//! Un adversaire vu du jeu. Rien de ce qu'il écrit n'est cru sans contrôle, et le jeu ne l'attend
//! jamais : muet, trop bavard ou incohérent, il est perdu et la course continue sans lui.
use crate::clock::Call;
use crate::message::{MAX_LINE, Message, Told, VERSION, now_ns};
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::marker::PhantomData;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::thread::{Builder, sleep};
use std::time::Duration;

const SECOND_NS: u64 = 1_000_000_000;
/// Du lancement à la première pose, chargement compris [supposé].
const START_NS: u64 = 10 * SECOND_NS;
/// Ensuite. Il donne une pose tous les centièmes de seconde, dès le lancement [supposé].
const SILENT_NS: u64 = 2 * SECOND_NS;
/// Débit permis, en octets par seconde : quatre fois celui d'un adversaire normal.
const RATE: u64 = 64 << 10;
/// Octets permis d'un coup : tout ce qu'un tube garde pendant que le jeu charge, deux fois.
const BURST: u64 = 128 << 10;
/// Une pose peut être datée un peu après la lecture de l'horloge, jamais plus.
const AHEAD_NS: u64 = SECOND_NS / 100;
/// Début gardé de ce qu'il écrit sur sa sortie d'erreur ; le reste est lu et jeté.
const MAX_ERRORS: usize = 4 << 10;

/// Messages contrôlés, à partir des octets reçus. Les heures viennent de [`now_ns`].
struct Reader {
    /// Début d'une ligne, plus courte que [`MAX_LINE`].
    rest: Vec<u8>,
    /// Octets encore permis.
    allowed: u64,
    refilled_ns: u64,
    started_ns: u64,
    heard_ns: u64,
    greeted: bool,
    ready: bool,
    flying: bool,
    late: bool,
    /// Date de la dernière pose, 0 avant la première.
    pose_ns: u64,
    passes: u32,
    time_s: f64,
    ended: bool,
}

impl Reader {
    fn new(now: u64) -> Self {
        Self {
            rest: vec![],
            allowed: BURST,
            refilled_ns: now,
            started_ns: now,
            heard_ns: now,
            greeted: false,
            ready: false,
            flying: false,
            late: false,
            pose_ns: 0,
            passes: 0,
            time_s: 0.0,
            ended: false,
        }
    }

    /// Ajoute les messages à `out`. Erreur : la raison de le déclarer perdu.
    fn feed(&mut self, bytes: &[u8], now: u64, out: &mut Vec<Message>) -> Result<(), &'static str> {
        let earned = (now - self.refilled_ns).min(BURST * SECOND_NS / RATE) * RATE / SECOND_NS;
        if earned > 0 {
            self.allowed = (self.allowed + earned).min(BURST);
            self.refilled_ns = now;
        }
        let left = self.allowed.checked_sub(bytes.len() as u64);
        self.allowed = left.ok_or("trop de messages")?;
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            if self.rest.len() + part.len() > MAX_LINE {
                return Err("message trop long");
            }
            self.rest.extend_from_slice(part);
            if self.rest.last() != Some(&b'\n') {
                break;
            }
            let line = &self.rest[..self.rest.len() - 1];
            let message = str::from_utf8(line).ok().and_then(Message::read);
            self.rest.clear();
            let message = message.ok_or("message refusé")?;
            self.follows(&message, now)?;
            self.heard_ns = now;
            out.push(message);
            if self.ended {
                break;
            }
        }
        Ok(())
    }

    /// Ce message peut-il venir maintenant ?
    fn follows(&mut self, m: &Message, now: u64) -> Result<(), &'static str> {
        let possible = match m {
            Message::Hello(VERSION) => !std::mem::replace(&mut self.greeted, true),
            Message::Hello(_) => return Err("programme d'une autre version du jeu"),
            _ if !self.greeted => false,
            Message::Pose(p) => {
                let onward = p.at_ns > std::mem::replace(&mut self.pose_ns, p.at_ns);
                onward && p.at_ns <= now + AHEAD_NS
            }
            Message::Shape(_) => self.pose_ns > 0,
            Message::Ready => !self.flying && !std::mem::replace(&mut self.ready, true),
            Message::Late { .. } => self.flying && !std::mem::replace(&mut self.late, true),
            Message::Flying => !std::mem::replace(&mut self.flying, true),
            Message::Pass { count, time_s } => {
                self.passes += 1;
                let onward = *time_s > std::mem::replace(&mut self.time_s, *time_s);
                self.flying && *count == self.passes && onward
            }
            Message::Arrived { time_s } => {
                self.ended = true;
                // Le dernier passage est l'arrivée : même temps.
                self.flying && self.passes > 0 && *time_s >= self.time_s
            }
            Message::Abandoned(_) | Message::Impossible(_) => {
                self.ended = true;
                true
            }
        };
        possible.then_some(()).ok_or("message inattendu")
    }

    /// À appeler après avoir lu tout ce qui attendait : un jeu lent n'est pas un adversaire muet.
    fn silent(&self, now: u64) -> bool {
        let late = if self.pose_ns == 0 {
            now - self.started_ns > START_NS
        } else {
            now - self.heard_ns > SILENT_NS
        };
        late && !self.ended
    }
}

/// Un programme `drone-pilot` en marche. Tué quand le fil qui l'a lancé se termine, même si le jeu
/// continue : le lancer depuis un fil qui dure ; ce type ne peut pas en changer.
pub struct Opponent {
    /// Absent une fois confié au fil qui attend sa fin.
    child: Option<Child>,
    /// Sa fermeture lui demande de s'arrêter. Une prise, pas un tube : écrire à un programme mort
    /// donne une erreur, sans le signal qui tuerait le jeu.
    input: Option<UnixStream>,
    /// Lignes qui n'ont pas encore pu partir.
    waiting: VecDeque<String>,
    output: ChildStdout,
    errors: ChildStderr,
    error_text: Vec<u8>,
    reader: Reader,
    lost: Option<&'static str>,
    _same_thread: PhantomData<*const ()>,
}

impl Opponent {
    /// `command` : le programme et ses options. Peut resservir.
    pub fn launch(command: &mut Command) -> io::Result<Self> {
        let (input, theirs) = UnixStream::pair()?;
        input.set_nonblocking(true)?;
        command.stdin(OwnedFd::from(theirs));
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = drone_bf_link::spawn(command);
        // Gardée ici, l'autre bout de la prise cacherait la mort du programme.
        command.stdin(Stdio::null());
        let mut child = child?;
        let missing = || io::Error::other("tube absent");
        let output = child.stdout.take().ok_or_else(missing)?;
        let errors = child.stderr.take().ok_or_else(missing)?;
        let opponent = Self {
            input: Some(input),
            waiting: VecDeque::new(),
            child: Some(child),
            output,
            errors,
            error_text: vec![],
            reader: Reader::new(now_ns()),
            lost: None,
            _same_thread: PhantomData,
        };
        for fd in [opponent.output.as_raw_fd(), opponent.errors.as_raw_fd()] {
            // SAFETY: le descripteur est ouvert ; ce bout du tube n'est qu'à nous.
            if unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(opponent)
    }

    /// Messages arrivés, sans jamais attendre. À appeler à chaque image.
    pub fn poll(&mut self) -> Vec<Message> {
        let mut out = vec![];
        if self.lost.is_none()
            && !self.reader.ended
            && let Err(why) = self.receive(&mut out)
        {
            self.lose(why);
        }
        self.hear_errors();
        out
    }

    /// Dit quelque chose à l'adversaire d'un duel, sans jamais attendre. S'il ne lit pas, une pose est
    /// perdue ; le reste part plus tard, dans l'ordre.
    pub fn tell(&mut self, what: &Told) {
        if !matches!(what, Told::Pose(_)) {
            self.waiting.push_back(format!("{what}\n"));
        }
        while let Some(line) = self.waiting.front() {
            if !send(&mut self.input, line) {
                return;
            }
            self.waiting.pop_front();
        }
        if matches!(what, Told::Pose(_)) {
            send(&mut self.input, &format!("{what}\n"));
        }
    }

    /// Donne un ordre, sans jamais attendre. Un adversaire qui n'en lit plus est perdu.
    pub fn call(&mut self, call: Call) {
        let line = format!("{call}\n");
        let sent = self.input.as_mut().map(|i| i.write(line.as_bytes()));
        if self.lost.is_none()
            && !self.reader.ended
            && !matches!(sent, Some(Ok(n)) if n == line.len())
        {
            self.lose("ordre non reçu");
        }
    }

    /// La course continue sans lui.
    pub fn stop(&mut self) {
        self.input = None;
        if self.lost.is_none() && !self.reader.ended {
            self.lose("arrêté par le jeu");
        }
    }

    /// Attend sa fin, une demi-seconde au plus : après, aucun fil ne reste.
    pub fn close(mut self) {
        self.input = None;
        if let Some(child) = self.child.take() {
            end(child);
        }
    }

    fn lose(&mut self, why: &'static str) {
        self.lost = Some(why);
        // Même figé, et son Betaflight avec lui.
        let _ = self.child.as_mut().map(Child::kill);
    }

    /// Une lecture par appel : au-delà, c'est lui qui attend, pas le jeu.
    fn hear_errors(&mut self) {
        let mut bytes = [0; MAX_ERRORS];
        if let Ok(n) = self.errors.read(&mut bytes) {
            let room = MAX_ERRORS - self.error_text.len();
            self.error_text.extend_from_slice(&bytes[..n.min(room)]);
        }
    }

    fn receive(&mut self, out: &mut Vec<Message>) -> Result<(), &'static str> {
        let mut bytes = [0; 16 << 10];
        let mut now = now_ns();
        // Le débit permis borne aussi cette boucle.
        while !self.reader.ended {
            match self.output.read(&mut bytes) {
                Ok(0) => return Err("programme arrêté"),
                Ok(n) => {
                    now = now_ns();
                    self.reader.feed(&bytes[..n], now, out)?;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err("lecture impossible"),
            }
        }
        if self.reader.silent(now) {
            return Err("adversaire muet");
        }
        Ok(())
    }

    /// Pourquoi il est perdu : le compter comme un abandon. `None` s'il vole ou a fini lui-même.
    pub fn lost(&self) -> Option<&'static str> {
        self.lost
    }

    /// Début de sa sortie d'erreur, pour le journal du jeu.
    pub fn errors(&self) -> String {
        let text = String::from_utf8_lossy(&self.error_text);
        let clean = |c: char| if c.is_control() && c != '\n' { ' ' } else { c };
        text.chars().map(clean).collect()
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }
}

/// Une ligne courte entre entière dans la prise, ou pas du tout.
fn send(input: &mut Option<UnixStream>, line: &str) -> bool {
    let sent = input.as_mut().map(|i| i.write(line.as_bytes()));
    matches!(sent, Some(Ok(n)) if n == line.len())
}

impl Drop for Opponent {
    /// Ne fait jamais attendre le jeu : un autre fil lui laisse une demi-seconde pour s'arrêter et
    /// effacer son dossier, puis le tue.
    fn drop(&mut self) {
        self.input = None;
        let Some(child) = self.child.take() else {
            return;
        };
        // Sans fil disponible, il s'arrête quand même : son entrée est fermée.
        let thread = Builder::new().name("adversaire-fin".into());
        let _ = thread.spawn(move || end(child));
    }
}

/// Son entrée est fermée : lui laisse une demi-seconde, puis le tue.
fn end(mut child: Child) {
    for _ in 0..100 {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 100 * SECOND_NS;

    fn all(text: &[u8]) -> Result<Vec<Message>, &'static str> {
        let mut out = vec![];
        Reader::new(T0).feed(text, T0, &mut out).map(|()| out)
    }

    fn after_hello(line: &str) -> Result<Vec<Message>, &'static str> {
        all(format!("PILOTE 2\n{line}\n").as_bytes())
    }

    #[test]
    fn a_flight_is_read_however_it_is_cut() {
        let text = "PILOTE 2\nPOSE 5 1 -2 3 0 0 0 1\nPRET\nVOL\nRETARD 1.5\nPASSAGE 1 2.5\nARRIVEE 9.25\nn'importe quoi\n";
        let whole = all(text.as_bytes()).unwrap();
        assert_eq!(whole.len(), 7, "ce qui suit la fin est ignoré");
        assert_eq!(whole[6], Message::Arrived { time_s: 9.25 });
        let (mut reader, mut out) = (Reader::new(T0), vec![]);
        for byte in text.as_bytes() {
            if !reader.ended {
                reader.feed(&[*byte], T0, &mut out).unwrap();
            }
        }
        assert_eq!(out, whole);
    }

    #[test]
    fn each_message_survives_writing() {
        let pose = Message::Pose(crate::message::Pose {
            at_ns: u64::MAX,
            position: glam::DVec3::new(-9999.9, 1e-4, 9999.9),
            attitude: glam::DQuat::from_xyzw(0.5, -0.5, 0.5, -0.5),
        });
        let why = "é".repeat(500) + "\n";
        let long = Message::Abandoned(why).to_string();
        assert!(pose.to_string().len() < 200 && long.len() < MAX_LINE);
        assert_eq!(Message::read(&pose.to_string()), Some(pose));
        let shape = Message::Shape(crate::seat::Shape {
            speed_mps: 4.25,
            armed: true,
            crashed: true,
            laser: [0, 3, 1, 2],
            ..Default::default()
        });
        assert_eq!(Message::read(&shape.to_string()), Some(shape));
        for told in [
            Told::Laser { rotor: 3, hits: 2 },
            Told::Shot(glam::DVec3::new(-1.5, 2.0, 3.25)),
            Told::Respawn(1),
            Told::Pause,
            Told::Resume,
        ] {
            assert_eq!(Told::read(&told.to_string()), Some(told));
        }
        for line in [
            "HELICE 4 1",
            "HELICE 0 4",
            "TIR 0 NaN 0",
            "TIR 0 0",
            "DEPART -1",
            "PAUSE 1",
            "X 1",
        ] {
            assert_eq!(Told::read(line), None, "{line}");
        }
        assert!(Message::read(&long).is_some());
        let line = Message::Abandoned("a\nARRIVEE 1".into()).to_string();
        assert!(!line.contains('\n'));
    }

    #[test]
    fn absurd_messages_lose_the_opponent() {
        for line in [
            "POSE 5 NaN 0 0 0 0 0 1",
            "POSE 5 0 inf 0 0 0 0 1",
            "POSE 5 0 0 1e300 0 0 0 1",
            "POSE 5 0 0 0 0 0 0 NaN",
            "POSE 5 0 0 0 0 0 0 0",
            "POSE 5 0 0 0 0 0 1",
            "POSE -5 0 0 0 0 0 0 1",
            "POSE 200000000000 0 0 0 0 0 0 1",
            "POSE 6 0 0 0 0 0 0 1\nPOSE 5 0 0 0 0 0 0 1",
            "PASSAGE 1 2",
            "VOL\nPASSAGE 2 2",
            "VOL\nPASSAGE 1 NaN",
            "VOL\nPASSAGE 1 3\nPASSAGE 2 2",
            "VOL\nPASSAGE 1 3\nPASSAGE 2 3",
            "VOL\nPASSAGE 1 0",
            "VOL\nPASSAGE 1 3\nARRIVEE 0",
            "POSE 5 0 0 0 0 0 0 1\nPOSE 5 1 0 0 0 0 0 1",
            "ETAT 0 1 0 0 0 1 0 0 0 0",
            "POSE 5 0 0 0 0 0 0 1\nETAT NaN 1 0 0 0 1 0 0 0 0",
            "POSE 5 0 0 0 0 0 0 1\nETAT 0 2 0 0 0 1 0 0 0 0",
            "POSE 5 0 0 0 0 0 0 1\nETAT 0 1 0 0 0 1 0 0 0 4",
            "POSE 5 0 0 0 0 0 0 1\nETAT 0 1 0 0 0 1 0 0 0",
            "VOL\nARRIVEE 1",
            "VOL\nVOL",
            "PRET\nPRET",
            "VOL\nPRET",
            "RETARD 2",
            "VOL\nRETARD 2\nRETARD 3",
            "PILOTE 2",
            "ABANDON a\u{7}",
            "",
        ] {
            assert!(after_hello(line).is_err(), "accepté : {line}");
        }
        assert!(after_hello("POSE 5 0 0 0 0 0 0 1").is_ok());
        assert!(all(b"VOL\n").is_err(), "sans version");
        assert!(all(b"PILOTE 1\n").is_err());
        assert!(all(b"PILOTE 2\nABANDON \xff\n").is_err());
        let endless = vec![b'a'; MAX_LINE + 1];
        assert_eq!(all(&endless), Err("message trop long"));
    }

    #[test]
    fn a_chatterbox_is_lost_and_a_slow_game_is_not_fooled() {
        let pose = |ns: u64| format!("POSE {ns} 1.2345 1.2345 1.2345 0 0 0 1.000000\n");
        // Cent poses par seconde pendant une heure, puis rien pendant 1,9 s : normal.
        let (mut reader, mut out) = (Reader::new(T0), vec![]);
        reader.feed(b"PILOTE 2\n", T0, &mut out).unwrap();
        let mut now = T0;
        for _ in 0..360_000 {
            now += SECOND_NS / 100;
            out.clear();
            reader.feed(pose(now).as_bytes(), now, &mut out).unwrap();
        }
        assert!(!reader.silent(now + 19 * SECOND_NS / 10));
        assert!(reader.silent(now + 21 * SECOND_NS / 10));
        // Dix mille par seconde : perdu avant 2 s.
        let start = now;
        let end = loop {
            now += SECOND_NS / 10_000;
            if let Err(why) = reader.feed(pose(now).as_bytes(), now, &mut out) {
                break why;
            }
            assert!(now < start + 2 * SECOND_NS);
        };
        assert_eq!(end, "trop de messages");
    }

    #[test]
    fn loading_after_the_greeting_is_not_silence() {
        let (mut reader, mut out) = (Reader::new(T0), vec![]);
        let hello = T0 + SECOND_NS / 10;
        reader.feed(b"PILOTE 2\n", hello, &mut out).unwrap();
        assert!(!reader.silent(T0 + 9 * SECOND_NS));
        assert!(reader.silent(T0 + 11 * SECOND_NS));
        // En vol, deux secondes seulement.
        let pose = T0 + 9 * SECOND_NS;
        let line = format!("POSE {pose} 0 0 0 0 0 0 1\n");
        reader.feed(line.as_bytes(), pose, &mut out).unwrap();
        assert!(!reader.silent(pose + SECOND_NS));
        assert!(reader.silent(pose + 3 * SECOND_NS));
    }

    /// Le jeu reste en pause dix jours : le calcul ne déborde pas, et rien ne s'accumule.
    #[test]
    fn a_long_pause_earns_no_more_than_one_burst() {
        let (mut reader, mut out) = (Reader::new(T0), vec![]);
        reader.feed(b"PILOTE 2\n", T0, &mut out).unwrap();
        let now = T0 + 10 * 86_400 * SECOND_NS;
        reader.feed(b"", now, &mut out).unwrap();
        assert_eq!(reader.allowed, BURST);
        let flood = vec![b'\n'; BURST as usize + 1];
        assert_eq!(reader.feed(&flood, now, &mut out), Err("trop de messages"));
    }

    fn start(script: &str) -> Opponent {
        let mut sh = Command::new("sh");
        sh.args(["-c", script]);
        Opponent::launch(&mut sh).unwrap()
    }

    fn until(what: &str, mut ok: impl FnMut() -> bool) {
        let limit = now_ns() + 3 * SECOND_NS;
        while !ok() {
            assert!(now_ns() < limit, "{what}");
            sleep(Duration::from_millis(1));
        }
    }

    /// État donné par le système : `Z` pour un programme mort que personne n'a encore attendu.
    fn state(pid: u32) -> Option<char> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit(") ").next()?.chars().next()
    }

    #[test]
    fn a_lost_opponent_is_killed_at_once() {
        let mut liar = start("echo POSE; exec sleep 60");
        let pid = liar.pid().unwrap();
        until("jamais perdu", || {
            liar.poll();
            liar.lost().is_some()
        });
        assert_eq!(liar.lost(), Some("message refusé"));
        // Encore tenu par le jeu : c'est bien la perte qui l'arrête, pas la fermeture.
        until("toujours en marche", || state(pid) == Some('Z'));
    }

    /// Il ne lit plus : le jeu n'attend pas, les poses se perdent, les demandes arrivent ensuite, une
    /// fois chacune et dans l'ordre.
    #[test]
    fn a_full_pipe_loses_poses_but_no_order() {
        let mut busy = start("echo PILOTE 2; sleep 0.5; grep -v POSE >&2");
        let pose = Told::Pose(crate::message::Pose {
            at_ns: 1,
            position: glam::DVec3::ZERO,
            attitude: glam::DQuat::IDENTITY,
        });
        let before = now_ns();
        for k in 0..4_000 {
            busy.tell(&pose);
            if k % 40 == 0 {
                busy.tell(&Told::Respawn(k / 40));
            }
        }
        assert!(now_ns() - before < SECOND_NS / 4, "le jeu a attendu");
        assert!(!busy.waiting.is_empty(), "le tube n'a jamais été plein");
        until("demandes perdues", || {
            busy.tell(&pose);
            busy.poll();
            busy.waiting.is_empty()
        });
        busy.input = None;
        let all: String = (0..100).map(|k| format!("DEPART {k}\n")).collect();
        until("demandes non lues", || {
            busy.poll();
            busy.errors() == all
        });
    }

    #[test]
    fn its_error_output_is_bounded() {
        let mut loud = start("echo PILOTE 2; while :; do echo aaaaaaaaaaaaaaaaaaaa >&2; done");
        until("rien lu", || {
            loud.poll();
            loud.errors().len() == MAX_ERRORS
        });
        for _ in 0..100 {
            loud.poll();
        }
        assert!(loud.error_text.capacity() <= 2 * MAX_ERRORS);
        assert_eq!((loud.errors().len(), loud.lost()), (MAX_ERRORS, None));
    }

    #[test]
    fn closing_never_makes_the_game_wait() {
        let mut gone = start("echo PILOTE 2");
        until("fin non vue", || {
            gone.poll();
            gone.lost() == Some("programme arrêté")
        });

        let mut deaf = start("exec sleep 60");
        assert!(deaf.poll().is_empty());
        let pid = deaf.pid().unwrap();
        let before = now_ns();
        drop(deaf);
        assert!(now_ns() - before < SECOND_NS / 10);
        until("sourd toujours en marche", || state(pid).is_none());
    }
}

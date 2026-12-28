//! Un adversaire vu du jeu. Rien de ce qu'il écrit n'est cru sans contrôle, et le jeu ne l'attend
//! jamais : muet, trop bavard ou incohérent, il est perdu et la course continue sans lui.
use crate::message::{MAX_LINE, Message, VERSION, now_ns};
use std::io::{self, ErrorKind, Read};
use std::marker::PhantomData;
use std::os::fd::AsRawFd;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const SECOND_NS: u64 = 1_000_000_000;
/// Sans premier message [supposé].
const START_NS: u64 = 10 * SECOND_NS;
/// Ensuite. Il donne une pose tous les centièmes de seconde, dès le lancement [supposé].
const SILENT_NS: u64 = 2 * SECOND_NS;
/// Débit permis, en octets par seconde : quatre fois celui d'un adversaire normal.
const RATE: u64 = 64 << 10;
/// Octets permis d'un coup : tout ce qu'un tube garde pendant que le jeu charge, deux fois.
const BURST: u64 = 128 << 10;
/// Une pose peut être datée un peu après la lecture de l'horloge, jamais plus.
const AHEAD_NS: u64 = SECOND_NS / 100;

/// Messages contrôlés, à partir des octets reçus. Les heures viennent de [`now_ns`].
struct Reader {
    /// Début d'une ligne, plus courte que [`MAX_LINE`].
    rest: Vec<u8>,
    /// Octets encore permis.
    allowed: u64,
    refilled_ns: u64,
    heard_ns: u64,
    greeted: bool,
    flying: bool,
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
            heard_ns: now,
            greeted: false,
            flying: false,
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
                let ordered = p.at_ns >= std::mem::replace(&mut self.pose_ns, p.at_ns);
                ordered && p.at_ns <= now + AHEAD_NS
            }
            Message::Flying => !std::mem::replace(&mut self.flying, true),
            Message::Pass { count, time_s } => {
                self.passes += 1;
                self.flying && *count == self.passes && self.later(*time_s)
            }
            Message::Arrived { time_s } => {
                self.ended = true;
                self.flying && self.passes > 0 && self.later(*time_s)
            }
            Message::Abandoned(_) | Message::Impossible(_) => {
                self.ended = true;
                true
            }
        };
        possible.then_some(()).ok_or("message inattendu")
    }

    fn later(&mut self, time_s: f64) -> bool {
        time_s >= std::mem::replace(&mut self.time_s, time_s)
    }

    /// À appeler après avoir lu tout ce qui attendait : un jeu lent n'est pas un adversaire muet.
    fn silent(&self, now: u64) -> bool {
        let limit = if self.greeted { SILENT_NS } else { START_NS };
        !self.ended && now - self.heard_ns > limit
    }
}

/// Un programme `drone-pilot` en marche. Tué quand le fil qui l'a lancé se termine, même si le jeu
/// continue : le lancer depuis un fil qui dure ; ce type ne peut pas en changer.
pub struct Opponent {
    child: Child,
    /// Sa fermeture lui demande de s'arrêter.
    input: Option<ChildStdin>,
    output: ChildStdout,
    reader: Reader,
    lost: Option<&'static str>,
    _same_thread: PhantomData<*const ()>,
}

impl Opponent {
    /// `command` : le programme et ses options.
    pub fn launch(mut command: Command) -> io::Result<Self> {
        let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn()?;
        let missing = || io::Error::other("tube absent");
        let output = child.stdout.take().ok_or_else(missing)?;
        // SAFETY: le descripteur est ouvert ; ce bout du tube n'est qu'à nous.
        let done = unsafe { libc::fcntl(output.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
        let opponent = Self {
            input: child.stdin.take(),
            child,
            output,
            reader: Reader::new(now_ns()),
            lost: None,
            _same_thread: PhantomData,
        };
        if done == 0 {
            Ok(opponent)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Messages arrivés, sans jamais attendre. À appeler à chaque image.
    pub fn poll(&mut self) -> Vec<Message> {
        let mut out = vec![];
        if self.lost.is_none()
            && !self.reader.ended
            && let Err(why) = self.receive(&mut out)
        {
            self.lost = Some(why);
            // Même figé, et son Betaflight avec lui.
            let _ = self.child.kill();
        }
        out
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

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Opponent {
    /// Lui laisse une demi-seconde pour s'arrêter et effacer son dossier.
    fn drop(&mut self) {
        self.input = None;
        for _ in 0..100 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            sleep(Duration::from_millis(5));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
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
        all(format!("PILOTE 1\n{line}\n").as_bytes())
    }

    #[test]
    fn a_flight_is_read_however_it_is_cut() {
        let text =
            "PILOTE 1\nPOSE 5 1 -2 3 0 0 0 1\nVOL\nPASSAGE 1 2.5\nARRIVEE 9.25\nn'importe quoi\n";
        let whole = all(text.as_bytes()).unwrap();
        assert_eq!(whole.len(), 5, "ce qui suit la fin est ignoré");
        assert_eq!(whole[4], Message::Arrived { time_s: 9.25 });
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
            "VOL\nARRIVEE 1",
            "VOL\nVOL",
            "PILOTE 1",
            "ABANDON a\u{7}",
            "",
        ] {
            assert!(after_hello(line).is_err(), "accepté : {line}");
        }
        assert!(after_hello("POSE 5 0 0 0 0 0 0 1").is_ok());
        assert!(all(b"VOL\n").is_err(), "sans version");
        assert!(all(b"PILOTE 2\n").is_err());
        assert!(all(b"PILOTE 1\nABANDON \xff\n").is_err());
        let endless = vec![b'a'; MAX_LINE + 1];
        assert_eq!(all(&endless), Err("message trop long"));
    }

    #[test]
    fn a_chatterbox_is_lost_and_a_slow_game_is_not_fooled() {
        let pose = |ns: u64| format!("POSE {ns} 1.2345 1.2345 1.2345 0 0 0 1.000000\n");
        // Cent poses par seconde pendant une heure, puis rien pendant 1,9 s : normal.
        let (mut reader, mut out) = (Reader::new(T0), vec![]);
        reader.feed(b"PILOTE 1\n", T0, &mut out).unwrap();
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
    fn a_program_that_ends_or_ignores_us_never_holds_the_game() {
        let start = |script: &str| {
            let mut sh = Command::new("sh");
            sh.args(["-c", script]);
            Opponent::launch(sh).unwrap()
        };
        let mut gone = start("echo PILOTE 1");
        while gone.lost().is_none() {
            gone.poll();
            sleep(Duration::from_millis(1));
        }
        assert_eq!(gone.lost(), Some("programme arrêté"));

        let before = now_ns();
        let mut deaf = start("exec sleep 60");
        assert!(deaf.poll().is_empty());
        let pid = deaf.pid();
        drop(deaf);
        assert!(now_ns() - before < 3 * SECOND_NS);
        let there = std::path::PathBuf::from(format!("/proc/{pid}"));
        assert!(!there.exists());
    }
}

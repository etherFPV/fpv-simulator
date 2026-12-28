//! Duel : un adversaire tué ou figé à tout moment ne change rien pour le joueur ; sans temps réel, le
//! duel ne commence pas. Le vrai Betaflight des deux côtés.
use content_id::ContentId;
use drone_bf_link::SitlPaths;
use drone_core::World;
use drone_pilot::referee::{Outcome, PLAYER, RIVAL, Referee, Refusal};
use drone_pilot::seat::{Seat, SeatSetup};
use drone_rules::{Cone, DuelEnd, DuelEvent, DuelMode, DuelView};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::{HISTORY, Level};
use glam::DVec3;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

const PILOT: &str = env!("CARGO_BIN_EXE_drone-pilot");
const RULES: &str = "rust/crates/drone-headless/essais/duel-bando.toml";

fn repo() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    root.canonicalize().unwrap()
}

/// Dossier neuf.
fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("plante")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Betaflight lancés dans ce dossier.
fn inside(dir: &Path) -> Vec<i32> {
    let all = fs::read_dir("/proc").unwrap().flatten();
    let there = |p: &fs::DirEntry| {
        let cwd = fs::read_link(p.path().join("cwd"));
        cwd.is_ok_and(|cwd| cwd.starts_with(dir))
    };
    all.filter(there)
        .filter_map(|p| p.file_name().to_str()?.parse().ok())
        .collect()
}

fn signal(pid: i32, signal: i32) {
    // SAFETY: appel système sans pointeur.
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

/// Un duel entier vu du joueur, qui joue lui aussi seul.
struct Match {
    seat: Seat,
    referee: Referee,
    news: Vec<DuelEvent>,
    dir: PathBuf,
    /// Départ du joueur.
    start: DVec3,
}

impl Match {
    /// `rival` : ce qui précède la commande de l'adversaire.
    fn new(name: &str, level: &str, rival: &[&str]) -> Self {
        Self::late(name, level, rival, 0)
    }

    /// Le joueur est lancé seul, l'adversaire tant de secondes après.
    fn late(name: &str, level: &str, rival: &[&str], late_s: u64) -> Self {
        let dir = folder(name);
        let base = repo().join("extensions/etherfpv.base");
        let rules = fs::read_to_string(repo().join(RULES)).unwrap();
        let mode = Arc::new(DuelMode::from_toml(&rules, "etherfpv.base").unwrap());
        let catalog = ContentCatalog::open(&base).unwrap();
        let drone = ContentId::resolve("5inch-6s", "etherfpv.base").unwrap();
        let drone = catalog.drone(&drone).unwrap();
        let package = catalog.map(&mode.map).unwrap();
        let world = World::from_scene(&package.scene).unwrap();
        let camera = drone.params.camera.pos_m.into();
        let mut words = rival.iter().copied().chain([PILOT]);
        let mut command = Command::new(words.next().unwrap());
        command
            .args(words)
            .args(["bando", "--duel", RULES, "--niveau", level, "--dossier"])
            .arg(dir.join("adversaire"))
            .current_dir(repo());
        let mut seat = Seat::launch(SeatSetup {
            params: drone.params,
            betaflight: SitlPaths {
                elf: repo().join("external/betaflight/obj/main/betaflight_SITL.elf"),
                settings: drone.settings,
                workdir: dir.join("joueur"),
            },
            world: world.clone(),
            world_id: package.map_hash,
            mode: mode.clone(),
            damage: Level::Realistic,
            level: "debutant".into(),
            seed: 1,
            start: PLAYER,
        })
        .unwrap();
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(late_s) {
            sleep(Duration::from_millis(2));
            seat.tick(None, None).unwrap();
        }
        let start = mode.starts[PLAYER].ground;
        let session = &mut seat.session;
        let referee = Referee::new(session, mode, Cone::Normal, 1, world, camera, command).unwrap();
        Self {
            seat,
            referee,
            news: vec![],
            dir,
            start,
        }
    }

    fn step(&mut self) -> Result<Outcome, Refusal> {
        sleep(Duration::from_millis(2));
        let shot = self.referee.view().seats[PLAYER].shot_from;
        let other = self.referee.rival().map(|p| p.position);
        let shape = self.seat.tick(other, shot).unwrap();
        if shape.crashed {
            self.referee.crashed();
        }
        let from = self.news.len();
        let session = &mut self.seat.session;
        let outcome = self.referee.step(session, &mut self.news);
        for e in &self.news[from..] {
            if let DuelEvent::Respawn {
                seat: PLAYER,
                start,
            } = *e
            {
                self.seat.respawned(start);
            }
        }
        if self.referee.view().seats[PLAYER].fallen {
            self.referee.ask();
        }
        outcome
    }

    /// Joue jusqu'à ce que l'arbitre voie cela.
    fn until(&mut self, limit_s: u64, what: &str, ok: impl Fn(&DuelView) -> bool) {
        let limit = Instant::now() + Duration::from_secs(limit_s);
        loop {
            let outcome = self.step().unwrap();
            if ok(&self.referee.view()) {
                return;
            }
            assert_eq!(outcome, Outcome::Running, "{what}");
            assert!(Instant::now() < limit, "{what} : rien après {limit_s} s");
        }
    }

    /// L'adversaire vient d'être arrêté : le duel finit sans résultat, et le joueur vole toujours.
    fn ends_without_result(mut self) {
        let hits = |news: &[DuelEvent]| {
            let hit = |e: &&DuelEvent| matches!(e, DuelEvent::Hit { .. });
            news.iter().filter(hit).count()
        };
        let before = hits(&self.news);
        let laser = self.seat.session.snapshot().laser;
        self.seat.session.clear_stats();
        let stopped = Instant::now();
        while self.step().unwrap() != Outcome::Ended(DuelEnd::Lost) {
            assert!(
                stopped.elapsed() < Duration::from_secs(5),
                "toujours en jeu"
            );
        }
        let end_s = self.seat.session.snapshot().time_s;
        // Le vol libre continue, seul.
        let alone = Instant::now();
        while alone.elapsed() < Duration::from_secs(3) {
            sleep(Duration::from_millis(2));
            self.seat.tick(None, None).unwrap();
            self.referee
                .step(&mut self.seat.session, &mut self.news)
                .unwrap();
        }
        let s = *self.seat.session.snapshot();
        let lasted = s.time_s - end_s;
        assert!(lasted > 2.9, "le temps du joueur a ralenti : {lasted} s");
        assert!(s.poses[HISTORY - 1].position.is_finite());
        assert_eq!(hits(&self.news), before, "touche après la mort");
        assert_eq!(s.laser, laser, "hélice changée après la mort");
        assert_eq!(self.news.last(), Some(&DuelEvent::End(DuelEnd::Lost)));
        let stats = self.seat.session.stats();
        let share = stats.replies as f64 / stats.steps as f64;
        assert!(share >= 0.99 && stats.slowdowns == 0, "{stats:?}");
        let gone = Instant::now();
        while !inside(&self.dir.join("adversaire")).is_empty() {
            assert!(gone.elapsed() < Duration::from_secs(3), "Betaflight reste");
            sleep(Duration::from_millis(5));
        }
    }

    fn kill(&self) {
        signal(self.referee.rival_pid().unwrap() as i32, libc::SIGKILL);
    }
}

#[test]
#[ignore = "Betaflight"]
fn killed_before_the_first_shot() {
    let mut m = Match::new("abri", "moyen", &[]);
    // Son drone est au départ, comme après une réapparition.
    let begin = Instant::now();
    // Le joueur vole déjà : avant, son propre temps n'avance pas encore.
    while m.referee.rival().is_none() || !m.seat.session.snapshot().fc.armed {
        m.step().unwrap();
        assert!(begin.elapsed() < Duration::from_secs(20));
    }
    assert!(m.referee.view().seats[RIVAL].protected);
    m.kill();
    m.ends_without_result();
}

/// À 250 ms de jauge : cinquante de plus, et c'était une touche.
#[test]
#[ignore = "Betaflight"]
fn killed_while_about_to_hit() {
    let mut m = Match::new("jauge", "bon", &[]);
    m.until(120, "jauge pleine", |v| v.seats[RIVAL].gauge >= 0.83);
    m.kill();
    m.ends_without_result();
}

/// Figé sans mourir, et son Betaflight avec lui : il se tait, il ne sert plus de cible.
#[test]
#[ignore = "Betaflight"]
fn frozen_in_flight() {
    let mut m = Match::new("fige", "moyen", &[]);
    m.until(60, "en jeu", |v| !v.seats[RIVAL].protected);
    inside(&m.dir.join("adversaire"))
        .into_iter()
        .for_each(|pid| signal(pid, libc::SIGSTOP));
    signal(m.referee.rival_pid().unwrap() as i32, libc::SIGSTOP);
    m.ends_without_result();
}

/// Seul son Betaflight se fige : son drone immobile en l'air ne doit pas servir de cible.
#[test]
#[ignore = "Betaflight"]
fn a_rival_without_betaflight_is_lost() {
    let mut m = Match::new("betaflight-fige", "moyen", &[]);
    m.until(60, "en jeu", |v| !v.seats[RIVAL].protected);
    let betaflight = inside(&m.dir.join("adversaire"));
    assert_eq!(betaflight.len(), 1);
    signal(betaflight[0], libc::SIGSTOP);
    m.ends_without_result();
}

/// Quarante secondes de pause en plein duel : personne n'est perdu, rien ne bouge, rien n'est compté ;
/// ensuite, le duel reprend.
#[test]
#[ignore = "Betaflight"]
fn a_long_pause_changes_nothing() {
    let mut m = Match::new("pause", "moyen", &[]);
    m.until(60, "en jeu", |v| v.seats.iter().all(|s| !s.protected));
    m.seat.pause(true);
    // Le temps que l'ordre arrive des deux côtés.
    let asked = Instant::now();
    while asked.elapsed() < Duration::from_millis(200) {
        assert_eq!(m.step().unwrap(), Outcome::Running);
    }
    let before = (m.referee.view(), m.news.len());
    let mine = m.seat.session.snapshot().poses[HISTORY - 1].position;
    let rival = m.referee.rival().unwrap();
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(40) {
        assert_eq!(
            m.step().unwrap(),
            Outcome::Running,
            "perdu pendant la pause"
        );
    }
    assert_eq!((m.referee.view(), m.news.len()), before);
    let still = m.seat.session.snapshot().poses[HISTORY - 1].position;
    let (now, moved) = (m.referee.rival().unwrap(), "il a bougé pendant la pause");
    assert!(still == mine && now.position == rival.position, "{moved}");
    assert!(now.at_ns > rival.at_ns + 39_000_000_000, "poses arrêtées");

    m.seat.pause(false);
    m.until(10, "reprise", |v| {
        v.left_ns + 3_000_000_000 < before.0.left_ns
    });
    let now = m.referee.rival().unwrap();
    assert!(
        now.position.distance(rival.position) > 0.5,
        "il ne repart pas"
    );
}

/// L'adversaire arrive neuf secondes après : le joueur a quitté son départ, et le duel commence.
#[test]
#[ignore = "Betaflight"]
fn a_late_rival_still_gets_a_duel() {
    let mut m = Match::late("retard", "moyen", &[], 9);
    let start = m.seat.session.snapshot().poses[HISTORY - 1].position;
    let from = m.start;
    assert!(start.distance(from) > 2.0, "encore au départ : {start}");
    m.until(40, "en jeu", |v| v.seats.iter().all(|s| !s.protected));
    let left = m.referee.view().left_ns;
    m.until(10, "le temps passe", |v| v.left_ns + 1_000_000_000 < left);
}

/// Partie jamais classée : un duel entier ne laisse ni record, ni dossier de profil.
#[test]
#[ignore = "Betaflight"]
fn a_whole_duel_writes_no_record() {
    let mut m = Match::new("sans-record", "bon", &[]);
    let limit = Instant::now() + Duration::from_secs(300);
    while !matches!(
        m.step().unwrap(),
        Outcome::Ended(DuelEnd::Won(_) | DuelEnd::Draw)
    ) {
        assert!(Instant::now() < limit, "duel sans fin");
    }
    assert!(m.seat.session.records().is_none(), "un profil est ouvert");
    assert!(m.seat.session.poll_records().is_empty());
    let mut folders = vec![m.dir.clone()];
    while let Some(dir) = folders.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let name = entry.file_name();
            assert!(name != "profiles" && name != "records", "{entry:?}");
            if entry.file_type().unwrap().is_dir() {
                folders.push(entry.path());
            }
        }
    }
}

/// Décision 53 : pas de duel, une raison claire, et aucun point.
#[test]
#[ignore = "Betaflight"]
fn without_real_time_the_duel_does_not_start() {
    let mut m = Match::new("sans-temps-reel", "moyen", &["prlimit", "--rtprio=0:0"]);
    let begin = Instant::now();
    let refusal = loop {
        match m.step() {
            Ok(outcome) => assert_eq!(outcome, Outcome::Running),
            Err(refusal) => break refusal,
        }
        assert!(begin.elapsed() < Duration::from_secs(40), "jamais refusé");
    };
    assert_eq!(
        refusal.to_string(),
        "Duel indisponible : temps réel refusé par le système"
    );
    assert!(m.news.is_empty(), "{:?}", m.news);
}

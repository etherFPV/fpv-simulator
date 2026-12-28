//! La course contre l'ordinateur vue de l'appelant : adversaires choisis, puis suivis.
use crate::catalog::{DsCatalog, known_to_rivals};
use crate::session::{Failure, event};
use crate::types::*;
use drone_params::DroneParams;
use drone_pilot::level::Level;
use drone_pilot::message::now_ns;
use drone_pilot::versus::{MAX_RIVALS, Move, News, Phase as Race, Versus};
use drone_rules::Standing;
use drone_runtime::{Event, EventKind, GameEvent, Level as Damage, Phase, Session};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use weather::{Setup, Weather};

/// Temps perdu par la simulation du joueur au-delà duquel son temps est dit perturbé : le même
/// que pour un adversaire [supposé].
const LATE_NS: i64 = 1_000_000_000;

/// Un adversaire choisi, pas encore lancé.
pub struct Choice {
    pub program: PathBuf,
    pub extension: PathBuf,
    pub map: String,
    pub workdir: PathBuf,
    pub seed: u64,
    pub level: u32,
    /// En duel seulement.
    pub cone: u32,
}

/// La météo du joueur, telle qu'un adversaire la relit dans le catalogue.
pub struct Wind {
    pub id: String,
    pub seed: u64,
    pub shelter: f64,
}

impl Choice {
    /// Refuse la météo où ce niveau n'arrive pas au bout, plutôt que de le faire voler sans elle.
    pub fn check_wind(&self, setup: &Setup) -> Result<(), Failure> {
        let name = level(self.level)?;
        let most = Level::named(name).map_or(0.0, |l| l.max_gust_mps);
        let gust = setup.scenario.gust_mps * (1.0 - setup.shelter);
        if gust <= most {
            return Ok(());
        }
        let name = if name == "debutant" {
            "débutant"
        } else {
            name
        };
        let why = format!(
            "Trop de vent pour un adversaire {name} : rafales de {gust:.0} m/s, {most:.0} au plus. \
             Choisis un temps plus calme"
        );
        Err(Failure::Race(DS_ERROR_RACE_WIND, why))
    }

    /// Carte, drone et programme connus : un refus arrive ici, jamais en pleine course. `drone` :
    /// celui qui doit avoir un tracé sur cette carte.
    pub fn check(
        &self,
        catalog: &DsCatalog,
        drone: Option<&DroneParams>,
        map_id: &[u8; 32],
    ) -> Result<(), Failure> {
        level(self.level)?;
        if !self.program.is_file() {
            let path = self.program.display();
            let why = format!("Programme absent : {path}");
            return Err(Failure::Race(DS_ERROR_RACE_PROGRAM, why));
        }
        known_to_rivals(self.map.as_bytes())?;
        if catalog.map_hash(self.map.as_bytes())? != *map_id {
            return Err(Failure::Argument("Adversaire sur une autre carte"));
        }
        // Un duel ne suit aucun tracé.
        drone.map_or(Ok(()), |d| catalog.has_trace(self.map.as_bytes(), d))
    }

    /// Duel : le mode est relu dans le catalogue, les chocs sont ceux du joueur.
    pub fn duel_command(&self, mode: &str, drone: &str, damage: Damage, elf: &Path) -> Command {
        let mut c = Command::new(&self.program);
        c.args([&self.map, "--duel", mode, "--drone", drone]);
        c.args(["--niveau", level(self.level).unwrap_or("moyen")]);
        c.args(["--graine", &self.seed.to_string()]);
        let damage = match damage {
            Damage::Off => "aucun",
            Damage::Simplified => "simplifie",
            Damage::Realistic => "realiste",
        };
        c.args(["--degats", damage]);
        c.arg("--extension").arg(&self.extension);
        c.arg("--betaflight").arg(elf);
        c.arg("--dossier").arg(&self.workdir);
        c
    }

    fn command(
        &self,
        place: usize,
        drone: &str,
        laps: u32,
        elf: &Path,
        wind: Option<&Wind>,
    ) -> Command {
        let mut c = Command::new(&self.program);
        c.args([&self.map, "--drone", drone]);
        c.args(["--niveau", level(self.level).unwrap_or("moyen")]);
        c.args(["--graine", &self.seed.to_string()]);
        c.args(["--tours", &laps.to_string(), "--place", &place.to_string()]);
        c.arg("--extension").arg(&self.extension);
        c.arg("--betaflight").arg(elf);
        c.arg("--dossier").arg(&self.workdir);
        if let Some(w) = wind {
            c.args([
                "--meteo",
                &w.id,
                &w.seed.to_string(),
                &w.shelter.to_string(),
            ]);
        }
        c
    }
}

fn level(level: u32) -> Result<&'static str, Failure> {
    let names = ["debutant", "moyen", "bon"];
    let name = names.get(level as usize);
    name.copied().ok_or(Failure::Argument("Niveau inconnu"))
}

pub struct Rivals {
    versus: Versus,
    levels: Vec<u32>,
    laps: u32,
    /// Le joueur est à remettre au départ, puis cela est demandé, et pas encore vu.
    send_back: bool,
    returning: bool,
    /// Dernière mesure : temps de course et numéro du pas, si la simulation avançait.
    before: Option<(i64, u64)>,
    lag_ns: i64,
    paused: bool,
    /// Relancée de zéro avec chaque décompte, comme chez les adversaires.
    pub weather: Option<Arc<Weather>>,
    restart_wind: bool,
}

// SAFETY: `Versus` ne change de fil que pour `destroy`, tous les autres appels finis ; le libérer
// n'exige pas le fil qui l'a créé. Seule la fin de ce fil-là tue les adversaires.
unsafe impl Send for Rivals {}

impl Rivals {
    pub fn launch(
        choices: &[Choice],
        drone: &str,
        (passes, laps): (u32, u32),
        elf: &Path,
        wind: Option<&Wind>,
    ) -> Result<Self, Failure> {
        let commands = choices.iter().enumerate();
        let commands = commands.map(|(k, c)| c.command(k + 1, drone, laps, elf, wind));
        // L'attente avant le signal change avec les adversaires.
        let seed = choices.iter().fold(0, |all, c| all ^ c.seed);
        let versus = Versus::launch(commands.collect(), passes, laps, seed);
        Ok(Self {
            versus: versus.map_err(|e| {
                Failure::Race(DS_ERROR_RACE_PROGRAM, format!("Adversaire non lancé : {e}"))
            })?,
            levels: choices.iter().map(|c| c.level).collect(),
            laps,
            send_back: false,
            returning: false,
            before: None,
            lag_ns: 0,
            paused: false,
            weather: None,
            restart_wind: false,
        })
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.versus.set_paused(paused, now_ns());
    }

    pub fn close(self) {
        self.versus.close();
    }

    /// Après chaque lecture des événements du vol. Vrai : remettre le joueur au départ.
    pub fn follow(&mut self, f: &mut Session, new: &[Event], out: &mut Vec<DsEvent>) -> bool {
        let v = f.snapshot();
        let now = now_ns();
        let step = v.poses[v.poses.len() - 1].step;
        let mut moves = vec![];
        for e in new {
            let EventKind::Game(game) = &e.kind else {
                continue;
            };
            let what = match game {
                GameEvent::Takeoff => Move::Takeoff,
                GameEvent::Gate { .. } => Move::Pass,
                GameEvent::Respawn | GameEvent::LeftMap => Move::LapLost,
                _ => continue,
            };
            self.returning &= *game != GameEvent::Respawn;
            // L'heure de la mesure, ramenée au pas de l'événement.
            let since = step.saturating_sub(e.step) * 1_000_000;
            moves.push((now.saturating_sub(since), what));
        }
        let ready = v.phase == Phase::Flying
            && v.fc.seq > 0
            // Armé, le vent ne pourrait pas repartir de zéro.
            && !v.maybe_armed
            && v.fc.blocks.is_empty()
            && !self.send_back
            && !self.returning;
        let runs = matches!(v.phase, Phase::Flying | Phase::Frozen);
        let waiting = self.versus.phase() == Race::Waiting;
        let news = self.versus.update(ready, &moves, now);
        self.restart_wind |= waiting && self.versus.phase() != Race::Waiting;
        if self.restart_wind {
            // File pleine : redemandé à l'appel suivant.
            self.restart_wind = self.weather.is_some() && !f.set_weather(self.weather.clone());
        }
        self.measure(runs, now, step, out);
        for n in news {
            self.send_back |= matches!(n, News::TooEarly | News::FalseStart);
            out.push(announce(&n, self.versus.phase() == Race::Waiting));
        }
        self.send_back
    }

    /// Le retour au départ est demandé.
    pub fn sent_back(&mut self) {
        (self.send_back, self.returning) = (false, true);
    }

    fn measure(&mut self, runs: bool, now: u64, step: u64, out: &mut Vec<DsEvent>) {
        let racing = self.versus.phase() == Race::Running && runs && !self.paused;
        let here = racing.then(|| (self.versus.time_ns(now) as i64, step));
        if let Some(((t0, s0), (t1, s1))) = self.before.zip(here) {
            let was_late = self.is_late();
            self.lag_ns += t1 - t0 - s1.saturating_sub(s0) as i64 * 1_000_000;
            if self.is_late() && !was_late {
                out.push(announce(&News::Late(0), false));
            }
        }
        self.before = here;
    }

    fn is_late(&self) -> bool {
        self.lag_ns > LATE_NS
    }

    pub fn view(&self, delay_s: f64) -> DsRace {
        let now = now_ns() - (delay_s * 1e9) as u64;
        let contest = self.versus.contest();
        let seats = std::array::from_fn(|k| {
            if k > self.levels.len() {
                return DsRaceSeat::default();
            }
            let standing = contest.standing(k);
            let gap = contest.gap(k, 0).filter(|_| k > 0);
            let shown = self.versus.pose(k, now);
            let (at, speed) = shown.map_or(Default::default(), |(p, v)| {
                let q = p.attitude;
                ((p.position.to_array(), [q.w, q.x, q.y, q.z]), v.to_array())
            });
            DsRaceSeat {
                state: match standing {
                    Standing::Racing => DS_SEAT_RACING,
                    Standing::Finished(_) => DS_SEAT_FINISHED,
                    Standing::Out => DS_SEAT_OUT,
                },
                rank: contest.rank(k),
                laps: contest.laps(k),
                level: k.checked_sub(1).map_or(0, |k| self.levels[k]),
                time_ns: match standing {
                    Standing::Finished(ns) => ns,
                    _ => 0,
                },
                gap_ns: gap.unwrap_or(0),
                has_gap: gap.is_some().into(),
                late: (self.versus.is_late(k) || k == 0 && self.is_late()).into(),
                shown: shown.is_some().into(),
                reserved: 0,
                position_m: at.0,
                attitude_wxyz: at.1,
                velocity_mps: speed,
            }
        });
        let (phase, countdown_s) = match self.versus.phase() {
            Race::Waiting => (DS_RACE_WAITING, 0),
            Race::Countdown(left) => (DS_RACE_COUNTDOWN, left),
            Race::Running => (DS_RACE_RUNNING, 0),
            Race::Over => (DS_RACE_OVER, 0),
        };
        DsRace {
            phase,
            countdown_s,
            laps: self.laps,
            seat_count: 1 + self.levels.len() as u32,
            time_ns: self.versus.time_ns(now),
            seats,
        }
    }
}

const _: () = assert!(DS_MAX_RACE_SEATS == 1 + MAX_RIVALS);

fn announce(news: &News, waiting: bool) -> DsEvent {
    let (seat, what, text) = match news {
        News::Signal => (0, DS_RACE_SIGNAL, "Partez !".into()),
        News::TooEarly => (0, DS_RACE_TOO_EARLY, "Attends le départ".into()),
        News::FalseStart => {
            let text = "Faux départ : on recommence. Au second, dernière place";
            (0, DS_RACE_FALSE_START, text.into())
        }
        News::Penalty => {
            let text = "Second faux départ : tu seras dernier";
            (0, DS_RACE_PENALTY, text.into())
        }
        News::Out(k, why) if waiting => {
            let text = format!("Course sans l'adversaire {k} : {why}");
            (*k, DS_RACE_OUT, text)
        }
        News::Out(k, why) => (*k, DS_RACE_OUT, format!("Adversaire {k} : abandon, {why}")),
        News::Late(0) => {
            let text = "La machine ne suit pas : ton temps est faussé";
            (0, DS_RACE_LATE, text.into())
        }
        News::Late(k) => {
            let text = format!("La machine ne suit pas : adversaire {k} ralenti, course faussée");
            (*k, DS_RACE_LATE, text)
        }
        News::Finished(0) => (0, DS_RACE_FINISHED, "Arrivée !".into()),
        News::Finished(k) => (*k, DS_RACE_FINISHED, format!("Adversaire {k} arrivé")),
        News::Over => (0, DS_RACE_OVER_NEWS, "Course finie".into()),
    };
    let mut event = event(0, DS_EVENT_RACE, what, &text);
    event.seat = seat as u32;
    if let News::Out(_, why) = news {
        event.data[0] = f64::from(match why {
            _ if waiting => DS_OUT_NOT_READY,
            why if why.starts_with("choc") => DS_OUT_CRASHED,
            _ => DS_OUT_OTHER,
        });
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use weather::Scenario;

    fn choice(level: u32) -> Choice {
        Choice {
            program: "p".into(),
            extension: "e".into(),
            map: "m".into(),
            workdir: "w".into(),
            seed: 1,
            level,
            cone: 0,
        }
    }

    #[test]
    fn the_reason_of_a_lost_rival_has_a_code() {
        let code = |why: &str, waiting| announce(&News::Out(2, why.into()), waiting).data[0];
        let crash = "choc à 5.6 m/s en [28.2, 48.5, 0.0]";
        assert_eq!(code(crash, false), f64::from(DS_OUT_CRASHED));
        assert_eq!(code("programme arrêté", false), f64::from(DS_OUT_OTHER));
        assert_eq!(
            code("pas prêt après 10 s", true),
            f64::from(DS_OUT_NOT_READY)
        );
    }

    /// Une seconde perdue par la simulation du joueur : dit une fois, et noté à sa place seulement.
    #[test]
    fn a_machine_too_slow_for_the_player_is_said_and_shown() {
        let script = std::env::temp_dir().join(format!("retard-{}.sh", std::process::id()));
        std::fs::write(&script, "echo PILOTE 2; echo PRET; cat").unwrap();
        let one = Choice {
            program: "sh".into(),
            map: script.to_str().unwrap().into(),
            ..choice(DS_LEVEL_GOOD)
        };
        let r = Rivals::launch(&[one], "d", (2, 1), Path::new("elf"), None);
        let mut r = r.unwrap_or_else(|e| panic!("{:?}", e.explain()));
        let begun = now_ns();
        while r.versus.phase() == Race::Waiting {
            assert!(now_ns() < begun + 3_000_000_000, "jamais prêt");
            r.versus.update(true, &[], now_ns());
            std::thread::sleep(Duration::from_millis(2));
        }
        let start = now_ns() + 6_000_000_000;
        r.versus.update(true, &[], start);
        assert_eq!(r.versus.phase(), Race::Running);
        let mut out = vec![];
        let mut at = |r: &mut Rivals, s: f64, step| {
            r.measure(true, start + (s * 1e9) as u64, step, &mut out);
            (out.len(), [0, 1].map(|k| r.view(0.0).seats[k].late))
        };
        assert_eq!(at(&mut r, 0.0, 0), (0, [0, 0]));
        assert_eq!(at(&mut r, 5.0, 4_100), (0, [0, 0]));
        // Une pause ne compte pas.
        r.paused = true;
        assert_eq!(at(&mut r, 25.0, 4_100), (0, [0, 0]));
        r.paused = false;
        assert_eq!(at(&mut r, 25.0, 4_100), (0, [0, 0]));
        assert_eq!(at(&mut r, 26.0, 4_900), (1, [1, 0]));
        assert_eq!(at(&mut r, 29.0, 4_900), (1, [1, 0]));
        assert_eq!((out[0].seat, out[0].object), (0, DS_RACE_LATE));
        r.close();
        std::fs::remove_file(script).unwrap();
    }

    /// Un contenu d'une autre extension : refusé au choix, pas perdu en pleine course.
    #[test]
    fn rivals_only_know_what_the_game_ships() {
        assert!(known_to_rivals(b"anneau-10").is_ok());
        let refused = known_to_rivals(b"ami.meteo/doux").unwrap_err().explain().1;
        assert!(refused.contains("ami.meteo/doux"), "{refused}");
    }

    /// Même vent que le joueur, au chiffre près ; trop fort, la course est refusée.
    #[test]
    fn rivals_get_the_wind_of_the_player_or_no_race() {
        let wind = Wind {
            id: "etherfpv.base/venteux".into(),
            seed: u64::MAX,
            shelter: 0.1 + 0.2,
        };
        let c = choice(DS_LEVEL_GOOD).command(1, "d", 3, Path::new("elf"), Some(&wind));
        let args: Vec<_> = c.get_args().map(|a| a.to_str().unwrap()).collect();
        let sent = args.iter().position(|a| *a == "--meteo").unwrap();
        assert_eq!(args[sent + 1], wind.id);
        assert_eq!(args[sent + 2].parse(), Ok(wind.seed));
        assert_eq!(args[sent + 3].parse(), Ok(wind.shelter));

        let gusty = include_str!("../../../../extensions/etherfpv.base/data/weather/rafales.toml");
        let mut setup = Setup {
            scenario: Scenario::from_toml(gusty).unwrap(),
            seed: 1,
            shelter: 0.0,
            ground_z_m: 0.0,
        };
        for level in [DS_LEVEL_BEGINNER, DS_LEVEL_MEDIUM, DS_LEVEL_GOOD] {
            let one = choice(level);
            // La météo la plus dure du jeu a été volée ; au-delà, rien n'est prouvé.
            setup.scenario.gust_mps = 13.0;
            assert!(one.check_wind(&setup).is_ok(), "niveau {level}");
            setup.scenario.gust_mps = 13.5;
            let (code, refused) = one.check_wind(&setup).unwrap_err().explain();
            assert_eq!(code, DS_ERROR_RACE_WIND);
            assert!(refused.contains("Trop de vent"), "{refused}");
            // À l'abri, les mêmes rafales n'entrent pas.
            setup.shelter = 1.0;
            assert!(one.check_wind(&setup).is_ok());
            setup.shelter = 0.0;
        }
    }
}

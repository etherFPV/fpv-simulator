//! Le duel laser vu de l'appelant : l'arbitre suivi à chaque lecture des événements.
use crate::race::Choice;
use crate::session::{Failure, event};
use crate::types::*;
use drone_core::World;
use drone_params::Camera;
use drone_pilot::message::now_ns;
use drone_pilot::referee::{LOST, Outcome, PLAYER, RIVAL, Referee, Refusal};
use drone_rules::{Cone, DuelEnd, DuelEvent, DuelMode, RELOAD_NS, REPAIR_NS, TOUCHES};
use drone_runtime::{Level, PoseSample, Session};
use glam::{DQuat, DVec3};
use std::path::Path;
use std::sync::Arc;

pub fn cone(cone: u32) -> Result<Cone, Failure> {
    let all = [Cone::Wide, Cone::Normal, Cone::Narrow];
    let cone = all.get(cone as usize);
    cone.copied().ok_or(Failure::Argument("Cône inconnu"))
}

/// Un duel lancé, jusqu'à la fermeture de la session.
pub struct Match {
    referee: Referee,
    mode: Arc<DuelMode>,
    level: u32,
    cone: u32,
    cone_in_image: f64,
    result: u32,
}

impl Match {
    /// `flight` : le vol du joueur, déjà lancé.
    pub fn launch(
        flight: &mut Session,
        mode: Arc<DuelMode>,
        choice: &Choice,
        world: World,
        (drone, lens): (&str, Camera),
        damage: Level,
        elf: &Path,
    ) -> Result<Self, Failure> {
        let width = cone(choice.cone)?;
        let command = choice.duel_command(mode.id.as_str(), drone, damage, elf);
        let camera = lens.pos_m.into();
        let half = |deg: f64| deg.to_radians().tan();
        let cone_in_image = half(mode.cone_deg(width)) / (0.5 * lens.fov_h_rad).tan();
        let (rules, seed) = (mode.clone(), choice.seed);
        let referee = Referee::new(flight, rules, width, seed, world, camera, command);
        Ok(Self {
            referee: referee.map_err(|e| {
                Failure::Failed(format!("Duel indisponible : adversaire non lancé, {e}"))
            })?,
            mode,
            level: choice.level,
            cone: choice.cone,
            cone_in_image,
            result: DS_RESULT_NONE,
        })
    }

    pub fn is_running(&self) -> bool {
        self.result == DS_RESULT_NONE
    }

    /// Le joueur demande à repartir. Refusé tant qu'il n'est pas tombé.
    pub fn ask(&mut self) -> Result<(), Failure> {
        if !self.referee.view().seats[PLAYER].fallen {
            let why =
                "En duel, on ne repart qu'après une chute, drone arrêté, ou coincé trois secondes";
            return Err(Failure::State(why));
        }
        self.referee.ask();
        Ok(())
    }

    /// Après chaque lecture des événements du vol. Vrai : le joueur vient d'être reposé.
    pub fn follow(&mut self, f: &mut Session, out: &mut Vec<DsEvent>) -> bool {
        if !self.is_running() {
            return false;
        }
        let mut news = vec![];
        let outcome = self.referee.step(f, &mut news);
        // Interrupteur baissé après une chute : comme dans les autres modes, c'est demander à repartir.
        if self.referee.view().seats[PLAYER].fallen && !f.snapshot().maybe_armed {
            self.referee.ask();
        }
        let sent_back = |e: &DuelEvent| matches!(e, DuelEvent::Respawn { seat: PLAYER, .. });
        out.extend(news.iter().map(announce));
        match outcome {
            Err(refusal) => {
                self.result = DS_RESULT_REFUSED;
                let mut e = say(PLAYER, DS_DUEL_REFUSED, &refusal.to_string());
                e.data[0] = f64::from(why(&refusal));
                out.push(e);
            }
            Ok(Outcome::Ended(end)) => self.result = result(end),
            Ok(Outcome::Running) => {}
        }
        news.iter().any(sent_back)
    }

    /// `me` : la pose montrée du joueur, avec le même retard.
    pub fn view(&mut self, me: &PoseSample, delay_s: f64) -> DsDuel {
        let v = self.referee.view();
        let at = now_ns() - (delay_s * 1e9) as u64;
        let rival = self.referee.rival_at(at).filter(|_| self.is_running());
        let noses = [
            Some((me.position, me.attitude)),
            rival.map(|(p, _)| (p.position, p.attitude)),
        ];
        let seats = std::array::from_fn(|k| {
            let s = &v.seats[k];
            let bearing = s.shot_from.zip(noses[k]);
            let shown = rival.filter(|_| k == RIVAL);
            let (at, turn, speed) = shown.map_or(Default::default(), |(p, v)| {
                let q = p.attitude;
                (p.position.to_array(), [q.w, q.x, q.y, q.z], v.to_array())
            });
            DsDuelSeat {
                score: s.score,
                idle_points: s.idle_points,
                points: s.points(),
                respawns: s.respawns,
                rotor_hits: s.laser.map(u32::from),
                gauge: s.gauge,
                reload: s.reload_ns as f64 / RELOAD_NS as f64,
                repair: s.repair_ns as f64 / REPAIR_NS as f64,
                respawn_ns: s.wait_ns,
                idle_ns: s.idle_left_ns.unwrap_or(0),
                sees: s.sees.into(),
                is_protected: s.protected.into(),
                fallen: s.fallen.into(),
                shot: s.shot_from.is_some().into(),
                shot_bearing_rad: bearing.map_or(0.0, |(from, (at, q))| bearing_rad(from - at, q)),
                shown: shown.is_some().into(),
                reserved: 0,
                position_m: at,
                attitude_wxyz: turn,
                velocity_mps: speed,
            }
        });
        DsDuel {
            result: self.result,
            level: self.level,
            cone: self.cone,
            touches: TOUCHES,
            left_ns: v.left_ns,
            cone_in_image: self.cone_in_image,
            seats,
            stands: std::array::from_fn(|k| DsStand {
                center_m: self.mode.stands[k].center_m,
                radius_m: self.mode.stands[k].radius_m,
                rest_ns: v.stands_ns[k],
            }),
        }
    }
}

/// Vu de dessus : 0 devant le nez, positif à droite.
fn bearing_rad(to: DVec3, attitude: DQuat) -> f64 {
    let nose = (attitude * DVec3::X).truncate();
    let to = to.truncate();
    (-nose.perp_dot(to)).atan2(nose.dot(to))
}

fn result(end: DuelEnd) -> u32 {
    match end {
        DuelEnd::Won(PLAYER) => DS_RESULT_WON,
        DuelEnd::Won(_) => DS_RESULT_LOST,
        DuelEnd::Draw => DS_RESULT_DRAW,
        DuelEnd::Lost => DS_RESULT_NO_RESULT,
    }
}

fn why(refusal: &Refusal) -> u32 {
    match refusal {
        Refusal::Priority => DS_REFUSED_PRIORITY,
        Refusal::Busy => DS_REFUSED_BUSY,
        Refusal::NotReady(PLAYER) => DS_REFUSED_PLAYER,
        Refusal::NotReady(_) | Refusal::Rival(_) => DS_REFUSED_RIVAL,
    }
}

fn say(seat: usize, what: u64, text: &str) -> DsEvent {
    DsEvent {
        seat: seat as u32,
        ..event(0, DS_EVENT_DUEL, what, text)
    }
}

fn announce(e: &DuelEvent) -> DsEvent {
    match *e {
        DuelEvent::Hit { seat: PLAYER, .. } => say(PLAYER, DS_DUEL_HIT, "Tu es touché"),
        DuelEvent::Hit { seat, .. } => say(seat, DS_DUEL_HIT, "Adversaire touché"),
        DuelEvent::Respawn { seat: PLAYER, .. } => {
            let text = "Nouveau drone. Baisser puis relever l'interrupteur pour armer";
            say(PLAYER, DS_DUEL_RESPAWN, text)
        }
        DuelEvent::Respawn { seat, .. } => say(seat, DS_DUEL_RESPAWN, ""),
        DuelEvent::Repaired { seat: PLAYER, .. } => {
            say(PLAYER, DS_DUEL_REPAIRED, "Hélices réparées")
        }
        DuelEvent::Repaired { seat, .. } => say(seat, DS_DUEL_REPAIRED, "Adversaire réparé"),
        DuelEvent::Idle { seat: PLAYER } => {
            say(PLAYER, DS_DUEL_IDLE, "Resté posé : un point à l'adversaire")
        }
        DuelEvent::Idle { seat } => say(
            seat,
            DS_DUEL_IDLE,
            "Adversaire resté posé : un point pour toi",
        ),
        DuelEvent::End(end) => {
            let text = match end {
                DuelEnd::Won(PLAYER) => "Duel gagné !",
                DuelEnd::Won(_) => "Duel perdu",
                DuelEnd::Draw => "Égalité",
                DuelEnd::Lost => LOST,
            };
            say(PLAYER, DS_DUEL_OVER, text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    /// Un tir venu de la droite du joueur est montré à droite, quel que soit son cap.
    #[test]
    fn a_shot_is_shown_from_where_it_came() {
        for yaw in [0.0, 1.0, -2.5] {
            let q = DQuat::from_rotation_z(yaw) * DQuat::from_rotation_y(0.4);
            let turn = DQuat::from_rotation_z(yaw);
            for (from, bearing) in [
                (DVec3::X, 0.0),
                (DVec3::NEG_Y + DVec3::Z, FRAC_PI_2),
                (DVec3::Y, -FRAC_PI_2),
            ] {
                assert!((bearing_rad(turn * from, q) - bearing).abs() < 1e-9);
            }
            assert!((bearing_rad(turn * DVec3::NEG_X, q).abs() - PI).abs() < 1e-9);
        }
    }

    /// La raison d'un duel sans adversaire arrive au joueur, et la fin a le bon côté.
    #[test]
    fn the_end_is_told_from_the_side_of_the_player() {
        let told = |end| (result(end), announce(&DuelEvent::End(end)));
        for (end, expected, text) in [
            (DuelEnd::Won(0), DS_RESULT_WON, "Duel gagné !"),
            (DuelEnd::Won(1), DS_RESULT_LOST, "Duel perdu"),
            (DuelEnd::Lost, DS_RESULT_NO_RESULT, LOST),
        ] {
            let (result, e) = told(end);
            assert_eq!((result, e.object), (expected, DS_DUEL_OVER));
            assert!(e.text.starts_with(text.as_bytes()), "{text}");
        }
    }
}

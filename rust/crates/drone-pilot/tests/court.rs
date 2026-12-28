//! Ce que l'arbitre fait du décor et des dates, sans programme ni Betaflight.
use drone_core::World;
use drone_pilot::message::Pose;
use drone_pilot::referee::{Court, PLAYER, RIVAL, Refusal};
use drone_pilot::seat::Shape;
use drone_rules::{Cone, DuelEnd, DuelEvents, DuelMode};
use glam::{DQuat, DVec3};
use std::sync::Arc;

const RULES: &str = include_str!("../../drone-headless/essais/duel-bando.toml");
const MS: u64 = 1_000_000;
const SECOND: u64 = 1_000 * MS;

struct Game {
    court: Court,
    now_ns: u64,
    places: [DVec3; 2],
    /// Âge de la pose de l'adversaire.
    age_ns: u64,
}

impl Game {
    /// Les deux drones passent leur protection, puis le joueur vise l'autre, à dix mètres.
    fn aiming(world: World) -> Self {
        let mode = Arc::new(DuelMode::from_toml(RULES, "etherfpv.base").unwrap());
        let mut g = Self {
            court: Court::new(mode, Cone::Normal, 1, world, DVec3::ZERO),
            now_ns: 100 * SECOND,
            places: [DVec3::ZERO, DVec3::Z * -10.0],
            age_ns: 0,
        };
        g.run(2_200);
        g
    }

    fn run(&mut self, steps: u32) {
        let shape = Shape {
            speed_mps: 1.0,
            armed: true,
            ready: true,
            ..Shape::default()
        };
        // L'axe du tir monte de 10 degrés dans le drone : il vise droit vers le bas.
        let down = DQuat::from_rotation_y(100f64.to_radians());
        for _ in 0..steps {
            self.now_ns += MS;
            let pose = |k: usize, at_ns| Pose {
                at_ns,
                position: self.places[k],
                attitude: down,
            };
            let me = pose(PLAYER, self.now_ns);
            let rival = pose(RIVAL, self.now_ns - self.age_ns);
            self.court
                .step((&shape, &me), (&shape, &rival), &mut DuelEvents::new());
        }
    }

    fn score(&self) -> u32 {
        self.court.duel.view().seats[PLAYER].score
    }
}

#[test]
fn the_scenery_hides_the_target() {
    let mut open = Game::aiming(World::empty());
    open.run(1_000);
    assert_eq!(open.score(), 1);
    // Un sol entre les deux.
    let mut hidden = Game::aiming(World::flat(-5.0));
    hidden.run(1_000);
    assert_eq!(hidden.score(), 0);
    assert!(!hidden.court.duel.view().seats[PLAYER].sees);
}

#[test]
fn an_old_pose_is_no_target_then_the_rival_is_lost() {
    let mut g = Game::aiming(World::empty());
    let (before, left) = (g.score(), g.court.duel.view().left_ns);
    g.age_ns = 60 * MS;
    g.run(2_000);
    assert_eq!(g.score(), before, "touché sur une pose ancienne");
    assert_eq!(g.court.duel.view().left_ns, left - 2 * SECOND);
    g.age_ns = 5 * SECOND;
    g.run(1);
    assert_eq!(g.court.duel.end(), Some(DuelEnd::Lost));
}

/// Un duel commence, ou dit pourquoi il ne commence pas.
#[test]
fn a_duel_that_does_not_start_is_refused() {
    let mode = Arc::new(DuelMode::from_toml(RULES, "etherfpv.base").unwrap());
    let mut court = Court::new(mode, Cone::Normal, 1, World::empty(), DVec3::ZERO);
    assert_eq!(court.late(100 * SECOND, false), None);
    assert_eq!(court.late(150 * SECOND, false), None);
    // La pause du joueur ne compte pas.
    assert_eq!(court.late(400 * SECOND, true), None);
    assert_eq!(court.late(410 * SECOND, false), None);
    let refusal = court.late(410 * SECOND + 1, false);
    assert_eq!(refusal, Some(Refusal::NotReady(PLAYER)));
    assert_eq!(
        refusal.unwrap().to_string(),
        "Duel indisponible : votre drone n'est pas prêt après une minute"
    );

    let mut g = Game::aiming(World::empty());
    assert_eq!(g.court.late(100 * SECOND, false), None);
    assert_eq!(g.court.late(900 * SECOND, false), None, "déjà commencé");
}

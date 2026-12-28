//! Ce qu'un adversaire sait de l'autre drone : seulement ce que sa caméra lui a montré, avec retard.
use drone_core::World;
use glam::{DQuat, DVec3};
use std::collections::VecDeque;

/// Format de l'image.
const ASPECT: f64 = 16.0 / 9.0;
/// La vitesse vient de deux places vues à cet écart de temps [supposé].
const COMPARE_S: f64 = 0.2;
/// Au-delà, la cible a été perdue entre deux regards.
const BLINK_S: f64 = 0.1;

/// Cible telle que le pilote l'a vue, à cet instant du vol.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub at_s: f64,
    pub position: DVec3,
    /// Estimée d'après les places vues ; nulle au premier regard.
    pub velocity: DVec3,
}

/// Caméra du drone, inclinée comme le veut le mode de jeu.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub place: DVec3,
    pub tilt: f64,
    /// Demi-largeur et demi-hauteur de l'image, à un mètre.
    half: [f64; 2],
}

impl Camera {
    pub fn new(place: DVec3, tilt_deg: f64, fov_h_rad: f64) -> Self {
        let wide = libm::tan(0.5 * fov_h_rad);
        Self {
            place,
            tilt: tilt_deg.to_radians(),
            half: [wide, wide / ASPECT],
        }
    }

    /// Cette cible est-elle dans l'image, sans rien devant ?
    pub fn sees(&self, world: &World, position: DVec3, attitude: DQuat, target: DVec3) -> bool {
        let eye = position + attitude * self.place;
        // Un tangage négatif lève l'axe : x devant, y à gauche, z en haut.
        let axes = attitude * DQuat::from_rotation_y(-self.tilt);
        let to = axes.inverse() * (target - eye);
        let [wide, high] = self.half;
        // Derrière lui, `to.x` est négatif : rien ne passe.
        to.y.abs() <= wide * to.x && to.z.abs() <= high * to.x && world.ray(eye, target).is_none()
    }
}

/// Mémoire de ce qu'il a vu.
pub struct Watch {
    delay_s: f64,
    /// Dates et places, de la plus ancienne à la plus récente.
    looks: VecDeque<(f64, DVec3)>,
}

impl Watch {
    pub fn new(delay_s: f64) -> Self {
        Self {
            delay_s,
            looks: VecDeque::new(),
        }
    }

    /// `target` : la place de la cible si elle est vue maintenant, sinon rien.
    pub fn look(&mut self, time_s: f64, target: Option<DVec3>) {
        if let Some(at) = target
            && self.looks.back().is_none_or(|l| time_s > l.0)
        {
            self.looks.push_back((time_s, at));
        }
        // Garde le dernier regard utile, et de quoi en tirer une vitesse.
        let old = time_s - self.delay_s - COMPARE_S;
        while self.looks.get(1).is_some_and(|l| l.0 <= old) {
            self.looks.pop_front();
        }
    }

    /// Ce qu'il en sait maintenant : rien de plus récent que sa réaction.
    pub fn known(&self, time_s: f64) -> Option<Seen> {
        let count = self
            .looks
            .partition_point(|l| l.0 <= time_s - self.delay_s + 1e-9);
        let (at_s, position) = *self.looks.get(count.checked_sub(1)?)?;
        let mut before = (at_s, position);
        for look in self.looks.range(..count).rev() {
            if before.0 - look.0 > BLINK_S {
                break;
            }
            before = *look;
            if at_s - look.0 >= COMPARE_S - 1e-9 {
                break;
            }
        }
        // Trop court, l'écart ne dit rien.
        let span = at_s - before.0;
        let velocity = if span >= 0.5 * COMPARE_S {
            (position - before.1) / span
        } else {
            DVec3::ZERO
        };
        Some(Seen {
            at_s,
            position,
            velocity,
        })
    }

    /// Il ne croit plus la cible là où il l'a vue.
    pub fn forget(&mut self) {
        self.looks.clear();
    }
}

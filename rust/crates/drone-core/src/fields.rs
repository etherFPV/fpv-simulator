//! Copie exacte de l'état en mots de 64 bits, pour le journal et les points de reprise.
//!
//! Chaque structure énumère ses champs une seule fois, dans `visit`. La même liste sert à
//! écrire et à relire : elles ne peuvent pas diverger.
use crate::{Sensors, State};
use glam::{DQuat, DVec3};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::SeedableRng;

/// Lit ou écrit des mots, dans l'ordre des appels.
pub struct Fields<'a> {
    words: &'a mut [u64],
    at: usize,
    loading: bool,
}

impl<'a> Fields<'a> {
    /// Écrit dans `words`, qui doit être assez grand.
    pub fn save(words: &'a mut [u64]) -> Self {
        Self {
            words,
            at: 0,
            loading: false,
        }
    }

    /// Relit des mots écrits par [`Fields::save`].
    pub fn load(words: &'a mut [u64]) -> Self {
        Self {
            words,
            at: 0,
            loading: true,
        }
    }

    pub fn used(&self) -> usize {
        self.at
    }

    pub fn u64(&mut self, x: &mut u64) {
        let word = &mut self.words[self.at];
        self.at += 1;
        if self.loading {
            *x = *word;
        } else {
            *word = *x;
        }
    }

    pub fn u32(&mut self, x: &mut u32) {
        let mut w = u64::from(*x);
        self.u64(&mut w);
        *x = w as u32;
    }

    pub fn bool(&mut self, x: &mut bool) {
        let mut w = u64::from(*x);
        self.u64(&mut w);
        *x = w != 0;
    }

    pub fn f64(&mut self, x: &mut f64) {
        let mut w = x.to_bits();
        self.u64(&mut w);
        *x = f64::from_bits(w);
    }

    pub fn f64s(&mut self, xs: &mut [f64]) {
        xs.iter_mut().for_each(|x| self.f64(x));
    }

    pub fn vec(&mut self, v: &mut DVec3) {
        self.f64s(v.as_mut());
    }

    pub fn quat(&mut self, q: &mut DQuat) {
        let mut a = q.to_array();
        self.f64s(&mut a);
        *q = DQuat::from_array(a);
    }
}

impl State {
    pub fn visit(&mut self, f: &mut Fields) {
        f.vec(&mut self.position);
        f.vec(&mut self.velocity);
        f.quat(&mut self.attitude);
        f.vec(&mut self.angular_momentum);
        f.f64s(&mut self.omega);
        let b = &mut self.battery;
        f.f64(&mut b.soc);
        f.f64(&mut b.vp);
        f.f64(&mut b.vb);
        f.f64(&mut b.low_time_s);
        f.bool(&mut b.empty);
        f.f64(&mut self.current);
        f.vec(&mut self.specific_force);
        f.vec(&mut self.angular_accel);
        f.f64s(self.delayed_cmd.as_flattened_mut());
    }
}

impl Sensors {
    /// L'amplitude du bruit, constante, n'en fait pas partie.
    pub fn visit(&mut self, f: &mut Fields) {
        let mut seed = self.rng.get_seed();
        for part in seed.chunks_exact_mut(8) {
            let mut w = u64::from_le_bytes(part.try_into().expect("8 octets"));
            f.u64(&mut w);
            part.copy_from_slice(&w.to_le_bytes());
        }
        let pos = self.rng.get_word_pos();
        let (mut low, mut high) = (pos as u64, (pos >> 64) as u64);
        f.u64(&mut low);
        f.u64(&mut high);
        self.rng = ChaCha8Rng::from_seed(seed);
        self.rng.set_word_pos(u128::from(high) << 64 | u128::from(low));
        f.vec(&mut self.gyro);
        f.vec(&mut self.accel_sum);
        f.f64(&mut self.count);
    }
}

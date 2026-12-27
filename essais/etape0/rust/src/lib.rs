//! Étape 0 : essai jetable. Pont entre Unreal et Betaflight, sans physique.
pub mod packets;
pub mod rt;
mod run;
mod sitl;

use std::ffi::{CStr, OsStr, c_char};
use std::os::unix::ffi::OsStrExt;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::Mutex;

/// Mesures de l'essai. `state` : 0 arrêté, 1 démarrage, 2 marche, 3 erreur.
/// `priority` : 0 normale, 1 nice -11, 2 temps réel.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct E0Stats {
    pub state: u32,
    pub priority: u32,
    pub steps: u64,
    pub replies: u64,
    /// Pas commencés avec plus de 1 ms de retard.
    pub late_steps: u64,
    pub wake_p50_us: f64,
    pub wake_p99_us: f64,
    pub wake_max_us: f64,
    /// Plus long trou entre deux réponses.
    pub max_gap_ms: f64,
}
const _: () = assert!(size_of::<E0Stats>() == 64);

static SESSION: Mutex<Option<run::Session>> = Mutex::new(None);

/// Version de l'API C.
#[unsafe(no_mangle)]
pub extern "C" fn e0_version() -> u32 {
    1
}

/// Lance l'essai et rend 0 aussitôt ; la suite se lit par `e0_stats`.
/// -1 : déjà lancé ou argument invalide.
///
/// # Safety
/// Chaque pointeur est nul ou désigne une chaîne C valide.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn e0_start(
    elf: *const c_char,
    config: *const c_char,
    workdir: *const c_char,
) -> i32 {
    if elf.is_null() || config.is_null() || workdir.is_null() {
        return -1;
    }
    // SAFETY: non nuls, et valides selon le contrat de la fonction.
    let path = |p| PathBuf::from(OsStr::from_bytes(unsafe { CStr::from_ptr(p) }.to_bytes()));
    let paths = sitl::Paths {
        elf: path(elf),
        config: path(config),
        workdir: path(workdir),
    };
    catch_unwind(|| {
        let mut g = SESSION.lock().unwrap();
        if g.is_some() {
            return -1;
        }
        *g = run::Session::start(paths).ok();
        if g.is_some() { 0 } else { -1 }
    })
    .unwrap_or(-1)
}

/// Écrit les mesures et rend 0, ou -1 si `out` est nul.
///
/// # Safety
/// `out` est nul ou désigne un `E0Stats` modifiable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn e0_stats(out: *mut E0Stats) -> i32 {
    if out.is_null() {
        return -1;
    }
    let read = || {
        let g = SESSION.lock().unwrap();
        g.as_ref().map(run::Session::stats).unwrap_or_default()
    };
    let Ok(s) = catch_unwind(read) else { return -1 };
    // SAFETY: non nul, et valide selon le contrat de la fonction.
    unsafe { out.write(s) };
    0
}

/// Copie le dernier message d'erreur, terminé par un zéro. Rend sa longueur complète.
///
/// # Safety
/// `buf` est nul ou désigne `len` octets modifiables.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn e0_last_error(buf: *mut c_char, len: usize) -> usize {
    let read = || {
        let g = SESSION.lock().unwrap();
        g.as_ref().map(run::Session::error).unwrap_or_default()
    };
    let e = catch_unwind(read).unwrap_or_default();
    if !buf.is_null() && len > 0 {
        let mut n = e.len().min(len - 1);
        while !e.is_char_boundary(n) {
            n -= 1;
        }
        // SAFETY: n + 1 <= len, et `buf` est valide selon le contrat de la fonction.
        unsafe {
            buf.copy_from_nonoverlapping(e.as_ptr().cast(), n);
            buf.add(n).write(0);
        }
    }
    e.len()
}

/// Arrête Betaflight et attend la fin du thread. Peut être répété.
#[unsafe(no_mangle)]
pub extern "C" fn e0_stop() -> i32 {
    let stop = || drop(SESSION.lock().unwrap().take());
    if catch_unwind(stop).is_ok() { 0 } else { -1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_one() {
        assert_eq!(e0_version(), 1);
    }
}

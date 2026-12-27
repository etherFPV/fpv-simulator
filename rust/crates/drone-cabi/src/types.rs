//! Structures partagées avec le C. Leurs tailles sont aussi vérifiées dans `tests/essai.c`.
//!
//! Mètres, secondes, radians, repère ENU (x est, y nord, z haut).

pub const DS_API_VERSION: u32 = 1;

pub const DS_OK: i32 = 0;
/// Pointeur nul, place inconnue ou valeur hors limites.
pub const DS_ERROR_ARGUMENT: i32 = 1;
/// Appel fait trop tôt ou trop tard.
pub const DS_ERROR_STATE: i32 = 2;
/// Contenu refusé ou système en échec.
pub const DS_ERROR_FAILED: i32 = 3;
/// Erreur interne : détruire la session.
pub const DS_ERROR_INTERNAL: i32 = 4;

pub const DS_PHASE_STARTING: u32 = 0;
pub const DS_PHASE_FLYING: u32 = 1;
pub const DS_PHASE_PAUSED: u32 = 2;
/// Betaflight muet : tout est figé jusqu'à sa réponse.
pub const DS_PHASE_FROZEN: u32 = 3;
pub const DS_PHASE_RESPAWNING: u32 = 4;

/// `object` : nouvelle phase.
pub const DS_EVENT_PHASE: u32 = 0;
/// `object` : objet touché ; `data` : point, normale, vitesse, impulsion.
pub const DS_EVENT_IMPACT: u32 = 1;
/// `object` : alerte de batterie.
pub const DS_EVENT_BATTERY: u32 = 2;
/// `object` : rang du portique ; `data` : fraction du pas, 1 dans le sens de l'azimut.
pub const DS_EVENT_GATE: u32 = 3;
/// Réglages enregistrés : Betaflight redémarre seul.
pub const DS_EVENT_FC_SAVED: u32 = 4;
/// Betaflight a planté : `relaunch` pour continuer.
pub const DS_EVENT_FC_CRASHED: u32 = 5;
pub const DS_EVENT_FC_SILENT: u32 = 6;
/// Réglages Betaflight inadaptés : armement bloqué.
pub const DS_EVENT_SETTINGS: u32 = 7;
/// Journal arrêté par une erreur du disque.
pub const DS_EVENT_RECORDING_STOPPED: u32 = 8;
/// Vol terminé par une erreur.
pub const DS_EVENT_FAILED: u32 = 9;
/// `object` : numéro de la demande.
pub const DS_EVENT_REQUEST_DONE: u32 = 10;
pub const DS_EVENT_REQUEST_FAILED: u32 = 11;
/// Radio trouvée, ou problème de radio.
pub const DS_EVENT_RADIO: u32 = 12;

pub const DS_BATTERY_OK: u32 = 0;
pub const DS_BATTERY_LOW: u32 = 1;
pub const DS_BATTERY_LAND: u32 = 2;
pub const DS_BATTERY_EMPTY: u32 = 3;

pub const DS_PRIORITY_NORMAL: u32 = 0;
pub const DS_PRIORITY_NICE: u32 = 1;
pub const DS_PRIORITY_REALTIME: u32 = 2;

/// Au départ : comme une radio débranchée.
pub const DS_INPUT_NONE: u32 = 0;
/// Première radio ou manette trouvée, réservée au jeu dès ce moment.
pub const DS_INPUT_RADIO: u32 = 1;
/// Voies données par `set_channels` : clavier ou essai.
pub const DS_INPUT_CALLER: u32 = 2;

pub const DS_OWNER_MENU: u32 = 0;
pub const DS_OWNER_DRONE: u32 = 1;

pub const DS_REFUSAL_NONE: u32 = 0;
pub const DS_REFUSAL_NO_DEVICE: u32 = 1;
pub const DS_REFUSAL_ARM_SWITCH: u32 = 2;
/// Remettre les gaz où ils étaient avant la pause.
pub const DS_REFUSAL_THROTTLE: u32 = 3;

pub const DS_ARM_FREE: u32 = 0;
pub const DS_ARM_FORCED_OFF: u32 = 1;
/// L'interrupteur doit repasser en bas.
pub const DS_ARM_SWITCH_LOW_FIRST: u32 = 2;
pub const DS_ARM_THROTTLE_NOT_LOW: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsEnvironment {
    pub gravity: f64,
    /// Densité de l'air, kg/m³ ; 0 dans le vide.
    pub rho: f64,
    pub sound_speed: f64,
    pub battery_r_factor: f64,
    pub thin_air_factor: f64,
    pub wind_mps: [f64; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsSeatState {
    /// Numéro du pas de 1 ms.
    pub step: u64,
    pub time_s: f64,
    pub phase: u32,
    /// 0 : Betaflight n'a encore rien dit, `armed` et la suite ne valent rien.
    pub has_report: u32,
    pub position_m: [f64; 3],
    /// Du corps (x avant, y gauche, z haut) vers le monde.
    pub attitude_wxyz: [f64; 4],
    pub velocity_mps: [f64; 3],
    /// Ordre Betaflight : arrière droit, avant droit, arrière gauche, avant gauche.
    pub rotor_rad_s: [f64; 4],
    pub battery_v: f64,
    pub current_a: f64,
    pub used_mah: f64,
    pub battery_alert: u32,
    pub armed: u32,
    pub angle_mode: u32,
    /// Bits de Betaflight ; 0 : rien n'empêche d'armer.
    pub arming_blocks: u32,
    /// 0 : radio débranchée.
    pub has_channels: u32,
    pub sim_priority: u32,
    pub fc_priority: u32,
    /// µs, ordre AETR puis auxiliaires.
    pub channels: [u16; 16],
    /// 0 : la simulation s'est arrêtée.
    pub running: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsEvent {
    pub step: u64,
    pub kind: u32,
    pub seat: u32,
    pub object: u64,
    pub data: [f64; 8],
    /// Message à montrer, en français, UTF-8.
    pub text: [u8; 256],
}

/// Depuis le départ, pauses exclues.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsStats {
    pub steps: u64,
    pub replies: u64,
    pub worst_second_replies: u64,
    pub late_steps: u64,
    pub slowdowns: u64,
    pub wake_p50_us: f64,
    pub wake_p99_us: f64,
    pub wake_max_us: f64,
    pub compute_p50_us: f64,
    pub compute_p99_us: f64,
    pub max_gap_steps: u64,
    pub long_gaps: u64,
    pub events_lost: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsRadioState {
    pub connected: u32,
    pub access_denied: u32,
    /// 0 : Unreal peut lire la radio aussi.
    pub grabbed: u32,
    /// Manette de jeu : moins précise qu'une radio.
    pub gamepad: u32,
    pub owner: u32,
    pub owner_pending: u32,
    pub owner_refusal: u32,
    pub arm_block: u32,
    pub has_channels: u32,
    pub channels: [u16; 16],
    pub name: [u8; 128],
    /// Valeurs brutes, par code d'axe Linux.
    pub raw_axes: [i32; 64],
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<DsEnvironment>() == 64);
    assert!(size_of::<DsSeatState>() == 224);
    assert!(offset_of!(DsSeatState, position_m) == 24);
    assert!(offset_of!(DsSeatState, battery_v) == 136);
    assert!(offset_of!(DsSeatState, channels) == 188);
    assert!(size_of::<DsEvent>() == 344);
    assert!(offset_of!(DsEvent, text) == 88);
    assert!(size_of::<DsStats>() == 104);
    assert!(size_of::<DsRadioState>() == 452);
};

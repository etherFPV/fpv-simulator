//! Réglages Betaflight que le jeu sait changer, et leur application sans risque.
//!
//! Rien n'est écrit dans le fichier du pilote avant que Betaflight, relancé sur une copie, ait
//! relu chaque valeur. Un arrêt en route, même brutal, laisse donc le fichier d'avant.
use crate::eeprom::{EepromVersion, VersionReason, fingerprint};
use crate::msp::{GAME_PORT, MspClient};
use crate::process::{MSP_LIMIT, configure, prepare};
use crate::space::Network;
use crate::{
    AxisRates, EepromStore, LinkError, MspError, Rates, RatesType, Required, SitlPaths,
    SitlProcess, mode,
};
use std::fmt;
use std::path::PathBuf;

const AXES: [&str; 3] = ["roll", "pitch", "yaw"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThrottleLimit {
    Off,
    /// Toute la course des gaz, réduite.
    Scale,
    /// Gaz coupés au-dessus de la limite.
    Clip,
}

/// Plage d'une voie auxiliaire qui met le mode Angle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngleSwitch {
    /// 2 pour AUX2.
    pub aux: u8,
    pub min_us: u16,
    pub max_us: u16,
}

/// Réglages de la première version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tuning {
    pub rates: Rates,
    /// Inclinaison maximale en mode Angle, °.
    pub angle_limit: u16,
    /// Force du mode Angle.
    pub angle_p_gain: u16,
    pub throttle_limit: ThrottleLimit,
    pub throttle_percent: u16,
    /// `None` : toujours en Acro.
    pub angle_switch: Option<AngleSwitch>,
}

/// Réglages refusés avant tout envoi à Betaflight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TuningError {
    OutOfRange {
        name: String,
        value: u16,
        min: u16,
        max: u16,
    },
    /// Le type de rates change, mais pas ses nombres, qui n'ont plus le même sens.
    RatesOfAnotherType,
    /// Voie AUX2 à AUX12, plage croissante de 900 à 2100 µs, par pas de 25.
    AngleSwitch,
    /// AUX1 arme. [`TuningState::angle_moved_off_arm`] donne la plage à proposer.
    AngleOnArm,
    /// Betaflight n'a plus de place pour la plage du mode Angle.
    NoFreeRange,
}

impl fmt::Display for TuningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange {
                name,
                value,
                min,
                max,
            } => write!(f, "{name} = {value} : il faut de {min} à {max}"),
            Self::RatesOfAnotherType => write!(
                f,
                "le type de rates change le sens des nombres : partir d'un préréglage de ce type"
            ),
            Self::AngleSwitch => write!(
                f,
                "interrupteur Angle : voie AUX2 à AUX12, plage de 900 à 2100 µs par pas de 25"
            ),
            Self::AngleOnArm => write!(
                f,
                "interrupteur Angle sur AUX1, la voie qui arme : le mettre sur AUX2"
            ),
            Self::NoFreeRange => write!(f, "Betaflight n'a plus de plage libre pour le mode Angle"),
        }
    }
}

impl std::error::Error for TuningError {}

/// Plage de Betaflight : numéro, mode, voie depuis AUX1, début, fin, puis logique et mode lié.
type Slot = [u16; 7];

/// Réglages lus, et l'état exact du fichier dont ils viennent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TuningState {
    pub tuning: Tuning,
    eeprom: String,
    /// Lignes qui choisissent les profils actifs.
    profiles: [String; 2],
    slots: Vec<Slot>,
}

impl ThrottleLimit {
    pub const ALL: [Self; 3] = [Self::Off, Self::Scale, Self::Clip];

    fn name(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Scale => "SCALE",
            Self::Clip => "CLIP",
        }
    }
}

impl AngleSwitch {
    fn is_valid(self) -> bool {
        let step = |us: u16| (900..=2100).contains(&us) && us.is_multiple_of(25);
        (2..=12).contains(&self.aux)
            && step(self.min_us)
            && step(self.max_us)
            && self.min_us < self.max_us
    }
}

impl Tuning {
    /// Plus petite et plus grande valeur de chaque nombre, pour ce type de rates.
    pub fn bounds(kind: RatesType) -> [Self; 2] {
        let make = |[rc_rate, srate, expo]: [u16; 3],
                    limit,
                    angle_limit,
                    angle_p_gain,
                    throttle_percent| {
            let axis = AxisRates {
                rc_rate,
                srate,
                expo,
                limit,
            };
            Self {
                rates: Rates {
                    kind,
                    axes: [axis; 3],
                },
                angle_limit,
                angle_p_gain,
                throttle_limit: ThrottleLimit::Off,
                throttle_percent,
                angle_switch: None,
            }
        };
        [
            make([1, 0, 0], 200, 10, 0, 25),
            make(kind.limits(), 1998, 80, 200, 100),
        ]
    }

    /// Refuse ce que Betaflight raboterait ou n'accepterait pas.
    pub fn validate(&self) -> Result<(), TuningError> {
        let [low, high] = Self::bounds(self.rates.kind);
        let limits = low.numbers().into_iter().zip(high.numbers());
        for ((name, value), ((_, min), (_, max))) in self.numbers().into_iter().zip(limits) {
            if !(min..=max).contains(&value) {
                return Err(TuningError::OutOfRange {
                    name,
                    value,
                    min,
                    max,
                });
            }
        }
        match self.angle_switch {
            Some(AngleSwitch { aux: 1, .. }) => Err(TuningError::AngleOnArm),
            Some(switch) if !switch.is_valid() => Err(TuningError::AngleSwitch),
            _ => Ok(()),
        }
    }

    /// Nombres, sous leur nom dans Betaflight.
    fn numbers(&self) -> Vec<(String, u16)> {
        let mut all = vec![];
        for (axis, r) in AXES.iter().zip(self.rates.axes) {
            for (what, value) in [
                ("rc_rate", r.rc_rate),
                ("srate", r.srate),
                ("expo", r.expo),
                ("rate_limit", r.limit),
            ] {
                all.push((format!("{axis}_{what}"), value));
            }
        }
        for (name, value) in [
            ("throttle_limit_percent", self.throttle_percent),
            ("angle_limit", self.angle_limit),
            ("angle_p_gain", self.angle_p_gain),
        ] {
            all.push((name.into(), value));
        }
        all
    }

    /// Noms et valeurs pour Betaflight, le type de rates en premier.
    fn settings(&self) -> Vec<(String, String)> {
        let numbers = self.numbers().into_iter();
        let mut all = vec![
            ("rates_type".into(), self.rates.kind.name().into()),
            (
                "throttle_limit_type".into(),
                self.throttle_limit.name().into(),
            ),
        ];
        all.extend(numbers.map(|(name, value)| (name, value.to_string())));
        all
    }
}

impl TuningState {
    /// Angle réglé hors du jeu sur la voie qui arme : la même plage sur AUX2, à proposer.
    pub fn angle_moved_off_arm(&self) -> Option<AngleSwitch> {
        let switch = self.tuning.angle_switch.filter(|s| s.aux == 1)?;
        Some(AngleSwitch { aux: 2, ..switch })
    }

    /// Lance Betaflight le temps de lire ses réglages. Aucun vol ne doit être en cours.
    pub fn read(
        network: &Network,
        paths: &SitlPaths,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, LinkError> {
        let process = SitlProcess::launch_in(network, paths, cancelled)?;
        let mut msp = MspClient::connect_in(network, GAME_PORT, MSP_LIMIT)?;
        Self::observe(process.eeprom(), &mut msp)
    }

    /// Applique `wanted` et rend les réglages relus. En cas d'erreur, le fichier du pilote reste
    /// celui d'avant.
    pub fn apply(
        &self,
        network: &Network,
        paths: &SitlPaths,
        required: &Required,
        wanted: &Tuning,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, LinkError> {
        let lines = self.lines(wanted)?;
        let (paths, _lock) = prepare(network, paths)?;
        let store = EepromStore::new(&paths.workdir);
        let before = store.read_valid()?;
        if fingerprint(&before) != self.eeprom {
            return Err(LinkError::SettingsChanged);
        }
        store.record()?;
        let (copy, bytes) = configure(network, &paths, Some(&before), &lines, cancelled)?;
        let (state, text) = Self::prove(
            network,
            paths,
            copy,
            &bytes,
            required,
            Some(wanted),
            cancelled,
        )?;
        store.replace(&before, &bytes)?;
        // Les réglages sont en place ; sans ce résumé, le prochain lancement garde la version.
        let _ = store.record_as(VersionReason::Tuning, Some(&text));
        Ok(state)
    }

    /// Revient aux réglages d'origine du drone, même depuis un fichier abîmé. Celui d'avant est
    /// gardé. En cas d'erreur, rien n'a changé.
    pub fn reset(
        network: &Network,
        paths: &SitlPaths,
        required: &Required,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, LinkError> {
        let (paths, _lock) = prepare(network, paths)?;
        let store = EepromStore::new(&paths.workdir);
        let (copy, bytes) = configure(network, &paths, None, &paths.settings, cancelled)?;
        let (state, text) = Self::prove(network, paths, copy, &bytes, required, None, cancelled)?;
        store.keep_current()?;
        store.write(&bytes)?;
        let _ = store.record_as(VersionReason::Reset, Some(&text));
        Ok(state)
    }

    /// Remet les réglages requis ; les autres restent, et l'ancien fichier est gardé parmi les
    /// versions. En cas d'erreur, rien n'a changé.
    pub fn repair(
        network: &Network,
        paths: &SitlPaths,
        required: &Required,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, LinkError> {
        let (paths, _lock) = prepare(network, paths)?;
        let store = EepromStore::new(&paths.workdir);
        store.record()?;
        let before = store.read_valid()?;
        let lines = required.repair_lines();
        let (copy, bytes) = configure(network, &paths, Some(&before), &lines, cancelled)?;
        let (state, text) = Self::prove(network, paths, copy, &bytes, required, None, cancelled)?;
        store.replace(&before, &bytes)?;
        let _ = store.record_as(VersionReason::Repair, Some(&text));
        Ok(state)
    }

    /// Reprend une version gardée, lue d'abord par Betaflight dans un dossier à part, et refusée
    /// s'il lui manque un réglage requis. En cas d'erreur, rien n'a changé.
    pub fn restore(
        network: &Network,
        paths: &SitlPaths,
        required: &Required,
        version: &EepromVersion,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, LinkError> {
        let (paths, lock) = prepare(network, paths)?;
        let store = EepromStore::new(&paths.workdir);
        let copy = paths.workdir.join("reprise");
        let _ = std::fs::remove_dir_all(&copy);
        std::fs::create_dir_all(&copy).map_err(LinkError::io("Dossier de reprise"))?;
        let bytes = store.load(version)?;
        EepromStore::new(&copy).write(&bytes)?;
        let (state, _) = Self::prove(network, paths, copy, &bytes, required, None, cancelled)?;
        drop(lock);
        store.restore(version)?;
        Ok(state)
    }

    /// Relance Betaflight sur la copie et relit tout : il ne garde pas toujours ce qu'il a
    /// accepté. Rend aussi le texte `diff all`.
    fn prove(
        network: &Network,
        paths: SitlPaths,
        copy: PathBuf,
        bytes: &[u8],
        required: &Required,
        wanted: Option<&Tuning>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Self, String), LinkError> {
        let copy = SitlPaths {
            workdir: copy,
            ..paths
        };
        let process = SitlProcess::launch_in(network, &copy, cancelled)?;
        let mut msp = MspClient::connect_in(network, GAME_PORT, MSP_LIMIT)?;
        let state = Self::observe(process.eeprom(), &mut msp)?;
        let wanted = wanted.unwrap_or(&state.tuning);
        let mut lost = wanted.settings().into_iter().zip(state.tuning.settings());
        if let Some(((name, expected), (_, found))) = lost.find(|(w, f)| w != f) {
            return Err(LinkError::SettingNotKept {
                name,
                expected,
                found,
            });
        }
        if state.tuning != *wanted || state.eeprom != fingerprint(bytes) {
            return Err(LinkError::SettingsChanged);
        }
        let problems = required.problems(&mut msp)?;
        if !problems.is_empty() {
            return Err(LinkError::Required(problems));
        }
        let text = msp.cli("diff all")?;
        Ok((state, text))
    }

    fn observe(store: &EepromStore, msp: &mut MspClient) -> Result<Self, LinkError> {
        // Prise d'abord : un changement pendant la lecture fera refuser l'application.
        let eeprom = fingerprint(&store.read_valid()?);
        let profiles = [profile(msp, "profile")?, profile(msp, "rateprofile")?];
        let slots = parse_slots(&msp.cli("aux")?);
        let kind = choice(msp, "rates_type", &RatesType::ALL, RatesType::name)?;
        let mut axes = [AxisRates {
            rc_rate: 0,
            srate: 0,
            expo: 0,
            limit: 0,
        }; 3];
        for (axis, r) in AXES.iter().zip(&mut axes) {
            r.rc_rate = number(msp, &format!("{axis}_rc_rate"))?;
            r.srate = number(msp, &format!("{axis}_srate"))?;
            r.expo = number(msp, &format!("{axis}_expo"))?;
            r.limit = number(msp, &format!("{axis}_rate_limit"))?;
        }
        let limits = &ThrottleLimit::ALL;
        let tuning = Tuning {
            rates: Rates { kind, axes },
            angle_limit: number(msp, "angle_limit")?,
            angle_p_gain: number(msp, "angle_p_gain")?,
            throttle_limit: choice(msp, "throttle_limit_type", limits, ThrottleLimit::name)?,
            throttle_percent: number(msp, "throttle_limit_percent")?,
            angle_switch: slots.iter().find(|s| is_angle(s)).map(|s| AngleSwitch {
                aux: s[2] as u8 + 1,
                min_us: s[3],
                max_us: s[4],
            }),
        };
        Ok(Self {
            tuning,
            eeprom,
            profiles,
            slots,
        })
    }

    /// Lignes de commande des seuls réglages changés.
    fn lines(&self, wanted: &Tuning) -> Result<String, TuningError> {
        let mut checked = wanted.clone();
        if wanted.angle_switch == self.tuning.angle_switch {
            // Réglé hors du jeu et laissé tel quel : il n'empêche pas les autres changements.
            checked.angle_switch = None;
        }
        checked.validate()?;
        let (old, new) = (&self.tuning.rates, &wanted.rates);
        let numbers = |r: &Rates| r.axes.map(|a| [a.rc_rate, a.srate, a.expo]);
        // Betaflight et Kiss se confondent sans expo : les mêmes nombres y sont alors permis.
        let kept = Rates {
            kind: old.kind,
            ..*new
        };
        let differs = |axis, stick| (kept.deg_s(axis, stick) - new.deg_s(axis, stick)).abs() > 1.0;
        let felt = (0..3).any(|axis| (1..=10).any(|i| differs(axis, f64::from(i) / 10.0)));
        if numbers(old) == numbers(new) && felt {
            return Err(TuningError::RatesOfAnotherType);
        }
        let mut lines = self.profiles.join("\n") + "\n";
        let before = self.tuning.settings();
        for (setting, old) in wanted.settings().iter().zip(&before) {
            if setting != old {
                lines += &format!("set {} = {}\n", setting.0, setting.1);
            }
        }
        if wanted.angle_switch != self.tuning.angle_switch {
            // Une seule plage Angle reste : les autres sont effacées.
            for s in self.slots.iter().filter(|s| is_angle(s)) {
                lines += &format!("aux {} 0 0 900 900 0 0\n", s[0]);
            }
            if let Some(switch) = wanted.angle_switch {
                let free = self.slots.iter().find(|s| is_angle(s) || !is_used(s));
                let slot = free.ok_or(TuningError::NoFreeRange)?[0];
                lines += &format!(
                    "aux {slot} {} {} {} {} 0 0\n",
                    mode::ANGLE,
                    switch.aux - 1,
                    switch.min_us,
                    switch.max_us
                );
            }
        }
        Ok(lines)
    }
}

fn has_range(slot: &Slot) -> bool {
    slot[3] < slot[4]
}

/// Un mode lié à un autre prend une place sans avoir de plage.
fn is_used(slot: &Slot) -> bool {
    has_range(slot) || slot[6] != 0
}

fn is_angle(slot: &Slot) -> bool {
    slot[1] == u16::from(mode::ANGLE) && has_range(slot)
}

fn parse_slots(text: &str) -> Vec<Slot> {
    let slot = |line: &str| {
        let numbers = line.trim().strip_prefix("aux ")?.split_whitespace();
        let numbers: Result<Vec<u16>, _> = numbers.map(str::parse).collect();
        numbers.ok()?.try_into().ok()
    };
    text.lines().filter_map(slot).collect()
}

/// Ligne qui reprend le profil actif, comme « profile 0 ».
fn profile(msp: &mut MspClient, command: &str) -> Result<String, MspError> {
    let text = msp.cli(command)?;
    let active = text.lines().map(str::trim).find(|l| {
        let number = l.strip_prefix(command).map(str::trim);
        number.is_some_and(|n| n.parse::<u8>().is_ok())
    });
    active
        .map(str::to_owned)
        .ok_or(MspError::BadFrame("profil actif absent"))
}

fn number(msp: &mut MspClient, name: &str) -> Result<u16, MspError> {
    let value = msp.setting(name)?.parse();
    value.map_err(|_| MspError::BadFrame("nombre attendu"))
}

fn choice<T: Copy>(
    msp: &mut MspClient,
    name: &str,
    all: &[T],
    text: fn(T) -> &'static str,
) -> Result<T, MspError> {
    let value = msp.setting(name)?;
    let found = all.iter().copied().find(|c| text(*c) == value);
    found.ok_or(MspError::BadFrame("choix inconnu"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Preset;

    fn state() -> TuningState {
        TuningState {
            tuning: Tuning {
                rates: Rates::preset(RatesType::Actual, Preset::Normal),
                angle_limit: 60,
                angle_p_gain: 50,
                throttle_limit: ThrottleLimit::Off,
                throttle_percent: 100,
                angle_switch: Some(AngleSwitch {
                    aux: 2,
                    min_us: 1700,
                    max_us: 2100,
                }),
            },
            eeprom: String::new(),
            profiles: ["profile 1".into(), "rateprofile 2".into()],
            slots: parse_slots(
                "aux 0 0 0 1700 2100 0 0\naux 1 1 1 1700 2100 0 0\naux 2 0 0 900 900 0 0\n",
            ),
        }
    }

    #[test]
    fn only_changed_settings_are_sent_to_the_active_profiles() {
        let state = state();
        let mut wanted = state.tuning.clone();
        let profiles = "profile 1\nrateprofile 2\n";
        assert_eq!(state.lines(&wanted).unwrap(), profiles);
        wanted.rates.axes[2].srate = 80;
        wanted.angle_limit = 45;
        assert_eq!(
            state.lines(&wanted).unwrap(),
            format!("{profiles}set yaw_srate = 80\nset angle_limit = 45\n")
        );
    }

    #[test]
    fn the_angle_switch_never_takes_the_place_of_arming() {
        let state = state();
        let mut wanted = state.tuning.clone();
        wanted.angle_switch.as_mut().unwrap().aux = 4;
        let lines = state.lines(&wanted).unwrap();
        assert!(lines.ends_with("aux 1 0 0 900 900 0 0\naux 1 1 3 1700 2100 0 0\n"));
        wanted.angle_switch = None;
        let lines = state.lines(&wanted).unwrap();
        assert!(lines.ends_with("rateprofile 2\naux 1 0 0 900 900 0 0\n"));

        let mut full = state.clone();
        full.slots.truncate(1);
        full.tuning.angle_switch = None;
        assert_eq!(full.lines(&state.tuning), Err(TuningError::NoFreeRange));
    }

    #[test]
    fn one_step_beyond_each_bound_is_refused() {
        for kind in RatesType::ALL {
            let mut top = state().tuning;
            top.rates = Rates::preset(kind, Preset::Normal);
            let [rc_rate, srate, expo] = kind.limits();
            top.rates.axes = [AxisRates {
                rc_rate,
                srate,
                expo,
                limit: 1998,
            }; 3];
            assert_eq!(top.validate(), Ok(()));
            let changes: [fn(&mut AxisRates); 6] = [
                |a| a.rc_rate += 1,
                |a| a.rc_rate = 0,
                |a| a.srate += 1,
                |a| a.expo += 1,
                |a| a.limit += 1,
                |a| a.limit = 199,
            ];
            for (i, change) in changes.iter().enumerate() {
                let mut bad = top.clone();
                change(&mut bad.rates.axes[i % 3]);
                assert!(bad.validate().is_err(), "{kind:?}, changement {i}");
            }
        }
        let changes: [fn(&mut Tuning); 8] = [
            |t| t.angle_limit = 9,
            |t| t.angle_limit = 81,
            |t| t.angle_p_gain = 201,
            |t| t.throttle_percent = 24,
            |t| t.throttle_percent = 101,
            // AUX1 arme.
            |t| t.angle_switch.as_mut().unwrap().aux = 1,
            |t| t.angle_switch.as_mut().unwrap().min_us = 1710,
            |t| t.angle_switch.as_mut().unwrap().max_us = 1700,
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut bad = state().tuning;
            change(&mut bad);
            assert!(bad.validate().is_err(), "changement {i}");
        }
    }

    #[test]
    fn numbers_never_survive_a_change_of_rates_type() {
        let state = state();
        let mut wanted = state.tuning.clone();
        wanted.rates.kind = RatesType::Quick;
        let refused = Err(TuningError::RatesOfAnotherType);
        assert_eq!(state.lines(&wanted), refused);
        wanted.rates = Rates::preset(RatesType::Quick, Preset::Normal);
        assert!(state.lines(&wanted).is_ok());
    }

    /// Ces deux types ont les mêmes nombres pour la même réponse, tant que l'expo est nulle.
    #[test]
    fn same_numbers_are_fine_when_the_response_is_the_same() {
        for preset in [Preset::Soft, Preset::Normal, Preset::Sharp] {
            let mut state = state();
            state.tuning.rates = Rates::preset(RatesType::Betaflight, preset);
            let mut wanted = state.tuning.clone();
            wanted.rates = Rates::preset(RatesType::Kiss, preset);
            assert!(state.lines(&wanted).is_ok(), "{preset:?}");
            state.tuning.rates.axes[1].expo = 20;
            wanted.rates.axes[1].expo = 20;
            assert!(state.lines(&wanted).is_err(), "{preset:?}");
        }
    }

    /// Fait dans Configurator, Angle sur la voie d'armement ne bloque pas les autres réglages.
    #[test]
    fn angle_already_on_the_arm_channel_blocks_nothing_else() {
        let mut state = state();
        state.slots[1][2] = 0;
        state.tuning.angle_switch.as_mut().unwrap().aux = 1;
        let mut wanted = state.tuning.clone();
        wanted.angle_limit = 45;
        let lines = state.lines(&wanted).unwrap();
        assert!(lines.ends_with("2\nset angle_limit = 45\n"), "{lines}");
        wanted.angle_switch.as_mut().unwrap().min_us = 1500;
        assert_eq!(state.lines(&wanted), Err(TuningError::AngleOnArm));
        // La solution proposée passe.
        wanted.angle_switch = state.angle_moved_off_arm();
        let lines = state.lines(&wanted).unwrap();
        assert!(lines.ends_with("aux 1 1 1 1700 2100 0 0\n"), "{lines}");
    }

    /// Un mode lié à un autre a une plage vide, mais sa place est prise.
    #[test]
    fn a_linked_mode_keeps_its_place() {
        let mut state = state();
        let wanted = state.tuning.clone();
        state.tuning.angle_switch = None;
        state.slots =
            parse_slots("aux 0 0 0 1700 2100 0 0\naux 1 2 0 900 900 0 28\naux 2 0 0 900 900 0 0\n");
        let lines = state.lines(&wanted).unwrap();
        assert!(
            lines.ends_with("rateprofile 2\naux 2 1 1 1700 2100 0 0\n"),
            "{lines}"
        );
    }
}

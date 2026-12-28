//! Réglages sans lesquels la simulation est fausse ou les moteurs muets.
use crate::MspError;
use crate::msp::MspClient;
use crate::status::{ModeRange, mode};
use std::fmt;

/// Réglages fixes, lisibles et réparables par leur nom.
const SETTINGS: [(&str, &str); 6] = [
    // Avec DShot, les moteurs restent muets sans erreur.
    ("motor_pwm_protocol", "PWM"),
    ("pid_process_denom", "1"),
    ("min_command", "1000"),
    ("max_aux_channels", "14"),
    // Sans ces deux-là, le cap est faux.
    ("mag_calibration", "1,1,1"),
    ("mag_declination", "20"),
];
const FEATURE_RX_UDP: u32 = 1 << 1;
/// Moteurs dans les deux sens : ses ordres négatifs sont refusés, et le vol reste figé.
const FEATURE_3D: u32 = 1 << 12;
const MIXER_QUADX: u8 = 3;

const ARM_SWITCH: &str = "AUX1 seule, en position haute";

/// Le jeu désarme le drone à la réapparition en baissant AUX1 : armer autrement lui échapperait.
/// L'interrupteur physique, lui, se choisit à l'étalonnage de la radio.
fn arms_with_aux1_high(ranges: &[ModeRange]) -> bool {
    let mut arm = ranges.iter().filter(|r| r.mode == mode::ARM).peekable();
    arm.peek().is_some() && arm.all(|r| r.channel == 4 && r.min_us > 1000 && r.max_us > 2000)
}

/// Ce que le drone simulé exige de Betaflight (`[bf_required]` de son fichier).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Required {
    pub yaw_motors_reversed: bool,
}

/// Un réglage qui empêche de voler juste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingProblem {
    pub name: &'static str,
    pub expected: String,
    pub found: String,
    /// `TuningState::repair` sait le corriger.
    pub repairable: bool,
}

impl fmt::Display for SettingProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            name,
            expected,
            found,
            ..
        } = self;
        write!(f, "{name} : {found}, il faut {expected}")
    }
}

impl Required {
    /// Compare les réglages actifs. Vide : tout est bon.
    pub fn problems(&self, msp: &mut MspClient) -> Result<Vec<SettingProblem>, MspError> {
        let mut problems = Vec::new();
        let mut check = |name, expected: &str, found: String, repairable| {
            if !found.eq_ignore_ascii_case(expected) {
                problems.push(SettingProblem {
                    name,
                    expected: expected.to_owned(),
                    found,
                    repairable,
                });
            }
        };
        for (name, expected) in SETTINGS {
            check(name, expected, msp.setting(name)?, true);
        }
        let features = msp.features()?;
        let udp = features & FEATURE_RX_UDP != 0;
        check(
            "récepteur",
            "RX_UDP",
            if udp { "RX_UDP" } else { "autre" }.into(),
            true,
        );
        let both_ways = on_off(features & FEATURE_3D != 0).to_owned();
        check("option 3D", "OFF", both_ways, true);
        let [mixer, reversed] = msp.mixer()?;
        let mixer = if mixer == MIXER_QUADX {
            "QUADX".into()
        } else {
            format!("type {mixer}")
        };
        check("mixer", "QUADX", mixer, true);
        let reversed = on_off(reversed != 0).to_owned();
        check(
            "yaw_motors_reversed",
            on_off(self.yaw_motors_reversed),
            reversed,
            true,
        );
        let arm = arms_with_aux1_high(&msp.mode_ranges()?);
        check(
            "voie d'armement",
            ARM_SWITCH,
            if arm { ARM_SWITCH } else { "autre réglage" }.into(),
            false,
        );
        Ok(problems)
    }

    /// Lignes de commande qui remettent ces réglages, et eux seuls.
    pub(crate) fn repair_lines(&self) -> String {
        let mut lines = String::from("set msp_2_uart = UART2\n");
        for (name, value) in SETTINGS {
            lines += &format!("set {name} = {value}\n");
        }
        lines += "feature -RX_SERIAL\nfeature -RX_MSP\nfeature RX_UDP\nfeature -3D\nmixer QUADX\n";
        lines += &format!(
            "set yaw_motors_reversed = {}\n",
            on_off(self.yaw_motors_reversed)
        );
        lines
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "ON" } else { "OFF" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_aux1_high_can_arm() {
        let range = |channel, min_us, max_us| ModeRange {
            mode: mode::ARM,
            channel,
            min_us,
            max_us,
        };
        let other = ModeRange {
            mode: mode::ANGLE,
            ..range(5, 900, 2100)
        };
        assert!(arms_with_aux1_high(&[other, range(4, 1700, 2100)]));
        for bad in [
            vec![other],
            vec![range(6, 1700, 2100)],
            vec![range(4, 900, 1300)],
            vec![range(4, 1700, 1900)],
            vec![range(4, 1700, 2100), range(6, 1700, 2100)],
        ] {
            assert!(!arms_with_aux1_high(&bad), "{bad:?}");
        }
    }
}

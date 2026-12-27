//! Réglages sans lesquels la simulation est fausse ou les moteurs muets.
use crate::MspError;
use crate::msp::MspClient;
use crate::status::mode;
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
const MIXER_QUADX: u8 = 3;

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
    /// `SitlProcess::repair` sait le corriger.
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
        let udp = msp.features()? & FEATURE_RX_UDP != 0;
        check(
            "récepteur",
            "RX_UDP",
            if udp { "RX_UDP" } else { "autre" }.into(),
            true,
        );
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
        // Betaflight ne reçoit que 16 voies en UDP. La voie reste au choix du pilote.
        let ranges = msp.mode_ranges()?;
        let arm = ranges.iter().any(|r| r.mode == mode::ARM && r.channel < 16);
        check(
            "voie d'armement",
            "AUX1 à AUX12",
            if arm { "AUX1 à AUX12" } else { "aucune" }.into(),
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
        lines += "feature -RX_SERIAL\nfeature -RX_MSP\nfeature RX_UDP\nmixer QUADX\n";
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

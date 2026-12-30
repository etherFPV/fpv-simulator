//! Ce que le drone sait faire, sur Terre, et ce qui l'empêche de voler.
use drone_calc::{
    CalcError, Finding, Physics, Profile, check, command_low, endurance, full_throttle, held,
    hover_range, physics, pull, settings, steady,
};
use drone_params::{DroneParams, Provenance};
use drone_power::Air;
use drone_spec::{Assembly, Part};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const G: f64 = 9.80665;

/// Centiles 5, 50 et 95, en secondes.
#[derive(Serialize)]
pub struct Range {
    pub p05: f64,
    pub p50: f64,
    pub p95: f64,
}

#[derive(Serialize)]
pub struct Endurance {
    pub hover: Range,
    pub cruise: Range,
    pub freestyle: Range,
    pub race: Range,
}

#[derive(Serialize)]
pub struct Problem {
    pub code: &'static str,
    pub slot: String,
    pub value: f64,
    pub limit: f64,
    pub suggest: Option<String>,
}

/// Charges calculées : les points de la table de tension. Entre eux, presque tout droit.
const CHARGES: [f64; 4] = [1.0, 0.8, 0.5, 0.2];

/// À cette charge : stationnaire, puis une seconde de plein gaz tenu droit.
#[derive(Serialize)]
pub struct AtCharge {
    pub charge: f64,
    pub hover_command: f64,
    pub hover_current_a: f64,
    pub hover_voltage_v: f64,
    /// Par rotor, dans l'ordre de `physics.toml`.
    pub hover_motor_omega_rad_s: [f64; 4],
    pub hover_motor_command: [f64; 4],
    /// Après 0,2 s de plein gaz.
    pub omega_rad_s: f64,
    pub current_a: f64,
    pub voltage_v: f64,
    /// Après 1 s.
    pub climb_m_s: f64,
}

#[derive(Serialize)]
pub struct Flight {
    /// Provenance la plus faible des valeurs employées.
    pub src: &'static str,
    pub thrust_to_weight: f64,
    /// Part du poids que portent les moteurs avant, en stationnaire.
    pub front_share: f64,
    /// Accélération en roulis et en tangage, moteurs d'un côté à fond, de l'autre arrêtés.
    pub agility_rad_s2: [f64; 2],
    /// Batterie pleine, plein gaz.
    pub max_current_a: f64,
    /// À mi-charge ; `None` : ne tient pas en l'air.
    pub hover_command: Option<f64>,
    /// 5 à 95 % des tirages (masse, KV, hélice…), en baissant encore le bas : un ESC tourne
    /// plus vite que supposé.
    pub hover_command_low: Option<f64>,
    pub hover_command_high: Option<f64>,
    /// `None` : trop lourd pour voler.
    pub endurance_s: Option<Endurance>,
    /// Ce que le vol automatique doit retrouver, à la charge qu'il lui reste. Sans les charges où
    /// le drone ne tient plus en l'air.
    pub at_charge: Vec<AtCharge>,
    pub capacity_mah: f64,
    pub refusals: Vec<Problem>,
    pub warnings: Vec<Problem>,
    pub cells: u32,
    pub params_blake3: String,
    pub settings_blake3: String,
    /// Provenance de chaque champ de `physics.toml`, sauf `constants`, communs à tous.
    pub fields: BTreeMap<String, Provenance>,
    pub constants: Vec<&'static str>,
}

/// Textes à donner au jeu.
pub struct Files {
    pub physics: String,
    pub settings: String,
}

pub fn flight(
    a: &Assembly,
    parts: &[Part],
    id: &str,
    rev: u32,
) -> Result<(Flight, Files), CalcError> {
    let id = content_id::ContentId::new(id).expect("identifiant déjà contrôlé");
    let p = physics(a, parts, &id, rev)?;
    let air = Air::default();
    let weight = p.params.body.mass_kg * G;
    let full = full_throttle(&p.params, &air, true);
    let time = |profile| {
        let r = endurance(&p.params, &air, profile, a.hash())?;
        Some(Range {
            p05: r.p05,
            p50: r.p50,
            p95: r.p95,
        })
    };
    let endurance_s = || {
        Some(Endurance {
            hover: time(Profile::Hover)?,
            cruise: time(Profile::Cruise)?,
            freestyle: time(Profile::Freestyle)?,
            race: time(Profile::Race)?,
        })
    };
    let range = hover_range(&p.params, &air, 0.5, a.hash());
    let hover = |soc| steady(&p.params, &air, weight, soc).map(|s| s.command);
    let at_charge = |charge| {
        let (h, f) = (
            held(&p.params, &air, charge)?,
            pull(&p.params, &air, charge)?,
        );
        Some(AtCharge {
            charge,
            hover_command: hover(charge)?,
            hover_current_a: h.bus_a,
            hover_voltage_v: h.volt,
            hover_motor_omega_rad_s: h.omega,
            hover_motor_command: h.command,
            omega_rad_s: f.omega,
            current_a: f.bus_a,
            voltage_v: f.volt,
            climb_m_s: f.climb,
        })
    };
    let found = check(a, &p, &air, parts)?;
    let problems = |list: Vec<Finding>| list.into_iter().map(problem).collect();
    let files = Files {
        physics: p.params.to_toml(),
        settings: settings(&p.params),
    };
    let flight = Flight {
        src: weakest(&p),
        thrust_to_weight: full.thrust_n / weight,
        front_share: front_share(&p.params),
        agility_rad_s2: agility(&p.params, full.thrust_n),
        max_current_a: full.bus_a,
        hover_command: hover(0.5),
        hover_command_low: range.map(|r| command_low(r[0])),
        hover_command_high: range.map(|r| r[1]),
        endurance_s: endurance_s(),
        at_charge: CHARGES.into_iter().filter_map(at_charge).collect(),
        capacity_mah: p.params.battery.capacity_c / 3.6,
        refusals: problems(found.refusals),
        warnings: problems(found.warnings),
        cells: p.params.battery.cells,
        params_blake3: p.params.identity.params_blake3.clone(),
        settings_blake3: blake3::hash(files.settings.as_bytes()).to_string(),
        fields: p.params.provenance.clone(),
        constants: p.constants,
    };
    Ok((flight, files))
}

/// Les places des moteurs se comptent depuis le centre de gravité.
fn front_share(p: &DroneParams) -> f64 {
    let [rear, front] = [[0, 2], [1, 3]].map(|pair| {
        let x = pair.map(|k: usize| p.rotors[k].pos_m[0]);
        (x[0] + x[1]) / 2.0
    });
    -rear / (front - rear)
}

fn agility(p: &DroneParams, thrust_n: f64) -> [f64; 2] {
    let reach = |k: usize| p.rotors.iter().map(|r| r.pos_m[k].abs()).sum::<f64>();
    [(0, 1), (1, 0)]
        .map(|(axis, along)| thrust_n / 4.0 * reach(along) / 2.0 / p.body.inertia_kg_m2[axis][axis])
}

fn problem(f: Finding) -> Problem {
    Problem {
        code: f.code,
        slot: f.slot,
        value: f.value,
        limit: f.limit,
        suggest: f.suggest.map(|p| p.to_string()),
    }
}

/// Du corps, seule la masse sert ici.
fn weakest(p: &Physics) -> &'static str {
    let used = |k: &str| {
        let group = k.split('.').next();
        k == "body.mass_kg" || matches!(group, Some("battery" | "motor" | "prop"))
    };
    let all = p.params.provenance.iter().filter(|(k, _)| used(k));
    let names: Vec<_> = all.map(|(_, v)| v.src.as_str()).collect();
    ["suppose", "a_caler"]
        .into_iter()
        .find(|s| names.contains(s))
        .unwrap_or("calcule")
}

/// Phrase, facteur et unité d'affichage ; sans unité, la valeur n'apprend rien.
fn sentence(code: &str) -> (&'static str, f64, &'static str) {
    match code {
        "PROPS_TOUCH" => ("hélices qui se touchent", 1000.0, "mm"),
        "PROP_HITS" => ("hélice qui touche une pièce", 1000.0, "mm"),
        "PARTS_CROSS" => ("deux pièces qui se traversent", 1000.0, "mm"),
        "MOUNT" => ("fixation différente de celle du châssis", 1.0, "mm"),
        "VOLTAGE" => ("trop d'éléments de batterie", 1.0, "éléments"),
        "TILTED" => ("moteur incliné", 1.0, "degrés"),
        "THRUST" => ("poussée trop faible", 1.0, "fois le poids"),
        "HOVER" => ("trop de gaz pour tenir en l'air", 100.0, "%"),
        "BATTERY_MASS" => ("masse douteuse", 1.0, "g par élément et par Ah"),
        "MOTOR_CURRENT" | "ESC_CURRENT" | "BATTERY_CURRENT" => ("trop de courant", 1.0, "A"),
        "BALANCE" => ("équilibre décalé", 1000.0, "mm"),
        "MACH" => ("bout de pale trop rapide", 1.0, "Mach"),
        "PROP_UNTESTED" => ("hélice sans essai, déduite d'une voisine", 1.0, ""),
        "NO_BENCH" => ("hélice sans essai, ni voisine assez proche", 1.0, ""),
        "DUCTED" => ("drone caréné, effet de l'anneau non calculé", 1.0, ""),
        other => unreachable!("contrôle sans phrase : {other}"),
    }
}

impl Problem {
    /// Calcul impossible à cause d'une pièce qu'une autre peut remplacer.
    pub(crate) fn blocking(e: &CalcError) -> Option<Self> {
        (e.code == "NO_BENCH").then(|| Self {
            code: e.code,
            slot: "prop".into(),
            value: 0.0,
            limit: 0.0,
            suggest: e.suggest.as_ref().map(|p| p.to_string()),
        })
    }

    /// Valeur et limite dans l'unité montrée au joueur.
    pub fn shown(&self) -> [f64; 2] {
        let (_, factor, _) = sentence(self.code);
        [self.value * factor, self.limit * factor]
    }

    fn text(&self) -> String {
        let (text, _, unit) = sentence(self.code);
        let mut out = format!("{} : {text}", self.slot);
        if !unit.is_empty() {
            let [v, limit] = self.shown();
            let _ = write!(out, ", {v:.1} {unit} pour {limit:.1}");
        }
        if let Some(s) = &self.suggest {
            let _ = write!(out, ". Essayer {s}");
        }
        out
    }
}

impl Flight {
    /// Pourquoi ce drone ne peut pas être produit.
    pub fn refusal(&self) -> Option<String> {
        let all: Vec<_> = self.refusals.iter().map(Problem::text).collect();
        (!all.is_empty()).then(|| all.join("\n"))
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        let src = self.src;
        let hover = match (self.hover_command_low, self.hover_command_high) {
            (Some(low), Some(high)) => format!(
                "{:.0} à {:.0} % des gaz, commande de l'ESC mal connue",
                low * 100.0,
                high * 100.0
            ),
            _ => "impossible".into(),
        };
        let _ = writeln!(
            out,
            "  poussée            {:.1} fois le poids  [{src}]\n  \
               courant maximal    {:.0} A  [{src}]\n  \
               stationnaire       {hover}  [{src}]",
            self.thrust_to_weight, self.max_current_a
        );
        if self.endurance_s.is_none() {
            let _ = writeln!(out, "  aucune durée, trop lourd pour voler  [{src}]");
        }
        let durations = self.endurance_s.iter().flat_map(|e| {
            [
                ("stationnaire", &e.hover),
                ("promenade", &e.cruise),
                ("freestyle", &e.freestyle),
                ("course", &e.race),
            ]
        });
        for (name, r) in durations {
            let [low, middle, high] = [r.p05, r.p50, r.p95].map(|t| t / 60.0);
            let _ = writeln!(
                out,
                "  durée {name:<12} {low:.1} à {high:.1} min, médiane {middle:.1}  [{src}, 5 à 95 %]"
            );
        }
        for (title, list) in [("REFUS", &self.refusals), ("ATTENTION", &self.warnings)] {
            for p in list {
                let _ = writeln!(out, "  {title}  {}  [{src}]", p.text());
            }
        }
        out
    }
}

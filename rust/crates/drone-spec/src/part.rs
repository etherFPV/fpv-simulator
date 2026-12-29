use crate::{Result, SpecError, Src, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Longueur d'une adresse, d'une date ou d'une licence.
const MAX_TEXT: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Frame,
    Motor,
    Prop,
    Battery,
    Esc,
    Fc,
    Camera,
    Receiver,
    Payload,
}

impl Kind {
    pub const ALL: [Self; 9] = [
        Self::Frame,
        Self::Motor,
        Self::Prop,
        Self::Battery,
        Self::Esc,
        Self::Fc,
        Self::Camera,
        Self::Receiver,
        Self::Payload,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Frame => "frame",
            Self::Motor => "motor",
            Self::Prop => "prop",
            Self::Battery => "battery",
            Self::Esc => "esc",
            Self::Fc => "fc",
            Self::Camera => "camera",
            Self::Receiver => "receiver",
            Self::Payload => "payload",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    /// Bornes d'un paramètre, ou `None` s'il n'existe pas pour ce genre de pièce.
    fn bounds(self, param: &str) -> Option<(f64, f64)> {
        Some(match (self, param) {
            (_, "mass_kg") => (1e-5, 20.0),
            // 0 ou 1 : hélices entourées d'un anneau.
            (Self::Frame, "ducted") => (0.0, 1.0),
            // Bras, de son attache sur le corps à la platine du moteur : tous ces champs, ou aucun.
            (Self::Frame, "arm_width_m") => (1e-3, 0.1),
            (Self::Frame, "arm_thickness_m") => (5e-4, 0.05),
            // Barre seule, sans la platine.
            (Self::Frame, "arm_kg_m") => (1e-3, 5.0),
            // Attache, depuis le centre du corps : vers l'avant ou l'arrière, puis de côté.
            (Self::Frame, "arm_root_x_m" | "arm_root_y_m") => (0.0, 1.0),
            (Self::Frame, "arm_plate_radius_m") => (1e-3, 0.1),
            // Diamètre du cercle des vis du moteur.
            (Self::Frame | Self::Motor, "mount_mm") => (1.0, 100.0),
            (Self::Motor | Self::Esc | Self::Battery, "i_max_a") => (0.1, 1000.0),
            (Self::Motor | Self::Esc, "max_cells") => (1.0, 14.0),
            (Self::Battery, "charge_cell_v") => (4.1, 4.45),
            (Self::Battery, "r0_ohm" | "r1_ohm") => (1e-4, 10.0),
            (Self::Camera, "fov_h_rad") => (0.2, 3.1),
            (Self::Esc | Self::Fc | Self::Camera | Self::Receiver | Self::Payload, "power_w") => {
                (0.0, 1000.0)
            }
            (Self::Battery, "cells") => (1.0, 14.0),
            (Self::Battery, "capacity_ah") => (0.05, 100.0),
            (Self::Motor, "kv_rpm_v") => (10.0, 1e5),
            // Entre phases, publiée.
            (Self::Motor, "r_ohm") => (1e-4, 100.0),
            // Courant à vide.
            (Self::Motor, "i0_a") => (0.0, 100.0),
            (Self::Prop, "diameter_m") => (0.01, 1.5),
            (Self::Prop, "pitch_m") => (0.001, 1.5),
            (Self::Prop, "blades") => (2.0, 8.0),
            _ => return None,
        })
    }
}

/// `<genre>/<nom>`, par exemple `motor/generic-2207`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct PartId(String);

impl PartId {
    pub fn new(text: &str) -> std::result::Result<Self, String> {
        let name = text.split_once('/').and_then(|(kind, name)| {
            Kind::from_name(kind)?;
            Some(name)
        });
        let name = name.ok_or("<genre>/<nom> attendu, avec un genre de pièce connu")?;
        crate::check_id(name)?;
        Ok(Self(text.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn kind(&self) -> Kind {
        let kind = self.0.split_once('/').and_then(|p| Kind::from_name(p.0));
        kind.expect("contrôlé à la création")
    }
}

impl TryFrom<String> for PartId {
    type Error = String;
    fn try_from(text: String) -> std::result::Result<Self, String> {
        Self::new(&text)
    }
}

impl fmt::Display for PartId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Volume simple, centré sur la position de la pièce. Cylindre d'axe z.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Shape {
    Box { size_m: [f64; 3] },
    Cylinder { radius_m: f64, height_m: f64 },
}

/// Côté où le courant est mesuré.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Bus,
    Motor,
}

/// Essai publié d'un moteur avec une hélice.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bench {
    /// Vrai moteur de l'essai, parfois voisin de celui de la fiche.
    pub motor: PartId,
    pub prop: PartId,
    pub current: Side,
    pub rho_kg_m3: Option<f64>,
    /// Provenance de la poussée, du courant et du régime.
    pub src: Src,
    /// Clé de `sources`, obligatoire.
    pub source: String,
    /// Provenance de la tension, quand elle n'est pas publiée.
    pub volt_src: Option<Src>,
    pub rows: Vec<Row>,
    /// Mis de côté : ne sert à aucun ajustement.
    pub held_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Row {
    pub throttle: f64,
    pub volt: f64,
    pub amp: f64,
    pub thrust_n: f64,
    pub rpm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub date: String,
    pub license: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    pub id: PartId,
    pub kind: Kind,
    pub params: BTreeMap<String, Value>,
    pub shape: Shape,
    pub bench: Vec<Bench>,
    pub sources: BTreeMap<String, Source>,
}

/// Forme écrite. Les valeurs sont lues une à une, pour nommer celle qui est refusée.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    id: String,
    kind: Kind,
    params: BTreeMap<String, toml::Value>,
    shape: toml::Value,
    #[serde(default)]
    bench: Vec<toml::Value>,
    #[serde(default)]
    sources: BTreeMap<String, toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BenchFile {
    motor: Option<PartId>,
    prop: PartId,
    current: Side,
    src: Src,
    #[serde(rename = "ref")]
    source: String,
    rho_kg_m3: Option<f64>,
    volt_src: Option<Src>,
    #[serde(default)]
    held_out: bool,
    columns: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Part {
    pub fn from_toml(text: &str) -> Result<Self> {
        let table: toml::Table =
            toml::from_str(text).map_err(|e| SpecError::new("pièce", "TOML", e.message()))?;
        let name = table.get("id").and_then(toml::Value::as_str);
        let name = name.unwrap_or("pièce sans id").to_owned();
        let bad = |field: &str, reason: String| SpecError::new(&name, field, reason);

        let f: File = read(table.into()).map_err(|e| bad("fiche", e))?;
        if f.schema != 1 {
            return Err(bad("schema", format!("version {} inconnue", f.schema)));
        }
        let id = PartId::new(&f.id).map_err(|e| bad("id", e))?;
        if id.kind() != f.kind {
            return Err(bad("kind", "différent du début de l'identifiant".into()));
        }

        let mut sources = BTreeMap::new();
        for (key, v) in f.sources {
            let field = format!("sources.{key}");
            let s: Source = read(v).map_err(|e| bad(&field, e))?;
            for text in [&s.url, &s.date, &s.license] {
                if text.trim().is_empty() || !content_id::is_line(text, MAX_TEXT) {
                    let reason = format!("une ligne de 1 à {MAX_TEXT} caractères attendue");
                    return Err(bad(&field, reason));
                }
            }
            sources.insert(key, s);
        }

        let mut params = BTreeMap::new();
        for (key, v) in f.params {
            let field = format!("params.{key}");
            let (min, max) = f
                .kind
                .bounds(&key)
                .ok_or_else(|| bad(&field, "champ inconnu pour ce genre de pièce".into()))?;
            let v: Value = read(v).map_err(|e| bad(&field, e))?;
            v.check(min, max).map_err(|e| bad(&field, e))?;
            if matches!(key.as_str(), "cells" | "max_cells" | "blades" | "ducted")
                && v.v.fract() != 0.0
            {
                return Err(bad(&field, "nombre entier attendu".into()));
            }
            if let Some(s) = v.source.as_ref().filter(|s| !sources.contains_key(*s)) {
                return Err(bad(&field, format!("source « {s} » non décrite")));
            }
            params.insert(key, v);
        }

        const ARM: [&str; 6] = [
            "arm_width_m",
            "arm_thickness_m",
            "arm_kg_m",
            "arm_root_x_m",
            "arm_root_y_m",
            "arm_plate_radius_m",
        ];
        let absent = ARM.iter().find(|k| !params.contains_key(**k));
        if let Some(absent) = absent.filter(|_| ARM.iter().any(|k| params.contains_key(*k))) {
            let reason = "absent : un bras demande tous ses champs, « arm_… »";
            return Err(bad(&format!("params.{absent}"), reason.into()));
        }

        let shape: Shape = read(f.shape).map_err(|e| bad("shape", e))?;
        let sizes = match shape {
            Shape::Box { size_m } => size_m.to_vec(),
            Shape::Cylinder { radius_m, height_m } => vec![radius_m, height_m],
        };
        if !sizes.iter().all(|s| (1e-4..=2.0).contains(s)) {
            return Err(bad("shape", "dimension hors de [0,0001 ; 2] m".into()));
        }
        if let (Some(x), Some(y)) = (params.get("arm_root_x_m"), params.get("arm_root_y_m")) {
            let held = match shape {
                Shape::Box { size_m } => x.v <= size_m[0] / 2.0 && y.v <= size_m[1] / 2.0,
                Shape::Cylinder { radius_m, .. } => x.v.hypot(y.v) <= radius_m,
            };
            if !held {
                let reason = "attache du bras hors du corps du châssis";
                return Err(bad("params.arm_root_x_m, arm_root_y_m", reason.into()));
            }
        }

        let mut bench = vec![];
        for (i, v) in f.bench.into_iter().enumerate() {
            let field = format!("bench[{i}]");
            if f.kind != Kind::Motor {
                return Err(bad(
                    &field,
                    "un banc s'écrit dans la fiche du moteur".into(),
                ));
            }
            let b = read(v).and_then(|b| self::bench(b, &id));
            let b = b.map_err(|e| bad(&field, e))?;
            if !sources.contains_key(&b.source) {
                return Err(bad(
                    &field,
                    format!("ref : source « {} » non décrite", b.source),
                ));
            }
            bench.push(b);
        }
        Ok(Self {
            id,
            kind: f.kind,
            params,
            shape,
            bench,
            sources,
        })
    }
}

fn read<T: serde::de::DeserializeOwned>(v: toml::Value) -> std::result::Result<T, String> {
    v.try_into()
        .map_err(|e: toml::de::Error| e.message().to_owned())
}

fn bench(f: BenchFile, owner: &PartId) -> std::result::Result<Bench, String> {
    const COLUMNS: [&str; 5] = ["throttle", "volt", "amp", "thrust_n", "rpm"];
    let motor = f.motor.unwrap_or_else(|| owner.clone());
    if motor.kind() != Kind::Motor || f.prop.kind() != Kind::Prop {
        return Err("motor/… et prop/… attendus".into());
    }
    for (i, c) in f.columns.iter().enumerate() {
        if !COLUMNS.contains(&c.as_str()) || f.columns[..i].contains(c) {
            return Err(format!("columns : « {c} » inconnue ou répétée"));
        }
    }
    let at = |name: &str| f.columns.iter().position(|c| c == name);
    let need = |name: &str| at(name).ok_or(format!("columns : « {name} » absente"));
    let places = [
        need("throttle")?,
        need("volt")?,
        need("amp")?,
        need("thrust_n")?,
    ];
    if let Some(rho) = f.rho_kg_m3.filter(|r| !(0.1..=10.0).contains(r)) {
        return Err(format!("rho_kg_m3 : {rho} hors de [0.1 ; 10]"));
    }
    if !(1..=64).contains(&f.rows.len()) {
        return Err("rows : 1 à 64 lignes attendues".into());
    }
    let mut rows: Vec<Row> = vec![];
    for (i, r) in f.rows.iter().enumerate() {
        let bad = |reason: &str| Err(format!("rows[{i}] : {reason}"));
        if r.len() != f.columns.len() {
            return bad("autant de nombres que de colonnes attendus");
        }
        let [throttle, volt, amp, thrust_n] = places.map(|p| r[p]);
        // Seul le régime peut manquer : `nan` veut dire « non publié ».
        let rpm = at("rpm").map(|p| r[p]).filter(|v| !v.is_nan());
        let row = Row {
            throttle,
            volt,
            amp,
            thrust_n,
            rpm,
        };
        let known = (0.0..=1.0).contains(&throttle)
            && (0.5..=100.0).contains(&volt)
            && (0.0..=1000.0).contains(&amp)
            && (0.0..=1000.0).contains(&thrust_n)
            && rpm.is_none_or(|v| (1.0..=1e6).contains(&v));
        if !known {
            return bad("valeur absente ou impossible");
        }
        if rows
            .last()
            .is_some_and(|before| before.throttle >= throttle)
        {
            return bad("gaz strictement croissants attendus");
        }
        rows.push(row);
    }
    Ok(Bench {
        motor,
        prop: f.prop,
        current: f.current,
        src: f.src,
        source: f.source,
        rho_kg_m3: f.rho_kg_m3,
        volt_src: f.volt_src,
        rows,
        held_out: f.held_out,
    })
}

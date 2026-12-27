//! Paramètres physiques d'un drone : lecture, contrôle et empreinte de `physics.toml`.
//!
//! Seule propriétaire du format, décrit dans l'annexe A du document du noyau de vol.
//! Repère FLU, origine au centre de gravité, unités SI.
mod check;
mod file;
mod table;

pub use file::{
    Battery, BfRequired, Body, BoxShape, Camera, Chemistry, DamageParams, File, Identity, Motor,
    PropFile, Provenance, RotorFile, Zone, ZoneKind,
};
use std::collections::BTreeMap;
use std::fmt;
pub use table::Table;

#[derive(Debug, Clone, PartialEq)]
pub enum ParamsError {
    /// TOML illisible, champ inconnu ou absent.
    Syntax(String),
    /// Valeur refusée.
    Field { field: String, reason: String },
    /// `identity.params_blake3` ne correspond pas aux paramètres physiques.
    Hash { expected: String },
}

impl fmt::Display for ParamsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => write!(f, "Fichier de drone illisible : {e}"),
            Self::Field { field, reason } => write!(f, "Drone refusé, {field} : {reason}"),
            Self::Hash { expected } => write!(
                f,
                "Drone modifié : identity.params_blake3 devrait valoir {expected}"
            ),
        }
    }
}

impl std::error::Error for ParamsError {}

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub diameter_m: f64,
    pub kf: f64,
    pub kq: f64,
    pub lambda: f64,
    pub kh: f64,
    pub km: f64,
    pub v_perp_max: f64,
    /// Coefficients relatifs selon l'avance `j = 2π·Vax/(Ω·D)`.
    pub ct: Table,
    pub cq: Table,
}

/// Rotor avec son moteur et son hélice.
#[derive(Clone, Debug, PartialEq)]
pub struct Rotor {
    pub pos_m: [f64; 3],
    /// +1 antihoraire vu de dessus, −1 horaire.
    pub spin: f64,
    pub j_kg_m2: f64,
    pub motor: Motor,
    pub prop: Prop,
    motor_name: String,
    prop_name: String,
}

/// Drone contrôlé, prêt pour le calcul.
#[derive(Clone, Debug, PartialEq)]
pub struct DroneParams {
    pub rho_ref: f64,
    pub identity: Identity,
    pub body: Body,
    pub battery: Battery,
    /// Tension à vide d'un élément selon la charge.
    pub ocv: Table,
    /// Ordre Betaflight : arrière droit, avant droit, arrière gauche, avant gauche.
    pub rotors: [Rotor; 4],
    pub boxes: Vec<BoxShape>,
    pub camera: Camera,
    pub bf_required: BfRequired,
    /// Absent : ce drone ne peut pas voler avec des dégâts.
    pub damage: Option<DamageParams>,
    pub provenance: BTreeMap<String, Provenance>,
}

impl DroneParams {
    pub fn from_toml(text: &str) -> Result<Self, ParamsError> {
        let p = Self::from_recorded(text)?;
        p.check_id()?;
        Ok(p)
    }

    /// Mêmes contrôles que [`Self::from_toml`] ; calcule l'empreinte au lieu de l'exiger.
    pub fn build(file: File) -> Result<Self, ParamsError> {
        check::file(&file)?;
        let mut p = Self::from_file(file);
        p.check_id()?;
        p.identity.params_blake3 = p.physics_hash();
        Ok(p)
    }

    fn check_id(&self) -> Result<(), ParamsError> {
        let id = content_id::ContentId::new(&self.identity.drone_id);
        id.map(drop).map_err(|e| ParamsError::Field {
            field: "identity.drone_id".into(),
            reason: e.to_string(),
        })
    }

    /// Fiche écrite dans un vieux journal : même contrôle, sauf la règle d'identifiant, plus
    /// récente que lui.
    pub fn from_recorded(text: &str) -> Result<Self, ParamsError> {
        let f: File = toml::from_str(text).map_err(|e| ParamsError::Syntax(e.to_string()))?;
        check::file(&f)?;
        let p = Self::from_file(f);
        let expected = p.physics_hash();
        if p.identity.params_blake3 != expected {
            return Err(ParamsError::Hash { expected });
        }
        Ok(p)
    }

    /// Écrit le fichier avec l'empreinte à jour.
    pub fn to_toml(&self) -> String {
        let mut f = self.to_file();
        f.identity.params_blake3 = self.physics_hash();
        toml::to_string(&f).expect("structure toujours représentable en TOML")
    }

    /// Empreinte des seuls paramètres qui changent le vol, sur une forme canonique.
    ///
    /// Un champ ajouté plus tard n'y entre que si sa valeur n'est pas neutre :
    /// les records existants restent alors valables.
    pub fn physics_hash(&self) -> String {
        let f = self.to_file();
        let mut t = toml::Table::try_from(&f).expect("structure toujours représentable en TOML");
        for k in ["identity", "provenance", "camera", "bf_required", "damage"] {
            t.remove(k);
        }
        for (section, field) in [("body", "frame_origin_m"), ("battery", "usable_fraction")] {
            if let Some(toml::Value::Table(s)) = t.get_mut(section) {
                s.remove(field);
            }
        }
        let mut h = blake3::Hasher::new();
        canonical(&toml::Value::Table(t), &mut h);
        h.finalize().to_hex().to_string()
    }

    /// Empreinte de la solidité des pièces, pour les records volés avec des dégâts.
    pub fn damage_hash(&self) -> Option<String> {
        let table = toml::Value::try_from(self.damage.as_ref()?);
        let mut h = blake3::Hasher::new();
        canonical(
            &table.expect("structure toujours représentable en TOML"),
            &mut h,
        );
        Some(h.finalize().to_hex().to_string())
    }

    fn from_file(f: File) -> Self {
        // `check::file` garantit quatre rotors, les noms cités et les tables.
        let table = |x: &[f64], y: &[f64]| Table::new(x, y).expect("table contrôlée");
        let rotors = std::array::from_fn(|i| {
            let r = &f.rotor[i];
            let p = &f.prop[&r.prop];
            Rotor {
                pos_m: r.pos_m,
                spin: r.spin.into(),
                j_kg_m2: r.j_rotor_kg_m2,
                motor: f.motor[&r.motor].clone(),
                prop: Prop {
                    diameter_m: p.diameter_m,
                    kf: p.kf_n_s2,
                    kq: p.kq_n_m_s2,
                    lambda: p.lambda_n_s2_m,
                    kh: p.kh_n_s2_m2,
                    km: p.km_n_s2,
                    v_perp_max: p.v_perp_max_m_s,
                    ct: table(&p.j, &p.ct),
                    cq: table(&p.j, &p.cq),
                },
                motor_name: r.motor.clone(),
                prop_name: r.prop.clone(),
            }
        });
        Self {
            rho_ref: f.rho_ref_kg_m3,
            identity: f.identity,
            body: f.body,
            ocv: table(&f.battery.soc, &f.battery.ocv_cell_v),
            battery: f.battery,
            rotors,
            boxes: f.boxes,
            camera: f.camera,
            bf_required: f.bf_required,
            damage: f.damage,
            provenance: f.provenance,
        }
    }

    fn to_file(&self) -> File {
        let mut motor = BTreeMap::new();
        let mut prop = BTreeMap::new();
        let mut rotor = Vec::new();
        for (r, (name, ..)) in self.rotors.iter().zip(check::ROTORS) {
            motor.insert(r.motor_name.clone(), r.motor.clone());
            let p = &r.prop;
            prop.insert(
                r.prop_name.clone(),
                PropFile {
                    diameter_m: p.diameter_m,
                    kf_n_s2: p.kf,
                    kq_n_m_s2: p.kq,
                    lambda_n_s2_m: p.lambda,
                    kh_n_s2_m2: p.kh,
                    km_n_s2: p.km,
                    v_perp_max_m_s: p.v_perp_max,
                    j: p.ct.x().into(),
                    ct: p.ct.y().into(),
                    cq: p.cq.y().into(),
                },
            );
            rotor.push(RotorFile {
                name: name.into(),
                pos_m: r.pos_m,
                spin: r.spin as i8,
                motor: r.motor_name.clone(),
                prop: r.prop_name.clone(),
                j_rotor_kg_m2: r.j_kg_m2,
            });
        }
        File {
            format: "drone-physics".into(),
            schema: 1,
            frame: "FLU".into(),
            origin: "cg".into(),
            rho_ref_kg_m3: self.rho_ref,
            identity: self.identity.clone(),
            body: self.body.clone(),
            battery: self.battery.clone(),
            motor,
            prop,
            rotor,
            boxes: self.boxes.clone(),
            camera: self.camera.clone(),
            bf_required: self.bf_required.clone(),
            damage: self.damage.clone(),
            provenance: self.provenance.clone(),
        }
    }
}

/// Écriture sans ambiguïté : clés triées, longueurs, bits exacts des nombres.
fn canonical(v: &toml::Value, h: &mut blake3::Hasher) {
    let mut put = |tag: u8, bytes: &[u8]| {
        h.update(&[tag]);
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    };
    match v {
        toml::Value::String(s) => put(b's', s.as_bytes()),
        toml::Value::Integer(i) => put(b'i', &i.to_le_bytes()),
        // `+ 0.0` : −0 et 0 donnent la même empreinte.
        toml::Value::Float(f) => put(b'f', &(f + 0.0).to_bits().to_le_bytes()),
        toml::Value::Boolean(b) => put(b'b', &[u8::from(*b)]),
        toml::Value::Datetime(d) => put(b'd', d.to_string().as_bytes()),
        toml::Value::Array(a) => {
            put(b'a', &(a.len() as u64).to_le_bytes());
            a.iter().for_each(|x| canonical(x, h));
        }
        toml::Value::Table(t) => {
            put(b't', &(t.len() as u64).to_le_bytes());
            let mut keys: Vec<_> = t.iter().collect();
            keys.sort_by_key(|(k, _)| k.as_str());
            for (k, x) in keys {
                h.update(&(k.len() as u64).to_le_bytes());
                h.update(k.as_bytes());
                canonical(x, h);
            }
        }
    }
}

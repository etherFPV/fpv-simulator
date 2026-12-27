//! Un record, ses conditions, et la fiche qui les garde.
use serde::{Deserialize, Serialize};

/// À augmenter à chaque champ ajouté ou changé dans la fiche : un jeu plus ancien refuse alors de
/// la réécrire au lieu de perdre ce champ.
const SCHEMA: u32 = 1;

/// Valeurs de [`Conditions::device`] qui peuvent avoir un record.
pub const RADIO: &str = "radio";
pub const GAMEPAD: &str = "gamepad";
/// Valeur de [`Conditions::damage`] sans dégâts.
pub const DAMAGE_OFF: &str = "off";

/// Tout doit être égal pour comparer deux temps.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Conditions {
    pub map_hash: String,
    pub rules_blake3: String,
    pub params_blake3: String,
    pub physics_version: String,
    /// `acro` ou `assisted`.
    pub flight: String,
    /// [`RADIO`] ou [`GAMEPAD`] ; autre chose n'a pas de record.
    pub device: String,
    /// `etherfpv.base/terre`, ou empreinte du milieu.
    pub world: String,
    /// `None` : aucune météo, ou `etherfpv.base/calme`. C'est le même vol, donc la même clé.
    pub weather: Option<WeatherKey>,
    /// [`DAMAGE_OFF`], ou le nom du réglage.
    pub damage: String,
    /// Empreinte de la solidité du drone. Sans effet si les dégâts sont désactivés.
    pub damage_hash: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct WeatherKey {
    pub scenario_blake3: String,
    pub seed: u64,
    /// De 0 à 1.
    pub shelter: f64,
}

impl Conditions {
    /// Nom du document : 64 chiffres hexadécimaux. Un champ ajouté, renommé ou déplacé change
    /// toutes les clés, donc cache tous les records.
    pub fn key(&self) -> String {
        let json = serde_json::to_vec(&self.normal()).expect("texte et nombres");
        blake3::hash(&json).to_hex().to_string()
    }

    fn normal(&self) -> Self {
        let mut c = self.clone();
        if c.damage == DAMAGE_OFF {
            c.damage_hash = None;
        }
        c
    }
}

/// Affichés, jamais comparés.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Labels {
    pub mode: String,
    pub map: String,
    pub map_version: String,
    pub drone: String,
    pub weather: String,
    pub throttle_limit: Option<String>,
    pub angle_limit: Option<String>,
}

/// Pourquoi un temps n'est pas classé.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Slowed,
    Frozen,
    Damage,
    Weather,
    World,
    Device,
    Mode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Best {
    Lap,
    ThreeLaps,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Record {
    pub ns: u64,
    pub unix_s: u64,
    /// Temps à chaque passage, depuis la ligne.
    pub splits_ns: Vec<u64>,
    /// Vide : classé.
    pub unranked: Vec<Reason>,
    /// Empreinte du fichier, remplie par `Profile::submit`.
    pub ghost: Option<String>,
    pub labels: Labels,
}

impl Record {
    pub fn ranked(&self) -> bool {
        self.unranked.is_empty()
    }
}

/// Un temps faussé par la machine, ou volé au clavier, n'est pas un record, même personnel.
pub(crate) fn keepable(c: &Conditions, r: &Record) -> Result<(), &'static str> {
    if r.ns == 0 {
        return Err("temps nul");
    }
    if r.unranked.contains(&Reason::Slowed) || r.unranked.contains(&Reason::Frozen) {
        return Err("simulation ralentie ou gelée");
    }
    if (c.device != RADIO && c.device != GAMEPAD) || r.unranked.contains(&Reason::Device) {
        return Err("ni radio, ni manette");
    }
    // Une valeur NaN s'écrirait sans pouvoir être relue.
    if c.weather
        .as_ref()
        .is_some_and(|w| !(0.0..=1.0).contains(&w.shelter))
    {
        return Err("météo impossible");
    }
    Ok(())
}

/// Les records de mêmes conditions : un document.
#[derive(Deserialize, Serialize)]
pub(crate) struct Sheet {
    conditions: Conditions,
    lap: Option<Record>,
    three_laps: Option<Record>,
}

#[derive(Debug)]
pub(crate) enum Damage {
    Damaged,
    /// Schéma plus récent que [`SCHEMA`].
    Newer(u32),
}

#[derive(Deserialize, Serialize)]
struct Document<T> {
    schema: u32,
    /// Empreinte de `data` : un chiffre changé donnerait sinon un faux record.
    blake3: String,
    data: T,
}

impl Sheet {
    pub fn new(c: &Conditions) -> Self {
        Self {
            conditions: c.normal(),
            lap: None,
            three_laps: None,
        }
    }

    pub fn best(&self, what: Best) -> Option<&Record> {
        match what {
            Best::Lap => self.lap.as_ref(),
            Best::ThreeLaps => self.three_laps.as_ref(),
        }
    }

    pub fn slot(&mut self, what: Best) -> &mut Option<Record> {
        match what {
            Best::Lap => &mut self.lap,
            Best::ThreeLaps => &mut self.three_laps,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let document = Document {
            schema: SCHEMA,
            blake3: self.hash(),
            data: self,
        };
        serde_json::to_vec(&document).expect("texte et nombres")
    }

    pub fn from_bytes(bytes: &[u8], key: &str) -> Result<Self, Damage> {
        // Lu avant le reste : un autre schéma peut avoir d'autres champs.
        #[derive(Deserialize)]
        struct Probe {
            schema: u32,
        }
        let probe: Probe = serde_json::from_slice(bytes).map_err(|_| Damage::Damaged)?;
        if probe.schema > SCHEMA {
            return Err(Damage::Newer(probe.schema));
        }
        let document: Document<Self> =
            serde_json::from_slice(bytes).map_err(|_| Damage::Damaged)?;
        let sheet = document.data;
        if document.blake3 != sheet.hash() || sheet.conditions.key() != key {
            return Err(Damage::Damaged);
        }
        Ok(sheet)
    }

    fn hash(&self) -> String {
        let json = serde_json::to_vec(self).expect("texte et nombres");
        blake3::hash(&json).to_hex().to_string()
    }
}

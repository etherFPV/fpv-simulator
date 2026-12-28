//! Un record, ses conditions, et la fiche qui les garde.
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

/// À augmenter à chaque champ ou raison ajouté ou changé dans la fiche : un jeu plus ancien refuse alors de
/// la réécrire au lieu de perdre ce champ.
const SCHEMA: u32 = 3;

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
    /// Le vent suit les obstacles de la carte. Absent des clés d'avant : elles ne changent pas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub obstacles: bool,
}

impl Conditions {
    /// Nom du document : 64 chiffres hexadécimaux. Un champ renommé ou déplacé change toutes les
    /// clés, donc cache tous les records. Un champ ajouté doit être facultatif, et non écrit
    /// quand il est vide.
    pub fn key(&self) -> String {
        let json = serde_json::to_vec(&self.normal()).expect("texte et nombres");
        blake3::hash(&json).to_hex().to_string()
    }

    /// Pourquoi un fantôme volé dans les conditions `ghost` ne se montre pas ici.
    pub(crate) fn refusal(&self, ghost: &Self) -> Option<&'static str> {
        let (here, there) = (self.normal(), ghost.normal());
        if here.map_hash != there.map_hash {
            Some("autre carte, ou autre version de cette carte")
        } else if here.params_blake3 != there.params_blake3 {
            Some("autre drone")
        } else if here.physics_version != there.physics_version {
            Some("autre version de la physique")
        } else {
            (here != there).then_some("autres conditions de vol")
        }
    }

    /// Seule la carte change.
    pub(crate) fn only_map_differs(&self, other: &Self) -> bool {
        let (here, mut there) = (self.normal(), other.normal());
        let moved = here.map_hash != there.map_hash;
        there.map_hash.clone_from(&here.map_hash);
        moved && here == there
    }

    pub(crate) fn normal(&self) -> Self {
        let mut c = self.clone();
        if c.damage == DAMAGE_OFF {
            c.damage_hash = None;
        }
        if let Some(w) = &mut c.weather {
            // -0,0 devient 0,0.
            w.shelter += 0.0;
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
    /// Style et ambiance montrés pendant le vol : une image, donc jamais une condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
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
    /// Drone modifié, ou non livré avec le jeu.
    Physics,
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
    if c.damage != DAMAGE_OFF && c.damage_hash.is_none() {
        return Err("dégâts sans la solidité du drone");
    }
    Ok(())
}

/// Les records de mêmes conditions : un document.
#[derive(Deserialize, Serialize)]
pub(crate) struct Sheet {
    conditions: Conditions,
    ranked: Bests,
    /// À part : un temps non classé n'empêche ni ne remplace un temps classé.
    unranked: Bests,
}

#[derive(Default, Deserialize, Serialize)]
struct Bests {
    lap: Option<Slot>,
    three_laps: Option<Slot>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Slot {
    record: Record,
    /// Fantôme du record d'avant : il sert si la dernière révision s'abîme.
    previous_ghost: Option<String>,
}

#[derive(Debug)]
pub(crate) enum Damage {
    Damaged,
    /// Schéma plus récent que [`SCHEMA`].
    Newer(u32),
}

#[derive(Deserialize, Serialize)]
struct Document<'a> {
    schema: u32,
    /// Empreinte des octets de `data` : un chiffre changé donnerait sinon un faux record.
    blake3: String,
    #[serde(borrow)]
    data: &'a RawValue,
}

impl Sheet {
    pub fn new(c: &Conditions) -> Self {
        Self {
            conditions: c.normal(),
            ranked: Bests::default(),
            unranked: Bests::default(),
        }
    }

    pub fn best(&self, what: Best, ranked: bool) -> Option<&Record> {
        let bests = if ranked { &self.ranked } else { &self.unranked };
        let slot = match what {
            Best::Lap => &bests.lap,
            Best::ThreeLaps => &bests.three_laps,
        };
        slot.as_ref().map(|s| &s.record)
    }

    /// Remplace le record et rend le fantôme qui ne sert plus à cette place.
    pub fn replace(&mut self, what: Best, record: Record) -> Option<String> {
        let bests = if record.ranked() {
            &mut self.ranked
        } else {
            &mut self.unranked
        };
        let slot = match what {
            Best::Lap => &mut bests.lap,
            Best::ThreeLaps => &mut bests.three_laps,
        };
        let old = slot.take();
        let (previous_ghost, unused) =
            old.map_or((None, None), |s| (s.record.ghost, s.previous_ghost));
        *slot = Some(Slot {
            record,
            previous_ghost,
        });
        unused
    }

    /// Reprend de `known` chaque record meilleur que celui d'ici.
    pub fn keep_best(&mut self, known: &Self) {
        for (mine, known) in self.slots_mut().into_iter().zip(known.slots()) {
            let ns = |s: &Option<Slot>| s.as_ref().map_or(u64::MAX, |s| s.record.ns);
            if ns(known) < ns(mine) {
                mine.clone_from(known);
            }
        }
    }

    /// Un temps des mêmes choix, sur une autre version de la carte `map`.
    pub fn is_other_map(&self, c: &Conditions, map: &str) -> bool {
        let named = |s: &Slot| s.record.labels.map == map;
        c.only_map_differs(&self.conditions) && self.slots().into_iter().flatten().any(named)
    }

    pub fn uses(&self, ghost: &str) -> bool {
        self.slots().into_iter().flatten().any(|s| {
            s.record.ghost.as_deref() == Some(ghost) || s.previous_ghost.as_deref() == Some(ghost)
        })
    }

    fn slots(&self) -> [&Option<Slot>; 4] {
        let (r, u) = (&self.ranked, &self.unranked);
        [&r.lap, &r.three_laps, &u.lap, &u.three_laps]
    }

    fn slots_mut(&mut self) -> [&mut Option<Slot>; 4] {
        let (r, u) = (&mut self.ranked, &mut self.unranked);
        [&mut r.lap, &mut r.three_laps, &mut u.lap, &mut u.three_laps]
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        seal(self)
    }

    pub fn from_bytes(bytes: &[u8], key: &str) -> Result<Self, Damage> {
        let sheet: Self = unseal(bytes)?;
        if sheet.conditions.key() != key {
            return Err(Damage::Damaged);
        }
        Ok(sheet)
    }
}

/// Fiche avec son schéma et son empreinte.
pub(crate) fn seal(sheet: &impl Serialize) -> Vec<u8> {
    let data = to_raw_value(sheet).expect("texte et nombres");
    let document = Document {
        schema: SCHEMA,
        blake3: hash(&data),
        data: &data,
    };
    serde_json::to_vec(&document).expect("texte et nombres")
}

pub(crate) fn unseal<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Damage> {
    // Lu avant le reste : un autre schéma peut avoir d'autres champs.
    #[derive(Deserialize)]
    struct Probe {
        schema: u32,
    }
    let probe: Probe = serde_json::from_slice(bytes).map_err(|_| Damage::Damaged)?;
    if probe.schema > SCHEMA {
        return Err(Damage::Newer(probe.schema));
    }
    let document: Document = serde_json::from_slice(bytes).map_err(|_| Damage::Damaged)?;
    // Les octets reçus, pas la fiche relue : un champ facultatif absent n'est pas un dégât.
    if document.blake3 != hash(document.data) {
        return Err(Damage::Damaged);
    }
    serde_json::from_str(document.data.get()).map_err(|_| Damage::Damaged)
}

fn hash(data: &RawValue) -> String {
    blake3::hash(data.get().as_bytes()).to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(shelter: f64) -> Sheet {
        Sheet::new(&Conditions {
            map_hash: "carte".into(),
            rules_blake3: "règles".into(),
            params_blake3: "drone".into(),
            physics_version: "1.0.0".into(),
            flight: "acro".into(),
            device: RADIO.into(),
            world: "etherfpv.base/terre".into(),
            weather: Some(WeatherKey {
                scenario_blake3: "rafales".into(),
                seed: 1,
                shelter,
                obstacles: false,
            }),
            damage: DAMAGE_OFF.into(),
            damage_hash: None,
        })
    }

    /// Un champ facultatif que ce fichier n'a pas encore : la fiche reste bonne.
    #[test]
    fn a_missing_optional_field_is_not_damage() {
        let sheet = sheet(0.5);
        let data = serde_json::to_string(&sheet).unwrap();
        let old = data.replace(r#","three_laps":null"#, "");
        assert_ne!(old, data);
        let hash = blake3::hash(old.as_bytes()).to_hex();
        let file = format!(r#"{{"schema":1,"blake3":"{hash}","data":{old}}}"#);
        assert!(Sheet::from_bytes(file.as_bytes(), &sheet.conditions.key()).is_ok());
    }

    /// Échoue sans l'option `float_roundtrip` de `serde_json`.
    #[test]
    fn every_shelter_is_read_back() {
        for k in 0..2_000 {
            let sheet = sheet((f64::from(k) * 0.618).fract());
            let read = Sheet::from_bytes(&sheet.to_bytes(), &sheet.conditions.key());
            assert!(read.is_ok(), "abri {k}");
        }
    }
}

use crate::layout::{BRICK, CONCRETE, LAMP, NET, STEEL, WALL};
use crate::shape::Opening;
use crate::{Code, MapError, check};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(crate) const SCHEMA: u32 = 1;

/// Carte décrite par son auteur. Un champ inconnu est refusé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub seed: u64,
    /// Version du générateur attendue : [`crate::ENGINE`].
    pub engine: String,
    /// Étendue vers l'est, puis vers le nord.
    pub size_m: [f64; 2],
    pub profile: Profile,
    pub layers: Vec<Layer>,
    pub course: Track,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<Override>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Standard,
    Expert,
}

/// Le terrain vient en premier, seul ; les autres couches suivent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RawLayer", into = "RawLayer")]
#[schemars(!try_from, !into)]
pub struct Layer {
    pub id: String,
    #[schemars(flatten)]
    pub content: LayerContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "gen", content = "params")]
pub enum LayerContent {
    #[serde(rename = "terrain.flat")]
    Flat(FlatParams),
    #[serde(rename = "terrain.noise")]
    Noise(NoiseParams),
    #[serde(rename = "building.bando")]
    Bando(BandoParams),
    #[serde(rename = "building.interior")]
    Interior(InteriorParams),
    #[serde(rename = "cable.span")]
    Cable(CableParams),
    #[serde(rename = "vegetation.forest")]
    Forest(ForestParams),
}

impl LayerContent {
    /// Nom du générateur, comme dans le document.
    pub fn generator(&self) -> &'static str {
        match self {
            Self::Flat(_) => "terrain.flat",
            Self::Noise(_) => "terrain.noise",
            Self::Bando(_) => "building.bando",
            Self::Interior(_) => "building.interior",
            Self::Cable(_) => "cable.span",
            Self::Forest(_) => "vegetation.forest",
        }
    }
}

/// Serde ne sait pas refuser un champ inconnu à travers un champ « aplati » : lecture en deux fois.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayer {
    id: String,
    #[serde(rename = "gen")]
    generator: String,
    #[serde(default, deserialize_with = "once")]
    params: serde_json::Map<String, serde_json::Value>,
}

/// Objet JSON dont aucun champ n'est répété : sinon la dernière valeur gagnerait en silence.
fn once<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<serde_json::Map<String, serde_json::Value>, D::Error> {
    struct Once;
    impl<'de> serde::de::Visitor<'de> for Once {
        type Value = serde_json::Map<String, serde_json::Value>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("un objet")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut fields: A,
        ) -> Result<Self::Value, A::Error> {
            let mut all = Self::Value::new();
            while let Some((key, value)) = fields.next_entry::<String, _>()? {
                if all.contains_key(&key) {
                    let message = format!("champ {key} répété");
                    return Err(serde::de::Error::custom(message));
                }
                all.insert(key, value);
            }
            Ok(all)
        }
    }
    d.deserialize_map(Once)
}

impl TryFrom<RawLayer> for Layer {
    type Error = serde_json::Error;

    fn try_from(raw: RawLayer) -> Result<Self, Self::Error> {
        let content = serde_json::json!({ "gen": raw.generator, "params": raw.params });
        Ok(Self {
            id: raw.id,
            content: serde_json::from_value(content)?,
        })
    }
}

impl From<Layer> for RawLayer {
    fn from(layer: Layer) -> Self {
        // Des champs simples, sans clé calculée : l'écriture ne peut pas échouer.
        let mut value = serde_json::to_value(&layer.content).unwrap_or_default();
        Self {
            id: layer.id,
            generator: value["gen"].as_str().unwrap_or_default().into(),
            params: value["params"]
                .as_object_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct FlatParams {
    /// Altitude du sol.
    pub height_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NoiseParams {
    /// Altitude moyenne.
    pub height_m: f64,
    /// Écart le plus grand au-dessus et au-dessous de la moyenne.
    pub amp_m: f64,
    /// Distance entre deux bosses.
    pub scale_m: f64,
}

impl Default for NoiseParams {
    fn default() -> Self {
        Self {
            height_m: 0.0,
            amp_m: 2.0,
            scale_m: 60.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BandoParams {
    /// Angle sud-ouest, avant rotation autour de ce point.
    pub xy_m: [f64; 2],
    pub yaw_deg: f64,
    /// Travées vers l'est, puis vers le nord.
    pub bays: [u32; 2],
    pub bay_m: f64,
    pub floors: u32,
    pub floor_height_m: f64,
    /// Part des murs de façade percés ou absents.
    pub openings: f64,
    /// Part des dalles manquantes.
    pub holes: f64,
    /// Part des cloisons présentes entre deux travées.
    pub partitions: f64,
    /// Part des travées meublées : fûts, pneus, tuyaux.
    pub props: f64,
    /// Travée de l'escalier ; `null` pour aucun.
    pub stairs: Option<[u32; 2]>,
    /// Tailles des fenêtres de façade, tirées selon leur part, 8 au plus. Vide : 2,4 × 1,6 m.
    /// `bottom_m` + `height_m` : au plus l'étage le plus bas moins 0,35 m.
    /// `width_m` : au plus `bay_m` moins 0,6 m.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<WindowSize>,
    /// Puits : travées ouvertes sur plusieurs étages, 16 au plus.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shafts: Vec<Shaft>,
    /// Hauteur de chaque étage, de bas en haut. Vide : `floor_height_m` partout.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub floor_heights_m: Vec<f64>,
    /// Angles effondrés, 4 au plus.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collapses: Vec<Collapse>,
    /// Part des dalles trouées et des murs pleins de façade cassés de façon irrégulière.
    #[serde(skip_serializing_if = "is_zero")]
    pub broken: f64,
    /// Matière des murs.
    #[serde(skip_serializing_if = "Walls::is_plaster")]
    pub walls: Walls,
    /// Dalle de béton au rez-de-chaussée. Sans elle, on y voit le terrain.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ground_slab: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Walls {
    #[default]
    Plaster,
    Brick,
}

impl Walls {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "signature voulue par serde"
    )]
    fn is_plaster(&self) -> bool {
        *self == Self::Plaster
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "signature voulue par serde"
)]
fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// La travée d'angle perd l'étage `floor` et ceux du dessus ; plus on s'en éloigne, plus le
/// bâtiment est resté haut, d'un étage par travée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Collapse {
    pub corner: Corner,
    /// Travées touchées, vers l'est ou l'ouest, puis vers le nord ou le sud.
    pub bays: [u32; 2],
    pub floor: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    SouthWest,
    SouthEast,
    NorthWest,
    NorthEast,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowSize {
    pub width_m: f64,
    pub height_m: f64,
    /// Hauteur du bord bas, depuis le pied du mur.
    pub bottom_m: f64,
    /// Poids dans le tirage : 3 sort trois fois plus souvent que 1.
    pub share: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shaft {
    pub bay: [u32; 2],
    /// Première et dernière dalle trouées, comprises. La dalle 0 est le plafond du rez-de-chaussée.
    pub slabs: [u32; 2],
}

impl Default for BandoParams {
    fn default() -> Self {
        Self {
            xy_m: [0.0; 2],
            yaw_deg: 0.0,
            bays: [4, 3],
            bay_m: 6.0,
            floors: 2,
            floor_height_m: 3.5,
            openings: 0.6,
            holes: 0.15,
            partitions: 0.2,
            props: 0.5,
            stairs: Some([0, 0]),
            windows: vec![],
            shafts: vec![],
            floor_heights_m: vec![],
            collapses: vec![],
            broken: 0.0,
            walls: Walls::Plaster,
            ground_slab: false,
        }
    }
}

/// Maison fermée. Un champ de la conception qui n'a pas encore d'effet est refusé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct InteriorParams {
    /// Angle sud-ouest, avant rotation autour de ce point.
    pub xy_m: [f64; 2],
    pub yaw_deg: f64,
    /// Dehors, murs compris : vers l'est, puis vers le nord.
    pub size_m: [f64; 2],
    pub ceiling_m: f64,
    /// Pièces de chaque niveau, du bas vers le haut, puis d'ouest en est ou du sud au nord.
    pub rooms: Vec<Vec<Room>>,
    /// Part des meubles présents.
    pub furniture: f64,
    /// Largeur du couloir, dans la longueur de la maison. Les pièces sont alors 3 à 8 : la
    /// première moitié d'un côté, le reste de l'autre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corridor_m: Option<f64>,
    /// Une fenêtre par pièce. La vitre est solide.
    #[serde(skip_serializing_if = "Windows::is_none")]
    pub windows: Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Windows {
    #[default]
    None,
    Glass,
}

impl Windows {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "signature voulue par serde"
    )]
    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Room {
    Living,
    Kitchen,
    Bedroom,
    Bath,
}

impl Default for InteriorParams {
    fn default() -> Self {
        Self {
            xy_m: [0.0; 2],
            yaw_deg: 0.0,
            size_m: [8.0, 5.0],
            ceiling_m: 2.5,
            rooms: vec![vec![Room::Living, Room::Kitchen]],
            furniture: 0.7,
            corridor_m: None,
            windows: Windows::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CableParams {
    /// Ancrages : est, nord, hauteur au-dessus du sol fini.
    pub points: Vec<[f64; 3]>,
    /// Creux au milieu de chaque portée.
    pub sag_m: f64,
    pub radius_m: f64,
    /// Un poteau sous chaque ancrage.
    pub poles: bool,
}

impl Default for CableParams {
    fn default() -> Self {
        Self {
            points: vec![],
            sag_m: 0.5,
            radius_m: 0.01,
            poles: true,
        }
    }
}

/// Troncs semés autour de la ligne de vol. Sans feuillage pour l'instant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForestParams {
    /// Arbres par hectare, loin du couloir ; deux fois plus serrés à moins de 3 m de lui.
    pub density_per_ha: f64,
    /// Largeur libre autour du tracé, de tronc à tronc. Le contrôle demande 1,96 m au moins en
    /// profil standard et 1,16 m en profil expert, pour un 5 pouces.
    pub corridor_m: f64,
    /// Rayon à la base des plus gros troncs ; les plus fins font 0,6 fois ce rayon.
    pub trunk_radius_m: f64,
    /// Hauteur des troncs.
    pub clear_trunk_m: f64,
    /// Troncs couchés en travers du couloir, un au plus entre deux passages. Sans effet en vol
    /// libre.
    pub fallen_trunks: u32,
    /// Ce qui est solide au-dessus de `clear_trunk_m`.
    #[serde(skip_serializing_if = "SolidBranches::is_none")]
    pub solid_branches: SolidBranches,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SolidBranches {
    /// Rien : l'arbre du jeu est une image, que le drone traverse.
    #[default]
    None,
    /// La suite du tronc, jusqu'à 5 cm de diamètre. Branches et feuilles se traversent.
    Trunk,
}

impl SolidBranches {
    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

impl Default for ForestParams {
    fn default() -> Self {
        Self {
            density_per_ha: 400.0,
            corridor_m: 2.2,
            trunk_radius_m: 0.35,
            clear_trunk_m: 7.0,
            fallen_trunks: 2,
            solid_branches: SolidBranches::None,
        }
    }
}

/// Retouche d'un objet du décor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Override {
    pub id: String,
    pub op: Op,
    /// Clé de l'objet, par exemple `hangar/e1/t3_0/nord`.
    pub target: String,
    /// Empreinte de l'objet d'origine ; absente, la retouche attend [`crate::confirm_overrides`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
    /// Décalage, ou place d'un ajout, dans les axes de la couche.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw_deg: Option<f64>,
    /// Longueur, épaisseur, hauteur de la pièce qui remplace ou s'ajoute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<Opening>,
    /// Matière de la pièce qui remplace ou s'ajoute.
    #[serde(default, skip_serializing_if = "PieceMaterial::is_plaster")]
    pub material: PieceMaterial,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PieceMaterial {
    /// Mur enduit.
    #[default]
    Plaster,
    Concrete,
    Brick,
    Steel,
    /// Filet tendu : il arrête le drone, pas la lumière.
    Net,
    /// Lampe, qui éclaire dessous. 64 au plus par carte, plafonniers des maisons non compris.
    Lamp,
}

impl PieceMaterial {
    fn is_plaster(&self) -> bool {
        *self == Self::Plaster
    }

    pub(crate) fn rank(self) -> u32 {
        match self {
            Self::Plaster => WALL,
            Self::Concrete => CONCRETE,
            Self::Brick => BRICK,
            Self::Steel => STEEL,
            Self::Net => NET,
            Self::Lamp => LAMP,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Remove,
    Move,
    Replace,
    Add,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Track {
    /// Zéro : carte de vol libre, sans passage. `target_lap_s` et `v_max_mps` ne servent alors pas.
    pub laps: u32,
    pub target_lap_s: f64,
    pub v_max_mps: f64,
    pub start: StartDoc,
    pub elements: Vec<Element>,
    pub passes: Vec<PassDoc>,
    /// Rang dans `passes`.
    pub finish: Finish,
}

pub type Finish = usize;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartDoc {
    pub xy_m: [f64; 2],
    pub yaw_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub id: String,
    pub kind: Kind,
    pub xy_m: [f64; 2],
    /// Hauteur du centre au-dessus du sol fini.
    pub center_height_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_height_m: Option<f64>,
    /// Sens de passage, depuis l'est, antihoraire vu de dessus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw_deg: Option<f64>,
    /// Négatif vers le bas : -90 pour un plongeon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    /// Épaisseur des barres d'un portique ; 0,1 m sinon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Side>")]
    pub side: Option<drone_course::Side>,
    #[serde(default)]
    pub locked: bool,
}

/// Côté de passage d'un drapeau, pour le schéma : celui de `drone-course`.
#[derive(JsonSchema)]
#[schemars(rename_all = "lowercase")]
#[expect(dead_code, reason = "lu par la dérivation seulement")]
enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Gate,
    Flag,
    Hurdle,
    /// Guide le tracé, sans objet ni passage compté.
    Waypoint,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PassDoc {
    #[serde(rename = "use")]
    pub element: String,
    #[serde(default)]
    pub direction: PassDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PassDirection {
    #[default]
    Forward,
    Backward,
}

impl Document {
    /// Lit et contrôle un document.
    pub fn from_json(text: &str) -> Result<Self, MapError> {
        let document = Self::parse(text)?;
        document.validate()?;
        Ok(document)
    }

    /// Lit un document sans le contrôler : voir [`Self::problems`].
    pub fn parse(text: &str) -> Result<Self, MapError> {
        // La version d'abord : un schéma futur aura d'autres champs.
        #[derive(Deserialize)]
        struct Probe {
            schema_version: u32,
        }
        let json = |e: serde_json::Error| {
            MapError::new(Code::InvalidOp, "", format!("document illisible : {e}"))
        };
        let probe: Probe = serde_json::from_str(text).map_err(json)?;
        check::schema(probe.schema_version)?;
        serde_json::from_str(text).map_err(json)
    }

    /// Écriture de référence : c'est elle qui est conservée et dont on prend l'empreinte.
    pub fn to_json(&self) -> Result<String, MapError> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self);
        let mut text = text.map_err(|e| MapError::new(Code::InvalidOp, "", e.to_string()))?;
        text.push('\n');
        Ok(text)
    }

    pub fn validate(&self) -> Result<(), MapError> {
        self.problems().into_iter().next().map_or(Ok(()), Err)
    }

    /// Tout ce qui empêche d'enregistrer ce document.
    pub fn problems(&self) -> Vec<MapError> {
        check::document(self)
    }
}

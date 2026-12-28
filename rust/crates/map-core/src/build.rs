use crate::document::{Layer, LayerContent, Op};
use crate::layout::{ALWAYS, COURSE, LAMP, MATERIALS, Object, Placed, mm, pose, turned};
use crate::objects::{Objects, object_id, register};
use crate::overrides::{self, Conflict, layer_of};
use crate::terrain::Ground;
use crate::{
    Code, Document, ENGINE, Element, Kind, MapError, PassDirection, bando, cable, forest, interior,
    shape,
};
use drone_course::{Course, Direction, Gate, GateKind, Pass, Side, Start};
use dscol::{DscolError, MAX_OBJECTS, Material, Mesh, Scene};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Lampes d'une carte, plafonniers compris. Le même nombre que dans `map-format`.
const MAX_LAMPS: usize = 256;

/// Mêmes positions et mêmes collisions ; seul le détail visuel pourra changer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Preview,
    Final,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Build {
    /// Même document, même générateur, même qualité : même identifiant.
    pub id: String,
    pub quality: Quality,
    pub scene: Scene,
    pub course: Course,
    /// Points de contournement, absents de `course` : identifiant et place dans le monde.
    pub waypoints: Vec<(String, [f64; 3])>,
    /// Clé de chaque objet, par identifiant entier.
    pub objects: Objects,
    /// Retouches non appliquées : la carte ne peut pas être publiée en l'état.
    pub conflicts: Vec<Conflict>,
}

pub fn build(document: &Document, quality: Quality) -> Result<Build, MapError> {
    let text = document.to_json()?;
    if document.engine != ENGINE {
        let message = format!(
            "vaut {}, le générateur installé est {ENGINE}. Mettre la carte à jour, puis la contrôler",
            document.engine
        );
        return Err(MapError::new(Code::EngineMismatch, "engine", message));
    }
    let mut objects = Objects::new();
    let mut scene = Scene { ..Scene::default() };
    let ground = Ground::new(document)?;
    let terrain = &document.layers[0].id;
    for (key, at, mesh) in ground.pieces(terrain) {
        let id = register(&mut objects, object_id(&key), key)?;
        pose(&mut scene, mesh, id, at, [1.0, 0.0, 0.0, 0.0]);
    }
    let mut conflicts = vec![];
    for placed in all_placed(document, &ground) {
        let (layer, mut placed) = placed?;
        let mine = document.overrides.iter();
        let mine = mine.filter(|o| layer_of(&o.target) == layer.id);
        conflicts.extend(overrides::apply(&mut placed, mine));
        placed.pose(&mut scene, |key| {
            register(&mut objects, object_id(&key), key)
        })?;
    }
    let orphans = document.overrides.iter();
    let orphans = orphans.filter(|o| !document.layers.iter().any(|l| layer_of(&o.target) == l.id));
    conflicts.extend(orphans.map(|o| overrides::conflict(o, "sa couche n'existe plus")));

    let waypoints = waypoints(document, &ground);
    let mut gates = vec![];
    for e in &document.course.elements {
        let Some(gate) = gate(e, &ground) else {
            continue;
        };
        let key = format!("course/{}", e.id);
        let id = register(&mut objects, object_id(&key), key)?;
        let mesh = mesh(&gate, e.bar_m.unwrap_or(shape::BAR_M), &ground);
        pose(&mut scene, mesh, id, gate.center_m, rotation(&gate));
        gates.push(gate);
    }
    let used = scene.meshes.iter().flat_map(|m| &m.triangle_materials);
    let used = used.chain(scene.capsules.iter().map(|c| &c.material));
    let count = used.max().map_or(0, |last| *last as usize + 1).max(ALWAYS);
    let list = MATERIALS.into_iter().take(count);
    scene.materials = (0..).zip(list).map(material).collect();
    let course = course(document, gates, &ground);
    // Un parcours refusé ici serait une erreur du générateur : le document a été contrôlé.
    course
        .validate()
        .map_err(|e| MapError::new(Code::InvalidOp, "course", e.to_string()))?;
    scene
        .validate()
        .and_then(|()| scene.check_cost())
        .map_err(|e| refused(e, &objects))?;
    few_lamps(&scene)?;

    let mut hash = blake3::Hasher::new();
    for part in [ENGINE, quality.name(), &text] {
        hash.update(&(part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    Ok(Build {
        id: format!("b_{}", &hash.finalize().to_hex()[..32]),
        quality,
        scene,
        course,
        waypoints,
        objects,
        conflicts,
    })
}

/// Plafonniers des maisons compris. Un paquet qui en a plus est refusé à la lecture, par
/// `map-format` : autant le dire ici, avec un remède.
fn few_lamps(scene: &Scene) -> Result<(), MapError> {
    let lit = |mesh: u32| {
        scene.meshes[mesh as usize]
            .triangle_materials
            .contains(&LAMP)
    };
    let count = scene.instances.iter().filter(|i| lit(i.mesh)).count();
    if count <= MAX_LAMPS {
        return Ok(());
    }
    let message = format!(
        "la carte compte {count} lampes, plafonniers des maisons compris, {MAX_LAMPS} au plus. \
         Réduire les maisons ou retirer des lampes"
    );
    Err(MapError::new(Code::LimitExceeded, "layers", message)
        .allowing(format!("{MAX_LAMPS} au plus")))
}

fn material((id, (restitution, friction)): (u32, (f64, f64))) -> Material {
    Material {
        id,
        restitution,
        friction,
    }
}

/// Objets de chaque couche, avant ses retouches. S'arrête dès qu'il y en a trop : un document
/// peut en demander des millions.
fn all_placed<'a>(
    document: &'a Document,
    ground: &'a Ground,
) -> impl Iterator<Item = Result<(&'a Layer, Placed), MapError>> + 'a {
    let mut count = 0;
    let layers = document.layers.iter().enumerate();
    layers.map_while(move |(i, layer)| {
        if count > MAX_OBJECTS {
            return None;
        }
        Some(
            match placed(document, layer, ground, &format!("layers[{i}]")) {
                Ok(placed) => {
                    count += placed.pieces();
                    if count > MAX_OBJECTS {
                        let message = format!(
                            "dépasse {MAX_OBJECTS} objets ou segments avec les couches d'avant"
                        );
                        let path = format!("layers[{i}]");
                        Err(MapError::new(Code::LimitExceeded, path, message))
                    } else {
                        Ok((layer, placed))
                    }
                }
                Err(e) => Err(e),
            },
        )
    })
}

/// Objets d'une couche, avant ses retouches. Aucun pour un terrain.
fn placed(
    document: &Document,
    layer: &Layer,
    ground: &Ground,
    path: &str,
) -> Result<Placed, MapError> {
    Ok(match &layer.content {
        LayerContent::Flat(_) | LayerContent::Noise(_) => Placed {
            origin: [0.0; 3],
            yaw_deg: 0.0,
            objects: BTreeMap::new(),
        },
        LayerContent::Bando(p) => {
            let center = bando::footprint(p).center;
            Placed {
                origin: [
                    mm(p.xy_m[0]),
                    mm(p.xy_m[1]),
                    ground.height(center[0], center[1]),
                ],
                yaw_deg: p.yaw_deg,
                objects: bando::objects(&layer.id, document.seed, p),
            }
        }
        LayerContent::Interior(p) => {
            let center = interior::footprint(p).center;
            Placed {
                origin: [
                    mm(p.xy_m[0]),
                    mm(p.xy_m[1]),
                    ground.height(center[0], center[1]),
                ],
                yaw_deg: p.yaw_deg,
                objects: interior::objects(&layer.id, document.seed, p),
            }
        }
        LayerContent::Cable(p) => cable::placed(&layer.id, p, ground, path)?,
        LayerContent::Forest(p) => {
            let elements = document.course.elements.iter();
            let gates: Vec<_> = elements.filter_map(|e| gate(e, ground)).collect();
            let course = (&gates[..], &waypoints(document, ground)[..]);
            forest::placed(document, &layer.id, p, ground, course, path)?
        }
    })
}

/// Objet du décor, retouches comprises.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    pub key: String,
    /// Empreinte de l'objet généré, celle que garde `expect`. Aucune pour un ajout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Retouche déjà appliquée.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retouch: Option<Op>,
    /// Origine de l'objet, dans la carte.
    pub position_m: [f64; 3],
    /// Milieu de sa boîte.
    pub center_m: [f64; 3],
    /// Côtés de sa boîte, dans les axes tournés de `yaw_deg`.
    pub size_m: [f64; 3],
    pub yaw_deg: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passage: Option<Passage>,
}

/// Trou d'un mur, avec les champs d'un portique : ils se recopient tels quels.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Passage {
    pub xy_m: [f64; 2],
    pub center_height_m: f64,
    pub width_m: f64,
    pub opening_height_m: f64,
    /// Perpendiculaire au mur ; l'autre sens convient aussi.
    pub yaw_deg: f64,
}

impl Listed {
    fn new(key: &str, placed: &Placed, object: &Object, ground: &Ground) -> Self {
        let yaw_deg = mm(placed.yaw_deg + object.yaw_deg);
        // Point donné dans le repère de l'objet.
        let world = |p: [f64; 3]| {
            let [x, y] = turned([p[0], p[1]], object.yaw_deg);
            let at = object.at;
            placed.world([at[0] + x, at[1] + y, at[2] + p[2]]).map(mm)
        };
        let [low, high] = object.bounds();
        let passage = object.opening.map(|o| {
            let [x, y, z] = world([0.0, 0.0, o.bottom_m + o.height_m / 2.0]);
            Passage {
                xy_m: [x, y],
                center_height_m: mm(z - ground.height(x, y)),
                width_m: o.width_m,
                opening_height_m: o.height_m,
                yaw_deg: mm((yaw_deg + 90.0).rem_euclid(360.0)),
            }
        });
        Self {
            key: key.into(),
            fingerprint: None,
            retouch: None,
            position_m: world([0.0; 3]),
            center_m: world([0, 1, 2].map(|k| (low[k] + high[k]) / 2.0)),
            size_m: [0, 1, 2].map(|k| mm(high[k] - low[k])),
            yaw_deg,
            passage,
        }
    }
}

/// Objets du décor, par couche puis par clé. Un objet retiré reste dans la liste, à sa place
/// d'origine.
pub fn list_objects(document: &Document) -> Result<Vec<Listed>, MapError> {
    document.validate()?;
    let ground = Ground::new(document)?;
    let mut all = vec![];
    for placed in all_placed(document, &ground) {
        let (layer, mut placed) = placed?;
        let original = placed.clone();
        let mine = document.overrides.iter();
        let mine: Vec<_> = mine.filter(|o| layer_of(&o.target) == layer.id).collect();
        let waiting = overrides::apply(&mut placed, mine.iter().copied());
        let applied: BTreeMap<_, _> = mine
            .iter()
            .filter(|o| !waiting.iter().any(|c| c.id == o.id))
            .map(|o| (&o.target, o.op))
            .collect();
        let keys: BTreeSet<_> = original
            .objects
            .keys()
            .chain(placed.objects.keys())
            .collect();
        for key in keys {
            let before = original.objects.get(key);
            let Some(object) = placed.objects.get(key).or(before) else {
                continue;
            };
            all.push(Listed {
                fingerprint: before.map(Object::fingerprint),
                retouch: applied.get(key).copied(),
                ..Listed::new(key, &placed, object, &ground)
            });
        }
    }
    Ok(all)
}

/// Accepte l'état actuel des objets pour les retouches sans `expect`. Une retouche dont
/// l'objet est absent reste en attente, donc en conflit. Un ajout hors de la carte est refusé.
pub fn confirm_overrides(document: &mut Document) -> Result<(), MapError> {
    if document.overrides.iter().all(|o| o.expect.is_some()) {
        return Ok(());
    }
    let listed = list_objects(document)?.into_iter();
    let known: BTreeMap<_, _> = listed.map(|o| (o.key.clone(), o)).collect();
    let size = document.size_m;
    for (i, o) in document.overrides.iter_mut().enumerate() {
        // Deux retouches peuvent viser le même objet.
        let Some(object) = known.get(&o.target) else {
            continue;
        };
        if o.expect.is_none() && o.op != Op::Add {
            o.expect.clone_from(&object.fingerprint);
        }
        let [x, y, _] = object.position_m;
        let inside = (0.0..=size[0]).contains(&x) && (0.0..=size[1]).contains(&y);
        if object.retouch == Some(Op::Add) && !inside {
            let message = format!(
                "pose l'objet en {x} {y}, hors de la carte : le décalage part de l'origine de la couche"
            );
            let e = MapError::new(Code::InvalidOp, format!("overrides[{i}].offset_m"), message);
            return Err(e.allowing(format!("carte de {} m sur {} m", size[0], size[1])));
        }
    }
    Ok(())
}

impl Quality {
    pub fn name(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Final => "final",
        }
    }
}

fn center(e: &Element, ground: &Ground) -> [f64; 3] {
    let [x, y] = e.xy_m.map(mm);
    [x, y, mm(ground.height(x, y) + e.center_height_m)]
}

fn waypoints(document: &Document, ground: &Ground) -> Vec<(String, [f64; 3])> {
    let guides = document.course.elements.iter();
    let guides = guides.filter(|e| e.kind == Kind::Waypoint);
    guides.map(|e| (e.id.clone(), center(e, ground))).collect()
}

/// Rien pour un point de contournement.
fn gate(e: &Element, ground: &Ground) -> Option<Gate> {
    let kind = match e.kind {
        Kind::Gate => GateKind::Gate,
        Kind::Flag => GateKind::Flag,
        Kind::Hurdle => GateKind::Hurdle,
        Kind::Waypoint => return None,
    };
    Some(Gate {
        id: e.id.clone(),
        kind,
        center_m: center(e, ground),
        azimuth_deg: e.yaw_deg?,
        tilt_deg: e.pitch_deg.unwrap_or(0.0),
        width_m: mm(e.width_m?),
        height_m: mm(e.opening_height_m?),
        side: e.side,
    })
}

fn mesh(g: &Gate, bar: f64, ground: &Ground) -> Mesh {
    let [x, y, z] = g.center_m;
    let bottom = z - g.height_m / 2.0;
    // Posé au sol, la barre basse serait enterrée.
    let raised = g.tilt_deg != 0.0 || bottom - ground.height(x, y) >= bar;
    // Vide sous le montant posé à `left` mètres du centre, sur un sol en pente.
    let gap = |left: f64| {
        if raised || ground.is_flat() {
            return 0.0;
        }
        let [dx, dy] = turned([0.0, left], g.azimuth_deg);
        // Un peu enterré : la pente continue sous l'épaisseur du montant.
        mm((bottom - ground.height(x + dx, y + dy) + 0.05).max(0.0))
    };
    let side = (g.width_m + bar) / 2.0;
    match g.kind {
        GateKind::Gate => {
            let legs = [gap(side), gap(-side)];
            shape::gate([g.width_m, g.height_m], bar, raised, legs, COURSE)
        }
        GateKind::Flag => {
            let open = g.side.unwrap_or(Side::Left);
            shape::flag(g.width_m, g.height_m, open, gap(0.0), COURSE)
        }
        GateKind::Hurdle => {
            let leg = gap(side).max(gap(-side));
            shape::hurdle(g.width_m, g.height_m, leg, COURSE)
        }
    }
}

/// Azimut autour de la verticale, après inclinaison vers le haut : voir [`Gate`].
fn rotation(g: &Gate) -> [f64; 4] {
    let half = |deg: f64| libm::sincos(deg.to_radians() / 2.0);
    let ((sa, ca), (st, ct)) = (half(g.azimuth_deg), half(g.tilt_deg));
    [ca * ct, sa * st, -ca * st, sa * ct]
}

fn course(document: &Document, gates: Vec<Gate>, ground: &Ground) -> Course {
    let c = &document.course;
    let counted = |id: &str| gates.iter().any(|g| g.id == id);
    let before = c.passes.iter().take(c.finish);
    let finish = before.filter(|p| counted(&p.element)).count();
    let passes = c.passes.iter().filter(|p| counted(&p.element));
    let passes = passes.map(|p| Pass {
        gate: p.element.clone(),
        direction: match p.direction {
            PassDirection::Forward => Direction::Forward,
            PassDirection::Backward => Direction::Backward,
        },
    });
    let [x, y] = c.start.xy_m.map(mm);
    Course {
        schema: drone_course::SCHEMA,
        start: Start {
            position_m: [x, y, ground.height(x, y)],
            azimuth_deg: c.start.yaw_deg,
        },
        passes: passes.collect(),
        finish,
        default_laps: c.laps,
        gates,
    }
}

fn refused(e: DscolError, names: &Objects) -> MapError {
    match e {
        DscolError::TooDense { objects, count, .. } => {
            let keys: Vec<_> = objects
                .iter()
                .filter_map(|id| names.get(id))
                .cloned()
                .collect();
            let message =
                format!("{count} triangles ou câbles au même endroit : écarter ou simplifier");
            MapError::new(Code::TooDense, keys.join(", "), message)
        }
        DscolError::TooMany { .. } | DscolError::TooLong => {
            MapError::new(Code::LimitExceeded, "", e.to_string())
        }
        e => MapError::new(Code::InvalidOp, "", e.to_string()),
    }
}

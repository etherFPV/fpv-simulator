use crate::document::{Layer, LayerContent, Op};
use crate::layout::{COURSE, MATERIALS, Placed, mm, pose, turned};
use crate::objects::{Objects, object_id, register};
use crate::overrides::{self, Conflict, layer_of};
use crate::terrain::Ground;
use crate::{
    Code, Document, ENGINE, Element, Kind, MapError, PassDirection, bando, cable, interior, shape,
};
use drone_course::{Course, Direction, Gate, GateKind, Pass, Side, Start};
use dscol::{DscolError, MAX_OBJECTS, Material, Mesh, Scene};
use std::collections::BTreeMap;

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
    let mut scene = Scene {
        materials: (0..).zip(MATERIALS).map(material).collect(),
        ..Scene::default()
    };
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

    let guides = document.course.elements.iter();
    let guides = guides.filter(|e| e.kind == Kind::Waypoint);
    let waypoints = guides.map(|e| (e.id.clone(), center(e, &ground))).collect();
    let mut gates = vec![];
    for e in &document.course.elements {
        let Some(gate) = gate(e, &ground) else {
            continue;
        };
        let key = format!("course/{}", e.id);
        let id = register(&mut objects, object_id(&key), key)?;
        let mesh = mesh(&gate, &ground);
        pose(&mut scene, mesh, id, gate.center_m, rotation(&gate));
        gates.push(gate);
    }
    let course = course(document, gates, &ground);
    // Un parcours refusé ici serait une erreur du générateur : le document a été contrôlé.
    course
        .validate()
        .map_err(|e| MapError::new(Code::InvalidOp, "course", e.to_string()))?;
    scene
        .validate()
        .and_then(|()| scene.check_cost())
        .map_err(|e| refused(e, &objects))?;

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
    })
}

/// Objet généré, avant retouche.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub key: String,
    /// Valeur attendue dans `expect` pour le retoucher.
    pub fingerprint: String,
    pub position_m: [f64; 3],
}

/// Objets que l'on peut retoucher, par couche puis par clé.
pub fn list_objects(document: &Document) -> Result<Vec<Listed>, MapError> {
    document.validate()?;
    let ground = Ground::new(document)?;
    let mut all = vec![];
    for placed in all_placed(document, &ground) {
        let (_, p) = placed?;
        all.extend(p.objects.iter().map(|(key, object)| Listed {
            key: key.clone(),
            fingerprint: object.fingerprint(),
            position_m: p.world(object.at).map(mm),
        }));
    }
    Ok(all)
}

/// Accepte l'état actuel des objets pour les retouches sans `expect`. Une retouche dont
/// l'objet est absent reste en attente, donc en conflit.
pub fn confirm_overrides(document: &mut Document) -> Result<(), MapError> {
    if document.overrides.iter().all(|o| o.expect.is_some()) {
        return Ok(());
    }
    let listed = list_objects(document)?.into_iter();
    let known: BTreeMap<_, _> = listed.map(|o| (o.key, o.fingerprint)).collect();
    let waiting = document.overrides.iter_mut();
    for o in waiting.filter(|o| o.expect.is_none() && o.op != Op::Add) {
        // Deux retouches peuvent viser le même objet.
        if let Some(print) = known.get(&o.target) {
            o.expect = Some(print.clone());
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

fn mesh(g: &Gate, ground: &Ground) -> Mesh {
    let [x, y, z] = g.center_m;
    let bottom = z - g.height_m / 2.0;
    // Posé au sol, la barre basse serait enterrée.
    let raised = g.tilt_deg != 0.0 || bottom - ground.height(x, y) >= shape::BAR_M;
    // Vide sous le montant posé à `left` mètres du centre, sur un sol en pente.
    let gap = |left: f64| {
        if raised || ground.is_flat() {
            return 0.0;
        }
        let [dx, dy] = turned([0.0, left], g.azimuth_deg);
        // Un peu enterré : la pente continue sous l'épaisseur du montant.
        mm((bottom - ground.height(x + dx, y + dy) + 0.05).max(0.0))
    };
    let side = (g.width_m + shape::BAR_M) / 2.0;
    match g.kind {
        GateKind::Gate => {
            let legs = [gap(side), gap(-side)];
            shape::gate(g.width_m, g.height_m, raised, legs, COURSE)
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

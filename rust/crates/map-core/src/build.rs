use crate::objects::{Objects, object_id, register};
use crate::{Code, Document, ENGINE, Element, Kind, MapError, PassDirection, shape};
use drone_course::{Course, Direction, Gate, GateKind, Pass, Side, Start};
use dscol::{DscolError, Instance, Material, Mesh, Scene};

/// Le sol continue autour de la carte : le drone ne tombe pas au bord.
const MARGIN_M: f64 = 50.0;
const GROUND: u32 = 0;
const COURSE: u32 = 1;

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
    /// Clé de chaque objet, par identifiant entier.
    pub objects: Objects,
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
        materials: [(GROUND, 0.2, 0.7), (COURSE, 0.3, 0.5)]
            .map(|(id, restitution, friction)| Material {
                id,
                restitution,
                friction,
            })
            .into(),
        ..Scene::default()
    };

    let terrain = &document.layers[0];
    let ground = mm(terrain.params.height_m);
    let far = document.size_m.map(|s| mm(s) + MARGIN_M);
    let slab = shape::slab([-MARGIN_M; 2], far, GROUND);
    let id = register(&mut objects, object_id(&terrain.id), terrain.id.clone())?;
    place(
        &mut scene,
        slab,
        id,
        [0.0, 0.0, ground],
        [1.0, 0.0, 0.0, 0.0],
    );

    let mut gates = vec![];
    for e in &document.course.elements {
        let Some(gate) = gate(e, ground) else {
            continue;
        };
        let key = format!("course/{}", e.id);
        let id = register(&mut objects, object_id(&key), key)?;
        place(
            &mut scene,
            mesh(&gate, ground),
            id,
            gate.center_m,
            rotation(&gate),
        );
        gates.push(gate);
    }
    let course = course(document, gates, ground);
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
        objects,
    })
}

impl Quality {
    pub fn name(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Final => "final",
        }
    }
}

/// Arrondi au millimètre, sans zéro négatif.
fn mm(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0 + 0.0
}

/// Deux objets de même forme partagent leur maillage.
fn place(scene: &mut Scene, mesh: Mesh, object_id: u64, position: [f64; 3], q: [f64; 4]) {
    let known = scene.meshes.iter().position(|m| *m == mesh);
    let rank = known.unwrap_or_else(|| {
        scene.meshes.push(mesh);
        scene.meshes.len() - 1
    });
    scene.instances.push(Instance {
        mesh: rank as u32,
        object_id,
        position,
        rotation_wxyz: q,
        scale: 1.0,
    });
}

/// Rien pour un point de contournement.
fn gate(e: &Element, ground: f64) -> Option<Gate> {
    let kind = match e.kind {
        Kind::Gate => GateKind::Gate,
        Kind::Flag => GateKind::Flag,
        Kind::Hurdle => GateKind::Hurdle,
        Kind::Waypoint => return None,
    };
    Some(Gate {
        id: e.id.clone(),
        kind,
        center_m: [mm(e.xy_m[0]), mm(e.xy_m[1]), mm(ground + e.center_height_m)],
        azimuth_deg: e.yaw_deg?,
        tilt_deg: e.pitch_deg.unwrap_or(0.0),
        width_m: mm(e.width_m?),
        height_m: mm(e.opening_height_m?),
        side: e.side,
    })
}

fn mesh(g: &Gate, ground: f64) -> Mesh {
    match g.kind {
        GateKind::Gate => {
            // Posé au sol, la barre basse serait enterrée.
            let bottom = g.center_m[2] - g.height_m / 2.0 - ground;
            let raised = g.tilt_deg != 0.0 || bottom >= shape::BAR_M;
            shape::gate(g.width_m, g.height_m, raised, COURSE)
        }
        GateKind::Flag => shape::flag(g.width_m, g.height_m, g.side.unwrap_or(Side::Left), COURSE),
        GateKind::Hurdle => shape::hurdle(g.width_m, g.height_m, COURSE),
    }
}

/// Azimut autour de la verticale, après inclinaison vers le haut : voir [`Gate`].
fn rotation(g: &Gate) -> [f64; 4] {
    let half = |deg: f64| libm::sincos(deg.to_radians() / 2.0);
    let ((sa, ca), (st, ct)) = (half(g.azimuth_deg), half(g.tilt_deg));
    [ca * ct, sa * st, -ca * st, sa * ct]
}

fn course(document: &Document, gates: Vec<Gate>, ground: f64) -> Course {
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
    Course {
        schema: drone_course::SCHEMA,
        start: Start {
            position_m: [mm(c.start.xy_m[0]), mm(c.start.xy_m[1]), ground],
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
        DscolError::TooDense { objects, count } => {
            let keys: Vec<_> = objects
                .iter()
                .filter_map(|id| names.get(id))
                .cloned()
                .collect();
            let message = format!("{count} triangles au même endroit : écarter ou simplifier");
            MapError::new(Code::TooDense, keys.join(", "), message)
        }
        DscolError::TooMany { .. } => MapError::new(Code::LimitExceeded, "", e.to_string()),
        e => MapError::new(Code::InvalidOp, "", e.to_string()),
    }
}

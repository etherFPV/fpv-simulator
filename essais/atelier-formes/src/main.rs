//! Usage : atelier-formes DOSSIER. Écrit un JSON par variante et un tableau de triangles.
mod parts;
mod solid;

use drone_spec::{Assembly, Kind, Part, Placed, Shape, Sheet};
use hangar_core::catalog::{Catalog, model};
use parts::{Arm, Frame, Prop};
use serde_json::json;
use solid::{Mesh, P3, Role};
use std::collections::BTreeMap;
use std::path::Path;

const MM: f64 = 1e-3;

struct Piece {
    /// Emplacement de la fiche, à allumer ensemble.
    slot: String,
    name: String,
    mesh: Mesh,
    /// Déplacement en vue éclatée.
    apart: P3,
    /// Forme sans masse dans les fiches.
    drawn_only: bool,
}

fn value(part: &Part, key: &str) -> f64 {
    part.params[key].v
}

fn box_of(shape: Shape) -> P3 {
    match shape {
        Shape::Box { size_m } => size_m,
        Shape::Cylinder { radius_m, height_m } => [2.0 * radius_m, 2.0 * radius_m, height_m],
    }
}

/// Même convention que le calcul : autour de x, puis y, puis z, axes fixes.
fn place(mesh: Mesh, at: &Placed) -> Mesh {
    let [(sx, cx), (sy, cy), (sz, cz)] = at.rot_deg.map(|d| d.to_radians().sin_cos());
    mesh.map(|[x, y, z]| {
        let (y, z) = (cx * y - sx * z, sx * y + cx * z);
        let (x, z) = (cy * x + sy * z, cy * z - sy * x);
        [cz * x - sz * y, sz * x + cz * y, z]
    })
    .shift(at.pos_m)
}

fn frame_of(part: &Part) -> Frame {
    Frame {
        size: box_of(part.shape),
        arm_width: 12.0 * MM,
        arm_thick: 5.0 * MM,
        plate: 2.0 * MM,
        root: [29.0 * MM, 17.0 * MM],
    }
}

fn arm_mesh(a: &Arm, mount: f64) -> Mesh {
    let (s, c) = a.yaw.sin_cos();
    let turned = parts::arm(a.size, mount).map(|[x, y, z]| [c * x - s * y, s * x + c * y, z]);
    turned.shift(a.center)
}

fn pieces(a: &Assembly) -> Vec<Piece> {
    let find = |slot: &str| a.placed().find(|(p, _)| p.slot == slot).expect(slot);
    let mut out = vec![];
    let mut push = |slot: &str, name: &str, mesh, apart, drawn_only| {
        let (slot, name) = (slot.to_owned(), name.to_owned());
        out.push(Piece {
            slot,
            name,
            mesh,
            apart,
            drawn_only,
        });
    };
    let (_, frame) = find("frame");
    let dims = frame_of(frame);
    let top = dims.size[2] / 2.0;
    for (at, part) in a.placed() {
        let size = box_of(part.shape);
        let slot = at.slot.as_str();
        let out_by = |d: f64, z: f64| [d * at.pos_m[0].signum(), d * at.pos_m[1].signum(), z];
        match part.kind {
            Kind::Frame => {
                let (cam, lens) = find("camera");
                let turned = place(solid::block(box_of(lens.shape), Role::Chip), cam);
                let (low, high) = turned.bounds();
                let (fc, fc_part) = find("fc");
                let half = box_of(fc_part.shape).map(|s| s / 2.0);
                let screws = [half[0] - 2.4 * MM, half[1] - 2.4 * MM];
                let screw_top = fc.pos_m[2] + half[2];
                let (rx, rx_part) = find("receiver");
                let body = parts::body(
                    &dims,
                    (cam.pos_m, box_of(lens.shape), (high[0] - low[0]) / 2.0),
                    (screws, screw_top),
                    (rx.pos_m, box_of(rx_part.shape)),
                );
                push(slot, "plaque basse", body.bottom, [0.0, 0.0, -0.075], false);
                push(slot, "entretoises", body.posts, [0.0, 0.0, -0.045], false);
                push(slot, "plaque haute", body.top, [0.0, 0.0, 0.062], false);
            }
            Kind::Motor => {
                let corner = slot.trim_start_matches("motor.");
                let low = at.pos_m[2] - size[2] / 2.0;
                let mount = value(part, "mount_mm") * MM;
                let arm = dims.arm([at.pos_m[0], at.pos_m[1]], low, mount);
                let mesh = arm_mesh(&arm, mount);
                push(
                    &format!("arm.{corner}"),
                    "bras",
                    mesh,
                    out_by(0.050, -0.022),
                    false,
                );
                push(
                    slot,
                    "moteur",
                    place(parts::motor(size[0] / 2.0, size[2]), at),
                    out_by(0.050, 0.012),
                    false,
                );
                let (prop, prop_part) = find(&format!("prop.{corner}"));
                let (from, to) = (
                    low + size[2],
                    prop.pos_m[2] - box_of(prop_part.shape)[2] / 2.0,
                );
                if to > from {
                    let gap = parts::spacer(0.3 * size[0] / 2.0, from, to, Role::Metal);
                    push(
                        slot,
                        "axe",
                        gap.shift([at.pos_m[0], at.pos_m[1], 0.0]),
                        out_by(0.050, 0.012),
                        true,
                    );
                }
            }
            Kind::Prop => {
                let direct = slot.ends_with("front_right") || slot.ends_with("rear_left");
                let mesh = parts::prop(&Prop {
                    diameter: value(part, "diameter_m"),
                    height: size[2],
                    pitch: value(part, "pitch_m"),
                    blades: value(part, "blades") as u32,
                    direct: direct != a.sheet().yaw_motors_reversed,
                });
                push(slot, "hélice", place(mesh, at), out_by(0.050, 0.050), false);
            }
            Kind::Battery => push(
                slot,
                "batterie",
                place(parts::battery(size), at),
                [-0.030, 0.0, 0.100],
                false,
            ),
            Kind::Camera => push(
                slot,
                "caméra",
                place(parts::camera(size), at),
                [0.085, 0.0, 0.0],
                false,
            ),
            Kind::Esc => push(
                slot,
                "ESC",
                place(parts::board(size, true), at),
                [0.0, 0.0, 0.0],
                false,
            ),
            Kind::Fc => push(
                slot,
                "contrôleur",
                place(parts::board(size, false), at),
                [0.0, 0.0, 0.025],
                false,
            ),
            Kind::Receiver => push(
                slot,
                "récepteur",
                place(parts::receiver(size), at),
                [-0.035, 0.0, 0.012],
                false,
            ),
            Kind::Payload => {
                push(
                    slot,
                    "charge",
                    place(parts::payload(size), at),
                    [0.060, 0.0, 0.110],
                    false,
                );
                let to = at.pos_m[2] - size[2] / 2.0;
                if to > top {
                    let foot = solid::block([0.7 * size[0], 0.4 * size[1], to - top], Role::Chip);
                    let at = [at.pos_m[0], at.pos_m[1], (to + top) / 2.0];
                    push(slot, "support", foot.shift(at), [0.045, 0.0, 0.080], true);
                }
            }
        }
    }
    out
}

fn assembly(sheet: Sheet, blades: Option<f64>) -> Assembly {
    let catalog = Catalog::load(Path::new("/nonexistent")).expect("catalogue");
    Assembly::new(sheet, |id| {
        let mut part = catalog.find(id)?;
        if let (Kind::Prop, Some(n)) = (part.kind, blades) {
            part.params.get_mut("blades")?.v = n;
        }
        Some(part)
    })
    .expect("montage")
}

/// Déplace moteurs et hélices : `front` et `rear` en mètres, côté gauche.
fn layout(front: [f64; 2], rear: [f64; 2]) -> Sheet {
    let mut sheet = model("generic-5in").expect("modèle");
    for p in &mut sheet.placed {
        if p.slot.starts_with("motor.") || p.slot.starts_with("prop.") {
            let [x, y] = if p.slot.contains("front") {
                front
            } else {
                rear
            };
            (p.pos_m[0], p.pos_m[1]) = (x, y * p.pos_m[1].signum());
        }
    }
    sheet
}

fn write(dir: &Path, name: &str, all: &[Piece]) {
    let list: Vec<_> = all
        .iter()
        .map(|p| {
            let faces: Vec<_> = p.mesh.triangles.iter().map(|t| t.0).collect();
            let roles: Vec<_> = p.mesh.triangles.iter().map(|t| format!("{:?}", t.1)).collect();
            json!({"slot": p.slot, "name": p.name, "apart": p.apart, "points": p.mesh.points, "faces": faces, "roles": roles})
        })
        .collect();
    std::fs::write(dir.join(format!("{name}.json")), json!(list).to_string()).expect("écriture");
}

fn main() {
    let dir = std::env::args().nth(1).expect("dossier de sortie");
    let dir = Path::new(&dir);
    let x = [0.078, 0.078];
    let base = pieces(&assembly(layout(x, [-0.078, 0.078]), None));
    let mut table = BTreeMap::<&str, (usize, usize)>::new();
    for p in &base {
        let row = table.entry(&p.name).or_default();
        *row = (row.0 + 1, p.mesh.triangles.len());
    }
    for (name, (count, each)) in &table {
        println!("{name:14} {count} × {each:5} = {:6}", count * each);
    }
    println!(
        "drone entier : {}",
        base.iter().map(|p| p.mesh.triangles.len()).sum::<usize>()
    );
    let drawn = base
        .iter()
        .filter(|p| p.drawn_only)
        .map(|p| p.name.as_str());
    println!(
        "dessiné, hors fiches : {:?}",
        drawn.collect::<std::collections::BTreeSet<_>>()
    );
    write(dir, "x", &base);
    write(
        dir,
        "etire",
        &pieces(&assembly(layout([0.092, 0.068], [-0.092, 0.068]), None)),
    );
    write(
        dir,
        "deadcat",
        &pieces(&assembly(layout([0.060, 0.098], [-0.082, 0.072]), None)),
    );
    write(
        dir,
        "deux-pales",
        &pieces(&assembly(layout(x, [-0.078, 0.078]), Some(2.0))),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn all() -> Vec<(Assembly, Vec<Piece>)> {
        let x = layout([0.078, 0.078], [-0.078, 0.078]);
        let cat = layout([0.060, 0.098], [-0.082, 0.072]);
        let mut big = x.clone();
        for p in &mut big.placed {
            if p.slot == "battery" {
                p.part = "battery/generic-2200".parse_id();
                p.pos_m[2] = 0.047;
            }
            if p.slot == "camera" {
                p.rot_deg[1] = -40.0;
            }
        }
        let sheets = [(x, None), (cat, Some(2.0)), (big, None)];
        let done = |(s, n)| {
            let a = assembly(s, n);
            let p = pieces(&a);
            (a, p)
        };
        sheets.map(done).into()
    }

    trait ParseId {
        fn parse_id(self) -> drone_spec::PartId;
    }
    impl ParseId for &str {
        fn parse_id(self) -> drone_spec::PartId {
            drone_spec::PartId::new(self).unwrap()
        }
    }

    fn near(a: P3, b: P3) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    /// Remet la pièce dans son propre repère.
    fn local(mesh: &Mesh, at: &Placed) -> Mesh {
        let unit = |k| {
            let mut p = [0.0; 3];
            p[k] = 1.0;
            let zero = Placed {
                pos_m: [0.0; 3],
                ..at.clone()
            };
            let one = Mesh {
                points: vec![p],
                triangles: vec![],
            };
            place(one, &zero).points[0]
        };
        let axes: [P3; 3] = std::array::from_fn(unit);
        mesh.clone().map(|p| {
            let d: P3 = std::array::from_fn(|k| p[k] - at.pos_m[k]);
            axes.map(|a| (0..3).map(|k| a[k] * d[k]).sum())
        })
    }

    /// Boîte exacte de chaque pièce, à la place de la fiche.
    #[test]
    fn same_size_as_the_sheet() {
        for (a, pieces) in all() {
            for (at, part) in a.placed() {
                let mut mesh = Mesh::default();
                for p in pieces.iter().filter(|p| p.slot == at.slot && !p.drawn_only) {
                    mesh.add(&p.mesh);
                }
                let mesh = local(&mesh, at);
                let (low, high) = mesh.bounds();
                let half = box_of(part.shape).map(|s| s / 2.0);
                if part.kind == Kind::Prop {
                    let reach = mesh
                        .points
                        .iter()
                        .map(|p| p[0].hypot(p[1]))
                        .fold(0.0, f64::max);
                    assert!(
                        (reach - value(part, "diameter_m") / 2.0).abs() < 1e-9,
                        "{}",
                        at.slot
                    );
                    assert!(
                        (low[2] + half[2]).abs() < 1e-9 && (high[2] - half[2]).abs() < 1e-9,
                        "{} {low:?} {high:?}",
                        at.slot
                    );
                } else {
                    assert!(
                        near(high, half) && near(low, half.map(|h| -h)),
                        "{} {low:?} {high:?}",
                        at.slot
                    );
                }
            }
        }
    }

    /// Chaque arête sert une fois dans chaque sens, et le volume est positif.
    #[test]
    fn closed_and_facing_out() {
        for (_, pieces) in all() {
            for p in pieces {
                let mut edges = HashMap::<_, i32>::new();
                let mut volume = 0.0;
                for (t, _) in &p.mesh.triangles {
                    let [a, b, c] = t.map(|i| p.mesh.points[i as usize]);
                    volume += a[0] * (b[1] * c[2] - b[2] * c[1])
                        + a[1] * (b[2] * c[0] - b[0] * c[2])
                        + a[2] * (b[0] * c[1] - b[1] * c[0]);
                    for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                        *edges.entry((i, j)).or_default() += 1;
                        *edges.entry((j, i)).or_default() -= 1;
                    }
                }
                assert!(edges.values().all(|n| *n == 0), "{} ouvert", p.name);
                assert!(volume > 0.0, "{} retourné", p.name);
            }
        }
    }

    /// Le bord d'attaque est en haut et du côté où tourne l'hélice.
    #[test]
    fn blades_lift() {
        for direct in [true, false] {
            let p = Prop {
                diameter: 0.127,
                height: 0.008,
                pitch: 0.109,
                blades: 2,
                direct,
            };
            let sign = if direct { 1.0 } else { -1.0 };
            let mesh = parts::prop(&p);
            let at = mesh.points.iter().filter(|q| q[0] > 0.03 && q[0] < 0.05);
            let lean: f64 = at.map(|q| q[1] * q[2]).sum();
            assert!(lean * sign > 0.0);
        }
    }

    /// Boîte exacte du bras ; seule la platine du moteur est plus large.
    #[test]
    fn arm_fills_its_box() {
        for mount in [0.012, 0.016] {
            let size = [0.095, 0.012, 0.005];
            let mesh = parts::arm(size, mount);
            let (low, high) = mesh.bounds();
            let pad = parts::pad(mount);
            assert!(
                near(high, [size[0] / 2.0, high[1], size[2] / 2.0])
                    && near(low, [-size[0] / 2.0, low[1], -size[2] / 2.0])
            );
            assert!(high[1] <= pad && high[1] > 0.98 * pad);
            let bar = mesh
                .points
                .iter()
                .filter(|p| p[0] < size[0] / 2.0 - 2.0 * pad);
            let wide = bar.map(|p| p[1].abs()).fold(0.0, f64::max);
            assert!((wide - size[1] / 2.0).abs() < 1e-9, "{wide}");
        }
    }

    /// Les bras ne traversent ni l'électronique, ni les hélices.
    #[test]
    fn arms_stay_clear() {
        for (a, pieces) in all() {
            let half = |slot: &str| {
                let (_, part) = a.placed().find(|(p, _)| p.slot == slot).unwrap();
                box_of(part.shape).map(|s| s / 2.0)
            };
            let esc = half("esc");
            for p in pieces.iter().filter(|p| p.name == "bras") {
                assert!(
                    p.mesh
                        .points
                        .iter()
                        .all(|q| q[0].abs() > esc[0] || q[1].abs() > esc[1])
                );
                assert!(p.mesh.bounds().1[2] <= 1e-9);
            }
        }
    }
}

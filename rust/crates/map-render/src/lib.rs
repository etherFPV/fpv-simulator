//! Plan et vues d'une carte générée, avec le tracé et les problèmes du contrôle.
//!
//! Lancer de rayons sur la géométrie de collision : ce qui se voit est ce qui se touche. Calcul pur,
//! sans thread : même carte, même image. Les images aident à juger ; le contrôle fait foi.

mod camera;
mod canvas;

pub use canvas::{Color, Image};

use camera::{Camera, slanted};
use glam::{DVec3, dvec3};
use map_check::{Checked, Hit, Kind, Space};
use map_core::{Build, Document, NET};
use map_format::Level;
use std::fmt;

pub const MAX_VIEWS: usize = 8;
/// Largeur d'une planche.
pub const SHEET_PX: usize = 1_400;
const PANEL_PX: [usize; 2] = [696, 460];
const HEADER_PX: usize = 34;
/// Longueur d'un trait du pointillé.
const DASH_PX: f64 = 5.0;
/// Problèmes écrits sous les vues.
const LISTED: usize = 12;

const INK: Color = [20, 24, 32];
const PAPER: Color = [250, 250, 248];
const SKY: Color = [214, 226, 238];
const CUT: Color = [44, 48, 58];
const COURSE: Color = [240, 140, 20];
const ERROR: Color = [208, 20, 32];
const WARNING: Color = [150, 90, 0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View {
    /// Vue de dessus, nord en haut.
    Plan,
    /// Vue de dessus de ce qui est plus bas que `z_m` au-dessus du sol du départ : sans toit.
    Section { z_m: f64 },
    /// Vue inclinée vers cet azimut, coupée 1 m au-dessus du tracé.
    Iso { azimuth_deg: f64 },
    /// Ce que voit le pilote une seconde avant ce passage, désigné par son rang.
    Fpv { pass: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub enum RenderError {
    /// Aucune vue, ou plus de [`MAX_VIEWS`].
    Views(usize),
    /// Ce passage n'existe pas, ou le parcours n'a pas de tracé.
    NoPass(usize),
    Png(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Views(n) => write!(f, "{n} vues demandées : de 1 à {MAX_VIEWS}"),
            Self::NoPass(k) => write!(f, "passage {k} absent du tracé"),
            Self::Png(e) => write!(f, "image non écrite : {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Plan, coupe, vue inclinée, et caméra du pilote devant le premier problème, sinon au premier
/// passage. Sans tracé, une seconde vue inclinée la remplace.
pub fn default_views(build: &Build, checked: &Checked) -> Vec<View> {
    let line = &checked.line;
    let ground = build.course.start.position_m[2];
    let tops = line.points.iter().map(|p| p.position_m.z - ground);
    let mut views = vec![
        View::Plan,
        View::Section {
            z_m: tops.fold(1.5, f64::max) + 0.5,
        },
        View::Iso { azimuth_deg: 60.0 },
    ];
    let trouble = checked.report.problems.iter().find_map(|p| {
        let name = p.object.strip_prefix("course/")?;
        line.passes.iter().position(|pass| pass.element == name)
    });
    views.push(if line.passes.is_empty() {
        View::Iso { azimuth_deg: 240.0 }
    } else {
        View::Fpv {
            pass: trouble.unwrap_or(0),
        }
    });
    views
}

/// Planche PNG de toutes les vues. `title` : carte, révision et identifiant de génération.
pub fn sheet(
    document: &Document,
    build: &Build,
    checked: &Checked,
    views: &[View],
    title: &str,
) -> Result<Vec<u8>, RenderError> {
    if !(1..=MAX_VIEWS).contains(&views.len()) {
        return Err(RenderError::Views(views.len()));
    }
    let scene = Scene::new(document, build, checked);
    let columns = views.len().min(2);
    let width = columns * PANEL_PX[0] + (columns + 1) * 2;
    let rows = views.len().div_ceil(columns);
    let report = &checked.report;
    let listed = report.problems.len().min(LISTED);
    let footer = 14 * (listed + 2);
    let below = HEADER_PX + rows * (PANEL_PX[1] + 2);
    let mut page = Image::new(width.min(SHEET_PX), below + footer, PAPER);

    page.text([8, 6], title, INK);
    let verdict = report.verdict();
    let color = if report.passed() { INK } else { ERROR };
    let drone = &report.drone;
    let state = if drone.calibrated { "" } else { " (NON CALÉ)" };
    let verdict = format!("{verdict} - {}{state}, {}", drone.id, report.profile);
    page.text([8, 19], &verdict, color);
    for (k, view) in views.iter().enumerate() {
        let panel = scene.picture(view, PANEL_PX)?;
        let at = [
            2 + (k % columns) * (PANEL_PX[0] + 2),
            HEADER_PX + (k / columns) * (PANEL_PX[1] + 2),
        ];
        page.paste(&panel, at);
    }
    let mut y = below as i64 + 6;
    let lap = if report.free_flight {
        "VOL LIBRE, SANS PARCOURS".into()
    } else {
        format!(
            "TOUR ESTIMÉ, NON PROUVÉ : {:.0} M, {:.1} S",
            report.lap_m, report.lap_s
        )
    };
    let count = report.problems.len() + report.omitted as usize;
    let lap = format!("{lap}. PROBLÈMES : {count}");
    page.text([8, y], &lap, INK);
    for (k, p) in report.problems.iter().take(LISTED).enumerate() {
        y += 14;
        let text = format!(
            "{} {} : {} / {} {}, {}",
            k + 1,
            p.object,
            p.measured,
            p.allowed,
            p.unit,
            p.message
        );
        page.text([8, y], &text, level_color(p.level));
    }
    encode(&page)
}

/// Une seule vue, sans la planche.
pub fn picture(
    document: &Document,
    build: &Build,
    checked: &Checked,
    view: &View,
    size: [usize; 2],
) -> Result<Image, RenderError> {
    Scene::new(document, build, checked).picture(view, size)
}

fn level_color(level: Level) -> Color {
    match level {
        Level::Error => ERROR,
        Level::Warning => WARNING,
    }
}

fn encode(image: &Image) -> Result<Vec<u8>, RenderError> {
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, image.width as u32, image.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let error = |e: png::EncodingError| RenderError::Png(e.to_string());
    let mut writer = encoder.write_header().map_err(error)?;
    writer.write_image_data(&image.rgb).map_err(error)?;
    writer.finish().map_err(error)?;
    Ok(bytes)
}

struct Scene<'a> {
    document: &'a Document,
    build: &'a Build,
    checked: &'a Checked,
    space: Space,
    ground: f64,
}

impl<'a> Scene<'a> {
    fn new(document: &'a Document, build: &'a Build, checked: &'a Checked) -> Self {
        Self {
            document,
            build,
            checked,
            space: Space::new(document, build),
            ground: build.course.start.position_m[2],
        }
    }

    /// Coins de la carte, au sol du départ et à la hauteur `top`.
    fn corners(&self, top: f64) -> Vec<DVec3> {
        let [x, y] = self.document.size_m;
        let flat = [[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]];
        let at = |z: f64| flat.map(|[a, b]| dvec3(a, b, z));
        [at(self.ground), at(top)].concat()
    }

    fn camera(&self, view: &View, size: [usize; 2]) -> Result<Camera, RenderError> {
        let highest = self.space.bounds()[1].z + 1.0;
        let line = &self.checked.line;
        Ok(match *view {
            View::Plan => Camera::fitted(-DVec3::Z, &self.corners(highest), size, None),
            View::Section { z_m } => {
                let z = self.ground + z_m;
                Camera::fitted(-DVec3::Z, &self.corners(highest.max(z)), size, Some(z))
            }
            View::Iso { azimuth_deg } => {
                let tops = line.points.iter().map(|p| p.position_m.z);
                let top = tops.fold(self.ground + 1.5, f64::max) + 1.0;
                Camera::fitted(slanted(azimuth_deg), &self.corners(top), size, Some(top))
            }
            View::Fpv { pass } => {
                let at = line.passes.get(pass).ok_or(RenderError::NoPass(pass))?;
                let lap = line.points.last().map_or(0.0, |p| p.time_s);
                let time = (line.points[at.point].time_s - 1.0).rem_euclid(lap.max(1e-9));
                let index = line.points.partition_point(|p| p.time_s < time);
                let eye = &line.points[index.min(line.points.len() - 1)];
                let [right, up, ahead] = Camera::axes(eye.direction);
                let [w, h] = size.map(|x| x as f64);
                Camera {
                    from: eye.position_m,
                    right,
                    up,
                    ahead,
                    // 120° de large, comme la caméra des drones livrés.
                    scale: w / 2.0 / 3f64.sqrt(),
                    perspective: true,
                    middle: [w / 2.0, h / 2.0],
                    cut_z: None,
                }
            }
        })
    }

    fn picture(&self, view: &View, size: [usize; 2]) -> Result<Image, RenderError> {
        let camera = self.camera(view, size)?;
        let mut image = Image::new(size[0], size[1], SKY);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let (from, toward) = camera.ray(x as f64 + 0.5, y as f64 + 0.5);
                // Dans un solide, un regard de côté en voit la face de dedans. Vers le haut ou le bas, un
                // plafond ou le sol collé au mur la cacherait.
                let side = || self.space.ray(from, DVec3::new(0.6, 0.8, 0.0), 5_000.0);
                let cut = camera.cut_z.is_some() && side().is_some_and(|h| !h.outside);
                if cut {
                    image.put(x as i64, y as i64, CUT);
                } else if let Some(hit) = self.see(from, toward) {
                    image.put(x as i64, y as i64, self.shade(&hit));
                }
            }
        }
        self.overlay(&mut image, &camera, view);
        Ok(image)
    }

    /// Premier objet dans cette direction, au travers des filets.
    fn see(&self, mut from: DVec3, toward: DVec3) -> Option<Hit> {
        let mut net = None;
        // Au-delà de huit filets l'un derrière l'autre, on voit le dernier.
        for _ in 0..8 {
            let hit = self.space.ray_past(from, toward, 5_000.0, net)?;
            if hit.material != NET {
                return Some(hit);
            }
            // Repartir d'avant le filet : un mur peut le toucher.
            net = Some(hit.object);
            from = hit.point - toward * 1e-4;
        }
        self.space.ray_past(from, toward, 5_000.0, net)
    }

    fn shade(&self, hit: &Hit) -> Color {
        let base = match self.space.kind(hit.object) {
            Kind::Course => COURSE,
            Kind::Ground => [170, 184, 150],
            Kind::Slab => [190, 188, 182],
            Kind::Cable => INK,
            // Une teinte par matériau, pour distinguer murs et meubles.
            Kind::Other => [
                [176, 172, 168],
                [160, 150, 140],
                [150, 160, 172],
                [184, 160, 140],
            ][hit.material as usize % 4],
        };
        let light = dvec3(0.36, 0.48, 0.8);
        let bright = 0.62 + 0.38 * hit.normal.dot(light).max(0.0);
        base.map(|c| (f64::from(c) * bright).round() as u8)
    }

    fn overlay(&self, image: &mut Image, camera: &Camera, view: &View) {
        let points = &self.checked.line.points;
        let speeds = points.iter().map(|p| p.speed_mps);
        let (slow, fast) = speeds.fold((f64::INFINITY, 0.0), |(a, b): (f64, f64), v| {
            (a.min(v), b.max(v))
        });
        let share = |v: f64| (v - slow) / (fast - slow).max(1.0);
        for path in [&self.checked.line.approach, points] {
            for pair in path.windows(2) {
                let ends = [pair[0].position_m, pair[1].position_m].map(|p| camera.project(p));
                if let [Some(a), Some(b)] = ends {
                    // Derrière un mur ou sous un toit : un pointillé fin.
                    let dashed = self.hidden(camera, pair[1].position_m, b);
                    if dashed && (pair[1].along_m * camera.scale / DASH_PX) as i64 % 2 == 1 {
                        continue;
                    }
                    let radius = if dashed { 0.0 } else { 1.0 };
                    image.line(a, b, radius, speed_color(share(pair[1].speed_mps)));
                }
            }
        }
        let start = DVec3::from_array(self.build.course.start.position_m);
        let gates = self.build.course.gates.iter();
        let mut names: Vec<_> = gates
            .map(|g| (g.id.as_str(), DVec3::from_array(g.center_m)))
            .collect();
        let guides = self.build.waypoints.iter();
        names.extend(guides.map(|(id, at)| (id.as_str(), DVec3::from_array(*at))));
        names.push(("DÉPART", start));
        for (name, at) in names {
            if let Some([x, y]) = camera.project(at) {
                image.disc([x, y], 2.0, INK);
                image.label([x as i64 + 6, y as i64 - 14], name, INK, PAPER);
            }
        }
        // À l'envers : le premier de la liste reste visible.
        let problems = self.checked.report.problems.iter().enumerate();
        for (k, p) in problems.take(LISTED).collect::<Vec<_>>().into_iter().rev() {
            if let Some([x, y]) = camera.project(DVec3::from_array(p.position_m)) {
                let color = level_color(p.level);
                image.disc([x, y], 8.0, color);
                let number = (k + 1).to_string();
                let left = x as i64 - 3 * number.len() as i64 + 1;
                image.text([left, y as i64 - 3], &number, PAPER);
            }
        }
        self.legend(image, camera, view, [slow, fast]);
    }

    /// Quelque chose cache-t-il ce point, projeté en `at` ?
    fn hidden(&self, camera: &Camera, p: DVec3, at: [f64; 2]) -> bool {
        let (from, toward) = camera.ray(at[0], at[1]);
        let far = (p - from).dot(toward) - 0.02;
        far > 0.0 && self.space.ray(from, toward, far).is_some()
    }

    fn legend(&self, image: &mut Image, camera: &Camera, view: &View, [slow, fast]: [f64; 2]) {
        let [w, h] = [image.width as i64, image.height as i64];
        let passes = &self.checked.line.passes;
        let title = match view {
            View::Plan => "PLAN".into(),
            View::Section { z_m } => format!("COUPE À {z_m:.1} M DU SOL"),
            View::Iso { azimuth_deg } => format!("VUE VERS {azimuth_deg:.0}°"),
            View::Fpv { pass } => {
                format!("PILOTE, 1 S AVANT {}", passes[*pass].element)
            }
        };
        image.label([8, 8], &title, INK, PAPER);
        if fast > 0.0 {
            let left = w - 130;
            for k in 0..60 {
                let color = speed_color(f64::from(k) / 59.0);
                image.fill([left + i64::from(k), h - 16], [1, 8], color);
            }
            let text = format!("{slow:.0}-{fast:.0} M/S");
            image.label([left + 66, h - 16], &text, INK, PAPER);
        }
        if matches!(view, View::Plan | View::Section { .. }) {
            // La plus grande longueur ronde qui tient dans un quart de l'image.
            let rooms = [500.0, 200.0, 100.0, 50.0, 20.0, 10.0, 5.0, 2.0, 1.0];
            let fits = |m: &f64| m * camera.scale <= w as f64 / 4.0;
            let metres = rooms.into_iter().find(fits).unwrap_or(1.0);
            let long = (metres * camera.scale).round() as i64;
            image.fill([12, h - 12], [long, 3], INK);
            image.label([12, h - 25], &format!("{metres} M"), INK, PAPER);
            let x = (w - 18) as f64;
            image.line([x, 36.0], [x, 12.0], 1.0, INK);
            image.line([x - 5.0, 19.0], [x, 12.0], 1.0, INK);
            image.line([x + 5.0, 19.0], [x, 12.0], 1.0, INK);
            image.label([w - 20, 42], "N", INK, PAPER);
        }
    }
}

/// Du bleu, lent, au rouge, rapide.
fn speed_color(share: f64) -> Color {
    const STEPS: [[f64; 3]; 3] = [
        [30.0, 70.0, 200.0],
        [150.0, 50.0, 160.0],
        [230.0, 40.0, 60.0],
    ];
    let x = 2.0 * share.clamp(0.0, 1.0);
    let k = (x as usize).min(1);
    let t = x - k as f64;
    [0, 1, 2].map(|c| (STEPS[k][c] * (1.0 - t) + STEPS[k + 1][c] * t).round() as u8)
}

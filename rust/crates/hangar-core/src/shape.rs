//! Forme d'un drone, lue dans sa fiche ou demandée : disposition, longueur des bras, place de la
//! batterie, angle de la caméra. Une demande devient des changements de la fiche, comme une pièce.
use crate::workspace::Change;
use drone_calc::{Form, Layout};
use drone_spec::{Kind, Sheet};

/// Châssis livré avant les bras : le premier changement de forme le remplace par `ARMS`.
const PLAIN: &str = "frame/generic";
const ARMS: &str = "frame/generic-arms";

/// Ce que l'on sait de la place des moteurs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Known(Layout),
    /// Moteurs posés autrement : choisir une disposition les remet en place.
    Other,
    /// Châssis sans mesures de bras, un petit drone caréné par exemple : ses moteurs ne bougent pas.
    Fixed,
}

/// Longueurs en m, du centre du châssis à l'axe du moteur ; batterie vers l'avant depuis ce centre ;
/// caméra en degrés vers le haut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub plan: Plan,
    pub front_m: f64,
    pub rear_m: f64,
    pub battery_m: f64,
    pub camera_deg: f64,
}

/// Bornes de l'écran. Bras : les châssis de 5 pouces publiés vont de 200 à 245 mm de diagonale ; en
/// dessous de 100 mm, seulement pour voir le refus des hélices qui se touchent. Batterie et caméra :
/// supposées. Sources dans le plan « Atelier en 3D ».
pub const LOW: [f64; 4] = [0.088, 0.088, -0.060, 0.0];
pub const HIGH: [f64; 4] = [0.123, 0.123, 0.020, 60.0];

impl Shape {
    /// Bras avant, bras arrière, batterie, caméra : l'ordre des bornes.
    pub fn sizes(&self) -> [f64; 4] {
        [self.front_m, self.rear_m, self.battery_m, self.camera_deg]
    }

    /// Point de départ. Derrière des bras avant écartés, les moteurs reculent : la batterie aussi.
    pub fn start(layout: Layout, camera_deg: f64) -> Self {
        let form = Form::start(layout);
        Self {
            plan: Plan::Known(layout),
            front_m: form.front_m,
            rear_m: form.rear_m,
            battery_m: match layout {
                Layout::X | Layout::StretchedX => -0.018,
                // Reste à 9,4 mm du milieu des moteurs, pour 10 permis ; 2 mm de plus et elle
                // toucherait les hélices arrière.
                Layout::DeadCat => -0.037,
            },
            camera_deg,
        }
    }

    fn form(&self) -> Option<Form> {
        let Plan::Known(layout) = self.plan else {
            return None;
        };
        Some(Form {
            layout,
            front_m: self.front_m,
            rear_m: self.rear_m,
        })
    }
}

/// `arms` : le châssis de cette fiche donne les mesures de ses bras.
pub fn read(sheet: &Sheet, arms: bool) -> Shape {
    let find = |slot: &str| sheet.placed.iter().find(|p| p.slot == slot);
    let at = |slot: &str| find(slot).map_or([0.0; 3], |p| p.pos_m);
    let center = at("frame");
    // Les moteurs sont posés au dixième de millimètre : sans cela, 111 mm se relirait 111,04.
    let length = |slot: &str| {
        let p = at(slot);
        let mm = (p[0] - center[0]).hypot(p[1] - center[1]) * 1e3;
        let whole = mm.round();
        let mm = if (mm - whole).abs() < 0.1 {
            whole
        } else {
            (mm * 10.0).round() / 10.0
        };
        mm / 1e3
    };
    let (front_m, rear_m) = (length("motor.front_left"), length("motor.rear_left"));
    let same = |layout: &Layout| {
        let mut placed = sheet.clone();
        let form = Form {
            layout: *layout,
            front_m,
            rear_m,
        };
        form.place(&mut placed);
        let near = |a: f64, b: f64| (a - b).abs() < 2.5e-4;
        let mut pairs = sheet.placed.iter().zip(&placed.placed);
        pairs.all(|(a, b)| near(a.pos_m[0], b.pos_m[0]) && near(a.pos_m[1], b.pos_m[1]))
    };
    let known = [Layout::X, Layout::StretchedX, Layout::DeadCat];
    let plain = find("frame").is_some_and(|p| p.part.as_str() == PLAIN);
    let plan = match known.into_iter().find(same) {
        _ if !arms && !plain => Plan::Fixed,
        Some(layout) => Plan::Known(layout),
        None => Plan::Other,
    };
    // Au dixième : l'écran compare des nombres entiers.
    let round = |v: f64| (v * 1e4).round() / 1e4;
    Shape {
        plan,
        front_m,
        rear_m,
        battery_m: round(at("battery")[0] - center[0]),
        camera_deg: find("camera").map_or(0.0, |p| round(-p.rot_deg[1])),
    }
}

/// Seulement ce qui change de `now` à `wanted`. À appliquer avant les pièces : une batterie plus
/// haute se repose ensuite contre le châssis.
pub fn changes(sheet: &Sheet, now: &Shape, wanted: &Shape) -> Vec<Change> {
    let mut out = vec![];
    if let Some(form) = wanted.form().filter(|f| now.form() != Some(*f)) {
        let mut placed = sheet.clone();
        form.place(&mut placed);
        for p in &placed.placed {
            let part = (p.part.as_str() == PLAIN).then(|| ARMS.to_owned());
            let moves = matches!(p.part.kind(), Kind::Motor | Kind::Prop);
            if part.is_some() || moves {
                out.push(Change {
                    slot: p.slot.clone(),
                    part,
                    pos_m: moves.then_some(p.pos_m),
                    rot_deg: None,
                });
            }
        }
    }
    for p in &sheet.placed {
        let mut change = Change {
            slot: p.slot.clone(),
            ..Change::default()
        };
        if p.slot == "battery" && wanted.battery_m != now.battery_m {
            let x = p.pos_m[0] + wanted.battery_m - now.battery_m;
            change.pos_m = Some([(x * 1e6).round() / 1e6, p.pos_m[1], p.pos_m[2]]);
        } else if p.slot == "camera" && wanted.camera_deg != now.camera_deg {
            change.rot_deg = Some([p.rot_deg[0], -wanted.camera_deg, p.rot_deg[2]]);
        } else {
            continue;
        }
        out.push(change);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::model;
    use crate::workspace::{Base, Programs, Report, Workspace, changed};
    use std::path::PathBuf;

    struct Shop(Workspace, PathBuf);

    impl Drop for Shop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    const MODEL: Base = Base::Model("generic-5in");

    impl Shop {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("forme-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(Workspace::open(&dir).unwrap(), dir)
        }

        fn with(&self, edit: impl Fn(&mut Shape)) -> Report {
            let sheet = model("generic-5in").unwrap();
            let now = read(&sheet, true);
            let mut wanted = now;
            edit(&mut wanted);
            let made = self.0.preview(&MODEL, &changes(&sheet, &now, &wanted));
            made.unwrap()
        }
    }

    fn codes(r: &Report) -> (Vec<&str>, Vec<&str>) {
        let f = r.flight.as_ref().unwrap();
        let all = |list: &[crate::flight::Problem]| list.iter().map(|p| p.code).collect();
        (all(&f.refusals), all(&f.warnings))
    }

    #[test]
    fn what_is_asked_is_read_back() {
        let none = crate::catalog::Catalog::load("/absent".as_ref()).unwrap();
        let sheet = model("generic-5in").unwrap();
        let now = read(&sheet, true);
        assert_eq!(now, Shape::start(Layout::X, 25.0));
        assert!(changes(&sheet, &now, &now).is_empty());
        for layout in [Layout::X, Layout::StretchedX, Layout::DeadCat] {
            for mm in 88..=123 {
                let wanted = Shape {
                    plan: Plan::Known(layout),
                    front_m: f64::from(mm) / 1e3,
                    rear_m: f64::from(211 - mm) / 1e3,
                    battery_m: f64::from(mm - 120) / 1e3,
                    camera_deg: f64::from(mm - 88),
                };
                let made = changed(sheet.clone(), &changes(&sheet, &now, &wanted), &none);
                assert_eq!(read(&made.unwrap(), true), wanted);
            }
        }
    }

    /// Chaque départ vole sans refus ni déséquilibre, dans les bornes de l'écran.
    #[test]
    fn starts_are_balanced() {
        let shop = Shop::new("departs");
        for layout in [Layout::X, Layout::StretchedX, Layout::DeadCat] {
            let start = Shape::start(layout, 25.0);
            let r = shop.with(|s| *s = start);
            assert_eq!(codes(&r), (vec![], vec![]), "{layout:?}");
            for (k, v) in start.sizes().into_iter().enumerate() {
                assert!((LOW[k]..=HIGH[k]).contains(&v), "{layout:?} {k}");
            }
        }
        // Avec la batterie du X, le DeadCat penche vers l'avant : dit, pas caché.
        let front = shop.with(|s| {
            *s = Shape {
                battery_m: -0.018,
                ..Shape::start(Layout::DeadCat, 25.0)
            }
        });
        assert_eq!(codes(&front), (vec![], vec!["BALANCE"]));
        assert!(front.flight.unwrap().front_share > 0.55);
    }

    #[test]
    fn each_setting_moves_the_right_figure() {
        let shop = Shop::new("sens");
        let of = |edit: &dyn Fn(&mut Shape)| shop.with(edit).flight.unwrap();
        let start = of(&|_| ());
        let [roll, pitch] = start.agility_rad_s2;
        assert!((0.5..0.6).contains(&start.front_share));
        // Accélérations d'un 5 pouces : quelques centaines de rad/s².
        assert!((200.0..3000.0).contains(&pitch) && roll > pitch);
        let back = of(&|s| s.battery_m -= 0.010);
        assert!(back.front_share < start.front_share - 0.01);
        // Plus long, un bras lève mieux mais pèse plus loin : le drone tourne moins vite.
        let long = of(&|s| (s.front_m, s.rear_m) = (0.123, 0.123));
        assert!(long.agility_rad_s2[0] < 0.97 * roll && long.agility_rad_s2[1] < pitch);
        // X étiré : moteurs plus près de l'axe de roulis, plus loin de celui de tangage.
        let stretched = of(&|s| *s = Shape::start(Layout::StretchedX, 25.0));
        assert!(stretched.agility_rad_s2[0] > roll && stretched.agility_rad_s2[1] < pitch);
        let short = shop.with(|s| (s.front_m, s.rear_m) = (0.088, 0.088));
        assert_eq!(codes(&short).0[0], "PROPS_TOUCH");
        let up = shop.with(|s| s.camera_deg = 40.0);
        let camera = up.assembly.placed().find(|(p, _)| p.slot == "camera");
        assert_eq!(camera.unwrap().0.rot_deg, [0.0, -40.0, 0.0]);
    }

    /// Ancien châssis : il ne prend des bras que si la place des moteurs change.
    #[test]
    fn old_frames_get_arms_only_when_reshaped() {
        let mut sheet = model("generic-5in").unwrap();
        let frame = sheet.placed.iter_mut().find(|p| p.slot == "frame");
        frame.unwrap().part = drone_spec::PartId::new(PLAIN).unwrap();
        let now = read(&sheet, false);
        assert_eq!(now.plan, Plan::Known(Layout::X));
        let frames = |wanted: &Shape| {
            let all = changes(&sheet, &now, wanted);
            all.iter().any(|c| c.part.as_deref() == Some(ARMS))
        };
        assert!(!frames(&Shape {
            battery_m: -0.03,
            camera_deg: 10.0,
            ..now
        }));
        assert!(frames(&Shape {
            front_m: 0.111,
            ..now
        }));
        // Un autre châssis sans bras garde ses moteurs.
        let frame = sheet.placed.iter_mut().find(|p| p.slot == "frame");
        frame.unwrap().part = drone_spec::PartId::new("frame/autre").unwrap();
        assert_eq!(read(&sheet, false).plan, Plan::Fixed);
    }

    /// Vrai Betaflight, plus d'une minute par forme : vol de contrôle, puis un tour de circuit.
    /// `FORMES_HEADLESS` et `FORMES_BETAFLIGHT` donnent les programmes.
    /// `cargo test --release -p hangar-core shapes_fly -- --ignored --nocapture`.
    #[test]
    #[ignore = "vols avec le vrai Betaflight"]
    fn shapes_fly() {
        let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
        let programs = Programs {
            headless: path("FORMES_HEADLESS"),
            betaflight: path("FORMES_BETAFLIGHT"),
        };
        let (sheet, shop) = (model("generic-5in").unwrap(), Shop::new("vols"));
        let now = read(&sheet, true);
        let look = |wanted: &Shape| {
            let list = changes(&sheet, &now, wanted);
            let made = shop.0.preview(&MODEL, &list).unwrap();
            let (refusals, _) = codes(&made);
            (list, refusals.is_empty(), format!("{:?}", codes(&made)))
        };
        let x = Shape::start(Layout::X, 25.0);
        let mut all = vec![
            ("x", x),
            ("x étiré", Shape::start(Layout::StretchedX, 25.0)),
            ("deadcat", Shape::start(Layout::DeadCat, 25.0)),
        ];
        // Chaque réglage du X, pas à pas vers sa borne : la dernière valeur acceptée vole.
        type Set = fn(&mut Shape, f64);
        let arms: Set = |s, by| {
            s.front_m += by;
            s.rear_m += by;
        };
        let battery: Set = |s, by| s.battery_m += by;
        let camera: Set = |s, by| s.camera_deg += by;
        for (name, set, step, of, at) in [
            ("bras courts", arms, -0.001, 1, LOW),
            ("bras longs", arms, 0.001, 1, HIGH),
            ("batterie en arrière", battery, -0.001, 2, LOW),
            ("batterie en avant", battery, 0.001, 2, HIGH),
            ("caméra à plat", camera, -5.0, 3, LOW),
            ("caméra levée", camera, 5.0, 3, HIGH),
        ] {
            let mut last = x;
            loop {
                let mut next = last;
                set(&mut next, step);
                if (next.sizes()[of] - at[of]) * step.signum() > 1e-9 {
                    break;
                }
                let (_, accepted, why) = look(&next);
                if !accepted {
                    println!("{name}, {} : {why}", next.sizes()[of]);
                    break;
                }
                last = next;
            }
            all.push((name, last));
        }
        let map =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../maps/tests/anneau-10.json");
        let mut bad = vec![];
        // `FORMES_SEULE=deadcat` : une seule forme.
        let only = std::env::var("FORMES_SEULE").unwrap_or_default();
        for (name, wanted) in all.into_iter().filter(|(name, _)| name.contains(&only)) {
            let (list, accepted, why) = look(&wanted);
            println!("{name} {:?} : {why}", wanted.sizes());
            assert!(accepted);
            let id = shop.0.keep(&MODEL, &list, "essai").unwrap();
            let flown = shop.0.validate(&id, &programs, &|| false).unwrap();
            println!("{}\n{:?}", flown.lines.join("\n"), flown.reasons);
            let lap = std::process::Command::new(&programs.headless)
                .arg("parcours")
                .arg(&map)
                .args(["--allure", "1", "--reseau", "isole", "--drone"])
                .arg(flown.dir.join("physics.toml"))
                .arg("--reglages")
                .arg(flown.dir.join("betaflight.txt"))
                .arg("--betaflight")
                .arg(&programs.betaflight)
                .arg("--dossier")
                .arg(shop.0.root().join("tour"))
                .output()
                .unwrap();
            for said in [&lap.stdout, &lap.stderr] {
                println!("{}", String::from_utf8_lossy(said));
            }
            // Le contrôle des parcours ne juge aucun drone de plus de 0,18 m de rayon : dit, pas volé.
            let wide = String::from_utf8_lossy(&lap.stderr).contains("aucun seuil connu");
            if flown.failed != [false; 2] || !(lap.status.success() || wide) {
                bad.push(name);
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn motors_placed_by_hand_are_said() {
        let mut sheet = model("generic-5in").unwrap();
        let motor = sheet
            .placed
            .iter_mut()
            .find(|p| p.slot == "motor.rear_right");
        motor.unwrap().pos_m[1] -= 0.004;
        let now = read(&sheet, true);
        assert_eq!(now.plan, Plan::Other);
        // Batterie seule : les moteurs restent où ils sont.
        let moved = changes(
            &sheet,
            &now,
            &Shape {
                battery_m: 0.0,
                ..now
            },
        );
        assert_eq!(moved.len(), 1);
    }
}

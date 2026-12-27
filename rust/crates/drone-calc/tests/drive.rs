use drone_calc::{Origin, command_low, drive, replay, settle};
use drone_params::{Motor, Prop};
use drone_power::Air;
use drone_spec::{Part, Quantity, Src};
use std::f64::consts::PI;

const G: f64 = 9.80665;

fn prop(id: &str, diameter: f64, pitch: f64, blades: u32) -> Part {
    let radius = diameter / 2.0;
    Part::from_toml(&format!(
        "schema = 1\nid = \"prop/{id}\"\nkind = \"prop\"\n[params]\n\
         diameter_m = {{ v = {diameter}, src = \"suppose\", sigma = 0 }}\n\
         pitch_m = {{ v = {pitch}, src = \"suppose\", sigma = 0 }}\n\
         blades = {{ v = {blades}, src = \"suppose\", sigma = 0 }}\n\
         [shape]\nkind = \"cylinder\"\nradius_m = {radius}\nheight_m = 0.008\n"
    ))
    .unwrap()
}

fn motor(id: &str, kv: f64, benches: &str) -> Part {
    let value = |v: f64| format!("{{ v = {v}, src = \"fabricant\", sigma = 0.03, ref = \"s\" }}");
    let (kv, r, i0) = (value(kv), value(0.06), value(1.1));
    Part::from_toml(&format!(
        "schema = 1\nid = \"motor/{id}\"\nkind = \"motor\"\n\
         [params]\nkv_rpm_v = {kv}\nr_ohm = {r}\ni0_a = {i0}\n\
         [shape]\nkind = \"cylinder\"\nradius_m = 0.014\nheight_m = 0.02\n{benches}\n\
         [sources.s]\nurl = \"u\"\ndate = \"d\"\nlicense = \"l\"\n"
    ))
    .unwrap()
}

/// Moteur et hélice inventés, dont on connaît tout.
#[derive(Clone, Copy)]
struct Truth {
    kv: f64,
    r: f64,
    i0: f64,
    kf: f64,
    kq: f64,
}

const TRUE: Truth = Truth {
    kv: 1950.0,
    r: 0.18,
    i0: 1.2,
    kf: 1.52e-6,
    kq: 1.76e-8,
};

impl Truth {
    /// Équilibre écrit ici sans `drone-power` : couple et tension, par dichotomie.
    fn row(&self, throttle: f64, volt: f64) -> [f64; 5] {
        let k = 30.0 / (PI * self.kv);
        let (mut lo, mut hi) = (0.0, 1e5);
        for _ in 0..200 {
            let w = 0.5 * (lo + hi);
            let i = (throttle * volt - w * k) / self.r;
            if k * (i - self.i0) > self.kq * w * w {
                lo = w;
            } else {
                hi = w;
            }
        }
        let i = (throttle * volt - lo * k) / self.r;
        // Courant de la batterie : celui du moteur, haché par l'ESC.
        let bus = throttle * i;
        [throttle, volt, bus, self.kf * lo * lo, lo * 30.0 / PI]
    }

    fn bench(&self, prop: &str, throttles: &[f64], more: &str, rpm: bool) -> String {
        let row = |t: &f64| {
            let [a, b, c, d, w] = self.row(*t, 24.0 - *t);
            let w = if rpm { w.to_string() } else { "nan".into() };
            format!("[{a:?}, {b:?}, {c:?}, {d:?}, {w}]")
        };
        let rows: Vec<_> = throttles.iter().map(row).collect();
        format!(
            "[[bench]]\nprop = \"prop/{prop}\"\ncurrent = \"bus\"\n\
             src = \"publie_mesure\"\nref = \"s\"\n{more}\n\
             columns = [\"throttle\", \"volt\", \"amp\", \"thrust_n\", \"rpm\"]\nrows = [{}]\n",
            rows.join(", ")
        )
    }
}

const ALL: [f64; 6] = [0.2, 0.3, 0.4, 0.6, 0.8, 1.0];

fn near(q: Quantity, expected: f64, tolerance: f64) {
    let gap = q.v / expected - 1.0;
    assert!(gap.abs() < tolerance, "{} au lieu de {expected}", q.v);
}

#[test]
fn recovers_synthetic_drive() {
    let p = prop("a", 0.127, 0.11, 3);
    let m = motor("a", TRUE.kv, &TRUE.bench("a", &ALL, "", true));
    let d = drive(&m, &p, &[m.clone(), p.clone()]).unwrap();
    near(d.kf, TRUE.kf, 0.01);
    near(d.kq, TRUE.kq, 0.01);
    near(d.r_eff_ohm, TRUE.r, 0.01);
    near(d.i0_a, TRUE.i0, 0.01);
    assert_eq!((d.fitted_on, d.kf.src), (Origin::Bench, Src::Calcule));
    assert!(d.r_eff_ohm.sigma < 0.2);
    for e in replay(&d, &m.bench[0]) {
        for gap in [e.thrust, e.rpm.unwrap(), e.current, e.current_at_thrust] {
            assert!(gap.abs() < 0.01, "{e:?}");
        }
    }
    // Un seul point entre 20 et 40 % des gaz : R et I0 moins sûrs.
    let few = TRUE.bench("a", &[0.25, 0.5, 0.75, 1.0], "", true);
    let m = motor("a", TRUE.kv, &few);
    let d = drive(&m, &p, &[m.clone(), p.clone()]).unwrap();
    assert_eq!((d.r_eff_ohm.sigma, d.i0_a.sigma), (0.35, 0.35));
    near(d.r_eff_ohm, TRUE.r, 0.01);
}

/// Banc fait dans un air plus fin : kf et kq sont ramenés à 1,225 kg/m³.
#[test]
fn bench_air_is_removed() {
    let p = prop("a", 0.127, 0.11, 3);
    let thin = TRUE.bench("a", &ALL, "rho_kg_m3 = 1.1025", true);
    let m = motor("a", TRUE.kv, &thin);
    let d = drive(&m, &p, &[m.clone(), p.clone()]).unwrap();
    near(d.kf, TRUE.kf / 0.9, 0.01);
    near(d.kq, TRUE.kq / 0.9, 0.01);
    assert!(replay(&d, &m.bench[0])[5].thrust.abs() < 0.01);
}

/// Mêmes nombres que l'essai de `drone-power` : ce sont les mêmes équations.
#[test]
fn bench_2207_full() {
    let table = drone_params::Table::new(&[0.0, 1.0], &[1.0, 0.5]).unwrap();
    let motor = Motor {
        kv_rad_s_v: 1950.0 * PI / 30.0,
        r_eff_ohm: 0.18,
        i0_a: 1.2,
        i_drive_max_a: 100.0,
        i_brake_max_a: 20.0,
    };
    let prop = Prop {
        diameter_m: 0.127,
        kf: 1.52e-6,
        kq: 1.76e-8,
        lambda: 0.0,
        kh: 0.0,
        km: 0.0,
        v_perp_max: 25.0,
        ct: table.clone(),
        cq: table,
    };
    let s = settle(&motor, &prop, &Air::default(), 1.0, 23.1);
    let near = |v: f64, r: f64| assert!((v / r - 1.0).abs() < 5e-3, "{v} au lieu de {r}");
    near(s.omega * 30.0 / PI, 31_177.0);
    near(s.thrust_n / G * 1000.0, 1_652.0);
    near(s.bus_a, 39.5);
}

#[test]
fn held_out_is_never_used() {
    let (a, b) = (prop("a", 0.127, 0.11, 3), prop("b", 0.13, 0.12, 3));
    let other = Truth {
        kf: 1.7e-6,
        kq: 2.1e-8,
        ..TRUE
    };
    let wild = Truth {
        r: 0.5,
        kf: 9e-6,
        kq: 9e-8,
        i0: 4.0,
        ..TRUE
    };
    // L'hélice b n'a qu'un banc permis, sur un autre moteur.
    let n = motor("n", TRUE.kv, &other.bench("b", &ALL, "", true));
    let with = |t: Truth| {
        let kept = TRUE.bench("a", &ALL, "", true);
        let aside = t.bench("b", &ALL, "held_out = true", true);
        // Mis de côté en premier : l'ordre ne doit pas le rendre utile.
        let m = motor("m", TRUE.kv, &(aside + &kept));
        let lib = [m.clone(), n.clone(), a.clone(), b.clone()];
        drive(&m, &b, &lib).unwrap()
    };
    assert_eq!(with(other), with(wild));
    let d = with(wild);
    assert_eq!(d.fitted_on, Origin::Combined);
    near(d.kf, other.kf, 0.01);
    near(d.kq, other.kq, 0.01);
    near(d.r_eff_ohm, TRUE.r, 0.01);
}

#[test]
fn close_prop_by_similarity() {
    // Même rapport pas/diamètre : seul le diamètre compte, puissances 4 et 5.
    let k: f64 = 1.05;
    let (a, b) = (prop("a", 0.127, 0.11, 3), prop("b", 0.127 * k, 0.11 * k, 3));
    let m = motor("a", TRUE.kv, &TRUE.bench("a", &ALL, "", true));
    let lib = [m.clone(), a.clone(), b.clone()];
    let d = drive(&m, &b, &lib).unwrap();
    assert_eq!(d.fitted_on, Origin::Similarity);
    assert_eq!((d.kf.sigma, d.kq.sigma), (0.25, 0.25));
    near(d.kf, TRUE.kf * k.powi(4), 0.01);
    near(d.kq, TRUE.kq * k.powi(5), 0.01);
    // 10 % de pas en plus, même diamètre : 10 % de plus.
    let c = prop("c", 0.127, 0.121, 3);
    let d = drive(&m, &c, &[m.clone(), a, c.clone()]).unwrap();
    near(d.kf, TRUE.kf * 1.1, 0.01);
    near(d.kq, TRUE.kq * 1.1, 0.01);
}

#[test]
fn far_prop_is_refused() {
    let a = prop("a", 0.127, 0.11, 3);
    let m = motor("a", TRUE.kv, &TRUE.bench("a", &ALL, "", true));
    // Trop petite, trop de pas, autre nombre de pales.
    for (diameter, pitch, blades) in [(0.031, 0.027, 3), (0.127, 0.14, 3), (0.127, 0.11, 2)] {
        let far = prop("x", diameter, pitch, blades);
        let e = drive(&m, &far, &[m.clone(), a.clone(), far.clone()]).unwrap_err();
        assert_eq!((e.code, e.what.as_str()), ("NO_BENCH", "prop/x"), "{e}");
        assert_eq!(e.suggest, Some(a.id.clone()));
    }
}

#[test]
fn missing_rpm() {
    let (a, b) = (prop("a", 0.127, 0.11, 3), prop("b", 0.13, 0.1126, 3));
    // Sans aucun régime nulle part, rien ne sépare le moteur de l'hélice.
    let m = motor("m", TRUE.kv, &TRUE.bench("b", &ALL, "", false));
    let e = drive(&m, &b, &[m.clone(), a.clone(), b.clone()]).unwrap_err();
    assert_eq!(e.code, "NO_BENCH");
    // Régime estimé d'après une hélice voisine.
    let n = motor("n", TRUE.kv, &TRUE.bench("a", &ALL, "", true));
    let d = drive(&m, &b, &[m.clone(), n, a, b.clone()]).unwrap();
    for q in [d.kf, d.kq, d.r_eff_ohm] {
        assert_eq!(q.src, Src::Calcule);
        assert!(q.sigma >= 0.25, "{q:?}");
    }
    assert_eq!(replay(&d, &m.bench[0])[0].rpm, None);
}

#[test]
fn motor_without_its_own_bench() {
    let a = prop("a", 0.127, 0.11, 3);
    let n = motor("n", TRUE.kv, &TRUE.bench("a", &ALL, "", true));
    // Aucun banc : résistance nominale fois 2,75.
    let m = motor("m", 1800.0, "");
    let d = drive(&m, &a, &[m.clone(), n.clone(), a.clone()]).unwrap();
    assert!((d.r_eff_ohm.v - 0.165).abs() < 1e-12);
    assert_eq!((d.r_eff_ohm.src, d.r_eff_ohm.sigma), (Src::Suppose, 0.35));
    near(d.kf, TRUE.kf, 0.01);
    // Banc d'un moteur voisin, nommé : accepté, « supposé », et le KV reste le sien.
    let borrowed = TRUE.bench("a", &ALL, "motor = \"motor/n\"", true);
    let m = motor("m", 1800.0, &borrowed);
    let d = drive(&m, &a, &[m.clone(), n, a.clone()]).unwrap();
    assert_eq!(d.fitted_on, Origin::NeighbourMotor);
    assert_eq!((d.r_eff_ohm.src, d.kf.src), (Src::Suppose, Src::Suppose));
    assert_eq!(d.kv.v, 1800.0);
    near(d.r_eff_ohm, TRUE.r, 0.01);
}

#[test]
fn low_throttle_is_less_certain() {
    let gap = |c: f64| c - command_low(c);
    assert!((gap(0.3) - 0.12).abs() < 1e-12 && (gap(0.74) - 0.12).abs() < 1e-12);
    assert!((gap(0.76) - 0.08).abs() < 1e-12);
    assert_eq!(command_low(0.05), 0.0);
}

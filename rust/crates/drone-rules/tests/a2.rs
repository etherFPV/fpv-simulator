//! Préparation A2 : trois leçons et leurs fiches. Un bon vol réussit, un vol fautif échoue avec le
//! conseil attendu, et la même faute passe quand on casse la règle. Les vrais vols sont dans
//! `scripts/vols.sh`.
mod common;
use common::*;
use drone_rules::*;
use glam::{DVec3, dvec3};

const ONE_TO_ONE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/lessons/a2-un-pour-un.toml");
const STOPPING: &str =
    include_str!("../../../../extensions/etherfpv.base/data/lessons/a2-arret.toml");
const LOW_SPEED: &str =
    include_str!("../../../../extensions/etherfpv.base/data/lessons/a2-basse-vitesse.toml");
const SHEETS: [(&str, &str); 3] = [
    (
        ONE_TO_ONE,
        include_str!("../../../../docs/formation-a2/fiches/a2-un-pour-un.toml"),
    ),
    (
        STOPPING,
        include_str!("../../../../docs/formation-a2/fiches/a2-arret.toml"),
    ),
    (
        LOW_SPEED,
        include_str!("../../../../docs/formation-a2/fiches/a2-basse-vitesse.toml"),
    ),
];
const FIGURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/formation-a2");
/// La personne fictive de la leçon « un pour un » : à découvert, devant le préau, depuis le départ.
const PERSON: DVec3 = DVec3::new(-37.5, 1.0, 0.0);

fn lesson(text: &str) -> Lesson {
    Lesson::from_toml(text, "etherfpv.base").unwrap()
}

fn begin(text: &str) -> Flying {
    let mut f = teach_in(text, vec![], None);
    f.pilot.assisted = true;
    f.take_off();
    f
}

fn at(y: f64, z: f64) -> DVec3 {
    HOME + dvec3(0.0, y, z)
}

/// En ligne droite jusqu'à ce point, en changeant de vitesse de `from` à `to` m/s.
fn go(f: &mut Flying, start: DVec3, end: DVec3, from: f64, to: f64) {
    let (way, length) = ((end - start).normalize(), start.distance(end));
    let (mut along, mut speed) = (0.0, from);
    // Accélération constante : v² = v0² + 2 a d.
    let gain = (to * to - from * from) / (2.0 * length);
    while along < length {
        speed = (speed + gain * 1e-3).max(0.0);
        along += speed.max(0.01) * 1e-3;
        f.velocity = way * speed;
        f.step(true, start + way * along.min(length));
    }
}

fn hold(f: &mut Flying, seconds: f64, at: DVec3) {
    f.stay((seconds * 1e3) as usize, at);
}

/// Seule fin d'essai et texte de son conseil ; `None` : l'essai continue.
fn end(f: &Flying, text: &str) -> Option<(Outcome, Option<String>)> {
    let ends = f.ends();
    let [(_, outcome, advice)] = ends[..] else {
        assert!(ends.is_empty(), "{ends:?}");
        return None;
    };
    let advice = advice.map(|k| lesson(text).advice[k as usize].text.fr.clone());
    Some((outcome, advice))
}

fn failed(advice: &str) -> Option<(Outcome, Option<String>)> {
    Some((Outcome::Failed, Some(advice.into())))
}

const SUCCESS: Option<(Outcome, Option<String>)> = Some((Outcome::Success, None));

/// Le même fichier, une règle changée.
fn broken(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

#[test]
fn the_files_agree() {
    for (text, name) in [
        (ONE_TO_ONE, "a2-un-pour-un"),
        (STOPPING, "a2-arret"),
        (LOW_SPEED, "a2-basse-vitesse"),
    ] {
        let l = lesson(text);
        assert_eq!(l.id.name(), name);
        assert_eq!(l.map.name(), "terrain-ecole");
        assert_eq!(l.flight, FlightMode::Angle);
        assert_eq!(Lesson::from_toml(&l.to_toml(), "autre").unwrap(), l);
        // Une leçon se vole par temps calme : le lecteur le refuse sinon.
        let windy = broken(text, "weather = \"calme\"", "weather = \"rafales\"");
        assert!(Lesson::from_toml(&windy, "etherfpv.base").is_err());
    }
}

/// Monte à 20 m, puis s'arrête deux secondes à `north` m devant le départ, 20 m de haut.
fn away(text: &str, north: f64) -> Flying {
    let mut f = begin(text);
    go(&mut f, at(0.0, 0.0), at(0.0, 20.0), 3.0, 3.0);
    hold(&mut f, 1.1, at(0.0, 20.0));
    go(&mut f, at(0.0, 20.0), at(north, 20.0), 5.0, 5.0);
    hold(&mut f, 2.1, at(north, 20.0));
    f
}

/// Depuis la personne : à `far` m d'elle au sol, dans cette direction, à cette hauteur.
fn from_person(far: f64, turn_deg: f64, z: f64) -> DVec3 {
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    HOME + PERSON + dvec3(far * cos, far * sin, z)
}

const NEAR: &str = "Trop près : 30 m est le minimum, même près du sol.";
const TOO_SOON: &str = "Tu es monté au-dessus de 30 m avant la borne 60. Éloigne-toi d'abord : jamais plus haut que loin.";

#[test]
fn one_to_one_away_then_up() {
    // À la borne 60, ou bien plus loin : plus loin est toujours juste.
    for north in [60.5, 125.0] {
        let mut f = away(ONE_TO_ONE, north);
        go(&mut f, at(north, 20.0), at(north, 60.0), 3.0, 3.0);
        hold(&mut f, 5.1, at(north, 60.0));
        assert_eq!(end(&f, ONE_TO_ONE), SUCCESS, "{north}");
    }
    // Le préau est son repère : le fichier de la carte le place là, de (20, 8) à (35, 13).
    let map = include_str!("../../../../maps/ecole/terrain-ecole.json");
    let map: String = map.split_whitespace().collect();
    for part in [
        "\"xy_m\":[20.0,8.0]",
        "\"xy_m\":[65.0,15.0]",
        "\"bays\":[3,1]",
        "\"bay_m\":5.0",
    ] {
        assert!(map.contains(part), "{part}");
    }
    // Elle est face au milieu du préau, 3 m devant le bord du toit : à découvert. Sous un toit,
    // elle ne serait pas comptée comme exposée, et la leçon enseignerait le contraire de la règle.
    let roof_north = 8.0 + 5.0 - 15.0;
    assert_eq!(PERSON, dvec3(20.0 + 7.5 - 65.0, roof_north + 3.0, 0.0));
    let l = lesson(ONE_TO_ONE);
    assert!(!l.text.fr.contains("sous") && l.text.fr.contains("à découvert"));
}

/// La règle des 30 m dit vrai dans toutes les directions, pas seulement devant.
#[test]
fn one_to_one_too_close_all_around() {
    for turn in [0.0, 45.0, 90.0, 135.0, 180.0, 270.0] {
        for (far, z, wrong) in [
            (44.0, 20.0, false),
            (31.0, 20.0, false),
            (31.0, 2.0, false),
            (29.0, 20.0, true),
            (29.0, 2.0, true),
            (10.0, 25.0, true),
        ] {
            // Deuxième étape, puis troisième.
            for third in [false, true] {
                let mut f = away(ONE_TO_ONE, if third { 60.5 } else { 10.0 });
                let place = from_person(far, turn, z);
                f.stay(10, place);
                let expected = if wrong { failed(NEAR) } else { None };
                assert_eq!(
                    end(&f, ONE_TO_ONE),
                    expected,
                    "{far} m, {turn}°, {z} m, {third}"
                );
            }
        }
    }
    // Règle cassée : boules de 20 m.
    let small = ONE_TO_ONE.replace("radius_m = 30.0", "radius_m = 20.0");
    let mut f = away(&small, 60.5);
    f.stay(10, from_person(29.0, 45.0, 20.0));
    assert_eq!(end(&f, &small), None);
    // Reculer de 5 m au départ n'est pas une faute : on reste à plus de 30 m d'elle.
    let mut f = away(ONE_TO_ONE, 10.0);
    go(&mut f, at(10.0, 20.0), at(-5.0, 20.0), 2.0, 2.0);
    assert_eq!(end(&f, ONE_TO_ONE), None);
}

#[test]
fn one_to_one_up_too_soon() {
    // Monte à 60 m avant la borne 60, à 50 ou 68 m de la personne.
    let up = |text: &str, north: f64| {
        let mut f = away(text, north);
        go(&mut f, at(north, 20.0), at(north, 60.0), 3.0, 3.0);
        hold(&mut f, 5.1, at(north, 60.0));
        end(&f, text)
    };
    assert_eq!(up(ONE_TO_ONE, 28.0), failed(TOO_SOON));
    assert_eq!(up(ONE_TO_ONE, 52.0), failed(TOO_SOON));
    // Le conseil ne prétend pas que la règle est enfreinte : à 31 m de haut et 55 m d'elle, elle
    // ne l'est pas.
    assert!(!TOO_SOON.contains("Trop près") && !TOO_SOON.contains("interdit"));
    // Règle cassée : la deuxième étape ne regarde plus la hauteur.
    let blind = broken(
        ONE_TO_ONE,
        "    { measure = \"inside\", target = \"au-dessus-30\" },\n",
        "",
    );
    assert_eq!(up(&blind, 28.0), None);
}

/// Une fois dans le cadre : en sortir par le haut, par l'arrière ou vers la personne est une faute.
#[test]
fn one_to_one_out_of_the_frame() {
    let leave = |text: &str, to: DVec3| {
        let mut f = away(text, 60.5);
        go(&mut f, at(60.5, 20.0), at(60.5, 60.0), 3.0, 3.0);
        go(&mut f, at(60.5, 60.0), to, 4.0, 4.0);
        end(&f, text).map(|(outcome, advice)| (outcome, advice.unwrap_or_default()))
    };
    let said = |to: DVec3, word: &str| {
        let (outcome, advice) = leave(ONE_TO_ONE, to).expect("une faute");
        assert!(
            outcome == Outcome::Failed && advice.contains(word),
            "{advice}"
        );
    };
    // À la borne 60, on est à 65 m d'elle : 80 m de haut, c'est plus haut que loin.
    said(at(60.5, 80.0), "Au-dessus de 65 m");
    said(at(50.0, 60.0), "avant la borne 60");
    said(HOME + dvec3(-20.0, 60.5, 60.0), "reste dans le couloir");
    // Plus loin ou plus à l'est, à la même hauteur : jamais une faute.
    for to in [at(120.0, 60.0), HOME + dvec3(60.0, 60.5, 60.0)] {
        let end = leave(ONE_TO_ONE, to);
        assert!(!matches!(end, Some((Outcome::Failed, _))), "{end:?}");
    }
    // Règle cassée : plus de plafond.
    let open = broken(
        ONE_TO_ONE,
        "    { measure = \"inside\", target = \"trop-haut\" },\n",
        "",
    );
    assert_eq!(leave(&open, at(60.5, 80.0)), None);
}

fn inside(l: &Lesson, zone: &str, p: DVec3) -> bool {
    let z = l.zones.iter().find(|z| z.id == zone).unwrap();
    match z.shape {
        Shape::Box { half_m } => (p - z.center_m).abs().cmple(half_m).all(),
        Shape::Sphere { radius_m } => p.distance(z.center_m) <= radius_m,
    }
}

/// Partout sur la carte, tous les 2 m et à toute hauteur : la faute « règle » ne punit jamais une
/// position permise, aucune position acceptée n'enfreint la règle, et toute infraction de plus de
/// 0,5 m est une faute.
#[test]
fn one_to_one_tells_the_truth_everywhere() {
    let l = lesson(ONE_TO_ONE);
    let near = ["pres-0", "pres-10", "pres-20", "pres-30"];
    let order = [
        vec!["au-dessus-30"],
        vec!["haut-avant", "haut-ouest", "trop-haut"],
    ];
    let (mut breaches, mut accepted) = (0, 0);
    for x in (-64..=84).step_by(2) {
        for y in (-14..=134).step_by(2) {
            for z in 0..=120 {
                let p = dvec3(f64::from(x), f64::from(y), f64::from(z));
                let far = (p - PERSON).truncate().length();
                let breach = far < 30.0 || p.z > far;
                let clear = far < 29.5 || p.z > far + 0.5;
                let rule = near.iter().any(|n| inside(&l, n, p));
                assert!(!rule || far < 30.0, "puni à tort : {p}, {far:.1} m");
                for (step, zones) in order.iter().enumerate() {
                    let told = rule || zones.iter().any(|n| inside(&l, n, p));
                    assert!(
                        !clear || told,
                        "étape {} : infraction ignorée en {p}",
                        step + 2
                    );
                    let goal = ["borne-60", "cadre"][step];
                    let won = inside(&l, goal, p) && !told;
                    assert!(!(won && breach), "acceptée à tort : {p}");
                    accepted += u32::from(won);
                }
                breaches += u32::from(breach);
            }
        }
    }
    assert!(
        breaches > 100_000 && accepted > 5_000,
        "{breaches}, {accepted}"
    );
}

/// Passe la borne 40 à `speed` m/s, réagit après `reaction_s`, puis freine à `braking` m/s².
fn stop(
    text: &str,
    speed: f64,
    reaction_s: f64,
    braking: f64,
) -> Option<(Outcome, Option<String>)> {
    let mut f = begin(text);
    hold(&mut f, 0.1, at(0.0, 3.0));
    let seen = 40.0 + speed * reaction_s;
    go(&mut f, at(0.0, 3.0), at(seen, 3.0), speed, speed);
    let length = speed * speed / (2.0 * braking);
    go(&mut f, at(seen, 3.0), at(seen + length, 3.0), speed, 0.0);
    hold(&mut f, 1.1, at(seen + length, 3.0));
    end(&f, text)
}

#[test]
fn stopping_takes_room() {
    let sooner = "Plus de 25 m pour t'arrêter (limite supposée, pas une règle) : ralentis plus tôt. Sur un C2, lis la notice.";
    // L'exemple de la fiche : 10 m/s, 1 s de réaction, 4 m/s², soit 22,5 m.
    assert_eq!(stop(STOPPING, 10.0, 1.0, 4.0), SUCCESS);
    // Freinage mou, 2 m/s² : 35 m. Réaction de 2 s : 32,5 m.
    assert_eq!(stop(STOPPING, 10.0, 1.0, 2.0), failed(sooner));
    assert_eq!(stop(STOPPING, 10.0, 2.0, 4.0), failed(sooner));
    // Trop lent ou trop rapide à la borne : l'étape ne s'ouvre pas, rien n'est jugé.
    assert_eq!(stop(STOPPING, 6.0, 0.0, 4.0), None);
    assert_eq!(stop(STOPPING, 14.0, 1.0, 12.0), None);
    // Règles cassées.
    let long = broken(
        STOPPING,
        "measure = \"path_m\", min = 25.0 }]",
        "measure = \"path_m\", min = 400.0 }]",
    );
    assert_eq!(stop(&long, 10.0, 1.0, 2.0), SUCCESS);
    let slow = broken(
        STOPPING,
        "measure = \"speed_mps\", min = 8.0",
        "measure = \"speed_mps\", min = 5.0",
    );
    assert_eq!(stop(&slow, 6.0, 0.0, 4.0), SUCCESS);
    let fast = broken(STOPPING, "min = 8.0, max = 12.0", "min = 8.0, max = 20.0");
    assert_eq!(stop(&fast, 14.0, 1.0, 12.0), SUCCESS);
}

/// 40 m à 2,5 m/s, avec une pointe à 4 m/s pendant `burst_s`.
fn slow(text: &str, burst_s: f64) -> Option<(Outcome, Option<String>)> {
    let mut f = begin(text);
    hold(&mut f, 1.1, at(0.0, 3.0));
    go(&mut f, at(0.0, 3.0), at(10.0, 3.0), 2.5, 2.5);
    let burst = 4.0 * burst_s;
    go(&mut f, at(10.0, 3.0), at(10.0 + burst, 3.0), 4.0, 4.0);
    go(&mut f, at(10.0 + burst, 3.0), at(42.0, 3.0), 2.5, 2.5);
    end(&f, text)
}

#[test]
fn low_speed_is_three_metres_per_second() {
    let fast =
        "Trop vite : penche à peine. Voler lentement à la main ne donne jamais droit aux 5 m.";
    assert_eq!(slow(LOW_SPEED, 0.0), SUCCESS);
    assert_eq!(slow(LOW_SPEED, 0.2), SUCCESS);
    assert_eq!(slow(LOW_SPEED, 0.5), failed(fast));
    // Règle cassée : une seconde de tolérance.
    let loose = LOW_SPEED.replace("min = 3.0, for_s = 0.3", "min = 3.0, for_s = 1.0");
    assert_ne!(loose, LOW_SPEED);
    assert_eq!(slow(&loose, 0.5), SUCCESS);
    // La consigne dit que la lenteur ne donne pas droit aux 5 m.
    let l = lesson(LOW_SPEED);
    assert!(l.steps[1].text.fr.contains("ne donne jamais droit aux 5 m"));
    // L'écran de vol affiche des km/h : la consigne les donne aussi.
    assert!(l.steps[1].text.fr.contains("3 m/s (11 km/h)"));
    assert!(
        lesson(STOPPING).steps[1]
            .text
            .fr
            .contains("8 et 12 m/s (29 à 43 km/h)")
    );
}

/// Lignes du programme A2 que ces fiches peuvent couvrir (AMC1 UAS.OPEN.030(2)(c)).
const LINES: [&str; 4] = ["a1", "b3i", "b3ii", "b3iii"];

fn text<'a>(t: &'a toml::Table, key: &str) -> &'a str {
    let found = t.get(key).and_then(|v| v.as_str());
    found.unwrap_or_else(|| panic!("{key} manque")).trim()
}

fn day(t: &toml::Table, key: &str) -> i32 {
    let date = t[key].as_datetime().and_then(|d| d.date).expect(key);
    i32::from(date.year) * 372 + i32::from(date.month) * 31 + i32::from(date.day)
}

#[test]
fn each_sheet_is_complete() {
    for (lesson_text, sheet) in SHEETS {
        let t: toml::Table = sheet.parse().unwrap();
        let l = lesson(lesson_text);
        assert_eq!(text(&t, "id"), l.id.name());
        assert_eq!(text(&t, "lesson"), l.id.name());
        // Brouillon tant qu'un télépilote formé ne l'a pas relue.
        assert_eq!(text(&t, "status"), "draft");
        assert!(["before", "after"].contains(&text(&t, "read")));
        let idea = text(&t, "idea");
        assert!(
            (5..=25).contains(&idea.split_whitespace().count()),
            "{idea}"
        );
        for key in [
            "example",
            "trap",
            "limit",
            "figure_alt",
            "source_title",
            "source_url",
        ] {
            assert!(text(&t, key).chars().count() >= 20, "{key}");
        }
        // La règle propre à la France est dite, avec sa source.
        assert!(text(&t, "france").contains("agglomération"));
        assert!(text(&t, "france_source").contains("Guide DSAC"));
        let covers = t["covers"].as_array().unwrap();
        assert!(!covers.is_empty());
        assert!(covers.iter().all(|c| LINES.contains(&c.as_str().unwrap())));
        // Vérifiée, et à revoir dans les six mois.
        let (checked, expires) = (day(&t, "checked_on"), day(&t, "expires_on"));
        assert!(checked < expires && expires <= checked + 6 * 31, "{}", l.id);
        // Le croquis existe et porte son texte équivalent.
        let figure = std::fs::read_to_string(format!("{FIGURES}/{}", text(&t, "figure"))).unwrap();
        assert!(figure.contains("<desc") && figure.contains("<title"));
    }
}

fn number(v: &toml::Value) -> f64 {
    v.as_float().expect("un nombre à virgule")
}

fn cases(t: &toml::Table) -> Vec<Vec<f64>> {
    let rows = t["numbers"]["cases"].as_array().unwrap().iter();
    rows.map(|r| r.as_array().unwrap().iter().map(number).collect())
        .collect()
}

/// Les chiffres des fiches se recalculent, et sont ceux des leçons.
#[test]
fn the_numbers_of_each_sheet_hold() {
    let [one, stop, low] = SHEETS.map(|(_, s)| s.parse::<toml::Table>().unwrap());
    // 1 pour 1 : la plus grande des deux, 30 m ou la hauteur.
    let floor = number(&one["numbers"]["floor_m"]);
    assert_eq!(floor, 30.0);
    for c in cases(&one) {
        assert_eq!(c[1], floor.max(c[0]), "{c:?}");
        assert!(text(&one, "example").contains(&format!("{} m de haut", c[0])));
    }
    let l = lesson(ONE_TO_ONE);
    assert_eq!(
        l.zones.iter().filter(|z| z.id.starts_with("pres-")).count(),
        4
    );
    let mut near = l.zones.iter().filter(|z| z.id.starts_with("pres-"));
    assert!(near.all(|z| z.shape == Shape::Sphere { radius_m: floor }
        && z.center_m.truncate() == PERSON.truncate()));
    // Au coin du cadre le plus proche d'elle, on est au moins aussi loin que haut.
    let top = l.zones.iter().find(|z| z.id == "cadre").unwrap();
    let Shape::Box { half_m } = top.shape else {
        panic!();
    };
    let corner = top.center_m - half_m;
    assert!((corner - PERSON).truncate().length() >= top.center_m.z + half_m.z);
    // La consigne annonce la distance du départ à la personne.
    assert_eq!(PERSON.length().round(), 38.0);
    assert!(l.steps[1].text.fr.contains("à 38 m"));
    // Arrêt : chemin pendant la réaction, puis v² / 2a.
    let (reaction, braking) = (
        number(&stop["numbers"]["reaction_s"]),
        number(&stop["numbers"]["braking_mps2"]),
    );
    for c in cases(&stop) {
        assert_eq!(c[1], c[0] * reaction);
        assert_eq!(c[2], c[0] * c[0] / (2.0 * braking));
        assert_eq!(c[3], c[1] + c[2]);
        assert!(text(&stop, "example").contains(&format!("soit {} m", c[3]).replace('.', ",")));
    }
    // La limite de la leçon laisse passer l'exemple à 10 m/s, de peu.
    let limit = lesson(STOPPING).steps[2].fail[0].min.unwrap();
    assert_eq!(number(&stop["numbers"]["lesson_limit_m"]), limit);
    let ten = cases(&stop).into_iter().find(|c| c[0] == 10.0).unwrap();
    assert!(ten[3] < limit && limit < ten[3] + 5.0);
    // Basse vitesse : la limite du règlement est celle que la leçon juge.
    let limit = number(&low["numbers"]["low_speed_mps"]);
    assert_eq!(limit, 3.0);
    assert_eq!(lesson(LOW_SPEED).steps[1].fail[0].min, Some(limit));
    assert_eq!(number(&low["numbers"]["low_speed_distance_m"]), 5.0);
    assert_eq!(number(&low["numbers"]["distance_m"]), floor);
}

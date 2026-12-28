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
/// La personne fictive de la leçon « un pour un » : 10 m derrière le départ.
const PERSON_Y: f64 = -10.0;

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

/// Monte à 20 m, puis s'éloigne jusqu'à `first` m devant le départ.
fn away(text: &str, first: f64) -> Flying {
    let mut f = begin(text);
    go(&mut f, at(0.0, 0.0), at(0.0, 20.0), 3.0, 3.0);
    hold(&mut f, 1.1, at(0.0, 20.0));
    go(&mut f, at(0.0, 20.0), at(first, 20.0), 5.0, 5.0);
    hold(&mut f, 3.1, at(first, 20.0));
    f
}

const CLIMB_LATER: &str = "Éloigne-toi avant de monter : à 60 m de haut, il faut 60 m de distance.";

#[test]
fn one_to_one_away_then_up() {
    // 70 m de la personne, ou bien plus loin : plus loin est toujours juste.
    for (first, far) in [(40.0, 60.5), (25.0, 60.5), (120.0, 125.0)] {
        let mut f = away(ONE_TO_ONE, first);
        go(&mut f, at(first, 20.0), at(far, 20.0), 5.0, 5.0);
        go(&mut f, at(far, 20.0), at(far, 60.0), 3.0, 3.0);
        hold(&mut f, 5.1, at(far, 60.0));
        assert_eq!(end(&f, ONE_TO_ONE), SUCCESS, "{first} puis {far}");
    }
}

#[test]
fn one_to_one_too_close() {
    let near = "Trop près : 30 m est le minimum, même près du sol.";
    // Revient à 25 m de la personne.
    let back = |text: &str| {
        let mut f = away(text, 40.0);
        go(&mut f, at(40.0, 20.0), at(15.0, 20.0), 5.0, 5.0);
        end(&f, text)
    };
    assert_eq!(back(ONE_TO_ONE), failed(near));
    // Règle cassée : la boîte s'arrête à 20 m de la personne.
    let small = broken(
        ONE_TO_ONE,
        "center_m = [0.0, -40.0, 60.0]\nhalf_m = [60.0, 60.0, 60.0]",
        "center_m = [0.0, -45.0, 60.0]\nhalf_m = [60.0, 55.0, 60.0]",
    );
    assert_eq!(back(&small), None);
    // Recule au-dessus de la personne dès la deuxième étape.
    let mut f = begin(ONE_TO_ONE);
    go(&mut f, at(0.0, 0.0), at(0.0, 20.0), 3.0, 3.0);
    hold(&mut f, 1.1, at(0.0, 20.0));
    go(&mut f, at(0.0, 20.0), at(-8.0, 20.0), 2.0, 2.0);
    let over = "Tu es passé au-dessus de la personne : éloigne-toi d'elle, droit devant.";
    assert_eq!(end(&f, ONE_TO_ONE), failed(over));
}

#[test]
fn one_to_one_up_too_soon() {
    // Monte à 60 m à 50 m de la personne, ou juste avant la borne 60.
    let up = |text: &str, y: f64| {
        let mut f = away(text, y);
        go(&mut f, at(y, 20.0), at(y, 60.0), 3.0, 3.0);
        hold(&mut f, 5.1, at(y, 60.0));
        end(&f, text)
    };
    assert_eq!(up(ONE_TO_ONE, 40.0), failed(CLIMB_LATER));
    assert_eq!(up(ONE_TO_ONE, 58.0), failed(CLIMB_LATER));
    // Monter dès la deuxième étape, sans attendre : même faute.
    let mut f = begin(ONE_TO_ONE);
    go(&mut f, at(0.0, 0.0), at(0.0, 20.0), 3.0, 3.0);
    hold(&mut f, 1.1, at(0.0, 20.0));
    go(&mut f, at(0.0, 20.0), at(10.0, 35.0), 3.0, 3.0);
    assert_eq!(end(&f, ONE_TO_ONE), failed(CLIMB_LATER));
    // Règle cassée : la troisième étape ne regarde plus la hauteur.
    let blind = broken(
        ONE_TO_ONE,
        "fail = [{ measure = \"inside\", target = \"pres-30\" }, { measure = \"inside\", target = \"haut-pres\" }]",
        "fail = [{ measure = \"inside\", target = \"pres-30\" }]",
    );
    assert_eq!(up(&blind, 40.0), None);
}

fn inside(l: &Lesson, zone: &str, p: DVec3) -> bool {
    let z = l.zones.iter().find(|z| z.id == zone).unwrap();
    let Shape::Box { half_m } = z.shape else {
        panic!("{zone} : une boîte attendue");
    };
    (p - z.center_m).abs().cmple(half_m).all()
}

/// Aucune position acceptée n'est à moins de 30 m de la personne, ni plus haute que loin.
#[test]
fn one_to_one_never_accepts_a_breach() {
    let l = lesson(ONE_TO_ONE);
    let mut accepted = 0;
    for y in -100..=130 {
        for z in 0..=120 {
            let p = dvec3(0.0, f64::from(y), f64::from(z));
            let far = (p.y - PERSON_Y).abs();
            let breach = far < 30.0 || p.z > far;
            let second = inside(&l, "loin-30", p) && p.z <= 30.0 && !inside(&l, "haut-pres", p);
            let third = inside(&l, "loin-60-haut", p)
                && !inside(&l, "pres-30", p)
                && !inside(&l, "haut-pres", p);
            assert!(!(breach && (second || third)), "{p}");
            accepted += u32::from(third);
            // Devant, sous 30 m de haut et à plus de 30 m : jamais une faute.
            if far > 30.0 && p.z < 30.0 && p.y > PERSON_Y {
                assert!(
                    !inside(&l, "pres-30", p) && !inside(&l, "haut-pres", p),
                    "{p}"
                );
            }
        }
    }
    assert!(accepted > 500);
    // La deuxième étape exige bien ces 30 m de haut au plus.
    let low = &l.steps[1].success[1];
    assert_eq!((low.measure, low.max), (Measure::HeightM, Some(30.0)));
}

/// Passe la borne 40 à `speed` m/s, puis freine à `braking` m/s².
fn stop(text: &str, speed: f64, braking: f64) -> Option<(Outcome, Option<String>)> {
    let mut f = begin(text);
    hold(&mut f, 0.1, at(0.0, 3.0));
    go(&mut f, at(0.0, 3.0), at(42.0, 3.0), speed, speed);
    let length = speed * speed / (2.0 * braking);
    go(&mut f, at(42.0, 3.0), at(42.0 + length, 3.0), speed, 0.0);
    hold(&mut f, 1.1, at(42.0 + length, 3.0));
    end(&f, text)
}

#[test]
fn stopping_takes_room() {
    let sooner = "Plus de 40 m pour t'arrêter : ralentis plus tôt. Sur un C2, lis la notice.";
    assert_eq!(stop(STOPPING, 9.0, 4.0), SUCCESS);
    // 81 m de freinage.
    assert_eq!(stop(STOPPING, 9.0, 0.5), failed(sooner));
    // Trop lent à la borne : l'étape ne s'ouvre pas, rien n'est jugé.
    assert_eq!(stop(STOPPING, 6.0, 4.0), None);
    // Règles cassées.
    let long = broken(
        STOPPING,
        "measure = \"path_m\", min = 40.0 }]",
        "measure = \"path_m\", min = 400.0 }]",
    );
    assert_eq!(stop(&long, 9.0, 0.5), SUCCESS);
    let slow = broken(
        STOPPING,
        "measure = \"speed_mps\", min = 8.0",
        "measure = \"speed_mps\", min = 5.0",
    );
    assert_eq!(stop(&slow, 6.0, 4.0), SUCCESS);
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
    let edge = |zone: &str, side: f64| {
        let z = l.zones.iter().find(|z| z.id == zone).unwrap();
        let Shape::Box { half_m } = z.shape else {
            panic!("{zone}");
        };
        z.center_m.y + side * half_m.y - PERSON_Y
    };
    assert_eq!(edge("loin-30", -1.0), floor);
    assert_eq!(edge("pres-30", 1.0), floor);
    // Dans le cadre du haut, on est au moins aussi loin que haut.
    let top = l.zones.iter().find(|z| z.id == "loin-60-haut").unwrap();
    let Shape::Box { half_m } = top.shape else {
        panic!();
    };
    assert!(edge("loin-60-haut", -1.0) >= top.center_m.z + half_m.z);
    // Arrêt : chemin pendant la réaction, puis v² / 2a.
    let (reaction, braking) = (
        number(&stop["numbers"]["reaction_s"]),
        number(&stop["numbers"]["braking_mps2"]),
    );
    for c in cases(&stop) {
        assert_eq!(c[1], c[0] * reaction);
        assert_eq!(c[2], c[0] * c[0] / (2.0 * braking));
        assert_eq!(c[3], c[1] + c[2]);
        assert!(text(&stop, "example").contains(&format!("soit {} m", c[3])));
    }
    // Basse vitesse : la limite du règlement est celle que la leçon juge.
    let limit = number(&low["numbers"]["low_speed_mps"]);
    assert_eq!(limit, 3.0);
    assert_eq!(lesson(LOW_SPEED).steps[1].fail[0].min, Some(limit));
    assert_eq!(number(&low["numbers"]["low_speed_distance_m"]), 5.0);
    assert_eq!(number(&low["numbers"]["distance_m"]), floor);
}

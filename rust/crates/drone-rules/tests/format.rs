mod common;
use common::{lesson_text, step_text};
use drone_rules::{Best, Kind, Lesson, Mode, ModeError, Shape};
use glam::DVec3;

const RACE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");
const FREE: &str = include_str!("../../../../extensions/etherfpv.base/data/modes/vol-libre.toml");

fn read(text: &str) -> Result<Mode, ModeError> {
    Mode::from_toml(text, "etherfpv.base")
}

#[test]
fn shipped_modes_are_read() {
    let race = read(RACE).unwrap();
    assert_eq!(race.id.as_str(), "etherfpv.base/contre-la-montre");
    assert!(race.kind == Kind::Race && race.ranked && race.ghost);
    assert_eq!(race.records, [Best::Lap, Best::ThreeLaps]);
    let free = read(FREE).unwrap();
    assert!(free.kind == Kind::Free && !free.ghost && free.records.is_empty());
    for mode in [race, free] {
        assert_eq!(Mode::from_toml(&mode.to_toml(), "autre").unwrap(), mode);
    }
}

#[test]
fn wrong_files_are_refused() {
    let mut wrong = 0;
    let mut refuse = |text: &str, newer: bool| {
        let e = read(text).expect_err(text);
        assert_eq!(matches!(e, ModeError::Newer(_)), newer, "{e} : {text}");
        assert!(e.to_string().chars().count() < 600);
        wrong += 1;
    };
    // Chaque ligne utile retirée, puis abîmée.
    let lines: Vec<_> = RACE.lines().filter(|l| l.contains(" = ")).collect();
    for line in &lines {
        if !line.starts_with("ghost") {
            refuse(&RACE.replace(line, ""), false);
        }
        let name = line.split(' ').next().unwrap();
        refuse(&RACE.replace(line, &format!("{name} = [1.5]")), false);
        refuse(&RACE.replace(line, &format!("{line}\n{name} = 1")), false);
        refuse(&RACE.replace(line, &format!("{name}x = 1\n{line}")), false);
    }
    for (from, to, newer) in [
        ("schema = 1", "schema = 2\nfutur = 1", true),
        ("schema = 1", "schema = 0", false),
        ("\"race\"", "\"lesson\"", true),
        ("\"race\"", "\"challenge\"", true),
        ("\"race\"", "\"combat\"", false),
        ("\"race\"", "\"free\"", false),
        ("\"contre-la-montre\"", "\"../x\"", false),
        ("\"contre-la-montre\"", "\"\"", false),
        ("\"contre-la-montre\"", "\"Contre\"", false),
        (
            "ranked",
            "title = { fr = \"a\", en = \"b\" }\nranked",
            false,
        ),
        ("map = \"any\"", "map = \"bando\"", true),
        ("world = \"any\"", "world = \"mars\"", true),
        ("laps = 0", "laps = -1", false),
        ("laps = 0", "laps = 3", true),
        ("ghost = \"best_lap\"", "ghost = \"best_3_laps\"", false),
        ("[\"best_lap\", ", "[\"best_3_laps\", ", false),
        ("[course]", "[autre]", false),
    ] {
        assert!(RACE.contains(from), "{from}");
        refuse(&RACE.replace(from, to), newer);
    }
    refuse("", false);
    refuse(&FREE.replace("\"free\"", "\"race\""), false);
    let long = format!("{RACE}#{}", "x".repeat(65 << 10));
    assert_eq!(read(&long), Err(ModeError::TooBig));
    assert!(wrong >= 60, "{wrong} fichiers faux");
}

#[test]
fn the_hash_follows_the_rules_only() {
    let hash = |text: &str| read(text).unwrap().rules_blake3();
    let same = RACE.replace("[course]\nlaps = 0", "# note\n[course]\nlaps  =  0");
    assert_ne!(same, RACE);
    assert_eq!(hash(&same), hash(RACE));
    for (from, to) in [
        ("ranked = true", "ranked = false"),
        ("ghost = \"best_lap\"", ""),
        (", \"best_3_laps\"", ""),
        ("contre-la-montre", "autre"),
    ] {
        assert_ne!(hash(&RACE.replace(from, to)), hash(RACE), "{from}");
    }
}

#[test]
fn a_race_against_others_is_never_ranked() {
    const VERSUS: &str =
        include_str!("../../../../extensions/etherfpv.base/data/modes/course-ordinateur.toml");
    let mode = read(VERSUS).unwrap();
    assert!(mode.kind == Kind::Versus && mode.laps == 3 && !mode.ranked);
    assert_eq!(Mode::from_toml(&mode.to_toml(), "autre").unwrap(), mode);
    assert!(mode.accepts(0).is_err() && mode.accepts(1).is_err() && mode.accepts(2).is_ok());
    for (from, to) in [
        ("ranked = false", "ranked = true"),
        ("laps = 3", "laps = 0"),
        ("laps = 3", "laps = 21"),
        ("laps = 3", "laps = 3\nrecords = []"),
        ("laps = 3", "laps = 3\nghost = \"best_lap\""),
        ("[course]\nlaps = 3", ""),
    ] {
        assert!(VERSUS.contains(from), "{from}");
        assert!(read(&VERSUS.replace(from, to)).is_err(), "{to}");
    }
}

/// Tout ce que le format permet.
fn full() -> String {
    let steps = [
        step_text(
            "{ measure = \"inside\", target = \"bulle\", for_s = 10.0 }",
            "",
        ),
        step_text(
            "{ measure = \"axis_moved\", target = \"roll\", min = 0.3 }",
            "{ measure = \"height_m\", min = 50 }",
        ),
    ];
    let rest = format!(
        r#"
[[zone]]
id = "bulle"
shape = "sphere"
center_m = [0.0, 10.0, 2.0]
radius_m = 1.0
[[zone]]
id = "loin"
shape = "box"
center_m = [0.0, 40.0, 0.0]
half_m = [20.0, 5.0, 10.0]
{}{}[[advice]]
when = {{ measure = "throttle_reversals_per_s", min = 2.0, for_s = 3.0 }}
count = 2
last = 5
text = {{ fr = "Bouge les gaz moins vite.", en = "Move the throttle slower." }}
"#,
        steps[0], steps[1]
    );
    lesson_text(&rest)
        .replace("needed = 1\nlast = 1", "needed = 3\nlast = 5")
        .replace("[setup]", "requires = [\"lecon-1\"]\n[setup]")
}

fn lesson(text: &str) -> Result<Lesson, ModeError> {
    Lesson::from_toml(text, "etherfpv.base")
}

#[test]
fn a_full_lesson_is_read_and_written_back() {
    let l = lesson(&full()).unwrap();
    assert_eq!(l.id.as_str(), "etherfpv.base/lecon-essai");
    assert_eq!(l.requires[0].as_str(), "etherfpv.base/lecon-1");
    assert_eq!((l.needed, l.last, l.time_limit_s), (3, 5, 60.0));
    let shapes: Vec<_> = l.zones.iter().map(|z| z.shape).collect();
    let half_m = DVec3::new(20.0, 5.0, 10.0);
    assert_eq!(
        shapes,
        [Shape::Sphere { radius_m: 1.0 }, Shape::Box { half_m }]
    );
    assert_eq!(
        (l.steps.len(), l.advice[0].count, l.advice[0].last),
        (2, 2, 5)
    );
    assert_eq!(Lesson::from_toml(&l.to_toml(), "autre").unwrap(), l);
}

#[test]
fn wrong_lessons_are_refused() {
    let good = full();
    let mut wrong = 0;
    let mut refuse = |text: &str, why: &str, newer: bool| {
        let e = lesson(text).expect_err(why);
        assert_eq!(matches!(e, ModeError::Newer(_)), newer, "{why} : {e}");
        assert!(e.to_string().chars().count() < 600);
        wrong += 1;
    };
    // Chaque ligne utile abîmée, puis doublée, puis avec un champ inconnu.
    for (at, _) in good.match_indices('\n') {
        let line = good[at + 1..].lines().next().unwrap_or("");
        let Some((name, _)) = line.split_once(" = ") else {
            continue;
        };
        let put = |new: &str| format!("{}\n{new}{}", &good[..at], &good[at + 1 + line.len()..]);
        refuse(&put(&format!("{name} = [true]")), line, false);
        refuse(&put(&format!("{line}\n{name} = 1")), line, false);
        refuse(&put(&format!("{name}x = 1\n{line}")), line, false);
        // Seuls ces champs ont une valeur par défaut.
        if !["fail", "requires", "count"].contains(&name) {
            refuse(&put(""), line, false);
        }
    }
    let long = "x".repeat(201);
    let long = format!("fr = \"{long}\"");
    for (from, to, newer) in [
        ("schema = 1", "schema = 2\nfutur = 1", true),
        ("schema = 1", "schema = 0", false),
        ("\"lesson\"", "\"race\"", false),
        ("\"lesson\"", "\"challenge\"", true),
        ("ranked = false", "ranked = true", false),
        ("fr = \"Essai.\"", "fr = \"\"", false),
        ("fr = \"Essai.\"", long.as_str(), false),
        ("fr = \"Essai.\"", "fr = \"a\\u0000b\"", false),
        (", en = \"Test.\"", "", false),
        ("\"lecon-1\"", "\"lecon-essai\"", false),
        ("\"lecon-1\"", "\"../x\"", false),
        ("\"etherfpv.base/terre\"", "\"etherfpv.base/mars\"", true),
        ("map = \"terrain\"", "map = \"any\"", false),
        ("drone = \"drone\"", "drone = \"any\"", false),
        ("\"calme\"", "\"rafales\"", false),
        ("\"calme\"", "\"any\"", false),
        ("\"acro\"", "\"horizon\"", false),
        ("time_limit_s = 60.0", "time_limit_s = 0", false),
        ("time_limit_s = 60.0", "time_limit_s = nan", false),
        ("time_limit_s = 60.0", "time_limit_s = 3601", false),
        // Dix secondes dans la bulle, en neuf.
        ("time_limit_s = 60.0", "time_limit_s = 9", false),
        ("needed = 3", "needed = 6", false),
        ("needed = 3", "needed = 0", false),
        ("last = 5\n\n", "last = 21\n\n", false),
        ("count = 2", "count = 6", false),
        ("count = 2", "count = 0", false),
        ("count = 2", "count = 2\nstep = 0", false),
        // Deux étapes seulement.
        ("count = 2", "count = 2\nstep = 3", false),
        ("id = \"loin\"", "id = \"bulle\"", false),
        ("id = \"loin\"", "id = \"Loin !\"", false),
        ("\"sphere\"", "\"cube\"", false),
        ("\"sphere\"", "\"box\"", false),
        ("radius_m = 1.0", "radius_m = 0", false),
        ("radius_m = 1.0", "radius_m = inf", false),
        (
            "radius_m = 1.0",
            "radius_m = 1.0\nhalf_m = [1.0, 1.0, 1.0]",
            false,
        ),
        ("[20.0, 5.0, 10.0]", "[20.0, -5.0, 10.0]", false),
        ("[0.0, 40.0, 0.0]", "[0.0, 20000.0, 0.0]", false),
        ("[0.0, 40.0, 0.0]", "[0.0, 40.0]", false),
        ("\"inside\"", "\"au_dedans\"", false),
        ("target = \"bulle\", ", "", false),
        ("target = \"bulle\"", "target = \"nuage\"", false),
        ("target = \"roll\"", "target = \"bulle\"", false),
        ("for_s = 10.0", "for_s = 10.0, min = 1", false),
        ("for_s = 10.0", "for_s = -1", false),
        ("for_s = 10.0", "for_s = inf", false),
        ("min = 0.3", "min = 0.3, max = 0.2", false),
        ("min = 0.3", "min = 1.1", false),
        ("min = 0.3", "min = nan", false),
        ("\"height_m\", min = 50", "\"height_m\"", false),
        (
            "\"height_m\", min = 50",
            "\"height_m\", target = \"bulle\", min = 50",
            false,
        ),
        ("\"height_m\", min = 50", "\"speed_mps\", max = -1", false),
        ("\"height_m\", min = 50", "\"tilt_deg\", min = 181", false),
        (
            "success = [{ measure = \"axis_moved\", target = \"roll\", min = 0.3 }]",
            "success = []",
            false,
        ),
    ] {
        assert!(good.contains(from), "{from}");
        refuse(&good.replacen(from, to, 1), to, newer);
    }
    // 255 octets tiennent entiers dans l'API C, 256 non.
    let accents = |n: usize| {
        good.replacen("Essai.", &"é".repeat(n), 1)
            .replacen("Test.", "x", 1)
    };
    assert!(lesson(&accents(127)).is_ok());
    refuse(&accents(128), "256 octets", false);
    refuse("", "vide", false);
    refuse(&lesson_text(""), "sans étape", false);
    let zone = |k: usize| {
        format!("[[zone]]\nid = \"z{k}\"\nshape = \"sphere\"\ncenter_m = [0, 0, 0]\nradius_m = 1\n")
    };
    let zones = |n: usize| good.clone() + &(0..n).map(zone).collect::<String>();
    assert!(lesson(&zones(62)).is_ok());
    refuse(&zones(63), "65 zones", false);
    let rules = |n: usize| {
        let one = step_text("{ measure = \"path_m\", min = 1 }", "");
        good.clone() + &one.repeat(n)
    };
    // Quatre règles déjà dans la leçon.
    assert!(lesson(&rules(60)).is_ok());
    refuse(&rules(61), "65 règles", false);
    // Deux étapes de 40 s ne tiennent pas en une minute ; deux de 30 s, juste.
    let held = |s: f64| {
        let one = format!("{{ measure = \"height_m\", min = 1, for_s = {s} }}");
        lesson_text(&step_text(&one, "").repeat(2))
    };
    refuse(&held(40.0), "80 s en 60 s", false);
    refuse(&held(30.001), "60,002 s en 60 s", false);
    assert!(lesson(&held(30.0)).is_ok());
    // Dans une étape, c'est la durée la plus longue qui compte.
    let mixed =
        "{ measure = \"height_m\", min = 1, for_s = 40 }, { measure = \"path_m\", min = 1 }";
    let mixed = lesson_text(&step_text(mixed, "").repeat(2));
    refuse(&mixed, "80 s en 60 s, avec une condition courte", false);
    // Se poser demande déjà une demi-seconde.
    let land = lesson_text(&step_text("{ measure = \"landed\" }", ""));
    refuse(&land.replace("= 60.0", "= 0.4"), "posé en 0,4 s", false);
    assert!(lesson(&land.replace("= 60.0", "= 0.5")).is_ok());
    // Étapes que rien ne peut réussir, avec leur voisine possible.
    let height = |rest: &str| format!("{{ measure = \"height_m\", {rest} }}");
    let axis = |name: &str, rest: &str| {
        format!("{{ measure = \"axis_moved\", target = \"{name}\", {rest} }}")
    };
    let two = |a: String, b: String| format!("{a}, {b}");
    for (success, fail, possible) in [
        (
            two(height("min = 5"), height("max = 4")),
            String::new(),
            false,
        ),
        (
            two(height("min = 5"), height("max = 5")),
            String::new(),
            true,
        ),
        (
            two(axis("roll", "min = 0.5"), axis("roll", "max = 0.4")),
            String::new(),
            false,
        ),
        (
            two(axis("roll", "min = 0.5"), axis("yaw", "max = 0.4")),
            String::new(),
            true,
        ),
        // L'échec couvre toute la réussite.
        (height("min = 5, max = 6"), height("min = 5"), false),
        (height("min = 5, max = 6"), height("min = 5.5"), true),
        (height("min = 5"), height("min = 5, max = 6"), true),
        (
            height("min = 5, for_s = 2"),
            height("min = 5, for_s = 2"),
            false,
        ),
        (
            height("min = 5, for_s = 2"),
            height("min = 5, for_s = 3"),
            true,
        ),
    ] {
        let text = lesson_text(&step_text(&success, &fail));
        if possible {
            assert!(lesson(&text).is_ok(), "{success} / {fail}");
        } else {
            refuse(&text, &format!("{success} / {fail}"), false);
        }
    }
    let heavy = format!("{good}#{}", "x".repeat(65 << 10));
    assert_eq!(lesson(&heavy), Err(ModeError::TooBig));
    lesson(&good.replace("count = 2", "count = 2\nstep = 2")).unwrap();
    assert!(wrong >= 100, "{wrong} leçons fausses");
}

/// Un texte corrigé ou traduit n'efface pas la progression du pilote.
#[test]
fn the_lesson_hash_ignores_the_texts() {
    let hash = |text: &str| lesson(text).unwrap().rules_blake3();
    let good = full();
    for (from, to, same) in [
        ("Essai.", "Essayer.", true),
        ("Move the throttle slower.", "Slower.", true),
        ("fr = \"a\"", "fr = \"c\"", true),
        // L'ordre conseillé non plus.
        ("\"lecon-1\"", "\"lecon-2\"", true),
        ("radius_m = 1.0", "radius_m = 1.1", false),
        ("for_s = 10.0", "for_s = 9.0", false),
        ("needed = 3", "needed = 2", false),
        ("count = 2", "count = 3", false),
        ("count = 2", "count = 2\nstep = 1", false),
        ("\"acro\"", "\"angle\"", false),
        ("time_limit_s = 60.0", "time_limit_s = 61.0", false),
    ] {
        assert!(good.contains(from), "{from}");
        assert_eq!(hash(&good.replace(from, to)) == hash(&good), same, "{from}");
    }
}

/// Leçon qui finit seule, ou que rien ne peut réussir. Chaque refus a son voisin accepté.
#[test]
fn lessons_that_teach_nothing_are_refused() {
    let zone = |id: &str, x: f64, shape: &str| {
        format!("[[zone]]\nid = \"{id}\"\ncenter_m = [{x}, 0, 2]\nshape = {shape}\n")
    };
    let zones = zone("a", 0.0, "\"sphere\"\nradius_m = 1")
        + &zone("b", 3.0, "\"sphere\"\nradius_m = 1.9")
        + &zone("c", 3.0, "\"sphere\"\nradius_m = 2")
        + &zone("d", 5.0, "\"box\"\nhalf_m = [3.9, 1, 1]")
        + &zone("e", 5.0, "\"box\"\nhalf_m = [4, 1, 1]")
        + &zone("f", 0.0, "\"box\"\nhalf_m = [1, 1, 1]")
        + &zone("sol", 0.0, "\"sphere\"\nradius_m = 2.5");
    let c = |text: &str| {
        let (measure, rest) = text.split_once(' ').unwrap_or((text, ""));
        let (measure, target) = measure.split_once(':').unwrap_or((measure, ""));
        let target = match target {
            "" => String::new(),
            t => format!(", target = \"{t}\""),
        };
        let rest = match rest {
            "" => String::new(),
            r => format!(", {r}"),
        };
        format!("{{ measure = \"{measure}\"{target}{rest} }}")
    };
    let all = |list: &str| {
        let list = list.split(" & ").filter(|l| !l.is_empty()).map(c);
        list.collect::<Vec<_>>().join(", ")
    };
    // Étapes séparées par « ; », réussite et échec par « ! ».
    let read = |steps: &str| {
        let step = |s: &str| {
            let (success, fail) = s.split_once(" ! ").unwrap_or((s, ""));
            step_text(&all(success), &all(fail))
        };
        let steps: String = steps.split(" ; ").map(step).collect();
        Lesson::from_toml(&lesson_text(&(zones.clone() + &steps)), "etherfpv.base")
    };
    for (word, refused, accepted) in [
        // Vraie dès le décollage, ou en retombant.
        (
            "sans rien faire",
            "height_m max = 100",
            "height_m min = 0.5, max = 100",
        ),
        ("sans rien faire", "path_m min = 0", "path_m min = 1"),
        ("sans rien faire", "speed_mps min = 0", "speed_mps min = 1"),
        (
            "sans rien faire",
            "speed_mps max = 0.5, for_s = 5",
            "height_m min = 1 & speed_mps max = 0.5, for_s = 5",
        ),
        ("sans rien faire", "tilt_deg max = 20", "tilt_deg min = 20"),
        (
            "sans rien faire",
            "gates_passed max = 3",
            "gates_passed min = 1",
        ),
        (
            "sans rien faire",
            "axis_moved:roll max = 0.3",
            "axis_moved:roll min = 0.3",
        ),
        (
            "sans rien faire",
            "axis_moved:throttle max = -0.5",
            "axis_moved:throttle min = -0.5",
        ),
        ("sans rien faire", "inside:sol", "inside:a"),
        (
            "sans rien faire",
            "distance_m:a max = 2",
            "distance_m:a max = 1.9",
        ),
        (
            "sans rien faire",
            "throttle_reversals_per_s max = 1",
            "landed",
        ),
        // Rester au sol fait échouer avant la fin : il faut voler.
        (
            "sans rien faire",
            "speed_mps max = 0.5, for_s = 5 ! height_m max = 1, for_s = 6",
            "speed_mps max = 0.5, for_s = 5 ! height_m max = 1, for_s = 1",
        ),
        // Plus tard : l'étape d'avant la donne déjà, ou la mesure repart de zéro.
        (
            "sans rien faire",
            "height_m min = 2 ; height_m min = 1",
            "height_m min = 2 ; height_m min = 3",
        ),
        (
            "sans rien faire",
            "inside:a ; inside:a",
            "inside:a ; inside:a for_s = 10",
        ),
        (
            "sans rien faire",
            "height_m min = 2 ; path_m max = 5",
            "height_m min = 2 ; path_m max = 5, for_s = 10",
        ),
        (
            "sans rien faire",
            "height_m min = 2 ; tilt_deg max = 180",
            "height_m min = 2 ; tilt_deg max = 20",
        ),
        (
            "sans rien faire",
            "height_m min = 2 ; speed_mps min = 0, for_s = 9",
            "path_m min = 9 ; path_m min = 5",
        ),
        // Posé veut dire immobile.
        (
            "jamais",
            "landed & speed_mps min = 5",
            "landed & speed_mps max = 5",
        ),
        (
            "jamais",
            "landed & vertical_speed_mps max = -1",
            "landed & touchdown_speed_mps max = 1",
        ),
        (
            "jamais",
            "landed ! speed_mps max = 0.2",
            "landed ! speed_mps max = 0.2, for_s = 2",
        ),
        (
            "jamais",
            "speed_mps min = 0.5, max = 1 & vertical_speed_mps min = 2",
            "speed_mps min = 1, max = 2 & vertical_speed_mps min = 2",
        ),
        // Zones et hauteurs qui ne se touchent pas.
        ("jamais", "inside:a & inside:b", "inside:a & inside:c"),
        ("jamais", "inside:a & inside:d", "inside:a & inside:e"),
        (
            "jamais",
            "inside:f & distance_m:b max = 1.9",
            "inside:f & distance_m:b max = 2",
        ),
        (
            "jamais",
            "inside:f & height_m min = 3.1",
            "inside:f & height_m min = 3",
        ),
        (
            "jamais",
            "inside:a & height_m min = 3.1",
            "inside:a & height_m min = 3",
        ),
        (
            "jamais",
            "inside:f & inside:d & height_m min = 1",
            "inside:e & inside:f & height_m min = 1",
        ),
        // Échecs qui couvrent tout, ensemble ou dès le début de l'étape.
        (
            "jamais",
            "path_m min = 9 ! height_m max = 5 & height_m min = 5",
            "path_m min = 9 ! height_m max = -1 & height_m min = 5",
        ),
        (
            "jamais",
            "height_m min = 2, max = 6 ! height_m min = 1, max = 4 & height_m min = 4",
            "height_m min = 2, max = 6 ! height_m min = 1, max = 3.9 & height_m min = 4",
        ),
        (
            "jamais",
            "path_m min = 9 ! tilt_deg max = 60 & tilt_deg min = 30",
            "path_m min = 9 ! tilt_deg max = 60, for_s = 9 & tilt_deg min = 60",
        ),
        (
            "jamais",
            "path_m min = 9 ! speed_mps min = 0",
            "path_m min = 9 ! touchdown_speed_mps min = 0",
        ),
        (
            "jamais",
            "height_m min = 2 ; gates_passed min = 5 ! path_m max = 3",
            "height_m min = 2 ; gates_passed min = 5 ! path_m max = 3, for_s = 5",
        ),
        (
            "jamais",
            "path_m min = 9 ! height_m max = 2",
            "height_m min = 3 ; path_m min = 9 ! height_m max = 2",
        ),
    ] {
        let why = read(refused).expect_err(refused).to_string();
        assert!(why.contains(word), "{refused} : {why}");
        let fine = read(accepted);
        assert!(fine.is_ok(), "{accepted} : {}", fine.unwrap_err());
    }
}

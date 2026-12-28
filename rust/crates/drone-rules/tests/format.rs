use drone_rules::{Best, Kind, Mode, ModeError};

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

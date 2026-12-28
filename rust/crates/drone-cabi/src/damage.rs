//! État du drone dit au joueur : la cause, puis le geste utile. Français et anglais.

use crate::types::*;
use drone_runtime::Text;

const ROTORS: [(&str, &str); 4] = [
    ("arrière droite", "rear right"),
    ("avant droite", "front right"),
    ("arrière gauche", "rear left"),
    ("avant gauche", "front left"),
];

/// Toutes les causes à la fois : un dégât n'en cache pas un autre. Vide si le drone est intact
/// et à l'endroit.
pub fn state(d: &DsDamage) -> Text {
    let mut causes: Vec<(String, String)> = vec![];
    let mut add = |fr: String, en: String| causes.push((fr, en));
    let broken = |x: f64| x >= 1.0;
    let blades = d.blade_count as usize;
    // Ce qui cloue le drone au sol d'abord, puis ce qui se répare, puis ce qui le diminue.
    for (k, (fr, en)) in ROTORS.iter().enumerate() {
        if broken(d.arm[k]) {
            add(format!("bras {fr} rompu"), format!("{en} arm broken"));
        }
        if broken(d.motor[k]) {
            add(format!("moteur {fr} bloqué"), format!("{en} motor seized"));
        }
    }
    if broken(d.frame) {
        add("châssis cassé".into(), "frame broken".into());
    }
    if broken(d.cells) {
        add("batterie détruite".into(), "battery destroyed".into());
    } else if broken(d.strap) {
        add("batterie éjectée".into(), "battery ejected".into());
    }
    for (k, (fr, en)) in ROTORS.iter().enumerate() {
        let missing = &d.blade_missing[k][..blades];
        let lost = missing.iter().filter(|x| broken(**x)).count();
        if blades > 0 && lost == blades {
            add(
                format!("hélice {fr} sans pale"),
                format!("{en} propeller has no blade left"),
            );
        } else if lost > 0 {
            add(
                format!("hélice {fr} : {lost} pale(s) perdue(s)"),
                format!("{en} propeller: {lost} blade(s) lost"),
            );
        } else if missing.iter().any(|x| *x > 0.0) {
            add(
                format!("hélice {fr} ébréchée"),
                format!("{en} propeller chipped"),
            );
        }
    }
    for (k, (fr, en)) in ROTORS.iter().enumerate() {
        if d.arm[k] > 0.0 && !broken(d.arm[k]) {
            add(format!("bras {fr} fendu"), format!("{en} arm cracked"));
        }
        if d.motor[k] > 0.0 && !broken(d.motor[k]) {
            add(
                format!("moteur {fr} faussé"),
                format!("{en} motor shaft bent"),
            );
        }
    }
    if d.frame > 0.0 && !broken(d.frame) {
        add("châssis abîmé".into(), "frame damaged".into());
    }
    if d.cells > 0.0 && !broken(d.cells) {
        add("batterie abîmée".into(), "battery damaged".into());
    }
    if d.strap > 0.0 && !broken(d.strap) {
        add(
            "sangle de batterie abîmée".into(),
            "battery strap damaged".into(),
        );
    }
    let turned = d.overturned != 0;
    let (fr, en) = match (d.verdict, turned) {
        (DS_VERDICT_GROUNDED, _) => (
            "Ce drone ne revolera pas : recommencer.",
            "This drone will not fly again: restart.",
        ),
        (DS_VERDICT_FIELD, true) => (
            "Désarmer, retourner le drone, puis réparer sur place.",
            "Disarm, turn the drone over, then repair on site.",
        ),
        (DS_VERDICT_FIELD, false) => (
            "Désarmer, puis réparer sur place.",
            "Disarm, then repair on site.",
        ),
        (_, true) => (
            "Trop penché : Betaflight refuse d'armer. Désarmer, puis retourner le drone.",
            "Tilted too far: Betaflight refuses to arm. Disarm, then turn the drone over.",
        ),
        _ if causes.is_empty() => ("", ""),
        _ => (
            "Il peut repartir, mais il vole moins bien.",
            "It can fly again, but not as well.",
        ),
    };
    let list = |pick: fn(&(String, String)) -> &String| {
        let all: Vec<&str> = causes.iter().map(|c| pick(c).as_str()).collect();
        let mut all = all.join(", ");
        if let Some(first) = all.get(..1).map(str::to_uppercase) {
            all.replace_range(..1, &first);
        }
        all
    };
    let join = |list: String, act: &str| match (list.is_empty(), act.is_empty()) {
        (true, _) => act.to_string(),
        (false, true) => format!("{list}."),
        (false, false) => format!("{list}. {act}"),
    };
    Text {
        fr: join(list(|c| &c.0), fr),
        en: join(list(|c| &c.1), en),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intact() -> DsDamage {
        DsDamage {
            level: DS_DAMAGE_REALISTIC,
            blade_count: 3,
            blade_missing: [[0.0; 4]; 4],
            motor: [0.0; 4],
            arm: [0.0; 4],
            frame: 0.0,
            cells: 0.0,
            strap: 0.0,
            verdict: DS_VERDICT_FIT,
            overturned: 0,
        }
    }

    #[test]
    fn an_intact_drone_says_nothing() {
        let t = state(&intact());
        assert_eq!((t.fr.as_str(), t.en.as_str()), ("", ""));
    }

    /// Chaque dégât est dit, le plus grave d'abord, puis un seul geste.
    #[test]
    fn every_damage_is_told_then_one_thing_to_do() {
        let mut d = intact();
        d.blade_missing[1][0] = 0.2;
        d.arm[2] = 0.5;
        let t = state(&d);
        assert_eq!(
            t.fr,
            "Hélice avant droite ébréchée, bras arrière gauche fendu. Il peut repartir, mais il \
             vole moins bien."
        );
        assert_eq!(
            t.en,
            "Front right propeller chipped, rear left arm cracked. It can fly again, but not as \
             well."
        );
        (d.strap, d.verdict, d.overturned) = (1.0, DS_VERDICT_FIELD, 1);
        let t = state(&d);
        assert_eq!(
            t.fr,
            "Batterie éjectée, hélice avant droite ébréchée, bras arrière gauche fendu. \
             Désarmer, retourner le drone, puis réparer sur place."
        );
        (d.motor[0], d.verdict) = (1.0, DS_VERDICT_GROUNDED);
        let t = state(&d);
        assert!(t.fr.starts_with("Moteur arrière droite bloqué, batterie éjectée, "));
        assert!(t.fr.ends_with("Ce drone ne revolera pas : recommencer."));
        assert!(t.en.ends_with("This drone will not fly again: restart."));
    }

    /// Sur le dos sans dégât : la cause est le refus de Betaflight.
    #[test]
    fn a_drone_on_its_back_is_told_why_it_will_not_arm() {
        let mut d = intact();
        d.overturned = 1;
        let t = state(&d);
        assert_eq!(
            t.fr,
            "Trop penché : Betaflight refuse d'armer. Désarmer, puis retourner le drone."
        );
        d.blade_missing[3] = [1.0, 1.0, 1.0, 0.0];
        d.verdict = DS_VERDICT_FIELD;
        assert!(
            state(&d)
                .en
                .starts_with("Front left propeller has no blade left. Disarm, turn")
        );
    }

    /// Le pire cas tient dans le texte rendu au jeu.
    #[test]
    fn the_longest_state_is_cut_cleanly() {
        let mut d = intact();
        (d.motor, d.arm, d.frame, d.cells) = ([0.5; 4], [0.5; 4], 0.5, 0.5);
        d.blade_missing = [[0.5; 4]; 4];
        let t = crate::session::both(&state(&d));
        assert!(std::str::from_utf8(&t.fr[..255]).is_ok() || t.fr[255] == 0);
        assert_eq!(t.fr[255], 0);
    }
}

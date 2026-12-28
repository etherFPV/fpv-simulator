//! État du drone dit au joueur : la cause, puis le geste utile. Français et anglais.

use crate::types::*;
use drone_runtime::Text;

const ROTORS: [(&str, &str); 4] = [
    ("arrière droite", "rear right"),
    ("avant droite", "front right"),
    ("arrière gauche", "rear left"),
    ("avant gauche", "front left"),
];

/// Au-delà, Betaflight refuse d'armer : son réglage `small_angle`, 25° par défaut (page
/// « Arming Sequence & Safety » de sa documentation). Un autre réglage du joueur n'est pas lu.
pub const SMALL_ANGLE: f64 = 25.0 * std::f64::consts::PI / 180.0;

/// Le drone est tombé et ne repartira pas ainsi : posé, arrêté, désarmé, trop penché. En vol,
/// une inclinaison de 25° est ordinaire et ne dit rien.
pub fn lying(tilt: f64, still: bool, armed: bool) -> bool {
    still && !armed && tilt > SMALL_ANGLE
}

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
    // Le geste d'abord : si la liste est longue, c'est elle qui est coupée.
    let join = |list: String, act: &str| match (list.is_empty(), act.is_empty()) {
        (true, _) => act.to_string(),
        (false, true) => format!("{list}."),
        (false, false) => format!("{act} {list}."),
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

    /// En vol, penché à 60° ou sur le dos en pleine figure : rien à dire.
    #[test]
    fn a_flying_drone_is_never_told_it_lies_on_the_ground() {
        let steep = 60f64.to_radians();
        assert!(lying(steep, true, false));
        assert!(!lying(steep, false, false), "en mouvement");
        assert!(!lying(steep, true, true), "armé");
        assert!(!lying(20f64.to_radians(), true, false));
        assert!(!lying(std::f64::consts::PI, false, true));
    }

    /// Le geste d'abord, puis chaque dégât, le plus grave en premier.
    #[test]
    fn one_thing_to_do_then_every_damage() {
        let mut d = intact();
        d.blade_missing[1][0] = 0.2;
        d.arm[2] = 0.5;
        let t = state(&d);
        assert_eq!(
            t.fr,
            "Il peut repartir, mais il vole moins bien. Hélice avant droite ébréchée, bras \
             arrière gauche fendu."
        );
        assert_eq!(
            t.en,
            "It can fly again, but not as well. Front right propeller chipped, rear left arm \
             cracked."
        );
        (d.strap, d.verdict, d.overturned) = (1.0, DS_VERDICT_FIELD, 1);
        let t = state(&d);
        assert_eq!(
            t.fr,
            "Désarmer, retourner le drone, puis réparer sur place. Batterie éjectée, hélice \
             avant droite ébréchée, bras arrière gauche fendu."
        );
        (d.motor[0], d.verdict) = (1.0, DS_VERDICT_GROUNDED);
        let t = state(&d);
        assert!(t.fr.starts_with(
            "Ce drone ne revolera pas : recommencer. Moteur arrière droite bloqué, batterie \
             éjectée, "
        ));
        assert!(t.en.starts_with("This drone will not fly again: restart. Rear right motor"));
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
        let en = state(&d).en;
        assert!(en.starts_with("Disarm, turn the drone over, then repair on site. Front left"));
    }

    /// Tout est abîmé : le texte dépasse la place. Le geste reste entier, la liste est coupée
    /// entre deux caractères.
    #[test]
    fn the_longest_state_keeps_what_to_do() {
        let mut d = intact();
        (d.motor, d.arm, d.frame, d.cells, d.strap) = ([0.5; 4], [0.5; 4], 0.5, 0.5, 0.5);
        d.blade_missing = [[0.5; 4]; 4];
        d.overturned = 1;
        let whole = state(&d);
        assert!(whole.fr.len() > 300, "{} octets", whole.fr.len());
        let t = crate::session::both(&whole);
        let fr = "Trop penché : Betaflight refuse d'armer. Désarmer, puis retourner le drone.";
        let en = "Tilted too far: Betaflight refuses to arm. Disarm, then turn the drone over.";
        for (cut, act) in [(&t.fr[..], fr), (&t.en[..], en)] {
            let end = cut.iter().position(|b| *b == 0).expect("zéro final");
            let said = std::str::from_utf8(&cut[..end]).expect("caractère coupé");
            assert!(end >= 250 && said.starts_with(act), "{said}");
        }
    }
}

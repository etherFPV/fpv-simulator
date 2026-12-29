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
/// La personne simulée de la leçon « un pour un », depuis le départ : à gauche, 27,5 m à l'ouest de
/// la borne 40.
const PERSON: DVec3 = DVec3::new(-37.5, 40.0, 0.0);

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

/// Au début de cette étape de « un pour un », de 1 à 3.
fn stage(text: &str, step: u32) -> Flying {
    let f = match step {
        1 => begin(text),
        2 => away(text, 10.0),
        _ => away(text, 100.5),
    };
    assert_eq!(step_of(&f), Some(step - 1));
    f
}

/// Rang de l'étape en cours.
fn step_of(f: &Flying) -> Option<u32> {
    let step = |(_, e): &(usize, LessonEvent)| match e {
        LessonEvent::Step { index } => Some(*index),
        _ => None,
    };
    f.told.iter().filter_map(step).next_back()
}

/// Depuis la personne : à `far` m d'elle au sol, dans cette direction, à cette hauteur.
fn from_person(far: f64, turn_deg: f64, z: f64) -> DVec3 {
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    HOME + PERSON + dvec3(far * cos, far * sin, z)
}

const NEAR: &str = "Trop près : 30 m est le minimum, même près du sol.";
const TOO_SOON: &str = "Tu es monté au-dessus de 30 m avant la borne 100. Éloigne-toi d'abord : jamais plus haut que loin.";

#[test]
fn one_to_one_away_then_up() {
    // À la borne 100, ou plus loin : plus loin est toujours juste.
    for north in [100.5, 125.0] {
        let mut f = away(ONE_TO_ONE, north);
        go(&mut f, at(north, 20.0), at(north, 60.0), 3.0, 3.0);
        hold(&mut f, 5.1, at(north, 60.0));
        assert_eq!(end(&f, ONE_TO_ONE), SUCCESS, "{north}");
    }
}

/// La silhouette est là d'où les règles mesurent, à découvert, et dans l'image au départ.
#[test]
fn the_person_stands_where_the_rules_measure() {
    let l = lesson(ONE_TO_ONE);
    assert_eq!(l.person_m, Some(PERSON));
    let near: Vec<_> = l
        .zones
        .iter()
        .filter(|z| z.id.starts_with("pres-"))
        .collect();
    assert_eq!(near.len(), 4);
    for z in near {
        assert_eq!(z.center_m.truncate(), PERSON.truncate(), "{}", z.id);
    }
    // Le fichier de la carte : départ en (65, 15) face au nord, préau de (20, 8) à (35, 13), borne
    // ouest 40 posée depuis le coin du préau.
    let map = include_str!("../../../../maps/ecole/terrain-ecole.json");
    let map: String = map.split_whitespace().collect();
    for part in [
        "\"start\":{\"xy_m\":[65.0,15.0],\"yaw_deg\":90.0}",
        "\"xy_m\":[20.0,8.0]",
        "\"bays\":[3,1]",
        "\"bay_m\":5.0",
        "\"target\":\"preau/borne-o40\",\"offset_m\":[35.0,47.0,0.0]",
    ] {
        assert!(map.contains(part), "{part}");
    }
    let marker = dvec3(20.0 + 35.0 - 65.0, 8.0 + 47.0 - 15.0, 0.0);
    assert_eq!(PERSON, marker - dvec3(27.5, 0.0, 0.0));
    // Sous un toit, elle ne serait pas comptée comme exposée : elle est loin du préau.
    let roof_north = 8.0 + 5.0 - 15.0;
    assert!(PERSON.y > roof_north + 10.0);
    // Du départ, face au nord, elle est à moins de 45° à gauche : dans l'image.
    let left = (-PERSON.x).atan2(PERSON.y).to_degrees();
    assert!(left > 0.0 && left < 45.0, "{left}");
    // Sans personne déclarée, rien à montrer ; trop loin, refusé.
    assert_eq!(lesson(STOPPING).person_m, None);
    assert_eq!(lesson(LOW_SPEED).person_m, None);
    let lost = broken(
        ONE_TO_ONE,
        "person_m = [-37.5, 40.0, 0.0]",
        "person_m = [-37.5, 40.0, 1e9]",
    );
    assert!(Lesson::from_toml(&lost, "etherfpv.base").is_err());
}

/// La règle des 30 m dit vrai dans toutes les directions et à toutes les étapes.
#[test]
fn one_to_one_too_close_all_around() {
    for step in 1..=3 {
        for turn in [0.0, 45.0, 90.0, 135.0, 180.0, 270.0] {
            for (far, z, wrong) in [
                (44.0, 20.0, false),
                (31.0, 20.0, false),
                (31.0, 2.0, false),
                (29.0, 20.0, true),
                (29.0, 2.0, true),
                (10.0, 25.0, true),
                // Survol.
                (0.0, 10.0, true),
            ] {
                let mut f = stage(ONE_TO_ONE, step);
                f.stay(10, from_person(far, turn, z));
                let expected = if wrong { failed(NEAR) } else { None };
                assert_eq!(
                    end(&f, ONE_TO_ONE),
                    expected,
                    "étape {step}, {far} m, {turn}°, {z} m"
                );
            }
        }
        // Règle cassée : boules de 20 m.
        let small = ONE_TO_ONE.replace("radius_m = 30.0", "radius_m = 20.0");
        let mut f = stage(&small, step);
        f.stay(10, from_person(29.0, 45.0, 20.0));
        assert_eq!(end(&f, &small), None, "étape {step}");
    }
}

#[test]
fn one_to_one_up_too_soon() {
    // Monte à 60 m à cet endroit de l'axe, d'un trait.
    let up = |text: &str, north: f64| {
        let mut f = away(text, north);
        go(&mut f, at(north, 20.0), at(north, 60.0), 3.0, 3.0);
        hold(&mut f, 5.1, at(north, 60.0));
        end(&f, text)
    };
    assert_eq!(up(ONE_TO_ONE, 40.0), failed(TOO_SOON));
    assert_eq!(up(ONE_TO_ONE, 80.0), failed(TOO_SOON));
    // Le conseil ne prétend pas que la règle est enfreinte : à 31 m de haut et 55 m d'elle, elle
    // ne l'est pas.
    assert!(!TOO_SOON.contains("Trop près") && !TOO_SOON.contains("interdit"));
    // Dès le décollage : monter à 60 m au départ, à 55 m d'elle, puis redescendre. Lentement, la
    // première étape est passée en chemin ; vite, non.
    for (speed, said) in [
        (3.0, TOO_SOON),
        (8.0, "Tu es monté au-dessus de 30 m. Reste vers 20 m"),
    ] {
        let mut f = begin(ONE_TO_ONE);
        go(&mut f, at(0.0, 0.0), at(0.0, 60.0), speed, speed);
        go(&mut f, at(0.0, 60.0), at(0.0, 20.0), 3.0, 3.0);
        let (outcome, advice) = end(&f, ONE_TO_ONE).expect("une faute");
        assert_eq!(outcome, Outcome::Failed);
        assert!(advice.unwrap().starts_with(said), "{speed} m/s");
    }
    // Arrivé à la borne 100, monter avant les deux secondes : le conseil ne dit pas « avant la
    // borne », ce serait faux.
    let mut f = begin(ONE_TO_ONE);
    go(&mut f, at(0.0, 0.0), at(0.0, 20.0), 3.0, 3.0);
    hold(&mut f, 1.1, at(0.0, 20.0));
    go(&mut f, at(0.0, 20.0), at(100.5, 20.0), 5.0, 5.0);
    go(&mut f, at(100.5, 20.0), at(100.5, 32.0), 8.0, 8.0);
    let (outcome, advice) = end(&f, ONE_TO_ONE).expect("une faute");
    let advice = advice.unwrap();
    assert_eq!(outcome, Outcome::Failed);
    assert!(
        advice.starts_with("Tu es monté trop tôt") && !advice.contains("borne"),
        "{advice}"
    );
    // Règle cassée : « au-dessus de 30 m » commence bien plus haut.
    let blind = broken(
        ONE_TO_ONE,
        "center_m = [0.0, 0.0, 530.0]",
        "center_m = [0.0, 0.0, 5300.0]",
    );
    assert_eq!(up(&blind, 40.0), None);
    let mut f = begin(&blind);
    go(&mut f, at(0.0, 0.0), at(0.0, 60.0), 3.0, 3.0);
    assert_eq!(end(&f, &blind), None);
}

/// Une fois dans le cadre : en sortir par le haut, par l'arrière ou vers la personne est une faute.
#[test]
fn one_to_one_out_of_the_frame() {
    let leave = |text: &str, to: DVec3| {
        let mut f = away(text, 105.0);
        go(&mut f, at(105.0, 20.0), at(105.0, 60.0), 3.0, 3.0);
        go(&mut f, at(105.0, 60.0), to, 4.0, 4.0);
        end(&f, text).map(|(outcome, advice)| (outcome, advice.unwrap_or_default()))
    };
    let said = |to: DVec3, word: &str| {
        let (outcome, advice) = leave(ONE_TO_ONE, to).expect("une faute");
        assert!(
            outcome == Outcome::Failed && advice.contains(word),
            "{advice}"
        );
    };
    // À la borne 100, on est à 66 m d'elle : 80 m de haut, c'est plus haut que loin.
    said(at(105.0, 80.0), "Au-dessus de 65 m");
    said(at(90.0, 60.0), "avant la borne 100");
    said(HOME + dvec3(-20.0, 105.0, 60.0), "reste dans le couloir");
    // Plus loin ou plus à l'est, à la même hauteur : jamais une faute.
    for to in [at(125.0, 60.0), HOME + dvec3(60.0, 105.0, 60.0)] {
        let end = leave(ONE_TO_ONE, to);
        assert!(!matches!(end, Some((Outcome::Failed, _))), "{end:?}");
    }
    // Règle cassée : plus de plafond.
    let open = broken(
        ONE_TO_ONE,
        "    { measure = \"inside\", target = \"trop-haut\" },\n",
        "",
    );
    assert_eq!(leave(&open, at(105.0, 80.0)), None);
}

fn inside(l: &Lesson, zone: &str, p: DVec3) -> bool {
    let z = l.zones.iter().find(|z| z.id == zone).unwrap();
    match z.shape {
        Shape::Box { half_m } => (p - z.center_m).abs().cmple(half_m).all(),
        Shape::Sphere { radius_m } => p.distance(z.center_m) <= radius_m,
    }
}

/// Partout sur la carte, tous les 2 m et à toute hauteur, à chacune des trois étapes : la faute
/// « règle » ne punit jamais une position permise, aucune position acceptée n'enfreint la règle, et
/// toute infraction de plus de 0,5 m est une faute.
#[test]
fn one_to_one_tells_the_truth_everywhere() {
    let l = lesson(ONE_TO_ONE);
    // Les fautes viennent du fichier : une étape sans faute ferait échouer l'essai.
    let faults: Vec<Vec<&str>> = l
        .steps
        .iter()
        .map(|s| s.fail.iter().filter_map(|c| c.target.as_deref()).collect())
        .collect();
    assert_eq!(faults.len(), 3);
    let (mut breaches, mut accepted) = (0, 0);
    for x in (-64..=84).step_by(2) {
        for y in (-14..=134).step_by(2) {
            for z in 0..=120 {
                let p = dvec3(f64::from(x), f64::from(y), f64::from(z));
                let far = (p - PERSON).truncate().length();
                let breach = far < 30.0 || p.z > far;
                let clear = far < 29.5 || p.z > far + 0.5;
                for (step, zones) in faults.iter().enumerate() {
                    let rule = |n: &&str| n.starts_with("pres-") && inside(&l, n, p);
                    assert!(
                        !zones.iter().any(rule) || far < 30.0,
                        "puni à tort : {p}, {far:.1} m"
                    );
                    let told = zones.iter().any(|n| inside(&l, n, p));
                    assert!(
                        !clear || told,
                        "étape {} : infraction ignorée en {p}",
                        step + 1
                    );
                    let goal = match step {
                        0 => (19.0..=25.0).contains(&p.z),
                        1 => inside(&l, "borne-100", p),
                        _ => inside(&l, "cadre", p),
                    };
                    // La première étape se réussit partout : l'écart de 0,5 m des boules s'y voit.
                    let wrong = if step == 0 { clear } else { breach };
                    assert!(!(goal && !told && wrong), "acceptée à tort : {p}");
                    accepted += u32::from(goal && !told);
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

/// Chaque règle, violée à chaque étape des trois leçons, fait échouer l'essai ; et aucune étape ne
/// se contourne.
#[test]
fn every_rule_holds_at_every_step() {
    // Un pour un : trop près au ras du sol, survol, plus haut que loin.
    for step in 1..=3 {
        let above = from_person(0.0, 0.0, 10.0);
        let higher = at(0.0, 58.0);
        assert!(higher.z - HOME.z > (higher - HOME - PERSON).truncate().length());
        for breach in [from_person(20.0, 45.0, 5.0), above, higher] {
            let mut f = stage(ONE_TO_ONE, step);
            f.stay(10, breach);
            let end = end(&f, ONE_TO_ONE);
            assert!(
                matches!(end, Some((Outcome::Failed, Some(_)))),
                "étape {step}, {breach}"
            );
        }
    }
    // Le vol du relecteur : survol à 10 m, retour, 60 m de haut au départ, 20 m, puis la suite.
    let mut f = begin(ONE_TO_ONE);
    go(&mut f, at(0.0, 0.0), at(0.0, 10.0), 3.0, 3.0);
    go(&mut f, at(0.0, 10.0), from_person(0.0, 0.0, 10.0), 5.0, 5.0);
    assert_eq!(end(&f, ONE_TO_ONE), failed(NEAR));
    // Arrêt : la seule règle est la distance d'arrêt, jugée dès la borne passée ; avant, il n'y a
    // rien à arrêter. Trop vite ou trop lent à la borne, l'étape jugée ne s'ouvre pas.
    let l = lesson(STOPPING);
    assert!(l.steps[2].fail.iter().any(|c| c.measure == Measure::PathM));
    for speed in [6.0, 11.0, 14.0] {
        let mut f = begin(STOPPING);
        hold(&mut f, 0.1, at(0.0, 3.0));
        go(&mut f, at(0.0, 3.0), at(60.0, 3.0), speed, speed);
        assert_eq!(step_of(&f), Some(1), "{speed} m/s");
    }
    // 3 m/s : dépassés au début, au milieu ou à la fin de l'étape jugée, l'essai échoue.
    for from in [2.0, 20.0, 36.0] {
        let mut f = begin(LOW_SPEED);
        hold(&mut f, 1.1, at(0.0, 3.0));
        go(&mut f, at(0.0, 3.0), at(from, 3.0), 2.5, 2.5);
        go(&mut f, at(from, 3.0), at(from + 3.0, 3.0), 4.0, 4.0);
        assert!(
            matches!(end(&f, LOW_SPEED), Some((Outcome::Failed, Some(_)))),
            "{from} m"
        );
    }
    // L'étape jugée ne s'ouvre qu'au départ : filer à 10 m/s jusqu'à 39 m puis s'arrêter ne la
    // raccourcit pas.
    let rush = |text: &str| {
        let mut f = begin(text);
        go(&mut f, at(0.0, 3.0), at(39.0, 3.0), 10.0, 0.5);
        hold(&mut f, 1.5, at(39.0, 3.0));
        go(&mut f, at(39.0, 3.0), at(42.0, 3.0), 1.0, 1.0);
        (step_of(&f), end(&f, text))
    };
    assert_eq!(rush(LOW_SPEED), (Some(0), None));
    // Règle cassée : sans la zone de départ, ce vol réussit.
    let anywhere = broken(
        LOW_SPEED,
        "    { measure = \"inside\", target = \"depart\" },\n",
        "",
    );
    assert_eq!(rush(&anywhere), (Some(1), SUCCESS));
}

/// Toucher la personne est une faute dite à part, même doucement, et une seule fois. D'habitude les
/// 30 m ont déjà arrêté l'essai : le drone vole encore, et c'est dit quand même.
#[test]
fn touching_the_person_is_told() {
    let touch = |f: &mut Flying, steps| {
        (f.person, f.impulse) = (true, 0.01);
        f.stay(steps, from_person(0.2, 0.0, 1.0));
        (f.person, f.impulse) = (false, 0.0);
    };
    let told = |f: &Flying| f.told.iter().filter(|e| e.1 == LessonEvent::Person).count();
    // Pendant l'essai : la faute grave d'abord, sans autre conseil.
    let mut f = stage(ONE_TO_ONE, 2);
    touch(&mut f, 20);
    assert_eq!(end(&f, ONE_TO_ONE), Some((Outcome::Person, None)));
    assert_eq!(told(&f), 0);
    let said = lesson(ONE_TO_ONE).explain(Outcome::Person, None).unwrap();
    assert!(said.fr.contains("touché la personne") && said.en.contains("hit the person"));
    // Après la fin : l'échec reste celui des 30 m, puis la faute se dit une fois jusqu'au retour.
    let mut f = stage(ONE_TO_ONE, 2);
    f.stay(10, from_person(20.0, 45.0, 5.0));
    for _ in 0..3 {
        touch(&mut f, 20);
        f.stay(20, from_person(2.0, 0.0, 1.0));
    }
    assert_eq!(end(&f, ONE_TO_ONE), failed(NEAR));
    assert_eq!(told(&f), 1);
    f.respawn();
    touch(&mut f, 20);
    assert_eq!(told(&f), 2);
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
    // À toute vitesse permise, le pilote du calcul réussit : 1 s de réaction, 4 m/s².
    for speed in [8.0, 9.0, 10.0, 10.4] {
        assert_eq!(stop(STOPPING, speed, 1.0, 4.0), SUCCESS, "{speed} m/s");
    }
    // Trop lent ou trop rapide à la borne : l'étape ne s'ouvre pas, rien n'est jugé.
    assert_eq!(stop(STOPPING, 6.0, 0.0, 4.0), None);
    assert_eq!(stop(STOPPING, 11.0, 1.0, 4.0), None);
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
    // Élan permis jusqu'à 12 m/s : le même pilote échoue, il lui faudrait 30 m.
    let fast = broken(STOPPING, "min = 8.0, max = 10.5", "min = 8.0, max = 12.0");
    assert_eq!(stop(&fast, 11.9, 1.0, 4.0), failed(sooner));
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
            .contains("8 et 10,5 m/s (29 à 38 km/h)")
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
    let mut near = l.zones.iter().filter(|z| z.id.starts_with("pres-"));
    assert!(near.all(|z| z.shape == Shape::Sphere { radius_m: floor }));
    // Au coin du cadre le plus proche d'elle, on est au moins aussi loin que haut.
    let top = l.zones.iter().find(|z| z.id == "cadre").unwrap();
    let Shape::Box { half_m } = top.shape else {
        panic!();
    };
    let corner = top.center_m - half_m;
    assert!((corner - PERSON).truncate().length() >= top.center_m.z + half_m.z);
    // La consigne annonce la distance du départ à la personne.
    assert_eq!(PERSON.length().round(), 55.0);
    assert!(l.steps[1].text.fr.contains("est à 55 m"));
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
    // L'élan permis par la leçon est la plus grande vitesse, à 0,5 m/s près, où le calcul de la
    // fiche tient dans la limite.
    let most = number(&stop["numbers"]["entry_max_mps"]);
    let needed = |v: f64| v * reaction + v * v / (2.0 * braking);
    assert!(needed(most) <= limit && needed(most + 0.5) > limit);
    let entry = &lesson(STOPPING).steps[1].success;
    assert!(
        entry
            .iter()
            .any(|c| c.measure == Measure::SpeedMps && c.max == Some(most))
    );
    // Basse vitesse : la limite du règlement est celle que la leçon juge.
    let limit = number(&low["numbers"]["low_speed_mps"]);
    assert_eq!(limit, 3.0);
    assert_eq!(lesson(LOW_SPEED).steps[1].fail[0].min, Some(limit));
    assert_eq!(number(&low["numbers"]["low_speed_distance_m"]), 5.0);
    assert_eq!(number(&low["numbers"]["distance_m"]), floor);
}

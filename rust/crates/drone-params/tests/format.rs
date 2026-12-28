use drone_params::{DroneParams, File, ParamsError};

const EXAMPLE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");

/// Remplace un texte unique de l'exemple et rend l'erreur obtenue, hors empreinte.
fn refused(from: &str, to: &str) -> String {
    assert!(EXAMPLE.contains(from), "absent de l'exemple : {from}");
    match DroneParams::from_toml(&EXAMPLE.replacen(from, to, 1)) {
        Err(ParamsError::Hash { .. }) => panic!("accepté sauf empreinte : {to}"),
        Err(e) => e.to_string(),
        Ok(_) => panic!("accepté : {to}"),
    }
}

#[test]
fn example_is_read() {
    let p = DroneParams::from_toml(EXAMPLE).unwrap();
    assert_eq!(p.body.mass_kg, 0.70);
    assert_eq!(p.battery.cells, 6);
    assert_eq!(p.rotors[1].pos_m, [0.078, -0.078, 0.0]);
    assert_eq!(p.rotors[1].spin, 1.0);
    assert_eq!(p.rotors[3].prop.ct.at(0.0), 1.0);
    assert_eq!(p.boxes.len(), 1);
}

#[test]
fn round_trip_is_identical() {
    let p = DroneParams::from_toml(EXAMPLE).unwrap();
    assert_eq!(DroneParams::from_toml(&p.to_toml()).unwrap(), p);
}

#[test]
fn bad_values_name_the_field() {
    for (from, to, field) in [
        ("mass_kg = 0.70", "mass_kg = nan", "body.mass_kg"),
        ("mass_kg = 0.70", "mass_kg = -1.0", "body.mass_kg"),
        ("mass_kg = 0.70", "mass_kgs = 0.70", "mass_kgs"),
        ("mass_kg = 0.70\n", "", "mass_kg"),
        ("schema = 1", "schema = 2", "schema"),
        (
            "drone_id = \"etherfpv.base/5inch-6s\"",
            "drone_id = \"Autre\"",
            "identity.drone_id",
        ),
        ("frame = \"FLU\"", "frame = \"FRD\"", "frame"),
        ("[0.0, 2.1e-3, 0.0]", "[1e-4, 2.1e-3, 0.0]", "inertia_kg_m2"),
        ("[0.0, 0.0, 3.1e-3]", "[0.0, 0.0, 9e-3]", "inertia_kg_m2"),
        ("[1.6e-3, 0.0, 0.0]", "[-1.6e-3, 0.0, 0.0]", "inertia_kg_m2"),
        // Mille fois trop, mais triangulaire : seule la masse la refuse.
        (
            "[[1.6e-3, 0.0, 0.0], [0.0, 2.1e-3, 0.0], [0.0, 0.0, 3.1e-3]]",
            "[[5.0, 0.0, 0.0], [0.0, 5.0, 0.0], [0.0, 0.0, 5.0]]",
            "inertia_kg_m2",
        ),
        ("soc = [0.0, 0.05", "soc = [0.0, 0.0", "battery.soc"),
        (
            "ocv_cell_v = [3.00, 3.45",
            "ocv_cell_v = [3.50, 3.45",
            "battery.ocv_cell_v",
        ),
        ("j = [-0.3, 0.0", "j = [-0.3, 0.5", "prop.a.j"),
        ("ct = [1.15, 1.0,", "ct = [1.15,", "prop.a.ct"),
        ("motor = \"a\"", "motor = \"b\"", "motor"),
        ("name = \"rear_right\"", "name = \"front_left\"", "rotor"),
        (
            "pos_m = [-0.078, -0.078, 0.0]",
            "pos_m = [0.078, -0.078, 0.0]",
            "rear_right",
        ),
        ("spin = -1", "spin = 0", "spin"),
        (
            "i_drive_max_a = 45.0",
            "i_drive_max_a = inf",
            "motor.a.i_drive_max_a",
        ),
        ("half_m = [0.09", "half_m = [0.0", "box"),
    ] {
        let e = refused(from, to);
        assert!(e.contains(field), "{to} : « {e} » ne nomme pas {field}");
    }
}

#[test]
fn wrong_hash_gives_the_right_one() {
    let p = DroneParams::from_toml(EXAMPLE).unwrap();
    let bad = EXAMPLE.replace(&p.physics_hash(), &"0".repeat(64));
    let Err(ParamsError::Hash { expected }) = DroneParams::from_toml(&bad) else {
        panic!("empreinte fausse acceptée")
    };
    assert_eq!(expected, p.physics_hash());
}

#[test]
fn hash_covers_physics_only() {
    let p = DroneParams::from_toml(EXAMPLE).unwrap();
    let mut q = p.clone();
    q.camera.tilt_rad = 0.1;
    q.battery.usable_fraction = 0.5;
    q.body.frame_origin_m[2] = 0.0;
    q.identity.drone_id = "local/autre".into();
    q.provenance.clear();
    assert_eq!(q.physics_hash(), p.physics_hash());
    q.body.mass_kg += 1e-9;
    assert_ne!(q.physics_hash(), p.physics_hash());
}

/// La solidité ne change pas le vol sans dégâts : les records restent valables.
#[test]
fn damage_is_optional_and_has_its_own_hash() {
    let p = DroneParams::from_toml(EXAMPLE).unwrap();
    let mut other = p.clone();
    other.damage.as_mut().unwrap().blade_j = [0.4, 1.5];
    assert_eq!(other.physics_hash(), p.physics_hash());
    assert_ne!(other.damage_hash(), p.damage_hash());
    other.damage = None;
    assert_eq!(other.physics_hash(), p.physics_hash());
    assert_eq!(other.damage_hash(), None);
    assert_eq!(DroneParams::from_toml(&other.to_toml()).unwrap(), other);
}

#[test]
fn bad_damage_names_the_field() {
    for (from, to, field) in [
        (
            "blade_j = [0.3, 1.5]",
            "blade_j = [1.5, 1.5]",
            "damage.blade_j",
        ),
        (
            "blade_j = [0.3, 1.5]",
            "blade_j = [0.0, 1.5]",
            "damage.blade_j",
        ),
        ("blade_count = 3", "blade_count = 5", "damage.blade_count"),
        (
            "blade_share = 0.3",
            "blade_share = nan",
            "damage.blade_share",
        ),
        ("blade_share = 0.3", "blade_part = 0.3", "blade_part"),
        ("\"radio_antenna\"", "\"camera\"", "zone[3].kind"),
        // Au milieu de la boîte, puis loin d'elle.
        (
            "pos_m = [-0.085, 0.02, -0.015]",
            "pos_m = [-0.05, 0.0, 0.0]",
            "zone[3].pos_m",
        ),
        (
            "pos_m = [0.08, 0.0, 0.01]",
            "pos_m = [0.08, 0.2, 0.01]",
            "zone[0].pos_m",
        ),
        ("mass_kg = 0.210", "mass_kg = 0.69", "damage.zone"),
        // Le point de reprise garde l'attente d'un choc sur un octet, en millisecondes.
        (
            "shock_gap_s = 0.020",
            "shock_gap_s = 0.300",
            "damage.shock_gap_s",
        ),
        // Possible en masse, mais il ne resterait plus d'inertie au drone sans elle.
        (
            "half_m = [0.036, 0.018, 0.013]\nmass_kg = 0.210",
            "half_m = [0.09, 0.03, 0.025]\nmass_kg = 0.60",
            "sans sa batterie",
        ),
    ] {
        let e = refused(from, to);
        assert!(e.contains(field), "{to} : {e}");
    }
}

#[test]
fn build_equals_from_toml() {
    for text in [
        EXAMPLE,
        include_str!("../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"),
        include_str!(
            "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
        ),
    ] {
        let read = DroneParams::from_toml(text).unwrap();
        let mut file: File = toml::from_str(text).unwrap();
        // `build` calcule l'empreinte : celle du fichier ne doit pas compter.
        file.identity.params_blake3 = String::new();
        assert_eq!(DroneParams::build(file).unwrap(), read);
    }
}

#[test]
fn build_checks() {
    let mut file: File = toml::from_str(EXAMPLE).unwrap();
    file.body.mass_kg = 0.0;
    let e = DroneParams::build(file.clone()).unwrap_err().to_string();
    assert!(e.contains("body.mass_kg"), "{e}");
    file.body.mass_kg = 0.7;
    file.identity.drone_id = "Autre".into();
    let e = DroneParams::build(file).unwrap_err().to_string();
    assert!(e.contains("identity.drone_id"), "{e}");
}

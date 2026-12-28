//! Bornes des valeurs d'un document : lues par le contrôle, et montrées aux auteurs de cartes.

/// Valeurs permises d'un champ, ou de chacune de ses composantes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub field: &'static str,
    pub min: f64,
    pub max: f64,
}

const fn r(field: &'static str, min: f64, max: f64) -> Range {
    Range { field, min, max }
}

/// Plus petite, une fenêtre ne serait qu'un piège.
pub const MIN_WINDOW_M: f64 = 0.9;
/// Ouverture d'une retouche : le plus petit passage qu'un contrôle accepte, celui du petit drone en
/// profil expert. Le contrôle juge ensuite selon le drone.
pub const MIN_HOLE_M: f64 = 0.25;

/// `subject` : `map`, `course`, `element`, ou un générateur de couche.
pub fn ranges(subject: &str) -> &'static [Range] {
    const HEIGHT: Range = r("height_m", -100.0, 1_000.0);
    const YAW: Range = r("yaw_deg", -360.0, 360.0);
    match subject {
        "map" => const { &[r("size_m", 4.0, 1_000.0)] },
        "course" => {
            const {
                &[
                    r("laps", 0.0, 100.0),
                    r("target_lap_s", 1.0, 3_600.0),
                    r("v_max_mps", 1.0, 100.0),
                    YAW,
                ]
            }
        }
        "element" => {
            const {
                &[
                    r("center_height_m", 0.0, 200.0),
                    r("width_m", 0.05, 50.0),
                    r("opening_height_m", 0.05, 50.0),
                    YAW,
                    r("pitch_deg", -90.0, 90.0),
                    r("bar_m", 0.02, 0.2),
                ]
            }
        }
        "override" => {
            const {
                &[
                    r("offset_m", -1_000.0, 1_000.0),
                    YAW,
                    r("size_m", 0.05, 100.0),
                ]
            }
        }
        "terrain.flat" => const { &[HEIGHT] },
        "terrain.noise" => {
            const {
                &[
                    HEIGHT,
                    r("amp_m", 0.0, 30.0),
                    // Plus serré, la maille de 2 m ne suivrait plus la forme.
                    r("scale_m", 20.0, 500.0),
                ]
            }
        }
        "building.bando" => {
            const {
                &[
                    YAW,
                    r("bays", 1.0, 30.0),
                    r("bay_m", 4.0, 10.0),
                    r("floors", 1.0, 10.0),
                    r("floor_height_m", 3.0, 8.0),
                    r("floor_heights_m", 3.0, 8.0),
                    r("openings", 0.0, 1.0),
                    r("holes", 0.0, 1.0),
                    r("partitions", 0.0, 1.0),
                    r("broken", 0.0, 1.0),
                    r("props", 0.0, 1.0),
                ]
            }
        }
        // `width_m` et `height_m` sont aussi bornées par la travée et l'étage le plus bas.
        "building.bando.windows" => {
            const {
                &[
                    r("width_m", MIN_WINDOW_M, 9.0),
                    r("height_m", MIN_WINDOW_M, 7.0),
                    r("bottom_m", 0.0, 6.0),
                    r("share", 0.01, 100.0),
                ]
            }
        }
        "building.interior" => {
            const {
                &[
                    YAW,
                    r("size_m", 4.0, 60.0),
                    r("ceiling_m", 2.2, 8.0),
                    r("furniture", 0.0, 1.0),
                    r("corridor_m", 0.9, 1.2),
                ]
            }
        }
        "vegetation.forest" => {
            const {
                &[
                    r("density_per_ha", 0.0, 1_000.0),
                    r("corridor_m", 1.16, 10.0),
                    r("trunk_radius_m", 0.1, 0.8),
                    r("clear_trunk_m", 2.0, 12.0),
                    r("fallen_trunks", 0.0, 20.0),
                ]
            }
        }
        "cable.span" => const { &[r("sag_m", 0.0, 20.0), r("radius_m", 0.003, 0.1)] },
        _ => &[],
    }
}

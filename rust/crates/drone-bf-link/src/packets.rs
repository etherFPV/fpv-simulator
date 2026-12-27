//! Paquets UDP de Betaflight SITL, petit-boutistes, et conversions depuis FLU/ENU.
use crate::Fdm;

/// Point du globe où se trouve l'origine du monde simulé. Fixe.
const ORIGIN_LON_DEG: f64 = 2.0;
const ORIGIN_LAT_DEG: f64 = 48.0;
const ORIGIN_ALT_M: f64 = 100.0;
/// Rayon équatorial : le même modèle de Terre plate que le GPS de Betaflight.
const M_PER_DEG: f64 = 6_378_137.0 * std::f64::consts::PI / 180.0;

pub const FDM_LEN: usize = 144;
pub const RC_LEN: usize = 40;

/// `anchor` : position horizontale du premier paquet envoyé à ce processus Betaflight.
/// Betaflight inverse les écarts autour de ce premier paquet ; on les inverse donc d'avance.
pub fn encode_fdm(fdm: &Fdm, anchor: [f64; 2]) -> [u8; FDM_LEN] {
    let [gx, gy, gz] = fdm.gyro;
    let [ax, ay, az] = fdm.specific_force;
    let [qw, qx, qy, qz] = fdm.attitude_wxyz;
    let [ve, vn, vu] = fdm.velocity;
    let east = 2.0 * anchor[0] - fdm.position[0];
    let north = 2.0 * anchor[1] - fdm.position[1];
    let lon = ORIGIN_LON_DEG + east / (M_PER_DEG * ORIGIN_LAT_DEG.to_radians().cos());
    let lat = ORIGIN_LAT_DEG + north / M_PER_DEG;
    let alt = ORIGIN_ALT_M + fdm.position[2];
    // Betaflight ignore la pression et la recalcule depuis l'altitude.
    let pressure = 101_325.0;
    #[rustfmt::skip]
    let fields: [f64; FDM_LEN / 8] = [
        fdm.time_s,
        gx, -gy, -gz,
        ax, -ay, -az,
        qw, qx, -qy, -qz,
        ve, vn, vu,
        lon, lat, alt,
        pressure,
    ];
    let mut out = [0; FDM_LEN];
    for (o, v) in out.as_chunks_mut::<8>().0.iter_mut().zip(fields) {
        *o = v.to_le_bytes();
    }
    out
}

pub fn encode_rc(time_s: f64, channels_us: &[u16; 16]) -> [u8; RC_LEN] {
    let mut out = [0; RC_LEN];
    let (time, channels) = out.split_at_mut(8);
    time.copy_from_slice(&time_s.to_le_bytes());
    for (o, v) in channels.as_chunks_mut::<2>().0.iter_mut().zip(channels_us) {
        *o = v.to_le_bytes();
    }
    out
}

/// Refuse une taille fausse et une commande hors de 0 à 1 (NaN compris).
pub fn decode_motors(bytes: &[u8]) -> Option<[f32; 4]> {
    let bytes: &[u8; 16] = bytes.try_into().ok()?;
    let mut motors = [0.0; 4];
    for (o, b) in motors.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *o = f32::from_le_bytes(*b);
    }
    motors
        .iter()
        .all(|m| (0.0..=1.0).contains(m))
        .then_some(motors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_1_SQRT_2 as H;

    fn field(b: &[u8], i: usize) -> f64 {
        f64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap())
    }
    fn fields(b: &[u8], from: usize, n: usize) -> Vec<f64> {
        (from..from + n).map(|i| field(b, i)).collect()
    }
    fn fdm() -> Fdm {
        Fdm {
            time_s: 1.5,
            gyro: [0.1, 0.2, 0.3],
            specific_force: [0.0, 0.0, 9.80665],
            attitude_wxyz: [H, 0.0, 0.0, H],
            velocity: [4.0, 5.0, 6.0],
            position: [0.0, 0.0, 7.0],
        }
    }

    #[test]
    fn fdm_facing_north_matches_the_document() {
        let b = encode_fdm(&fdm(), [0.0, 0.0]);
        assert_eq!(field(&b, 0), 1.5);
        assert_eq!(fields(&b, 1, 3), [0.1, -0.2, -0.3]);
        assert_eq!(fields(&b, 4, 3), [0.0, 0.0, -9.80665]);
        assert_eq!(fields(&b, 7, 4), [H, 0.0, 0.0, -H]);
        assert_eq!(fields(&b, 11, 3), [4.0, 5.0, 6.0]);
        assert_eq!(fields(&b, 14, 3), [2.0, 48.0, 107.0]);
    }

    /// Ce que Betaflight calcule : 2 × premier paquet − paquet.
    #[test]
    fn position_seen_by_betaflight_is_right_even_when_started_away_from_origin() {
        let anchor = [300.0, -50.0];
        let at = |x, y| {
            let position = [x, y, 0.0];
            let b = encode_fdm(&Fdm { position, ..fdm() }, anchor);
            [field(&b, 14), field(&b, 15)]
        };
        let first = at(anchor[0], anchor[1]);
        let seen = |x, y| {
            let p = at(x, y);
            [2.0 * first[0] - p[0], 2.0 * first[1] - p[1]]
        };
        let world_origin = seen(0.0, 0.0);
        assert!((world_origin[0] - 2.0).abs() < 1e-9 && (world_origin[1] - 48.0).abs() < 1e-9);
        // 111,32 m vers l'est et le nord : un millième de degré de latitude.
        let p = seen(111.3195, 111.3195);
        assert!((p[1] - 48.001).abs() < 1e-8, "{p:?}");
        assert!((p[0] - (2.0 + 0.001 / 48f64.to_radians().cos())).abs() < 1e-8);
    }

    #[test]
    fn rc_keeps_channel_order() {
        let channels = std::array::from_fn(|i| 1000 + i as u16);
        let b = encode_rc(2.5, &channels);
        assert_eq!(field(&b, 0), 2.5);
        assert_eq!(b[8..12], [0xE8, 0x03, 0xE9, 0x03]);
        assert_eq!(b[38..], [0xF7, 0x03]);
    }

    #[test]
    fn motors_are_checked() {
        let bytes = |m: [f32; 4]| -> Vec<u8> { m.iter().flat_map(|v| v.to_le_bytes()).collect() };
        let good = bytes([0.0, 0.25, 0.5, 1.0]);
        assert_eq!(decode_motors(&good), Some([0.0, 0.25, 0.5, 1.0]));
        assert_eq!(decode_motors(&good[..15]), None);
        assert_eq!(decode_motors(&bytes([0.0, f32::NAN, 0.0, 0.0])), None);
        assert_eq!(decode_motors(&bytes([0.0, 0.0, 1.5, 0.0])), None);
    }
}

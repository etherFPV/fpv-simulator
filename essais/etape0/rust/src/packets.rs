//! Les trois paquets UDP de Betaflight SITL, petit-boutistes.

/// État d'un drone posé, à plat, face au nord. `t` en secondes.
pub fn encode_fdm(t: f64) -> [u8; 144] {
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let v: [f64; 18] = [
        t, // horodatage
        0.0, 0.0, 0.0, // gyro
        0.0, 0.0, -9.80665, // accélération
        h, 0.0, 0.0, -h, // quaternion wxyz
        0.0, 0.0, 0.0, // vitesse
        2.0, 48.0, 100.0,    // longitude, latitude, altitude
        101325.0, // pression, ignorée par Betaflight
    ];
    let mut b = [0; 144];
    for (o, x) in b.as_chunks_mut::<8>().0.iter_mut().zip(v) {
        *o = x.to_le_bytes();
    }
    b
}

/// Manches au repos, ordre AETR, toutes les voies auxiliaires basses (désarmé).
pub fn encode_rc(t: f64) -> [u8; 40] {
    let mut b = [0; 40];
    b[..8].copy_from_slice(&t.to_le_bytes());
    for (i, o) in b[8..].as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let v: u16 = if matches!(i, 0 | 1 | 3) { 1500 } else { 1000 };
        *o = v.to_le_bytes();
    }
    b
}

/// Quatre commandes de 0 à 1 : arrière droit, avant droit, arrière gauche, avant gauche.
pub fn decode_motors(b: &[u8]) -> Option<[f32; 4]> {
    let b: &[u8; 16] = b.try_into().ok()?;
    let mut m = [0.0; 4];
    for (o, c) in m.iter_mut().zip(b.as_chunks::<4>().0) {
        *o = f32::from_le_bytes(*c);
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fdm_at_rest() {
        let b = encode_fdm(1.5);
        let f = |i: usize| f64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
        assert_eq!(f(0), 1.5);
        assert_eq!((f(4), f(5), f(6)), (0.0, 0.0, -9.80665));
        let h = std::f64::consts::FRAC_1_SQRT_2;
        assert_eq!((f(7), f(8), f(9), f(10)), (h, 0.0, 0.0, -h));
        assert_eq!((f(14), f(15), f(16)), (2.0, 48.0, 100.0));
        assert_eq!(f(17), 101325.0);
    }
    #[test]
    fn rc_at_rest() {
        let b = encode_rc(1.5);
        let c = |i: usize| u16::from_le_bytes([b[8 + 2 * i], b[9 + 2 * i]]);
        assert_eq!(
            [c(0), c(1), c(2), c(3), c(4)],
            [1500, 1500, 1000, 1500, 1000]
        );
    }
    #[test]
    fn motors_reject_bad_size() {
        assert!(decode_motors(&[0; 15]).is_none());
    }
    #[test]
    fn motors_keep_order() {
        let b: Vec<u8> = [0.1f32, 0.2, 0.3, 0.4]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(decode_motors(&b), Some([0.1, 0.2, 0.3, 0.4]));
    }
}

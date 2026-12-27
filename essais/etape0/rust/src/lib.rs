//! Étape 0 : essai jetable. Pont entre Unreal et Betaflight, sans physique.

/// Version de l'API C.
#[unsafe(no_mangle)]
pub extern "C" fn e0_version() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_one() {
        assert_eq!(e0_version(), 1);
    }
}

use content_id::{ContentId, IdError, check_extension, check_part, is_line, visible};

#[test]
fn only_well_written_identifiers_are_accepted() {
    let longest = "a".repeat(64);
    for good in [
        "etherfpv.base/5inch-6s",
        "local/a_b",
        &format!("a/{longest}"),
    ] {
        assert_eq!(ContentId::new(good).unwrap().to_string(), good);
    }
    let too_long = format!("a/{longest}a");
    for bad in [
        "", "a", "a/", "/a", "a/b/c", "A/b", "a/é", "a/..", "../a", "a/.b", "a/-b", "a/b c",
        &too_long,
    ] {
        assert!(ContentId::new(bad).is_err(), "accepté : {bad}");
    }
    let id = ContentId::new("etherfpv.base/bando").unwrap();
    assert_eq!((id.extension(), id.name()), ("etherfpv.base", "bando"));
}

#[test]
fn a_short_name_belongs_to_the_extension_that_cites_it() {
    let resolved = |text| ContentId::resolve(text, "etherfpv.base").map(|id| id.to_string());
    assert_eq!(resolved("bando").unwrap(), "etherfpv.base/bando");
    assert_eq!(resolved("x.y/z").unwrap(), "x.y/z");
    assert!(resolved("../x").is_err());
    assert!(resolved("Bando").is_err());
}

#[test]
fn local_is_not_an_extension() {
    assert_eq!(check_extension("local"), Err(IdError::Reserved));
    assert!(check_extension("Mars").is_err());
    check_extension("etherfpv.base").unwrap();
    check_part("local").unwrap();
}

#[test]
fn hidden_characters_are_refused_or_shown() {
    for text in ["a\u{200b}", "\u{202e}a", "a\nb", "\u{e0041}"] {
        assert!(!is_line(text, 64), "{text:?}");
    }
    assert!(is_line("Forêt « été » 5\"", 64));
    assert!(!is_line("abc", 2));
    assert_eq!(visible("é\u{202e}\nb"), "é\\u{202e}\nb");
}

/// Le joueur lit une phrase française ; le numéro permet de retrouver le détail.
#[test]
fn system_errors_are_said_in_french() {
    use std::io::{Error, ErrorKind};
    for (code, said) in [
        (2, "fichier ou dossier absent (erreur système 2)"),
        (13, "accès refusé (erreur système 13)"),
        (28, "plus de place sur le disque (erreur système 28)"),
        (5, "le système refuse (erreur système 5)"),
    ] {
        assert_eq!(content_id::system(&Error::from_raw_os_error(code)), said);
    }
    assert_eq!(
        content_id::system(&Error::other("écrit par nous")),
        "écrit par nous"
    );
    let odd = Error::new(ErrorKind::InvalidData, "invalid data");
    assert_eq!(content_id::system(&odd), "contenu illisible");
}

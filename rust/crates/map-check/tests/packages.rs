//! Paquets d'essai lus par le jeu : ils sont bien ce que donnent leurs documents.
use map_core::{Document, Quality, build};
use map_format::Package;
use std::path::Path;

#[test]
fn test_packages_follow_their_documents() {
    let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../maps");
    for (document, package) in [
        ("duel/arene.json", "tests/arene-duel.dsmap"),
        ("tests/petit-bois.json", "tests/petit-bois.dsmap"),
        ("tests/bois-solide.json", "tests/bois-solide.dsmap"),
        ("tests/lampes.json", "tests/lampes.dsmap"),
        ("tests/grande-maison.json", "tests/grande-maison.dsmap"),
    ] {
        let text = std::fs::read_to_string(maps.join(document)).unwrap();
        let made = build(&Document::from_json(&text).unwrap(), Quality::Final).unwrap();
        let read = Package::read(&maps.join(package)).unwrap();
        let refait = "à refaire par drone-map generate";
        assert!(made.scene == read.scene, "{package} : décor {refait}");
        assert!(made.course == read.course, "{package} : parcours {refait}");
        assert!(made.objects == read.objects, "{package} : objets {refait}");
    }
}

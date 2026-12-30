//! Usage : atelier-formes DOSSIER. Un JSON par forme pour `rendu.py`, et le compte des triangles.
use drone_calc::{Form, Layout};
use drone_shape::pieces;
use drone_spec::{Assembly, Kind};
use hangar_core::catalog::{Catalog, model};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("dossier de sortie");
    let catalog = Catalog::load(Path::new("/dossier/absent")).expect("catalogue");
    let forms = [
        ("x", None, None),
        ("etire", Some(Layout::StretchedX), None),
        ("deadcat", Some(Layout::DeadCat), None),
        ("deux-pales", None, Some(2.0)),
    ];
    for (name, layout, blades) in forms {
        let mut sheet = model("generic-5in").expect("modèle");
        if let Some(layout) = layout {
            Form::start(layout).place(&mut sheet);
        }
        let drone = Assembly::new(sheet, |id| {
            let mut part = catalog.find(id)?;
            if let (Kind::Prop, Some(n)) = (part.kind, blades) {
                part.params.get_mut("blades")?.v = n;
            }
            Some(part)
        });
        let all = pieces(&drone.expect("montage"));
        let mut table = BTreeMap::<&str, usize>::new();
        for p in &all {
            *table.entry(&p.slot).or_default() += p.triangles.len();
        }
        println!("{name} : {} {table:?}", table.values().sum::<usize>());
        let list = all.iter().map(|p| {
            let roles: Vec<_> = p.roles.iter().map(|r| format!("{r:?}")).collect();
            json!({"slot": p.slot, "apart": p.apart_m, "points": p.points_m, "faces": p.triangles, "roles": roles})
        });
        let list: Vec<_> = list.collect();
        let file = Path::new(&dir).join(format!("{name}.json"));
        std::fs::write(file, json!(list).to_string()).expect("écriture");
    }
}

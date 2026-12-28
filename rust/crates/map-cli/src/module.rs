//! Bibliothèque de modèles 3D : un visuel et sa collision, jamais l'un sans l'autre.
use crate::workspace::{Refusal, Result};
use gltf::accessor::{DataType, Dimensions};
use gltf::mesh::Mode;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_FILE: u64 = 64 << 20;
/// Triangles d'un fichier. Valeur supposée.
const MAX_TRIANGLES: usize = 200_000;
/// Points lus en tout : un petit texte peut citer mille fois les mêmes.
const MAX_POINTS: usize = 3 * MAX_TRIANGLES;
/// Écart permis entre ce que l'on voit et ce que l'on touche.
pub const MAX_GAP_M: f64 = 0.05;
const LICENCES: [&str; 4] = ["CC0-1.0", "CC-BY-4.0", "MIT", "Apache-2.0"];
/// Contenus qui ne peuvent pas être redistribués. Le reste relève de la personne qui ajoute.
const BANNED: [&str; 4] = ["epicgames.com", "unrealengine.com", "fab.com", "quixel.com"];

/// En mètres, ENU.
pub type Triangle = [[f64; 3]; 3];

/// D'où vient un modèle, et ce qu'il est permis d'en faire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rights {
    pub licence: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

/// Plus grande distance, dans chaque sens.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gap {
    pub visual_to_proxy_m: f64,
    pub proxy_to_visual_m: f64,
    /// Point le plus éloigné de l'autre maillage.
    pub worst_at_m: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub schema_version: u32,
    #[serde(flatten)]
    pub rights: Rights,
    pub visual_triangles: usize,
    pub proxy_triangles: usize,
    /// Coins de la boîte du proxy.
    pub bounds_m: [[f64; 3]; 2],
    pub gap: Gap,
}

fn invalid(message: impl Into<String>) -> Refusal {
    Refusal::new("INVALID_OP", message)
}

fn io(path: &Path, e: &std::io::Error) -> Refusal {
    Refusal::new("IO", format!("{} : {e}", path.display()))
}

impl Rights {
    fn check(&self) -> Result<()> {
        if !LICENCES.contains(&self.licence.as_str()) {
            let list = LICENCES.join(", ");
            return Err(invalid(format!("--licence : {list} seulement")));
        }
        let plain = |t: &str| (1..=300).contains(&t.len()) && !t.chars().any(char::is_control);
        let host = self.source.strip_prefix("https://");
        let host = host.and_then(|rest| rest.split(['/', '?', '#']).next());
        let host = host.filter(|h| !h.is_empty() && plain(&self.source));
        let host = host.ok_or_else(|| invalid("--source : adresse https:// attendue"))?;
        // Ni nom d'utilisateur, ni port : ils cacheraient le vrai site.
        let host = host.rsplit('@').next().unwrap_or(host);
        let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
        let host = host.trim_end_matches('.');
        let from = |site: &str| host == site || host.ends_with(&format!(".{site}"));
        if let Some(site) = BANNED.into_iter().find(|site| from(site)) {
            let message = format!("--source : contenu de {site}, interdit de redistribution");
            return Err(invalid(message));
        }
        match &self.author {
            Some(name) if !plain(name) => Err(invalid("--auteur : 1 à 300 caractères")),
            None if self.licence.starts_with("CC-BY") => Err(invalid(format!(
                "--auteur : obligatoire avec {}",
                self.licence
            ))),
            _ => Ok(()),
        }
    }
}

type Matrix = [[f64; 4]; 4];

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}

/// Triangles d'un fichier .glb, posés comme dans sa scène.
pub fn read(bytes: &[u8]) -> std::result::Result<Vec<Triangle>, String> {
    if !bytes.starts_with(b"glTF") {
        return Err("fichier .glb attendu".into());
    }
    let file = gltf::Gltf::from_slice(bytes).map_err(|e| format!("illisible : {e}"))?;
    if let Some(name) = file.extensions_required().next() {
        return Err(format!(
            "demande l'extension {name} : exporter sans compression"
        ));
    }
    if file.animations().len() > 0 || file.skins().len() > 0 {
        return Err("animation ou squelette : exporter un objet fixe".into());
    }
    let linked = |s: gltf::image::Source| matches!(s, gltf::image::Source::Uri { .. });
    let outside = |b: gltf::Buffer| !matches!(b.source(), gltf::buffer::Source::Bin);
    if file.buffers().any(outside) || file.images().any(|i| linked(i.source())) {
        return Err("lié à un autre fichier : exporter tout dans le .glb".into());
    }
    let blob = file.blob.as_deref().unwrap_or_default();
    let scene = file.default_scene().or_else(|| file.scenes().next());
    let scene = scene.ok_or("aucune scène")?;
    let one = std::array::from_fn(|c| std::array::from_fn(|r| f64::from(u8::from(c == r))));
    let mut waiting: Vec<(gltf::Node, Matrix)> = scene.nodes().map(|n| (n, one)).collect();
    let mut seen = HashSet::new();
    let mut triangles = vec![];
    let mut points = 0;
    while let Some((node, parent)) = waiting.pop() {
        // Un nœud vu deux fois : boucle, ou copie permise nulle part dans le format.
        if !seen.insert(node.index()) {
            return Err("nœud présent deux fois dans la scène".into());
        }
        let own = node.transform().matrix().map(|c| c.map(f64::from));
        let place = times(&parent, &own);
        if let Some(mesh) = node.mesh() {
            for part in mesh.primitives() {
                add(&part, &place, blob, &mut points, &mut triangles)?;
            }
        }
        waiting.extend(node.children().map(|n| (n, place)));
    }
    if triangles.is_empty() {
        return Err("aucun triangle".into());
    }
    Ok(triangles)
}

/// La bibliothèque lit sans vérifier les longueurs : les contrôler avant évite un arrêt brutal.
fn fits(a: &gltf::Accessor, blob: &[u8]) -> bool {
    let Some(view) = a.view().filter(|_| a.sparse().is_none()) else {
        return false;
    };
    let stride = view.stride().unwrap_or(a.size());
    let last = a.count().checked_sub(1).and_then(|n| n.checked_mul(stride));
    let end = last.and_then(|n| n.checked_add(a.offset())?.checked_add(a.size()));
    let whole = view.offset().checked_add(view.length());
    stride >= a.size()
        && end.is_some_and(|e| e <= view.length())
        && whole.is_some_and(|e| e <= blob.len())
}

fn add(
    part: &gltf::Primitive,
    place: &Matrix,
    blob: &[u8],
    points_read: &mut usize,
    triangles: &mut Vec<Triangle>,
) -> std::result::Result<(), String> {
    if part.mode() != Mode::Triangles || part.morph_targets().len() > 0 {
        return Err("triangles simples attendus".into());
    }
    let points = part
        .get(&gltf::Semantic::Positions)
        .ok_or("maillage sans position")?;
    let right = points.data_type() == DataType::F32 && points.dimensions() == Dimensions::Vec3;
    // La bibliothèque s'arrête net devant des indices d'un autre type.
    let indices = |a: gltf::Accessor| {
        let whole = matches!(a.data_type(), DataType::U8 | DataType::U16 | DataType::U32);
        whole && a.dimensions() == Dimensions::Scalar && fits(&a, blob)
    };
    if !right || !fits(&points, blob) || !part.indices().is_none_or(indices) {
        return Err("données du maillage incohérentes".into());
    }
    let corners = part.indices().map_or(points.count(), |i| i.count());
    if !corners.is_multiple_of(3) {
        return Err("triangle incomplet".into());
    }
    if triangles.len() + corners / 3 > MAX_TRIANGLES {
        return Err(format!("plus de {MAX_TRIANGLES} triangles"));
    }
    *points_read = points_read.saturating_add(points.count());
    if *points_read > MAX_POINTS {
        return Err(format!("plus de {MAX_POINTS} points"));
    }
    let reader = part.reader(|_| Some(blob));
    let points = reader.read_positions().ok_or("maillage sans position")?;
    // Un point (x, y, z) du fichier est (x, -z, y) en ENU.
    let world = |p: [f32; 3]| {
        let p = p.map(f64::from);
        let at = |r: usize| (0..3).map(|c| place[c][r] * p[c]).sum::<f64>() + place[3][r];
        [at(0), -at(2), at(1)]
    };
    let points: Vec<_> = points.map(world).collect();
    if points
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1_000.0)
    {
        return Err("position absente ou à plus de 1 000 m".into());
    }
    let ranks: Vec<usize> = match reader.read_indices() {
        Some(list) => list.into_u32().map(|i| i as usize).collect(),
        None => (0..points.len()).collect(),
    };
    // Une symétrie retourne les triangles.
    let [a, b, c, _] = place;
    let turned = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
        < 0.0;
    for rank in ranks.as_chunks::<3>().0 {
        let corner = |k: usize| points.get(rank[k]).copied();
        let order = if turned { [0, 2, 1] } else { [0, 1, 2] };
        let [Some(a), Some(b), Some(c)] = order.map(corner) else {
            return Err("sommet absent".into());
        };
        triangles.push([a, b, c]);
    }
    Ok(())
}

/// La collision seule, dans un décor vide : même limite de finesse que les cartes.
fn affordable(proxy: &[Triangle]) -> Result<()> {
    let count = proxy.len() as u32;
    let mesh = dscol::Mesh {
        vertices: proxy
            .iter()
            .flatten()
            .map(|p| p.map(|x| x as f32))
            .collect(),
        triangles: (0..count).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect(),
        triangle_materials: vec![0; proxy.len()],
    };
    let scene = dscol::Scene {
        materials: vec![dscol::Material {
            id: 0,
            restitution: 0.2,
            friction: 0.6,
        }],
        meshes: vec![mesh],
        instances: vec![dscol::Instance {
            object_id: 1,
            mesh: 0,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..dscol::Scene::default()
    };
    let checked = scene.validate().and_then(|()| scene.check_cost());
    checked.map_err(|e| Refusal::new("TOO_DENSE", format!("--proxy : {e}")))
}

/// Mesure de l'écart, tenue par `map-check`.
pub type Measure = fn(&[Triangle], &[Triangle]) -> Result<Gap>;

pub fn measured(visual: &[Triangle], proxy: &[Triangle]) -> Result<Gap> {
    let points = |list: &[Triangle]| -> Vec<_> {
        list.iter()
            .map(|t| t.map(glam::DVec3::from_array))
            .collect()
    };
    let gap = map_check::module_gap(&points(visual), &points(proxy));
    let gap = gap.map_err(|e| invalid(e.to_string()))?;
    Ok(Gap {
        visual_to_proxy_m: gap.visual_to_proxy_m,
        proxy_to_visual_m: gap.proxy_to_visual_m,
        worst_at_m: gap.worst_at.to_array(),
    })
}

/// Contrôle et range un modèle. Rend son empreinte ; un second ajout identique ne change rien.
pub fn store(
    folder: &Path,
    visual: &[u8],
    proxy: &[u8],
    rights: Rights,
    measure: Measure,
) -> Result<String> {
    rights.check()?;
    let open = |bytes, what| read(bytes).map_err(|e| invalid(format!("{what} : {e}")));
    let (seen, touched) = (open(visual, "visuel")?, open(proxy, "--proxy")?);
    affordable(&touched)?;
    let gap = measure(&seen, &touched)?;
    // Chaque sens à part : `max` cacherait un écart qui n'est pas un nombre.
    let close = |m: f64| (0.0..=MAX_GAP_M).contains(&m);
    if !(close(gap.visual_to_proxy_m) && close(gap.proxy_to_visual_m)) {
        let [x, y, z] = gap.worst_at_m;
        let [a, b] = [gap.visual_to_proxy_m, gap.proxy_to_visual_m].map(|m| m * 100.0);
        return Err(invalid(format!(
            "visuel et collision diffèrent : {a:.1} cm du visuel au proxy, {b:.1} cm du proxy au \
             visuel, 5 cm au plus ; au pire en x {x:.2}, y {y:.2}, z {z:.2} m"
        )));
    }
    let mut hash = blake3::Hasher::new();
    for part in [visual, proxy] {
        hash.update(&(part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    let id = format!("m_{}", &hash.finalize().to_hex()[..32]);
    let bounds = touched.iter().flatten().fold(
        [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]],
        |[low, high], p| {
            [
                std::array::from_fn(|k| low[k].min(p[k])),
                std::array::from_fn(|k| high[k].max(p[k])),
            ]
        },
    );
    let sheet = Sheet {
        schema_version: 1,
        rights,
        visual_triangles: seen.len(),
        proxy_triangles: touched.len(),
        bounds_m: bounds,
        gap,
    };
    let place = folder.join(&id);
    let known = |place: &Path| -> Result<String> {
        if load(place)?.rights == sheet.rights {
            return Ok(id.clone());
        }
        Err(Refusal::new(
            "VERSION_EXISTS",
            format!("{id} est déjà rangé avec d'autres droits"),
        ))
    };
    if place.exists() {
        return known(&place);
    }
    let text = serde_json::to_string_pretty(&sheet).map_err(|e| invalid(e.to_string()))?;
    let part = folder.join(format!(".part-{}-{id}", std::process::id()));
    let fail = |e| io(&part, &e);
    let _ = fs::remove_dir_all(&part);
    fs::create_dir_all(&part).map_err(fail)?;
    let files: [(&str, &[u8]); 3] = [
        ("visual.glb", visual),
        ("proxy.glb", proxy),
        ("module.json", text.as_bytes()),
    ];
    let written = files.iter().try_for_each(|(name, bytes)| {
        let path = part.join(name);
        fs::write(&path, bytes)?;
        fs::File::open(&path)?.sync_all()
    });
    let done = written.and_then(|()| fs::rename(&part, &place));
    if let Err(e) = done {
        let _ = fs::remove_dir_all(&part);
        // Un voisin a pu ranger le même entre-temps.
        return if place.exists() {
            known(&place)
        } else {
            Err(fail(e))
        };
    }
    Ok(id)
}

fn load(place: &Path) -> Result<Sheet> {
    let path = place.join("module.json");
    let text = fs::read_to_string(&path).map_err(|e| io(&path, &e))?;
    let bad = |e| Refusal::new("BAD_PACKAGE", format!("{} : {e}", path.display()));
    serde_json::from_str(&text).map_err(bad)
}

/// Modèles rangés, par empreinte.
pub fn list(folder: &Path) -> Result<Vec<(String, Sheet)>> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        other => other.map_err(|e| io(folder, &e))?,
    };
    let names = entries.flatten().map(|e| e.path());
    let ours = |p: &PathBuf| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("m_"))
    };
    let mut all = names
        .filter(ours)
        .map(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            Ok((name.into_owned(), load(&p)?))
        })
        .collect::<Result<Vec<_>>>()?;
    all.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Fichier .glb d'un maillage, puis une retouche de son texte.
    fn glb(points: &[[f32; 3]], ranks: &[u16], change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut data: Vec<u8> = points
            .as_flattened()
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        let split = data.len();
        data.extend(ranks.iter().flat_map(|x| x.to_le_bytes()));
        let size = data.len();
        data.resize(size.next_multiple_of(4), 0);
        let on = |k: usize| points.iter().map(move |p| p[k]);
        let low: [f32; 3] = std::array::from_fn(|k| on(k).fold(f32::MAX, f32::min));
        let high: [f32; 3] = std::array::from_fn(|k| on(k).fold(f32::MIN, f32::max));
        let mut d = json!({ "asset": { "version": "2.0" }, "scene": 0,
            "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }],
            "buffers": [{ "byteLength": data.len() }],
            "bufferViews": [{ "buffer": 0, "byteLength": split },
                { "buffer": 0, "byteOffset": split, "byteLength": size - split }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": points.len(),
                "type": "VEC3", "min": low, "max": high },
                { "bufferView": 1, "componentType": 5123, "count": ranks.len(), "type": "SCALAR" }] });
        change(&mut d);
        let mut text = d.to_string().into_bytes();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut out = b"glTF".to_vec();
        let word = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_le_bytes());
        word(&mut out, 2);
        word(&mut out, 28 + text.len() + data.len());
        word(&mut out, text.len());
        out.extend(b"JSON");
        out.extend(&text);
        word(&mut out, data.len());
        out.extend(b"BIN\0");
        out.extend(&data);
        out
    }

    /// Un seul triangle, différent sur chaque axe.
    const WITNESS: [[f32; 3]; 3] = [[1.0, 2.0, 3.0], [4.0, 2.0, 3.0], [1.0, 7.0, 3.0]];

    fn witness(change: impl FnOnce(&mut Value)) -> Vec<u8> {
        glb(&WITNESS, &[0, 1, 2], change)
    }

    fn rights() -> Rights {
        Rights {
            licence: "CC0-1.0".into(),
            source: "https://polyhaven.com/a/essai".into(),
            author: None,
        }
    }

    const EXACT: Measure = |_, _| {
        Ok(Gap {
            visual_to_proxy_m: 0.0,
            proxy_to_visual_m: 0.05,
            worst_at_m: [0.0; 3],
        })
    };

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("drone-module-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// Le haut du fichier est y : il devient z, et ce qui vient vers nous part au sud.
    #[test]
    fn axes_follow_the_file() {
        let wanted = [[1.0, -3.0, 2.0], [4.0, -3.0, 2.0], [1.0, -3.0, 7.0]];
        assert_eq!(read(&witness(|_| {})).unwrap(), [wanted]);
        // Déplacé, agrandi, puis placé dans un parent décalé.
        let moved = read(&witness(|d| {
            d["nodes"] = json!([{ "children": [1], "translation": [10, 0, 0] },
                { "mesh": 0, "scale": [2, 2, 2], "translation": [0, 5, 0] }]);
        }));
        assert_eq!(moved.unwrap()[0][0], [12.0, -6.0, 9.0]);
        // En miroir : l'endroit reste dehors.
        let mirror = read(&witness(|d| d["nodes"][0]["scale"] = json!([-1, 1, 1]))).unwrap();
        assert_eq!(
            mirror,
            [[[-1.0, -3.0, 2.0], [-1.0, -3.0, 7.0], [-4.0, -3.0, 2.0]]]
        );
    }

    #[test]
    fn unusable_files_are_refused_without_stopping() {
        type Change = fn(&mut Value);
        let cases: [(&str, Change); 12] = [
            ("extension", |d| {
                d["extensionsUsed"] = json!(["KHR_draco_mesh_compression"]);
                d["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
            }),
            ("squelette", |d| d["skins"] = json!([{ "joints": [0] }])),
            ("autre fichier", |d| {
                d["buffers"][0]["uri"] = json!("ailleurs.bin")
            }),
            ("autre fichier", |d| {
                d["images"] = json!([{ "uri": "peau.png" }])
            }),
            ("deux fois", |d| {
                d["nodes"] = json!([{ "children": [1] }, { "children": [0] }]);
            }),
            ("incohérentes", |d| {
                d["accessors"][0]["count"] = json!(4_000_000)
            }),
            ("incohérentes", |d| {
                d["accessors"][1]["byteOffset"] = json!(2)
            }),
            ("incohérentes", |d| {
                d["bufferViews"][0]["byteLength"] = json!(1_000_000)
            }),
            ("simples", |d| {
                d["meshes"][0]["primitives"][0]["mode"] = json!(1)
            }),
            ("incomplet", |d| d["accessors"][1]["count"] = json!(2)),
            ("1 000 m", |d| d["nodes"][0]["scale"] = json!([1e9, 1, 1])),
            ("aucun triangle", |d| {
                d["nodes"][0] = json!({ "name": "vide" })
            }),
        ];
        for (wanted, change) in cases {
            let e = read(&witness(change)).unwrap_err();
            assert!(e.contains(wanted), "{wanted} : {e}");
        }
        // Indices d'un type que le format interdit.
        for (component, shape) in [(5126, "SCALAR"), (5120, "SCALAR"), (5123, "VEC3")] {
            let e = read(&witness(|d| {
                d["accessors"][1] = json!({ "bufferView": 0, "componentType": component,
                    "count": 3, "type": shape });
            }))
            .unwrap_err();
            assert!(e.contains("incohérentes"), "{component} {shape} : {e}");
        }
        let missing = read(&glb(&WITNESS, &[0, 1, 9], |_| {})).unwrap_err();
        assert!(missing.contains("sommet absent"), "{missing}");
        let endless = read(&glb(&[[f32::NAN; 3]; 3], &[0, 1, 2], |d| {
            d["accessors"][0]["min"] = json!([0, 0, 0]);
            d["accessors"][0]["max"] = json!([0, 0, 0]);
        }));
        assert!(endless.is_err());
        // Coupé n'importe où : un refus, jamais un arrêt.
        let whole = witness(|_| {});
        for end in 0..whole.len() {
            assert!(read(&whole[..end]).is_err(), "coupé à {end}");
        }
    }

    /// Un petit texte qui cite mille fois les mêmes points ne donne pas un long travail.
    #[test]
    fn repeated_points_are_counted() {
        let points = vec![[0.0; 3]; 1_000];
        let many = glb(&points, &[0, 1, 2], |d| {
            let part = d["meshes"][0]["primitives"][0].clone();
            d["meshes"][0]["primitives"] = json!(vec![part; 1_000]);
        });
        let e = read(&many).unwrap_err();
        assert!(e.contains("points"), "{e}");
    }

    #[test]
    fn rights_are_checked() {
        let with = |change: fn(&mut Rights)| {
            let mut r = rights();
            change(&mut r);
            r.check().map_err(|e| e.to_string())
        };
        with(|_| {}).unwrap();
        with(|r| {
            r.licence = "CC-BY-4.0".into();
            r.author = Some("Une autrice".into());
        })
        .unwrap();
        // Un site au nom voisin n'est pas visé.
        with(|r| r.source = "https://notfab.com/a".into()).unwrap();
        type Change = fn(&mut Rights);
        let refused: [(&str, Change); 8] = [
            ("--licence", |r| r.licence = "CC-BY-NC-4.0".into()),
            ("--licence", |r| r.licence = "cc0-1.0".into()),
            ("--auteur", |r| r.licence = "CC-BY-4.0".into()),
            ("--source", |r| r.source = "http://polyhaven.com/a".into()),
            ("--source", |r| r.source = "https://".into()),
            ("fab.com", |r| {
                r.source = "https://www.FAB.com/listings/1".into()
            }),
            ("quixel.com", |r| {
                r.source = "https://moi@quixel.com:443/a".into()
            }),
            ("--source", |r| r.source = "https://a.fr/\u{1b}[2J".into()),
        ];
        for (wanted, change) in refused {
            let e = with(change).unwrap_err();
            assert!(e.contains(wanted), "{wanted} : {e}");
        }
    }

    #[test]
    fn a_module_is_stored_once_and_never_changes() {
        let dir = folder("range");
        let file = witness(|_| {});
        let id = store(&dir, &file, &file, rights(), EXACT).unwrap();
        let before = fs::read(dir.join(&id).join("module.json")).unwrap();
        assert_eq!(store(&dir, &file, &file, rights(), EXACT).unwrap(), id);
        let other = Rights {
            licence: "MIT".into(),
            ..rights()
        };
        let e = store(&dir, &file, &file, other, EXACT).unwrap_err();
        assert!(e.to_string().starts_with("VERSION_EXISTS"), "{e}");
        assert_eq!(fs::read(dir.join(&id).join("module.json")).unwrap(), before);
        assert_eq!(fs::read(dir.join(&id).join("visual.glb")).unwrap(), file);
        let all = list(&dir).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1.bounds_m, [[1.0, -3.0, 2.0], [4.0, -3.0, 7.0]]);
        // Rien d'autre : ni dossier de travail, ni reste.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_module_that_lies_does_not_enter() {
        let dir = folder("ecart");
        let file = witness(|_| {});
        let wide: [Measure; 3] = [
            |_, _| {
                Ok(Gap {
                    visual_to_proxy_m: 0.051,
                    proxy_to_visual_m: 0.0,
                    worst_at_m: [0.0; 3],
                })
            },
            |_, _| {
                Ok(Gap {
                    visual_to_proxy_m: 0.0,
                    proxy_to_visual_m: 0.051,
                    worst_at_m: [0.0; 3],
                })
            },
            |_, _| {
                Ok(Gap {
                    visual_to_proxy_m: 0.0,
                    proxy_to_visual_m: f64::NAN,
                    worst_at_m: [0.0; 3],
                })
            },
        ];
        for measure in wide {
            assert!(store(&dir, &file, &file, rights(), measure).is_err());
        }
        assert!(!dir.exists(), "rien ne s'écrit avant la fin des contrôles");
    }

    /// La vraie mesure : un proxy à 2 cm entre, à 8 cm il est refusé et l'endroit est dit.
    #[test]
    fn a_shifted_proxy_enters_only_within_the_limit() {
        let dir = folder("decale");
        let visual = witness(|_| {});
        let shifted = |by: f64| witness(|d| d["nodes"][0]["translation"] = json!([0, 0, by]));
        let add = |by: f64| store(&dir, &visual, &shifted(by), rights(), measured);
        let id = add(0.02).unwrap();
        let gap = load(&dir.join(id)).unwrap().gap;
        assert!((0.0199..0.03).contains(&gap.visual_to_proxy_m), "{gap:?}");
        let e = add(0.08).unwrap_err().to_string();
        assert!(
            e.contains("diffèrent : 8.") && e.contains("au pire en x"),
            "{e}"
        );
        assert_eq!(list(&dir).unwrap().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Un proxy aussi fin qu'un visuel ralentirait la physique.
    #[test]
    fn a_proxy_too_fine_is_refused() {
        let points: Vec<_> = (0..1_000)
            .flat_map(|k| {
                let x = 0.0001 * k as f32;
                [[x, 0.0, 0.0], [x + 0.05, 0.0, 0.0], [x, 0.05, 0.0]]
            })
            .collect();
        let ranks: Vec<_> = (0..3_000).collect();
        let fine = glb(&points, &ranks, |_| {});
        let e = store(&folder("fin"), &witness(|_| {}), &fine, rights(), EXACT).unwrap_err();
        assert!(e.to_string().starts_with("TOO_DENSE"), "{e}");
    }
}

//! Commande `drone-map`.
mod workspace;

use drone_params::DroneParams;
use map_core::Quality;
use map_format::{Package, Status};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use workspace::{Refusal, Workspace};

const HELP: &str = "\
drone-map <commande>

  create ID [FICHIER]                nouvelle carte, vide ou copiée d'un document
  list                               cartes et dernière révision
  get ID [--rev N]                   affiche le document
  put ID FICHIER --base N            remplace le document, si N est toujours la dernière révision
  objects ID [--rev N]               objets du décor à retoucher : clé, empreinte, position
  engine-update ID --base N          passe la carte au générateur installé
  generate ID [--rev N] [--apercu]   affiche l'identifiant et le dossier de la carte générée
  check ID --drone FICHIER [--rev N]
                                     contrôle le parcours pour ce drone (physics.toml) et affiche le
                                     rapport ; en échec si le parcours est refusé
  render ID SORTIE.png --drone FICHIER [--rev N]
                                     dessine le plan, une coupe et deux vues, avec le tracé et les
                                     problèmes
  publish ID VERSION --build B [--drone FICHIER] [--extension E]
                                     publie la dernière révision, déjà générée en version finale ;
                                     contrôlée pour ce drone, sinon marquée « non contrôlée » ;
                                     pour l'extension E, sinon pour cette machine (local)
  verify DOSSIER                     contrôle un paquet

  --workspace DOSSIER    ~/.local/share/drone-simul ; refusé dans un dépôt git relié à un serveur
  --motif TEXTE          raison de la modification, notée dans le journal";

#[derive(Default)]
struct Args {
    /// Options données, dans l'ordre.
    options: Vec<String>,
    words: Vec<String>,
    rev: Option<u32>,
    base: Option<u32>,
    build: Option<String>,
    extension: Option<String>,
    drone: Option<PathBuf>,
    workspace: Option<PathBuf>,
    why: String,
    preview: bool,
}

fn usage(message: impl Into<String>) -> Refusal {
    Refusal::new("USAGE", message)
}

fn args(mut list: impl Iterator<Item = String>) -> Result<Args, Refusal> {
    let mut a = Args::default();
    while let Some(word) = list.next() {
        if word == "--apercu" {
            a.preview = true;
            a.options.push(word);
            continue;
        }
        if !word.starts_with("--") {
            a.words.push(word);
            continue;
        }
        let missing = || usage(format!("{word} : valeur absente"));
        let value = list.next().ok_or_else(missing)?;
        let number = || {
            let bad = |_| usage(format!("{word} : numéro de révision attendu"));
            value.parse().map_err(bad)
        };
        match word.as_str() {
            "--rev" => a.rev = Some(number()?),
            "--base" => a.base = Some(number()?),
            "--build" => a.build = Some(value),
            "--extension" => a.extension = Some(value),
            "--drone" => a.drone = Some(value.into()),
            "--workspace" => a.workspace = Some(value.into()),
            "--motif" => a.why = value,
            _ => return Err(usage(format!("option inconnue : {word}"))),
        }
        a.options.push(word);
    }
    Ok(a)
}

fn default_folder() -> Result<PathBuf, Refusal> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data = set("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.or_else(|| set("HOME").map(|h| Path::new(&h).join(".local/share")));
    let data = data.ok_or_else(|| usage("--workspace : obligatoire, aucun dossier personnel"))?;
    Ok(data.join("drone-simul"))
}

fn text(path: &str) -> Result<String, Refusal> {
    std::fs::read_to_string(path).map_err(|e| Refusal::new("IO", format!("{path} : {e}")))
}

fn drone(path: &Path) -> Result<DroneParams, Refusal> {
    let bad = |e: String| Refusal::new("INVALID_OP", format!("{} : {e}", path.display()));
    let text = std::fs::read_to_string(path).map_err(|e| bad(e.to_string()))?;
    DroneParams::from_toml(&text).map_err(|e| bad(e.to_string()))
}

/// Une option ignorée en silence ferait croire qu'elle a servi.
fn check_options(a: &Args) -> Result<(), Refusal> {
    let command = a.words.first().map_or("", String::as_str);
    let allowed: &[_] = match command {
        "create" => &["--motif"],
        "get" | "objects" => &["--rev"],
        "put" | "engine-update" => &["--base", "--motif"],
        "generate" => &["--rev", "--apercu"],
        "check" | "render" => &["--rev", "--drone"],
        "publish" => &["--build", "--extension", "--drone"],
        _ => &[],
    };
    let useless = |o: &&String| *o != "--workspace" && !allowed.contains(&o.as_str());
    match a.options.iter().find(useless) {
        Some(o) => Err(usage(format!("{o} : sans effet avec {command:?}"))),
        None => Ok(()),
    }
}

fn status(p: &Package) -> String {
    match (p.status, &p.report) {
        (Status::Validated, Some(r)) => {
            let warnings = r.problems.len();
            let drone = &r.drone.id;
            let verdict = r.verdict();
            format!("{verdict}, avec {drone}, drone non calé, {warnings} avertissements")
        }
        _ if p.course.is_free_flight() => "vol libre, carte non contrôlée".into(),
        _ => "parcours non contrôlé".into(),
    }
}

/// Rend le texte à afficher.
fn run(a: &Args) -> Result<String, Refusal> {
    check_options(a)?;
    let words: Vec<_> = a.words.iter().map(String::as_str).collect();
    if let ["verify", dir] = words[..] {
        let p = Package::read(Path::new(dir))?;
        let version = p.origin.version.as_deref().unwrap_or("non publiée");
        return Ok(format!(
            "{} {version} : paquet intact, {} objets, {} passages par tour, {}\n",
            p.origin.content_id,
            p.objects.len(),
            p.course.passes.len(),
            status(&p)
        ));
    }
    let open = || Workspace::open(&a.workspace.clone().map_or_else(default_folder, Ok)?);
    let base = || {
        a.base
            .ok_or_else(|| usage("--base N : révision de départ obligatoire"))
    };
    let wanted = || {
        let missing = || usage("--drone FICHIER : fiche du drone obligatoire");
        drone(a.drone.as_deref().ok_or_else(missing)?)
    };
    Ok(match words[..] {
        ["create", id] => format!("{}\n", open()?.create(id, None, &a.why)?),
        ["create", id, file] => format!("{}\n", open()?.create(id, Some(&text(file)?), &a.why)?),
        ["list"] => {
            let maps = open()?.list()?;
            maps.iter()
                .map(|(id, rev)| format!("{id}\t{rev}\n"))
                .collect()
        }
        ["get", id] => open()?.get(id, a.rev)?.1.to_json()?,
        ["objects", id] => {
            let line = |o: &map_core::Listed| {
                let [x, y, z] = o.position_m;
                format!("{}\t{}\t{x} {y} {z}\n", o.key, o.fingerprint)
            };
            open()?.objects(id, a.rev)?.iter().map(line).collect()
        }
        ["put", id, file] => format!("{}\n", open()?.put(id, base()?, &text(file)?, &a.why)?),
        ["engine-update", id] => format!("{}\n", open()?.engine_update(id, base()?, &a.why)?),
        ["generate", id] => {
            let quality = if a.preview {
                Quality::Preview
            } else {
                Quality::Final
            };
            let made = open()?.generate(id, a.rev, quality)?;
            for c in &made.conflicts {
                eprintln!(
                    "retouche {} non appliquée : {} : {}",
                    c.id, c.target, c.reason
                );
            }
            eprintln!("parcours non contrôlé : voir drone-map check");
            format!("{}\t{}\n", made.id, made.dir.display())
        }
        ["check", id] => {
            let report = open()?.check(id, a.rev, &wanted()?)?.3.report;
            let text = serde_json::to_string_pretty(&report);
            let text = text.map_err(|e| Refusal::new("IO", e.to_string()))?;
            if !report.passed() {
                // Le rapport d'abord : l'échec ne doit pas le cacher.
                println!("{text}");
                return Err(Refusal::new("VALIDATION_FAILED", report.verdict()));
            }
            format!("{text}\n")
        }
        ["render", id, file] => {
            let image = open()?.render(id, a.rev, &wanted()?)?;
            std::fs::write(file, image).map_err(|e| Refusal::new("IO", format!("{file} : {e}")))?;
            format!("{file}\n")
        }
        ["publish", id, version] => {
            let build = a.build.as_deref();
            let build = build.ok_or_else(|| usage("--build B : résultat de generate"))?;
            let extension = a.extension.as_deref();
            let drone = a.drone.as_deref().map(drone).transpose()?;
            let dir = open()?.publish(id, build, version, extension, drone.as_ref())?;
            eprintln!("{}", status(&Package::read(&dir)?));
            format!("{}\n", dir.display())
        }
        [] | ["help"] => format!("{HELP}\n"),
        _ => {
            return Err(usage(
                "commande inconnue ou incomplète : voir drone-map help",
            ));
        }
    })
}

fn main() -> ExitCode {
    match args(std::env::args().skip(1)).and_then(|a| run(&a)) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

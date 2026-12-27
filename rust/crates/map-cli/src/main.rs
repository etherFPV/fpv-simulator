//! Commande `drone-map`.
mod mcp;
mod tools;
mod workspace;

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
  publish ID VERSION --build B [--extension E]
                                     publie la dernière révision, déjà générée en version finale ;
                                     pour l'extension E, sinon pour cette machine (local)
  verify DOSSIER                     contrôle un paquet
  mcp [--delai S] [--memoire MIO]    serveur pour un agent IA, par l'entrée et la sortie standard ;
                                     limites d'un appel : 600 s et 8192 Mio au départ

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
    workspace: Option<PathBuf>,
    why: String,
    preview: bool,
    limits: mcp::Limits,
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
            let bad = |_| usage(format!("{word} : nombre entier attendu"));
            value.parse().map_err(bad)
        };
        match word.as_str() {
            "--rev" => a.rev = Some(number()?),
            "--base" => a.base = Some(number()?),
            "--build" => a.build = Some(value),
            "--extension" => a.extension = Some(value),
            "--workspace" => a.workspace = Some(value.into()),
            "--delai" => a.limits.seconds = u64::from(number()?.max(1)),
            "--memoire" => a.limits.memory_mib = u64::from(number()?.max(1)),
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

/// Une option ignorée en silence ferait croire qu'elle a servi.
fn check_options(a: &Args) -> Result<(), Refusal> {
    let command = a.words.first().map_or("", String::as_str);
    let allowed: &[_] = match command {
        "create" => &["--motif"],
        "get" | "objects" => &["--rev"],
        "put" | "engine-update" => &["--base", "--motif"],
        "generate" => &["--rev", "--apercu"],
        "publish" => &["--build", "--extension"],
        "mcp" => &["--delai", "--memoire"],
        "mcp-appel" => &["--memoire"],
        _ => &[],
    };
    let useless = |o: &&String| *o != "--workspace" && !allowed.contains(&o.as_str());
    match a.options.iter().find(useless) {
        Some(o) => Err(usage(format!("{o} : sans effet avec {command:?}"))),
        None => Ok(()),
    }
}

/// Rend le texte à afficher.
fn run(a: &Args) -> Result<String, Refusal> {
    check_options(a)?;
    let words: Vec<_> = a.words.iter().map(String::as_str).collect();
    if let ["verify", dir] = words[..] {
        let p = Package::read(Path::new(dir))?;
        let status = match p.status {
            Status::NotValidated => "parcours non contrôlé",
        };
        let version = p.origin.version.as_deref().unwrap_or("non publiée");
        return Ok(format!(
            "{} {version} : paquet intact, {} objets, {} passages par tour, {status}\n",
            p.origin.content_id,
            p.objects.len(),
            p.course.passes.len()
        ));
    }
    let folder = || a.workspace.clone().map_or_else(default_folder, Ok);
    let open = || Workspace::open(&folder()?);
    let base = || {
        a.base
            .ok_or_else(|| usage("--base N : révision de départ obligatoire"))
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
                // Un ajout n'a pas d'objet d'origine.
                let print = o.fingerprint.as_deref().unwrap_or("-");
                format!("{}\t{print}\t{x} {y} {z}\n", o.key)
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
            for c in &made.build.conflicts {
                eprintln!(
                    "retouche {} non appliquée : {} : {}",
                    c.id, c.target, c.reason
                );
            }
            format!("{}\t{}\n", made.build.id, made.dir.display())
        }
        ["publish", id, version] => {
            let build = a.build.as_deref();
            let build = build.ok_or_else(|| usage("--build B : résultat de generate"))?;
            let extension = a.extension.as_deref();
            let dir = open()?.publish(id, build, version, extension)?;
            format!("{}\n", dir.display())
        }
        ["mcp"] => mcp::serve(&folder()?, a.limits).map(|()| String::new())?,
        // Lancée par `mcp`, pour un seul appel.
        ["mcp-appel", tool] => mcp::one_call(tool, folder()?, a.limits)?,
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

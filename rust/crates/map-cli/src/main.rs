//! Commande `drone-map`.
mod drones;
mod mcp;
mod module;
mod tools;
mod workspace;

use drone_params::DroneParams;
use map_core::Quality;
use map_format::{Package, Status, is_version};
use std::io::{ErrorKind, Read, Write};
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
  discard ID --base N                met la carte à la corbeille, sans rien effacer
  restore ID --base N [--numero K]   reprend la dernière carte jetée sous ce nom, ou celle-là
  trash                              cartes à la corbeille : nom, numéro, dernière révision
  engine-update ID --base N          passe la carte au générateur installé
  generate ID [--rev N] [--apercu]   affiche l'identifiant et le dossier de la carte générée
  check ID --drone DRONE [--rev N]
                                     contrôle le parcours pour ce drone et affiche le
                                     rapport ; en échec si le parcours est refusé
  render ID SORTIE.png --drone DRONE [--rev N]
                                     dessine le plan, une coupe et deux vues, avec le tracé et les
                                     problèmes
  publish ID VERSION --build B [--drone DRONE] [--extension E]
                                     publie la dernière révision, déjà générée en version finale ;
                                     contrôlée pour ce drone, sinon marquée « non contrôlée » ;
                                     pour l'extension E, sinon pour cette machine (local)
  verify DOSSIER                     contrôle un paquet
  trace ID DOSSIER --drone DRONE [--rev N]
                                     écrit à côté d'un paquet publié le tracé que suivront les
                                     drones pilotés par l'ordinateur, pour ce drone seulement
  module add VISUEL.glb --proxy PROXY.glb --licence L --source ADRESSE [--auteur NOM]
                                     range un modèle 3D et sa collision, à 5 cm près au plus ;
                                     L : CC0-1.0, CC-BY-4.0, MIT ou Apache-2.0
  module list                        modèles rangés
  mcp [--delai S] [--memoire MIO]    serveur pour un agent IA, par l'entrée et la sortie standard ;
                                     limites d'un appel : 600 s et 8192 Mio au départ

  DRONE                  5inch-6s, reference-5inch-6s, whoop-65-1s, ou une fiche physics.toml
  FICHIER                16 Mio au plus ; - pour l'entrée standard
  --workspace DOSSIER    ~/.local/share/drone-simul ; refusé dans un dépôt git relié à un serveur
  --motif TEXTE          raison de la modification, notée dans le journal

Exemple :
  drone-map create ma-carte
  drone-map get ma-carte > carte.json        puis modifier carte.json
  drone-map put ma-carte carte.json --base 1
  drone-map generate ma-carte                affiche B
  drone-map publish ma-carte 1.0.0 --build B

Un refus s'écrit « CODE : explication » sur la sortie d'erreur, avec le code de retour 1 :
  USAGE              commande mal écrite
  IO                 fichier ou dossier illisible, disque plein
  INVALID_OP         valeur refusée, avec sa place dans le document
  LIMIT_EXCEEDED     carte ou fichier trop gros
  NOT_FOUND          carte ou révision absente
  REV_CONFLICT       carte modifiée entre-temps : relire la dernière révision
  BUSY               carte occupée par un autre programme : réessayer
  UNSAFE_FOLDER      lien, ou dossier qui pourrait être publié
  ENGINE_MISMATCH    autre générateur : engine-update
  TOO_DENSE          trop d'objets au même endroit
  ID_COLLISION       deux objets de même identifiant : en renommer un
  NOT_FINAL          aperçu : generate sans --apercu
  STALE_BUILD        la carte a changé : generate de nouveau
  OVERRIDE_CONFLICT  retouche dont l'objet a changé
  LOCKED             élément verrouillé : le déverrouiller d'abord
  VALIDATION_FAILED  parcours refusé par le contrôle : voir check
  VERSION_EXISTS     numéro déjà publié avec un autre contenu
  BAD_PACKAGE        paquet abîmé ou incohérent";

/// Un document valable, avec toutes ses listes pleines, approche 8 Mio [Mesuré : 7,75].
const MAX_DOCUMENT: u64 = 16 << 20;
/// Limite d'une erreur dans la conception.
const MAX_MESSAGE: usize = 4_000;

#[derive(Default)]
struct Args {
    /// Options données, dans l'ordre.
    options: Vec<String>,
    words: Vec<String>,
    rev: Option<u32>,
    base: Option<u32>,
    number: Option<u32>,
    build: Option<String>,
    extension: Option<String>,
    drone: Option<PathBuf>,
    proxy: Option<String>,
    licence: Option<String>,
    source: Option<String>,
    author: Option<String>,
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
        if word == "--help" || word == "-h" {
            a.words = vec!["help".into()];
            a.options.clear();
            return Ok(a);
        }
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
            "--numero" => a.number = Some(number()?),
            "--build" => a.build = Some(value),
            "--extension" => a.extension = Some(value),
            "--proxy" => a.proxy = Some(value),
            "--licence" => a.licence = Some(value),
            "--source" => a.source = Some(value),
            "--auteur" => a.author = Some(value),
            "--drone" => a.drone = Some(value.into()),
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
    String::from_utf8(bytes(path, MAX_DOCUMENT)?)
        .map_err(|e| Refusal::new("INVALID_OP", format!("{path} : texte UTF-8 attendu : {e}")))
}

fn bytes(path: &str, max: u64) -> Result<Vec<u8>, Refusal> {
    let io = |e| Refusal::new("IO", format!("{path} : {e}"));
    let input: Box<dyn Read> = if path == "-" {
        Box::new(std::io::stdin())
    } else {
        // Avant d'ouvrir : un tube attendrait son autre bout.
        if !std::fs::metadata(path).map_err(io)?.is_file() {
            let message = format!("{path} : fichier ordinaire attendu, ou - pour un tube");
            return Err(Refusal::new("INVALID_OP", message));
        }
        Box::new(std::fs::File::open(path).map_err(io)?)
    };
    let mut bytes = vec![];
    // Un octet de plus que permis, sans jamais lire le reste.
    let mut input = input.take(max + 1);
    input.read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 > max {
        let message = format!("{path} : plus de {} Mio", max >> 20);
        return Err(Refusal::new("LIMIT_EXCEEDED", message));
    }
    Ok(bytes)
}

/// Texte venu d'un document ou d'un paquet : court, et sans effet sur le terminal.
fn shown(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let next = if c.is_control() && c != '\n' {
            c.escape_unicode().to_string()
        } else {
            c.into()
        };
        // Tout caractère ajouté compte pour un octet au moins.
        if out.len() + next.len() > MAX_MESSAGE - '…'.len_utf8() {
            return out + "…";
        }
        out += &next;
    }
    out
}

/// Drone livré, par son nom, ou fiche dans un fichier.
fn drone(path: &Path) -> Result<DroneParams, Refusal> {
    if let Some(known) = path.to_str().and_then(drones::known) {
        return known;
    }
    let bad = |e: String| Refusal::new("INVALID_OP", format!("{} : {e}", path.display()));
    DroneParams::from_toml(&text(&path.to_string_lossy())?).map_err(|e| bad(e.to_string()))
}

/// Une option ignorée en silence ferait croire qu'elle a servi.
fn check_options(a: &Args) -> Result<(), Refusal> {
    let command = a.words.first().map_or("", String::as_str);
    let allowed: &[_] = match command {
        "create" => &["--motif"],
        "get" | "objects" => &["--rev"],
        "put" | "engine-update" => &["--base", "--motif"],
        "discard" => &["--base"],
        "restore" => &["--base", "--numero"],
        "generate" => &["--rev", "--apercu"],
        "check" | "render" | "trace" => &["--rev", "--drone"],
        "publish" => &["--build", "--extension", "--drone"],
        "module" if a.words.get(1).is_some_and(|w| w == "add") => {
            &["--proxy", "--licence", "--source", "--auteur"]
        }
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
        // Aucune empreinte ne protège le numéro : `publish` le met aussi dans le nom du dossier.
        // Chemin réel : `.` ou un lien cacheraient ce nom.
        let real = std::fs::canonicalize(dir);
        let real = real.map_err(|e| Refusal::new("IO", format!("{dir} : {e}")))?;
        let folder = real.file_stem().unwrap_or_default();
        let folder = folder.to_string_lossy();
        if is_version(&folder) && folder != version {
            let message = format!("le dossier dit {folder}, le paquet dit {version}");
            return Err(Refusal::new("BAD_PACKAGE", message));
        }
        return Ok(shown(&format!(
            "{} {version} : paquet intact, {} objets, {} passages par tour, {}\n",
            p.origin.content_id,
            p.objects.len(),
            p.course.passes.len(),
            status(&p)
        )));
    }
    let folder = || a.workspace.clone().map_or_else(default_folder, Ok);
    let open = || Workspace::open(&folder()?);
    let base = || {
        a.base
            .ok_or_else(|| usage("--base N : révision de départ obligatoire"))
    };
    let wanted = || {
        let missing = || usage("--drone DRONE : obligatoire");
        drone(a.drone.as_deref().ok_or_else(missing)?)
    };
    Ok(match words[..] {
        ["create", id] => format!("{}\n", open()?.create(id, None, &a.why)?),
        ["create", id, file] => format!("{}\n", open()?.create(id, Some(&text(file)?), &a.why)?),
        ["list"] => {
            let (mut lines, mut unreadable) = (String::new(), None);
            for (id, rev) in open()?.list()? {
                match rev {
                    Ok(rev) => lines += &format!("{id}\t{rev}\n"),
                    Err(e) => {
                        // La dernière s'affiche à la fin, avec le code de retour 1.
                        if let Some(before) = unreadable.replace(e) {
                            warn(&before.to_string());
                        }
                    }
                }
            }
            if let Some(e) = unreadable {
                print(&lines)?;
                return Err(e);
            }
            lines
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
        ["discard", id] => {
            open()?.discard(id, base()?)?;
            format!("{id} : à la corbeille, reprise par restore\n")
        }
        ["restore", id] => {
            open()?.restore(id, a.number, base()?)?;
            format!("{id} : repris\n")
        }
        ["trash"] => {
            let line = |d: &doc_store::Discarded| format!("{}\t{}\t{}\n", d.id, d.number, d.rev);
            open()?.discarded()?.iter().map(line).collect()
        }
        ["engine-update", id] => format!("{}\n", open()?.engine_update(id, base()?, &a.why)?),
        ["generate", id] => {
            let quality = if a.preview {
                Quality::Preview
            } else {
                Quality::Final
            };
            let made = open()?.generate(id, a.rev, quality)?;
            for c in &made.build.conflicts {
                let (id, target, reason) = (&c.id, &c.target, c.reason);
                warn(&format!(
                    "retouche {id} non appliquée : {target} : {reason}"
                ));
            }
            warn("parcours non contrôlé : voir drone-map check");
            format!("{}\t{}\n", made.build.id, made.dir.display())
        }
        ["check", id] => {
            let report = open()?.check(id, a.rev, &wanted()?)?.3.report;
            let text = serde_json::to_string_pretty(&report);
            let text = text.map_err(|e| Refusal::new("IO", e.to_string()))?;
            if !report.passed() {
                // Le rapport d'abord : l'échec ne doit pas le cacher.
                print(&format!("{text}\n"))?;
                return Err(Refusal::new("VALIDATION_FAILED", report.verdict()));
            }
            format!("{text}\n")
        }
        ["render", id, file] => {
            let image = open()?.render(id, a.rev, &wanted()?)?.3;
            std::fs::write(file, image).map_err(|e| Refusal::new("IO", format!("{file} : {e}")))?;
            format!("{file}\n")
        }
        ["publish", id, version] => {
            let build = a.build.as_deref();
            let build = build.ok_or_else(|| usage("--build B : résultat de generate"))?;
            let extension = a.extension.as_deref();
            let drone = a.drone.as_deref().map(drone).transpose()?;
            let dir = open()?.publish(id, build, version, extension, drone.as_ref())?;
            warn(&status(&Package::read(&dir)?));
            format!("{}\n", dir.display())
        }
        ["trace", id, dir] => {
            let path = open()?.trace(id, a.rev, Path::new(dir), &wanted()?)?;
            format!("{}\n", path.display())
        }
        ["mcp"] => mcp::serve(&folder()?, a.limits).map(|()| String::new())?,
        ["module", "add", visual] => {
            let given = |value: &Option<String>, name: &str| {
                let missing = || usage(format!("{name} : obligatoire"));
                value.clone().ok_or_else(missing)
            };
            let rights = module::Rights {
                licence: given(&a.licence, "--licence")?,
                source: given(&a.source, "--source")?,
                author: a.author.clone(),
            };
            let proxy = given(&a.proxy, "--proxy")?;
            let read = |path: &str| bytes(path, module::MAX_FILE);
            let (visual, proxy) = (read(visual)?, read(&proxy)?);
            let folder = open()?.modules()?;
            let id = module::store(&folder, &visual, &proxy, rights, module::measured)?;
            format!("{id}\n")
        }
        ["module", "list"] => {
            let line = |(id, s): (String, module::Sheet)| {
                let (n, r) = (s.proxy_triangles, s.rights);
                shown(&format!(
                    "{id}\t{}\t{n} triangles\t{}\n",
                    r.licence, r.source
                ))
            };
            module::list(&open()?.modules()?)?
                .into_iter()
                .map(line)
                .collect()
        }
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

/// Sans `eprintln!`, qui panique si la sortie d'erreur est fermée.
fn warn(message: &str) {
    let _ = writeln!(std::io::stderr(), "{}", shown(message));
}

fn print(text: &str) -> Result<(), Refusal> {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        // Le lecteur a fini, comme dans `drone-map objects a | head`.
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
        other => other.map_err(|e| Refusal::new("IO", format!("sortie : {e}"))),
    }
}

fn main() -> ExitCode {
    let word = |w: std::ffi::OsString| {
        w.into_string()
            .map_err(|w| usage(format!("{} : texte mal codé", w.display())))
    };
    let words = std::env::args_os().skip(1).map(word);
    let words = words.collect::<Result<Vec<_>, _>>();
    let done = words
        .and_then(|w| args(w.into_iter()))
        .and_then(|a| run(&a));
    match done.and_then(|text| print(&text)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            warn(&e.to_string());
            ExitCode::FAILURE
        }
    }
}

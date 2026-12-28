//! Commande `drone-hangar`.
mod bench;
mod built;
mod catalog;
mod flight;
mod mcp;
mod tools;
mod workspace;

use drone_spec::{Kind, Quantity, Src};
use std::fmt::{self, Write as _};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use workspace::{Change, Report, Workspace};

const HELP: &str = "\
drone-hangar <commande>

  parts [--kind GENRE]               pièces, avec la provenance de chaque valeur
  list                               drones composés et dernière révision
  create ID --from MODELE            nouveau drone ; modèle : generic-5in
  edit ID --base-rev N EMPLACEMENT=PIECE…
                                     change toutes ces pièces, ou aucune, si N est toujours la
                                     dernière révision ; motor et prop : les quatre à la fois
       --dry-run                     montre le résultat sans rien écrire
  report ID [--rev N]                masse, équilibre, poussée, autonomie et contrôles,
                                     avec leur provenance
  compare A B                        écarts entre deux drones, de A vers B
  build ID                           écrit built/ID : physics.toml, betaflight.txt, report.json ;
                                     refusé si un contrôle échoue, l'ancien dossier reste alors
  validate ID [--headless PROGRAMME] produit, puis vole avec Betaflight, depuis la racine du dépôt ;
                                     programme : drone-headless, à côté de celui-ci
  publish ID VERSION --base-rev N    copie dans published/ID/VERSION ce qui a réussi son vol ;
                                     VERSION : trois nombres, comme 1.0.0
  mcp [--delai S] [--memoire MIO] [--headless PROGRAMME]
                                     serveur pour un agent IA, par l'entrée et la sortie standard,
                                     depuis la racine du dépôt ; limites d'un appel : 600 s, 8192 Mio
  bench                              rejoue les bancs publiés, pris dans les pièces de cette machine

  --json                 sortie pour un programme
  --workspace DOSSIER    ~/.local/share/drone-simul ; refusé dans un dépôt git relié à un serveur
                         pièces de cette machine : DOSSIER/catalog/*.toml

Exemple :
  drone-hangar create essai --from generic-5in
  drone-hangar report essai

Code de retour : 0 réussi, 1 refusé ou écart trop grand, 2 commande mal écrite, 3 aucun banc publié.";

/// Raison d'un échec.
#[derive(Debug)]
pub enum Refusal {
    /// Commande mal écrite, code 2.
    Usage(String),
    /// Code 1.
    Refused(String),
    /// Code 1, avec un code stable pour les programmes.
    Coded {
        code: &'static str,
        path: String,
        message: String,
    },
}

impl Refusal {
    pub fn coded(code: &'static str, path: &str, message: impl Into<String>) -> Self {
        Self::Coded {
            code,
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Usage(m) | Self::Refused(m) | Self::Coded { message: m, .. }) = self;
        f.write_str(m)
    }
}

impl From<doc_store::StoreError> for Refusal {
    fn from(e: doc_store::StoreError) -> Self {
        use doc_store::StoreError as E;
        let code = match e {
            E::BadId(_) | E::Exists(_) => "INVALID_OP",
            E::NotFound(_) => "NOT_FOUND",
            E::Conflict { .. } => "REV_CONFLICT",
            E::Busy => "BUSY",
            E::Unsafe(_) | E::Published(_) => "UNSAFE_FOLDER",
            E::Io(..) => "IO",
        };
        Self::coded(code, "", e.to_string())
    }
}

macro_rules! refused_from {
    ($($error:ty),*) => {$(
        impl From<$error> for Refusal {
            fn from(e: $error) -> Self {
                Self::Refused(e.to_string())
            }
        }
    )*};
}
refused_from!(
    drone_calc::CalcError,
    drone_spec::SpecError,
    serde_json::Error
);

fn usage(message: impl Into<String>) -> Refusal {
    Refusal::Usage(message.into())
}

#[derive(Default)]
struct Args {
    /// Options données, dans l'ordre.
    options: Vec<String>,
    words: Vec<String>,
    kind: Option<Kind>,
    from: Option<String>,
    rev: Option<u32>,
    base_rev: Option<u32>,
    workspace: Option<PathBuf>,
    headless: Option<PathBuf>,
    limits: mcp_stdio::Limits,
    json: bool,
    dry_run: bool,
}

fn args(mut list: impl Iterator<Item = String>) -> Result<Args, Refusal> {
    let mut a = Args::default();
    while let Some(word) = list.next() {
        match word.as_str() {
            "--help" | "-h" => {
                return Ok(Args {
                    words: vec!["help".into()],
                    ..Args::default()
                });
            }
            "--json" => a.json = true,
            "--dry-run" => a.dry_run = true,
            option if option.starts_with("--") => {
                let missing = || usage(format!("{word} : valeur absente"));
                let value = list.next().ok_or_else(missing)?;
                let number = || {
                    let bad = |_| usage(format!("{word} : nombre entier attendu"));
                    value.parse().map_err(bad)
                };
                match option {
                    "--kind" => {
                        let names = Kind::ALL.map(Kind::name).join(", ");
                        let bad = || usage(format!("--kind : un genre parmi {names}"));
                        a.kind = Some(Kind::from_name(&value).ok_or_else(bad)?);
                    }
                    "--from" => a.from = Some(value),
                    "--rev" => a.rev = Some(number()?),
                    "--base-rev" => a.base_rev = Some(number()?),
                    "--delai" => a.limits.seconds = u64::from(number()?.max(1)),
                    "--memoire" => a.limits.memory_mib = u64::from(number()?.max(1)),
                    "--headless" => a.headless = Some(value.into()),
                    "--workspace" => a.workspace = Some(value.into()),
                    _ => return Err(usage(format!("option inconnue : {word}"))),
                }
            }
            _ => {
                a.words.push(word);
                continue;
            }
        }
        a.options.push(word);
    }
    Ok(a)
}

/// Une option ignorée en silence ferait croire qu'elle a servi.
fn check_options(a: &Args) -> Result<(), Refusal> {
    let command = a.words.first().map_or("", String::as_str);
    let allowed: &[_] = match command {
        "parts" => &["--kind"],
        "create" => &["--from"],
        "edit" => &["--base-rev", "--dry-run"],
        "report" => &["--rev"],
        "validate" => &["--headless"],
        "publish" => &["--base-rev"],
        "mcp" | "mcp-appel" => &["--delai", "--memoire", "--headless"],
        _ => &[],
    };
    let common = ["--json", "--workspace"];
    let useless = |o: &&String| !common.contains(&o.as_str()) && !allowed.contains(&o.as_str());
    match a.options.iter().find(useless) {
        Some(o) => Err(usage(format!("{o} : sans effet avec {command:?}"))),
        None => Ok(()),
    }
}

fn default_folder() -> Result<PathBuf, Refusal> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data = set("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.or_else(|| set("HOME").map(|h| Path::new(&h).join(".local/share")));
    let data = data.ok_or_else(|| usage("--workspace : obligatoire, aucun dossier personnel"))?;
    Ok(data.join("drone-simul"))
}

/// Rend le texte à afficher et le code de retour.
fn run(a: &Args) -> Result<(String, u8), Refusal> {
    check_options(a)?;
    if a.words != ["bench"] {
        return Ok((answer(a)?, 0));
    }
    let results = bench::run(&open(a)?.catalog.parts())?;
    let text = if a.json {
        json(&results)?
    } else {
        results.text()
    };
    Ok((text, results.code()))
}

fn open(a: &Args) -> Result<Workspace, Refusal> {
    let w = Workspace::open(&a.workspace.clone().map_or_else(default_folder, Ok)?)?;
    for broken in w.catalog.warnings() {
        let text = content_id::visible(broken);
        let _ = writeln!(std::io::stderr(), "Pièce ignorée : {text}");
    }
    Ok(w)
}

fn answer(a: &Args) -> Result<String, Refusal> {
    let words: Vec<_> = a.words.iter().map(String::as_str).collect();
    if let ["help"] = words[..] {
        return Ok(HELP.into());
    }
    let open = || open(a);
    match words[..] {
        ["parts"] => {
            let w = open()?;
            let wanted = |e: &&catalog::Entry| a.kind.is_none_or(|k| k == e.part.kind);
            let entries: Vec<_> = w.catalog.entries().filter(wanted).collect();
            if a.json {
                let line = |e: &&catalog::Entry| serde_json::json!({ "part": e.part, "local": e.file.is_some() });
                return json(&entries.iter().map(line).collect::<Vec<_>>());
            }
            let mut out = String::new();
            for e in entries {
                let place = if e.file.is_some() {
                    "cette machine"
                } else {
                    "programme"
                };
                let _ = writeln!(out, "{}  ({place})", e.part.id);
                for (name, v) in &e.part.params {
                    let source = v
                        .source
                        .as_ref()
                        .map_or(String::new(), |s| format!(", {s}"));
                    let label = label(v.src, Some(v.sigma));
                    let _ = writeln!(out, "  {name:<14} {:<10} {label}{source}", v.v);
                }
            }
            Ok(out)
        }
        ["list"] => {
            let all = open()?.list()?;
            if a.json {
                return json(&all);
            }
            let line = |d: &workspace::Listed| match (&d.rev, &d.name, &d.error) {
                (Some(rev), Some(name), _) => format!("{}  {rev}  {name}\n", d.id),
                (.., e) => format!("{}  illisible : {}\n", d.id, e.as_deref().unwrap_or("?")),
            };
            Ok(all.iter().map(line).collect())
        }
        ["create", id] => {
            let from = a.from.as_deref();
            let from = from.ok_or_else(|| usage("--from MODELE : obligatoire"))?;
            let rev = open()?.create(id, from, &format!("create --from {from}"))?;
            if a.json {
                return json(&serde_json::json!({ "id": id, "rev": rev }));
            }
            Ok(format!("{id} : révision {rev}\n"))
        }
        ["edit", id, ref changes @ ..] if !changes.is_empty() => {
            let base = a.base_rev;
            let base = base.ok_or_else(|| usage("--base-rev N : obligatoire"))?;
            let mut list = vec![];
            for c in changes {
                let bad = || usage(format!("« {c} » : EMPLACEMENT=PIECE attendu"));
                let (slot, part) = c.split_once('=').ok_or_else(bad)?;
                list.push(Change {
                    slot: slot.into(),
                    part: Some(part.into()),
                    ..Change::default()
                });
            }
            let why = format!("edit {}", changes.join(" "));
            let why: String = why.chars().take(workspace::MAX_WHY).collect();
            show(&open()?.edit(id, base, &list, &why, a.dry_run)?, a.json)
        }
        ["report", id] => show(&open()?.report(id, a.rev)?, a.json),
        ["build", id] => written(&open()?.build(id)?, a.json),
        ["validate", id] => {
            let flown = open()?.validate(id, &headless(a)?)?;
            // Le déroulé du vol ne se mélange pas au résultat.
            for line in &flown.lines {
                let _ = writeln!(std::io::stderr(), "{}", content_id::visible(line));
            }
            if !flown.reasons.is_empty() {
                let why = flown.reasons.join(" ; ");
                return Err(Refusal::Refused(format!("vol automatique : {why}")));
            }
            written(&flown.dir, a.json)
        }
        ["publish", id, version] => {
            let base = a.base_rev;
            let base = base.ok_or_else(|| usage("--base-rev N : obligatoire"))?;
            written(&open()?.publish(id, base, version)?, a.json)
        }
        ["mcp"] => mcp::serve(&open()?, &headless(a)?, a.limits).map(|()| String::new()),
        // Lancée par `mcp`, pour un seul appel.
        ["mcp-appel", tool] => mcp::one_call(tool, || Ok((open()?, headless(a)?)), a.limits),
        ["compare", one, two] => {
            let w = open()?;
            compare(&w.report(one, None)?, &w.report(two, None)?, a.json)
        }
        _ => Err(usage("commande inconnue ou incomplète : voir --help")),
    }
}

/// Programme de vol : celui donné, ou `drone-headless` à côté de celui-ci.
fn headless(a: &Args) -> Result<PathBuf, Refusal> {
    let beside = || Ok(std::env::current_exe()?.with_file_name("drone-headless"));
    let found = a.headless.clone().map_or_else(beside, Ok);
    found.map_err(|e: std::io::Error| Refusal::Refused(e.to_string()))
}

fn written(dir: &Path, as_json: bool) -> Result<String, Refusal> {
    if as_json {
        return json(&serde_json::json!({ "written": dir }));
    }
    Ok(format!("écrit : {}\n", dir.display()))
}

fn json(value: &impl serde::Serialize) -> Result<String, Refusal> {
    Ok(serde_json::to_string_pretty(value)? + "\n")
}

fn label(src: Src, sigma: Option<f64>) -> String {
    let error = sigma.map_or(String::new(), |s| format!(", ± {:.0} %", s * 100.0));
    format!("[{}{error}]", src.name())
}

fn show(r: &Report, as_json: bool) -> Result<String, Refusal> {
    if as_json {
        return json(r);
    }
    let mut out = String::new();
    let rev = match r.rev {
        0 => "essai à blanc, rien n'est écrit".into(),
        n => format!("révision {n}"),
    };
    let _ = writeln!(
        out,
        "{} ({}), {rev}. NON CALÉ : aucun vol réel ne le confirme.{}",
        r.name,
        r.id,
        if r.flown() {
            " Vol simulé réussi : fabrication vérifiée, pas le réalisme."
        } else {
            ""
        }
    );
    let mut grams = |name: &str, part: &str, q: &Quantity| {
        let label = label(q.src, Some(q.sigma));
        let _ = writeln!(
            out,
            "  {name:<18} {part:<28} {:>7.1} g  {label}",
            q.v * 1000.0
        );
    };
    for l in &r.parts {
        grams(&l.slot, &l.part, &l.mass_kg);
    }
    if let Some(misc) = &r.misc_kg {
        grams("câbles et divers", "", misc);
    }
    grams("MASSE", "", &r.mass_kg);
    let cg = r.cg_m.v.map(|v| format!("{:.1}", v * 1000.0)).join(" ; ");
    let _ = writeln!(
        out,
        "  centre de gravité  {cg} mm (avant, gauche, haut), depuis le châssis  {}",
        label(r.cg_m.src, r.cg_m.sigma)
    );
    let i = &r.inertia_kg_m2;
    let diagonal: Vec<_> = (0..3).map(|k| format!("{:.3e}", i.v[k][k])).collect();
    let _ = writeln!(
        out,
        "  inertie            {} kg·m² (roulis, tangage, lacet)  {}",
        diagonal.join(" ; "),
        label(i.src, i.sigma)
    );
    match (&r.flight, &r.no_flight) {
        (Some(f), _) => out += &f.text(),
        (None, why) => {
            let why = why.as_deref().unwrap_or("?");
            let _ = writeln!(out, "  REFUS  vol non calculable : {why}");
        }
    }
    Ok(out)
}

fn compare(a: &Report, b: &Report, as_json: bool) -> Result<String, Refusal> {
    let gap = workspace::gap(a, b);
    if as_json {
        return json(&serde_json::json!({ "a": a, "b": b, "difference": gap }));
    }
    let mut out = format!("De {} à {} {}\n", a.id, b.id, label(gap.src, None));
    for change in gap.parts {
        let name = |p: Option<String>| p.unwrap_or_else(|| "rien".into());
        let (one, two) = (name(change.a), name(change.b));
        let _ = writeln!(out, "  {} : {one} -> {two}", change.slot);
    }
    let cg = gap.cg_m.map(|v| format!("{:+.1}", v * 1000.0)).join(" ; ");
    let inertia = gap.inertia_ratio.map(|v| format!("{:+.1} %", v * 100.0));
    let _ = writeln!(out, "  masse {:+.1} g", gap.mass_kg * 1000.0);
    let _ = writeln!(out, "  centre de gravité {cg} mm (avant, gauche, haut)");
    let _ = writeln!(
        out,
        "  inertie {} (roulis, tangage, lacet)",
        inertia.join(" ; ")
    );
    Ok(out)
}

fn main() -> ExitCode {
    match args(std::env::args().skip(1)).and_then(|a| run(&a)) {
        Ok((text, code)) => {
            let text = content_id::visible(text.trim_end());
            // Un lecteur parti trop tôt, comme `head`, n'est pas un refus.
            let _ = writeln!(std::io::stdout(), "{text}");
            ExitCode::from(code)
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "{}", content_id::visible(&e.to_string()));
            ExitCode::from(if matches!(e, Refusal::Usage(_)) { 2 } else { 1 })
        }
    }
}

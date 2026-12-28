//! Serveur MCP, par l'entrée et la sortie standard seulement.
//!
//! Chaque appel d'outil tourne dans un autre exemplaire du programme : l'arrêter règle d'un coup
//! l'annulation, le délai, la mémoire et les plantages. Un outil écrit tout ou rien, donc l'arrêt
//! est sans danger à tout moment.
use nix::sys::{prctl, resource, signal::Signal};
use rmcp::model::*;
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{ErrorData, ServerHandler, ServiceExt};
use schemars::Schema;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::Semaphore;

/// Une demande entière. Un lot de 100 opérations tient dans quelques dizaines de Kio.
const MAX_REQUEST: usize = 1024 * 1024;
/// Réponse d'un outil. Au-delà, c'est une erreur du programme.
const MAX_ANSWER: u64 = 16 * 1024 * 1024;
/// Appels en cours, puis en attente. Supposés.
const RUNNING: usize = 4;
const WAITING: usize = 32;

/// Taille du journal des appels avant d'en ouvrir un autre ; un seul ancien est gardé.
const MAX_CALLS: u64 = 10 * 1024 * 1024;
/// Champ d'une réponse que le serveur retire pour envoyer une vraie image PNG.
pub const IMAGE: &str = "image_png";
/// Numéro du serveur, donné au programme d'un appel.
const PARENT: &str = "MCP_PARENT";

pub struct ToolInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub schema: Schema,
}

/// Texte servi tel quel.
pub struct Page {
    pub uri: &'static str,
    pub title: &'static str,
    pub mime: &'static str,
    pub text: String,
}

pub struct Service {
    pub name: &'static str,
    /// Celle du programme, pas de cette crate.
    pub version: &'static str,
    pub instructions: &'static str,
    pub tools: Vec<ToolInfo>,
    pub pages: Vec<Page>,
    /// Arguments du programme d'un appel, après `mcp-appel OUTIL --memoire N`.
    pub arguments: Vec<OsString>,
    /// Dossier où noter les appels.
    pub journal: PathBuf,
    /// Nom, dans le journal, de ce que vise un appel, et arguments qui le donnent.
    pub subject: (&'static str, [&'static str; 2]),
    /// Met en forme un refus du serveur : code, message.
    pub refusal: fn(&'static str, &str) -> Value,
}

/// Limites d'un appel.
#[derive(Clone, Copy)]
pub struct Limits {
    pub seconds: u64,
    pub memory_mib: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            seconds: 600,
            memory_mib: 8 * 1024,
        }
    }
}

struct Server {
    service: Service,
    limits: Limits,
    running: Semaphore,
    accepted: Semaphore,
}

/// Sert jusqu'à la fermeture de l'entrée.
pub fn serve(service: Service, limits: Limits) -> Result<(), String> {
    let server = Server {
        service,
        limits,
        running: Semaphore::new(RUNNING),
        accepted: Semaphore::new(RUNNING + WAITING),
    };
    let failed = |e: &dyn std::fmt::Display| e.to_string();
    // Un seul fil : le noyau arrête un sous-programme à la mort du fil qui l'a lancé.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| failed(&e))?;
    let done = runtime.block_on(async {
        let (read, write) = (tokio::io::stdin(), tokio::io::stdout());
        let transport = AsyncRwTransport::new(read, write).with_max_line_length(MAX_REQUEST);
        let service = server.serve(transport).await.map_err(|e| failed(&e))?;
        service.waiting().await.map(drop).map_err(|e| failed(&e))
    });
    // L'entrée peut rester ouverte : ne pas attendre le fil qui la lit.
    runtime.shutdown_background();
    done
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new(self.service.name, self.service.version))
            .with_instructions(self.service.instructions)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = self.service.tools.iter().map(|t| {
            let mut schema = t.schema.clone().to_value();
            let fields = schema.as_object_mut().map(std::mem::take);
            let hints = ToolAnnotations::new()
                .read_only(t.read_only)
                .destructive(false)
                .open_world(false);
            Tool::new(t.name, t.description, Arc::new(fields.unwrap_or_default()))
                .with_annotations(hints)
        });
        Ok(ListToolsResult::with_all_items(tools.collect()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(tool) = self.service.tools.iter().find(|t| t.name == request.name) else {
            return Err(ErrorData::invalid_params("outil inconnu", None));
        };
        let start = Instant::now();
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let answer = self.run(tool.name, &arguments, &context).await;
        let (subject, fields) = self.service.subject;
        let call = json!({
            "tool": tool.name,
            subject: name_of(&arguments, fields),
            "ms": start.elapsed().as_millis() as u64,
            "rev": answer.as_ref().ok().map(|v| &v["rev"]),
            "code": answer.as_ref().err().map(|e| &e["code"]),
        });
        note(&self.service.journal, &call);
        Ok(match answer {
            Ok(mut value) => {
                let image = value.as_object_mut().and_then(|v| v.remove(IMAGE));
                let mut result = CallToolResult::structured(value);
                if let Some(Value::String(data)) = image {
                    let image = ContentBlock::image(data, "image/png");
                    result.content.push(image);
                }
                result
            }
            Err(error) => CallToolResult::structured_error(json!({ "error": error })),
        }
        .into())
    }

    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let pages = self.service.pages.iter();
        let pages = pages.map(|p| Resource::new(p.uri, p.title).with_mime_type(p.mime));
        Ok(ListResourcesResult::with_all_items(pages.collect()))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let known = self.service.pages.iter().find(|p| p.uri == request.uri);
        let unknown = || ErrorData::resource_not_found("ressource inconnue", None);
        let text = known.ok_or_else(unknown)?.text.clone();
        let contents = ResourceContents::text(text, request.uri);
        Ok(ReadResourceResult::new(vec![contents]).into())
    }
}

/// Dit que le calcul continue, si le client le demande : il pourrait sinon le croire bloqué.
async fn beat(context: &RequestContext<RoleServer>) {
    let Some(token) = context.meta.get_progress_token() else {
        return std::future::pending().await;
    };
    for step in 1..=u32::MAX {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let progress = ProgressNotificationParam::new(token.clone(), f64::from(step));
        // Client parti : la fin de session arrêtera le calcul.
        let _ = context.peer.notify_progress(progress).await;
    }
}

/// Objet visé par un appel, pour le journal.
fn name_of(arguments: &Value, fields: [&str; 2]) -> Option<String> {
    let text = fields.iter().find_map(|f| arguments[*f].as_str())?;
    Some(content_id::visible(
        &text.chars().take(80).collect::<String>(),
    ))
}

/// Note un appel. Un journal impossible à écrire ne bloque pas l'appel.
fn note(dir: &Path, call: &Value) {
    // Le dossier a pu être remplacé par un lien depuis l'ouverture.
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let path = dir.join(".appels.jsonl");
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let line = json!({ "unix_s": now.map_or(0, |d| d.as_secs()), "call": call });
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    options.custom_flags(libc::O_NOFOLLOW);
    let _ = options.open(&path).and_then(|mut f| {
        f.write_all(format!("{line}\n").as_bytes())?;
        if f.metadata()?.len() > MAX_CALLS {
            fs::rename(&path, dir.join(".appels-avant.jsonl"))?;
        }
        Ok(())
    });
}

impl Server {
    fn refusal(&self, code: &'static str, message: &str) -> Value {
        (self.service.refusal)(code, message)
    }

    async fn run(
        &self,
        tool: &str,
        arguments: &Value,
        context: &RequestContext<RoleServer>,
    ) -> Result<Value, Value> {
        let busy = |_| self.refusal("BUSY", "trop d'appels en attente");
        let _accepted = self.accepted.try_acquire().map_err(busy)?;
        let cancelled = || self.refusal("CANCELLED", "appel annulé");
        let _running = tokio::select! {
            place = self.running.acquire() => place,
            () = context.ct.cancelled() => return Err(cancelled()),
        };
        let failed = |e: std::io::Error| self.refusal("INTERNAL", &e.to_string());
        let mut child = self.spawn(tool).map_err(failed)?;
        let done = tokio::select! {
            bytes = exchange(&mut child, arguments) => bytes.map_err(failed),
            () = context.ct.cancelled() => Err(cancelled()),
            () = tokio::time::sleep(Duration::from_secs(self.limits.seconds)) => {
                let message = format!("appel arrêté après {} s", self.limits.seconds);
                Err(self.refusal("LIMIT_EXCEEDED", &message))
            }
            () = beat(context) => Err(cancelled()),
        };
        // Attend sa fin : aucun calcul ne continue une fois la réponse partie.
        child.kill().await.map_err(failed)?;
        match serde_json::from_slice::<Result<Value, Value>>(&done?) {
            Ok(answer) => answer,
            // Arrêté par le système : presque toujours une demande de mémoire refusée.
            Err(_) => {
                let max = self.limits.memory_mib;
                let message =
                    format!("calcul interrompu : plus de {max} Mio de mémoire, ou une erreur");
                Err(self.refusal("LIMIT_EXCEEDED", &message))
            }
        }
    }

    fn spawn(&self, tool: &str) -> std::io::Result<Child> {
        // Le même programme, même s'il a été recompilé entre-temps.
        Command::new("/proc/self/exe")
            .args(["mcp-appel", tool, "--memoire"])
            .arg(self.limits.memory_mib.to_string())
            .args(&self.service.arguments)
            .env(PARENT, std::process::id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
    }
}

/// Donne les arguments au sous-programme et lit sa réponse, vide s'il est mort.
async fn exchange(child: &mut Child, arguments: &Value) -> std::io::Result<Vec<u8>> {
    if let Some(mut input) = child.stdin.take() {
        // Un sous-programme mort trop tôt se voit à sa réponse vide.
        let _ = input.write_all(arguments.to_string().as_bytes()).await;
    }
    let mut bytes = vec![];
    if let Some(output) = child.stdout.take() {
        output.take(MAX_ANSWER).read_to_end(&mut bytes).await?;
    }
    Ok(bytes)
}

/// Corps du programme d'un seul appel : arguments sur l'entrée, `{"Ok": …}` ou `{"Err": …}` à
/// écrire en sortie.
pub fn one_call(
    limits: Limits,
    tool: impl FnOnce(Value) -> Result<Value, Value>,
) -> Result<String, String> {
    let system = |e: nix::errno::Errno| e.to_string();
    let bytes = limits.memory_mib * 1024 * 1024;
    resource::setrlimit(resource::Resource::RLIMIT_AS, bytes, bytes).map_err(system)?;
    // Une mémoire refusée arrête le programme : inutile d'en garder l'image sur le disque.
    resource::setrlimit(resource::Resource::RLIMIT_CORE, 0, 0).map_err(system)?;
    // Le serveur tué brutalement ne laisse pas de calcul derrière lui.
    prctl::set_pdeathsig(Signal::SIGKILL).map_err(system)?;
    let parent = std::env::var(PARENT).ok();
    if parent.is_some_and(|p| p != parent_id().to_string()) {
        return Err("serveur déjà arrêté".into());
    }
    let arguments = serde_json::from_reader(std::io::stdin().lock()).map_err(|e| e.to_string())?;
    serde_json::to_string(&tool(arguments)).map_err(|e| e.to_string())
}

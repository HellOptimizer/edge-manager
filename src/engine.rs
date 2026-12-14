//! Moteur : applique, vérifie et retire les protections contre Microsoft Edge.
//!
//! Chaque modification est mémorisée avec sa valeur d'origine (état enregistré dans
//! HKLM\SOFTWARE\EdgeManager) pour pouvoir être annulée exactement. Le format de cet état, les
//! dossiers de sauvegarde et le journal sont ceux de la version 3.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::hosts::{self, Hosts};
use crate::info;
use crate::reg::{self, Value};
use crate::state::{
    CreatedKey, HostsEntry, MARKER_HIVE, MARKER_KEY, RedirectorEntry, RegEntry, ServiceEntry, ShortcutEntry, State,
    TaskEntry,
};
use crate::win;

// ─── Configuration ──────────────────────────────────────────────────────────

pub const MODULES: [&str; 6] = ["Policies", "Block", "Shortcuts", "Tasks", "Services", "Hosts"];
pub const RECOMMENDED: [&str; 3] = ["Policies", "Block", "Shortcuts"];

/// Titre d'un module, tel qu'il apparaît dans le journal et dans l'état détaillé.
pub fn title(id: &str) -> &'static str {
    match id {
        "Policies" => "Stratégies de groupe",
        "Block" => "Blocage de l'exécution",
        "Shortcuts" => "Raccourcis",
        "Tasks" => "Tâches planifiées",
        "Services" => "Services",
        "Hosts" => "Blocage réseau (hosts)",
        "Legacy" => "Résidus de la v2",
        "Data" => "Données de navigation",
        _ => "",
    }
}

/// Description d'un module pour l'interface.
pub struct ModuleInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub note: &'static str,
    pub recommended: bool,
}

pub const MODULE_INFO: [ModuleInfo; 6] = [
    ModuleInfo {
        id: "Policies",
        name: "Stratégies de groupe",
        what: "Bloque l'installation et les mises à jour d'Edge (Stable, Beta, Dev, Canary), coupe le démarrage anticipé, l'exécution en arrière-plan, la télémétrie et les incitations à devenir navigateur par défaut.",
        note: "Méthode officielle Microsoft. WebView2 continue de recevoir ses mises à jour de sécurité.",
        recommended: true,
    },
    ModuleInfo {
        id: "Block",
        name: "Blocage de l'exécution",
        what: "Empêche msedge.exe de démarrer, quel que soit le point d'entrée\u{a0}: raccourci, recherche Windows, widgets, liens «\u{a0}microsoft-edge:\u{a0}».",
        note: "Avec la redirection intelligente, ces liens s'ouvrent dans votre navigateur par défaut.",
        recommended: true,
    },
    ModuleInfo {
        id: "Shortcuts",
        name: "Raccourcis",
        what: "Retire les raccourcis Microsoft Edge du Bureau et du menu Démarrer. Ils sont sauvegardés et remis en place lors de la restauration.",
        note: "Aucun effet sur les autres applications.",
        recommended: true,
    },
    ModuleInfo {
        id: "Tasks",
        name: "Tâches planifiées",
        what: "Désactive les tâches planifiées Microsoft Edge Update qui vérifient et réinstallent Edge.",
        note: "Suspend aussi les mises à jour automatiques de WebView2.",
        recommended: false,
    },
    ModuleInfo {
        id: "Services",
        name: "Services",
        what: "Arrête et désactive les services Microsoft Edge Update et Microsoft Edge Elevation.",
        note: "Suspend aussi les mises à jour automatiques de WebView2.",
        recommended: false,
    },
    ModuleInfo {
        id: "Hosts",
        name: "Blocage réseau",
        what: "Bloque les serveurs de mise à jour et de services d'Edge dans le fichier hosts (cache DNS vidé automatiquement).",
        note: "Microsoft Defender peut signaler une modification du fichier hosts.",
        recommended: false,
    },
];

pub fn module_info(id: &str) -> &'static ModuleInfo {
    MODULE_INFO.iter().find(|m| m.id == id).unwrap_or(&MODULE_INFO[0])
}

const CHANNELS: [(&str, &str); 4] = [
    ("Stable", "{56EB18F8-B008-4CBD-B6D2-8C97FE7E9062}"),
    ("Beta", "{2CD8A007-E189-409D-A2C8-9AF4EF3C72AA}"),
    ("Dev", "{0D50BFEC-CD6A-4F9A-964C-C7416E3ACB10}"),
    ("Canary", "{65C35B14-6C1D-4122-AC46-7148CC9D6497}"),
];
const WEBVIEW2_GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

const EDGE_UPDATE_POLICY_KEY: &str = "SOFTWARE\\Policies\\Microsoft\\EdgeUpdate";
const EDGE_POLICY_KEY: &str = "SOFTWARE\\Policies\\Microsoft\\Edge";

const EDGE_POLICIES: [(&str, u32); 11] = [
    ("StartupBoostEnabled", 0),             // Pas de démarrage anticipé à l'ouverture de session
    ("BackgroundModeEnabled", 0),           // Pas d'exécution en arrière-plan
    ("HideFirstRunExperience", 1),          // Pas d'assistant de premier lancement
    ("AutoImportAtFirstRun", 4),            // Pas d'import automatique des données des autres navigateurs
    ("DefaultBrowserSettingEnabled", 0),    // Edge ne réclame plus d'être navigateur par défaut
    ("DiagnosticData", 0),                  // Télémétrie désactivée
    ("PersonalizationReportingEnabled", 0),
    ("UserFeedbackAllowed", 0),
    ("EdgeShoppingAssistantEnabled", 0),
    ("HubsSidebarEnabled", 0),
    ("ShowMicrosoftRewards", 0),
];

const SERVICES: [&str; 3] = ["edgeupdate", "edgeupdatem", "MicrosoftEdgeElevationService"];

/// Démarrage d'origine de Windows, utilisé seulement si aucun état n'a été mémorisé.
fn service_default(name: &str) -> &'static str {
    if name == "edgeupdate" { "delayed-auto" } else { "demand" }
}

const TASK_PATTERNS: [&str; 2] = ["MicrosoftEdgeUpdate*", "*Edge*Update*"];

const IFEO_KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options";
const IFEO_KEY32: &str = "SOFTWARE\\WOW6432Node\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options";

const V2_EDGE_POLICY_NAMES: [&str; 12] = [
    "HideFirstRunExperience",
    "StartupBoostEnabled",
    "BackgroundModeEnabled",
    "EdgePreloadEnabled",
    "DefaultBrowserSettingEnabled",
    "EdgeAssetDeliveryServiceEnabled",
    "EdgeCollectionsEnabled",
    "EdgeShoppingAssistantEnabled",
    "EdgeEnhanceImagesEnabled",
    "PersonalizationReportingEnabled",
    "DiagnosticData",
    "UserFeedbackAllowed",
];
const V2_UPDATE_VALUE_NAMES: [&str; 3] = ["UpdateDefault", "InstallDefault", "AutoUpdateCheckPeriodMinutes"];
const V2_IFEO_EXECUTABLES: [&str; 4] = ["msedge.exe", "MicrosoftEdge.exe", "MicrosoftEdgeCP.exe", "MicrosoftEdgeSH.exe"];

const BROWSER_NAMES: [(&str, &str); 18] = [
    ("MSEdge", "Microsoft Edge"),
    ("ChromeHTML", "Google Chrome"),
    ("ChromeBHTML", "Google Chrome Beta"),
    ("ChromeSSHTM", "Google Chrome Canary"),
    ("ChromiumHTM", "Chromium"),
    ("BraveHTML", "Brave"),
    ("BraveBHTML", "Brave Beta"),
    ("FirefoxURL", "Mozilla Firefox"),
    ("FirefoxHTML", "Mozilla Firefox"),
    ("OperaGX", "Opera GX"),
    ("Opera", "Opera"),
    ("VivaldiHTM", "Vivaldi"),
    ("LibreWolf", "LibreWolf"),
    ("WaterfoxURL", "Waterfox"),
    ("FloorpHTML", "Floorp"),
    ("ZenHTML", "Zen Browser"),
    ("TorBrowserURL", "Tor Browser"),
    ("IE.HTTP", "Internet Explorer"),
];

const SEARCH_ENGINES: [&str; 6] = ["bing", "google", "duckduckgo", "qwant", "ecosia", "brave"];

pub fn is_search_engine(id: &str) -> bool {
    SEARCH_ENGINES.contains(&id)
}

/// Emplacements utilisés par Edge Manager sur le poste.
pub struct Paths {
    pub data_root: PathBuf,
    pub backup_root: PathBuf,
    pub log_file: PathBuf,
    pub hosts_file: PathBuf,
    pub redirector_dir: PathBuf,
    pub silent_blocker: PathBuf,
}

pub fn paths() -> &'static Paths {
    static PATHS: OnceLock<Paths> = OnceLock::new();
    PATHS.get_or_init(|| {
        let data_root = PathBuf::from(win::env("ProgramData")).join("EdgeManager");
        let program_files = match win::env("ProgramW6432") {
            p if !p.is_empty() => p,
            _ => win::env("ProgramFiles"),
        };
        let system_root = PathBuf::from(win::env("SystemRoot"));
        Paths {
            backup_root: data_root.join("Backup"),
            log_file: data_root.join("Logs").join("EdgeManager.log"),
            hosts_file: system_root.join("System32\\drivers\\etc\\hosts"),
            redirector_dir: PathBuf::from(program_files).join("Edge Manager"),
            silent_blocker: system_root.join("System32\\systray.exe"),
            data_root,
        }
    })
}

fn allowed_key(key: &str) -> bool {
    let prefixes = [
        EDGE_POLICY_KEY.to_string(),
        EDGE_UPDATE_POLICY_KEY.to_string(),
        format!("{IFEO_KEY}\\msedge.exe"),
        format!("{IFEO_KEY32}\\msedge.exe"),
    ];
    prefixes.iter().any(|p| key.eq_ignore_ascii_case(p) || starts_with_ci(key, &format!("{p}\\")))
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len() && text.is_char_boundary(prefix.len()) && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn ends_with_ci(text: &str, suffix: &str) -> bool {
    text.len() >= suffix.len()
        && text.is_char_boundary(text.len() - suffix.len())
        && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

fn ifeo_keys() -> [String; 2] {
    [format!("{IFEO_KEY}\\msedge.exe"), format!("{IFEO_KEY32}\\msedge.exe")]
}

// ─── Journal ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
    Step,
    Debug,
}

impl Level {
    pub fn tag(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Ok => "OK",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
            Level::Step => "STEP",
            Level::Debug => "DEBUG",
        }
    }
}

pub enum Event {
    Log(Level, String),
    Progress(u8, String),
}

/// Ajoute une ligne au journal commun (C:\ProgramData\EdgeManager\Logs\EdgeManager.log).
pub fn append_log(level: Level, message: &str) {
    use std::io::Write;
    let file = &paths().log_file;
    let line = format!("{} [{:<5}] {}\r\n", win::now_text(), level.tag(), message);
    let _ = (|| -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        if fs::metadata(file).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
            let mut old = file.clone().into_os_string();
            old.push(".old");
            let _ = fs::remove_file(&old);
            fs::rename(file, &old)?;
        }
        let new_file = !file.exists();
        let mut f = fs::OpenOptions::new().create(true).append(true).open(file)?;
        if new_file {
            f.write_all(&[0xEF, 0xBB, 0xBF])?;
        }
        f.write_all(line.as_bytes())
    })();
}

// ─── Résultats ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct StepResult {
    pub module: String,
    pub title: String,
    pub status: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub success: bool,
    pub exit_code: i32,
    pub results: Vec<StepResult>,
}

fn step(module: &str, status: &str, message: impl Into<String>) -> StepResult {
    StepResult { module: module.into(), title: title(module).into(), status: status.into(), message: message.into() }
}

fn outcome(results: Vec<StepResult>) -> Outcome {
    let errors = results.iter().filter(|r| r.status == "ERROR").count();
    let modules = results.iter().filter(|r| r.module != "Legacy").count();
    let exit_code = if errors == 0 {
        0
    } else if errors < modules {
        2
    } else {
        1
    };
    Outcome { success: errors == 0, exit_code, results }
}

/// Échec avant toute étape (droits insuffisants, module inconnu…).
pub fn failure(message: &str) -> Outcome {
    let code = if message.to_lowercase().contains("administrateur") { 3 } else { 1 };
    Outcome { success: false, exit_code: code, results: vec![step("Policies", "ERROR", message)] }
}

// ─── État global ────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct EdgeInfo {
    pub installed: bool,
    pub version: String,
    pub channels: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct WebView2Info {
    pub installed: bool,
    pub version: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct BrowserInfo {
    pub prog_id: String,
    pub name: String,
    pub is_edge: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ModuleState {
    pub id: String,
    pub title: String,
    pub state: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct LegacyItem {
    pub id: String,
    pub description: String,
    pub ambiguous: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Status {
    pub engine_version: String,
    pub computer_name: String,
    pub user_name: String,
    pub is_admin: bool,
    pub os_name: String,
    pub edge: EdgeInfo,
    #[serde(rename = "WebView2")]
    pub webview2: WebView2Info,
    pub default_browser: BrowserInfo,
    pub edge_processes: usize,
    pub overall: String,
    pub block_mode: String,
    pub modules: Vec<ModuleState>,
    pub applied_modules: Vec<String>,
    pub last_applied: String,
    pub search_engine: String,
    pub legacy: Vec<LegacyItem>,
    pub log_file: String,
    pub backup_dir: String,
}

impl Status {
    pub fn module(&self, id: &str) -> Option<&ModuleState> {
        self.modules.iter().find(|m| m.id == id)
    }

    pub fn module_state(&self, id: &str) -> &str {
        self.module(id).map(|m| m.state.as_str()).unwrap_or("NotApplied")
    }

    /// Modules appliqués par Edge Manager qui ne sont plus (entièrement) en place.
    pub fn undone(&self) -> Vec<String> {
        self.applied_modules
            .iter()
            .filter(|id| matches!(self.module_state(id), "Partial" | "NotApplied"))
            .filter(|id| !(id.as_str() == "Block" && self.block_mode == "Broken"))
            .cloned()
            .collect()
    }
}

/// Lit l'état enregistré ; un état illisible est ignoré.
fn read_state(log: impl Fn(Level, &str)) -> State {
    let raw = reg::get_text(MARKER_HIVE, MARKER_KEY, "State");
    if raw.is_empty() {
        return State::new(info::VERSION);
    }
    State::parse(&raw, info::VERSION, &MODULES).unwrap_or_else(|| {
        log(Level::Warn, "État enregistré illisible : il est ignoré.");
        State::new(info::VERSION)
    })
}

fn set_marker(name: &str, value: &str) -> Result<(), String> {
    reg::set(MARKER_HIVE, MARKER_KEY, name, &Value::Str(value.into()))
}

pub fn edge_install() -> EdgeInfo {
    let pf86 = win::env("ProgramFiles(x86)");
    let pf = match win::env("ProgramW6432") {
        p if !p.is_empty() => p,
        _ => win::env("ProgramFiles"),
    };
    let local = win::env("LOCALAPPDATA");
    let candidates = [
        ("Stable", format!("{pf86}\\Microsoft\\Edge\\Application\\msedge.exe")),
        ("Stable", format!("{pf}\\Microsoft\\Edge\\Application\\msedge.exe")),
        ("Beta", format!("{pf86}\\Microsoft\\Edge Beta\\Application\\msedge.exe")),
        ("Beta", format!("{pf}\\Microsoft\\Edge Beta\\Application\\msedge.exe")),
        ("Dev", format!("{pf86}\\Microsoft\\Edge Dev\\Application\\msedge.exe")),
        ("Dev", format!("{pf}\\Microsoft\\Edge Dev\\Application\\msedge.exe")),
        ("Canary", format!("{local}\\Microsoft\\Edge SxS\\Application\\msedge.exe")),
    ];
    let mut found: Vec<(&str, String, String)> = Vec::new();
    for (channel, path) in candidates {
        // Variable d'environnement absente : le chemin commence alors par « \ » et il est ignoré
        if !path.starts_with('\\') && Path::new(&path).exists() {
            let version = win::product_version(Path::new(&path));
            found.push((channel, version, path));
        }
    }
    let mut channels: Vec<&str> = Vec::new();
    for (c, _, _) in &found {
        if !channels.contains(c) {
            channels.push(c);
        }
    }
    EdgeInfo {
        installed: !found.is_empty(),
        version: found.first().map(|f| f.1.clone()).unwrap_or_default(),
        channels: channels.join(", "),
        path: found.first().map(|f| f.2.clone()).unwrap_or_default(),
    }
}

fn webview2() -> WebView2Info {
    let mut v = reg::get_text("HKLM", &format!("SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{WEBVIEW2_GUID}"), "pv");
    if v.is_empty() {
        v = reg::get_text("HKLM", &format!("SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{WEBVIEW2_GUID}"), "pv");
    }
    if v.is_empty() {
        v = reg::get_text("HKCU", &format!("Software\\Microsoft\\EdgeUpdate\\Clients\\{WEBVIEW2_GUID}"), "pv");
    }
    let installed = !v.is_empty() && v != "0.0.0.0";
    WebView2Info { installed, version: if installed { v } else { String::new() } }
}

pub fn default_browser() -> BrowserInfo {
    let mut prog_id = String::new();
    for sub in ["UserChoiceLatest\\ProgId", "UserChoice"] {
        let v = reg::get_text(
            "HKCU",
            &format!("Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\{sub}"),
            "ProgId",
        );
        if !v.is_empty() {
            prog_id = v;
            break;
        }
    }
    let mut name = String::new();
    if !prog_id.is_empty() {
        if let Some((_, n)) = BROWSER_NAMES.iter().find(|(p, _)| starts_with_ci(&prog_id, p)) {
            name = n.to_string();
        } else {
            let mut app = reg::get_text("HKCU", &format!("Software\\Classes\\{prog_id}\\Application"), "ApplicationName");
            if app.is_empty() {
                app = reg::get_text("HKLM", &format!("SOFTWARE\\Classes\\{prog_id}\\Application"), "ApplicationName");
            }
            name = if !app.is_empty() && !app.starts_with('@') { app } else { prog_id.clone() };
        }
    }
    let is_edge = starts_with_ci(&prog_id, "MSEdge") || starts_with_ci(&prog_id, "AppX90nv6nhay5n6a98fnetv7tpk64pp35es");
    BrowserInfo { prog_id, name, is_edge }
}

fn os_name() -> String {
    let display = reg::get_text("HKLM", "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "DisplayVersion");
    let (mut name, build) = match win::os_caption() {
        Some((caption, build)) => {
            let c = caption.trim();
            let c = c.strip_prefix("Microsoft").map(str::trim_start).unwrap_or(c);
            (c.trim().to_string(), build)
        }
        None => {
            // Repli : le registre, qui nomme encore « Windows 10 » les éditions de Windows 11
            let key = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
            let build = reg::get_text("HKLM", key, "CurrentBuildNumber");
            let mut product = reg::get_text("HKLM", key, "ProductName");
            if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
                product = product.replace("Windows 10", "Windows 11");
            }
            (product, build)
        }
    };
    if !display.is_empty() {
        name.push(' ');
        name.push_str(&display);
    }
    format!("{name} (build {build})")
}

pub fn debugger_kind(value: &str) -> &'static str {
    let v = value.to_lowercase();
    if value.is_empty() {
        return "None";
    }
    if v.contains("--edge-redirect") {
        return "Redirect";
    }
    if v.contains("systray.exe") {
        return "Silent";
    }
    // « cmd.exe /c exit » (éventuellement « cmd.exe" /c exit ») : blocage de la version 2
    if let Some(at) = v.find("cmd.exe") {
        let rest = v[at + 7..].strip_prefix('"').unwrap_or(&v[at + 7..]);
        let trimmed = rest.trim_start();
        if trimmed.len() < rest.len() {
            if let Some(after) = trimmed.strip_prefix("/c") {
                let after_trim = after.trim_start();
                if after_trim.len() < after.len() && after_trim.starts_with("exit") {
                    return "LegacyV2";
                }
            }
        }
    }
    "Foreign"
}

fn debugger_path(value: &str) -> String {
    let v = value.trim_start();
    if let Some(rest) = v.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            if end > 0 {
                return rest[..end].to_string();
            }
        }
    }
    value.split_whitespace().next().unwrap_or_default().to_string()
}

fn policy_definitions() -> Vec<(&'static str, String, u32)> {
    let mut list = Vec::new();
    for (_, guid) in CHANNELS {
        for prefix in ["Install", "Update", "CreateDesktopShortcut"] {
            list.push((EDGE_UPDATE_POLICY_KEY, format!("{prefix}{guid}"), 0));
        }
    }
    for (name, value) in EDGE_POLICIES {
        list.push((EDGE_POLICY_KEY, name.to_string(), value));
    }
    list
}

fn policy_in_place(key: &str, name: &str, expected: u32) -> bool {
    reg::get("HKLM", key, name).is_some_and(|v| v.text() == expected.to_string())
}

fn ratio(ok: usize, total: usize) -> &'static str {
    if total == 0 {
        "NotApplicable"
    } else if ok == total {
        "Applied"
    } else if ok > 0 {
        "Partial"
    } else {
        "NotApplied"
    }
}

fn shortcut_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let candidates = [
        Some(PathBuf::from(win::env("PUBLIC")).join("Desktop")),
        Some(PathBuf::from(win::env("ProgramData")).join("Microsoft\\Windows\\Start Menu\\Programs")),
        win::desktop_dir(),
        Some(PathBuf::from(win::env("APPDATA")).join("Microsoft\\Windows\\Start Menu\\Programs")),
    ];
    for d in candidates.into_iter().flatten() {
        if d.is_absolute() && d.is_dir() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs
}

/// Raccourcis « Microsoft Edge*.lnk » qui pointent vers msedge.exe.
fn edge_shortcuts() -> Vec<PathBuf> {
    use std::os::windows::fs::MetadataExt;
    let mut found = Vec::new();
    for dir in shortcut_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !starts_with_ci(&name, "Microsoft Edge") || !ends_with_ci(&name, ".lnk") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            // Comme l'Explorateur : les fichiers cachés ne sont pas pris en compte
            if !meta.is_file() || meta.file_attributes() & 0x2 != 0 {
                continue;
            }
            let path = entry.path();
            if win::shortcut_target(&path).is_some_and(|t| ends_with_ci(&t, "\\msedge.exe")) {
                found.push(path);
            }
        }
    }
    found
}

fn service_key(name: &str) -> String {
    format!("SYSTEM\\CurrentControlSet\\Services\\{name}")
}

pub fn service_start_mode(name: &str) -> Option<&'static str> {
    let key = service_key(name);
    let start = reg::get("HKLM", &key, "Start")?.as_int()?;
    let delayed = reg::get("HKLM", &key, "DelayedAutostart").and_then(|v| v.as_int());
    Some(match start {
        2 => {
            if delayed == Some(1) {
                "delayed-auto"
            } else {
                "auto"
            }
        }
        3 => "demand",
        4 => "disabled",
        0 => "boot",
        1 => "system",
        _ => "demand",
    })
}

fn edge_tasks() -> Vec<win::Task> {
    win::find_tasks(&TASK_PATTERNS).unwrap_or_else(|e| {
        append_log(Level::Debug, &format!("Planificateur de tâches inaccessible : {e}"));
        Vec::new()
    })
}

fn read_hosts(path: &Path) -> Result<Hosts, String> {
    fs::read(path).map(|b| Hosts::parse(&b)).map_err(|e| format!("{} : {e}", path.display()))
}

/// Vrai si une collection AppLocker contient au moins une règle (autre que la fausse règle v2).
fn applocker_rules() -> bool {
    let root = "SOFTWARE\\Policies\\Microsoft\\Windows\\SrpV2";
    let Some((_, collections)) = reg::key_info("HKLM", root) else { return false };
    collections.iter().any(|c| {
        reg::key_info("HKLM", &format!("{root}\\{c}"))
            .is_some_and(|(_, subs)| subs.iter().any(|s| s != "{EdgeManager-Block-Rule}"))
    })
}

/// Réglages laissés par l'ancienne version 2.0 du script.
pub fn legacy_items(state: &State) -> Vec<LegacyItem> {
    let mut items: Vec<LegacyItem> = Vec::new();
    let mut add = |id: &str, text: String, ambiguous: bool| {
        items.push(LegacyItem { id: id.into(), description: text, ambiguous });
    };

    if reg::get_text(MARKER_HIVE, MARKER_KEY, "Version").starts_with('2') {
        add("MarkerV2", "Désactivation de la version 2.0 encore active".into(), false);
    }

    let mut ifeo = 0;
    for exe in V2_IFEO_EXECUTABLES {
        for base in [IFEO_KEY, IFEO_KEY32] {
            if debugger_kind(&reg::get_text("HKLM", &format!("{base}\\{exe}"), "Debugger")) == "LegacyV2" {
                ifeo += 1;
            }
        }
    }
    if ifeo > 0 {
        add("IfeoV2", format!("Blocage v2 par cmd.exe ({ifeo} entrée(s)) : fenêtre console furtive à chaque lancement"), false);
    }

    if read_hosts(&paths().hosts_file).is_ok_and(|h| h.has_block(true)) {
        add("HostsV2", "Bloc hosts v2 (bloque assets.msn.com : Widgets et actualités Windows cassés)".into(), false);
    }

    let srp = "SOFTWARE\\Policies\\Microsoft\\Windows\\SrpV2\\Exe";
    if reg::key_exists("HKLM", &format!("{srp}\\{{EdgeManager-Block-Rule}}")) {
        add("AppLockerRule", "Fausse règle AppLocker v2 (XML invalide, sans effet)".into(), false);
    }
    if let Some((values, subs)) = reg::key_info("HKLM", srp) {
        if values.is_empty() && subs.iter().all(|s| s == "{EdgeManager-Block-Rule}") {
            add("AppLockerEmpty", "Collection AppLocker « Exe » vide laissée par la v2".into(), false);
        }
    }

    let asr = "SOFTWARE\\Policies\\Microsoft\\Windows Defender\\Windows Defender Exploit Guard\\ASR";
    if reg::has_value("HKLM", asr, "ExploitGuard_ASR_Rules") {
        let rules = reg::key_info("HKLM", &format!("{asr}\\Rules"));
        if rules.is_none_or(|(values, _)| values.is_empty()) {
            add("AsrEmpty", "Stratégie ASR activée sans aucune règle (réglage v2 sans effet)".into(), false);
        }
    }

    for n in V2_UPDATE_VALUE_NAMES {
        if reg::has_value("HKLM", EDGE_UPDATE_POLICY_KEY, n) && !state.tracks(EDGE_UPDATE_POLICY_KEY, n) {
            add(
                "UpdateDefaultV2",
                format!("Stratégie {n} : peut aussi bloquer WebView2 (programme de mise à jour commun avec Teams, Outlook, Widgets…)"),
                true,
            );
        }
    }
    if reg::has_value("HKLM", "SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate", "UpdateDefault") {
        add("Wow64UpdateDefault", "Valeur UpdateDefault v2 placée hors des stratégies (sans effet)".into(), false);
    }
    if reg::has_value("HKLM", EDGE_POLICY_KEY, "EdgePreloadEnabled") && !state.tracks(EDGE_POLICY_KEY, "EdgePreloadEnabled") {
        add("EdgePreload", "Stratégie inexistante « EdgePreloadEnabled » écrite par la v2".into(), false);
    }
    let legacy_edge = "SOFTWARE\\Policies\\Microsoft\\MicrosoftEdge";
    if reg::has_value("HKLM", legacy_edge, "AllowPrelaunch") || reg::has_value("HKLM", legacy_edge, "AllowTabPreloading") {
        add("LegacyEdgeRoot", "Stratégies Edge Legacy v2 mal placées (sans effet)".into(), false);
    }

    let evidence = items.iter().any(|i| !i.ambiguous);
    if evidence && matches!(service_start_mode("AppIDSvc"), Some("auto" | "delayed-auto")) && !applocker_rules() {
        items.push(LegacyItem {
            id: "AppIdSvc".into(),
            description: "Service AppIDSvc forcé en démarrage automatique par la v2 (normalement : manuel)".into(),
            ambiguous: true,
        });
    }
    items
}

fn modules_status(state: &State) -> Vec<ModuleState> {
    let mut out = Vec::new();
    let module = |id: &str, st: &str, detail: String| ModuleState {
        id: id.into(),
        title: title(id).into(),
        state: st.into(),
        detail,
        mode: None,
    };

    let defs = policy_definitions();
    let ok = defs.iter().filter(|(k, n, v)| policy_in_place(k, n, *v)).count();
    out.push(module("Policies", ratio(ok, defs.len()), format!("{ok} / {} stratégies en place", defs.len())));

    let values: Vec<String> = ifeo_keys().iter().map(|k| reg::get_text("HKLM", k, "Debugger")).collect();
    let kinds: Vec<&str> = values.iter().map(|v| debugger_kind(v)).collect();
    let ok = kinds.iter().filter(|k| matches!(**k, "Silent" | "Redirect")).count();
    let mut mode = kinds[0];
    let mut state_text = ratio(ok, kinds.len());
    let mut detail = match mode {
        "Redirect" => "Liens redirigés vers le navigateur par défaut",
        "Silent" => "Blocage silencieux",
        "LegacyV2" => "Blocage hérité de la v2 (à migrer)",
        "Foreign" => "Débogueur défini par un autre outil",
        _ => "msedge.exe peut être lancé",
    };
    if mode == "Redirect" {
        let exe = debugger_path(&values[0]);
        if exe.is_empty() || !Path::new(&exe).exists() {
            state_text = "Partial";
            mode = "Broken";
            detail = "Redirecteur introuvable : réappliquez ce module";
        }
    }
    if matches!(mode, "LegacyV2" | "Foreign") {
        state_text = "Partial";
    }
    let mut block = module("Block", state_text, detail.into());
    block.mode = Some(mode.into());
    out.push(block);

    let present = edge_shortcuts().len();
    let moved = state.shortcuts.iter().filter(|s| !s.backup.is_empty() && Path::new(&s.backup).exists()).count();
    let sc_state = match (present, moved) {
        (0, m) if m > 0 => "Applied",
        (p, m) if p > 0 && m > 0 => "Partial",
        (p, _) if p > 0 => "NotApplied",
        _ => "NotApplicable",
    };
    let sc_detail = if present > 0 {
        format!("{present} raccourci(s) Edge présent(s)")
    } else if moved > 0 {
        format!("{moved} raccourci(s) sauvegardé(s)")
    } else {
        "Aucun raccourci Edge".into()
    };
    out.push(module("Shortcuts", sc_state, sc_detail));

    let tasks = edge_tasks();
    let disabled = tasks.iter().filter(|t| !t.enabled).count();
    let t_detail = if tasks.is_empty() {
        "Aucune tâche Edge".into()
    } else {
        format!("{disabled} / {} tâche(s) désactivée(s)", tasks.len())
    };
    out.push(module("Tasks", ratio(disabled, tasks.len()), t_detail));

    let modes: Vec<&str> = SERVICES.iter().filter_map(|s| service_start_mode(s)).collect();
    let off = modes.iter().filter(|m| **m == "disabled").count();
    let s_detail = if modes.is_empty() {
        "Aucun service Edge".into()
    } else {
        format!("{off} / {} service(s) désactivé(s)", modes.len())
    };
    out.push(module("Services", ratio(off, modes.len()), s_detail));

    let hosts_on = read_hosts(&paths().hosts_file).is_ok_and(|h| h.has_block(false));
    out.push(module(
        "Hosts",
        if hosts_on { "Applied" } else { "NotApplied" },
        if hosts_on { format!("{} domaines bloqués", hosts::DOMAINS.len()) } else { "Fichier hosts standard".into() },
    ));
    out
}

/// État complet du poste (lecture seule, sans droits administrateur).
pub fn status() -> Status {
    let state = read_state(|_, _| {});
    let modules = modules_status(&state);
    let get = |id: &str| modules.iter().find(|m| m.id == id).map(|m| m.state.as_str()).unwrap_or("");
    let overall = if get("Block") == "Applied" && get("Policies") == "Applied" {
        "Protected"
    } else if modules.iter().any(|m| matches!(m.state.as_str(), "Applied" | "Partial")) {
        "Partial"
    } else {
        "Unprotected"
    };
    let block_mode = modules.iter().find(|m| m.id == "Block").and_then(|m| m.mode.clone()).unwrap_or_default();
    Status {
        engine_version: info::VERSION.into(),
        computer_name: win::env("COMPUTERNAME"),
        user_name: format!("{}\\{}", win::env("USERDOMAIN"), win::env("USERNAME")),
        is_admin: win::is_admin(),
        os_name: os_name(),
        edge: edge_install(),
        webview2: webview2(),
        default_browser: default_browser(),
        edge_processes: win::process_ids("msedge.exe").len(),
        overall: overall.into(),
        block_mode,
        applied_modules: state.modules.clone(),
        last_applied: reg::get_text(MARKER_HIVE, MARKER_KEY, "AppliedAt"),
        search_engine: reg::get_text(MARKER_HIVE, MARKER_KEY, "SearchEngine"),
        legacy: legacy_items(&state),
        log_file: paths().log_file.display().to_string(),
        backup_dir: paths().backup_root.display().to_string(),
        modules,
    }
}

// ─── Actions ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Exécutable installé comme redirecteur des liens ; `None` pour le blocage silencieux.
    pub redirector_source: Option<PathBuf>,
    pub search_engine: String,
    pub restore_point: bool,
}

pub struct Engine {
    state: State,
    options: Options,
    sink: Box<dyn Fn(Event) + Send>,
}

/// Déplace un fichier, y compris d'un disque à l'autre.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    fs::remove_file(from)
}

/// Préfixe aléatoire de 8 caractères hexadécimaux.
fn random_prefix() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(Instant::now().elapsed().as_nanos());
    h.write_u32(std::process::id());
    format!("{:08x}", h.finish() as u32)
}

/// Exécute une écriture de fichier en levant temporairement l'attribut « lecture seule ».
fn with_writable<T>(path: &Path, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let read_only = fs::metadata(path).map(|m| m.permissions().readonly()).unwrap_or(false);
    if read_only {
        if let Ok(m) = fs::metadata(path) {
            let mut p = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = fs::set_permissions(path, p);
        }
    }
    let result = f();
    if read_only {
        if let Ok(m) = fs::metadata(path) {
            let mut p = m.permissions();
            p.set_readonly(true);
            let _ = fs::set_permissions(path, p);
        }
    }
    result
}

fn flush_dns() {
    let _ = win::run_hidden(&win::system32("ipconfig.exe"), &["/flushdns"]);
}

fn dacl_protected(path: &Path) -> Option<bool> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows::Win32::Security::{
        DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
    };
    let p = win::wide(&path.to_string_lossy());
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let r = GetNamedSecurityInfoW(
            windows::core::PCWSTR(p.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut sd,
        );
        if r.is_err() {
            return None;
        }
        let mut control = 0u16;
        let mut revision = 0u32;
        let ok = GetSecurityDescriptorControl(sd, &mut control, &mut revision).is_ok();
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        ok.then_some(control & SE_DACL_PROTECTED.0 != 0)
    }
}

impl Engine {
    pub fn new(options: Options, sink: Box<dyn Fn(Event) + Send>) -> Self {
        Engine { state: State::new(info::VERSION), options, sink }
    }

    fn log(&self, level: Level, message: &str) {
        append_log(level, message);
        if level != Level::Debug {
            (self.sink)(Event::Log(level, message.to_string()));
        }
    }

    fn progress(&self, percent: usize, text: &str) {
        (self.sink)(Event::Progress(percent.min(100) as u8, text.to_string()));
    }

    fn load_state(&mut self) {
        let sink = &self.sink;
        self.state = read_state(|level, msg| {
            append_log(level, msg);
            sink(Event::Log(level, msg.to_string()));
        });
    }

    fn save_state(&mut self) {
        self.state.version = info::VERSION.into();
        if let Err(e) = set_marker("State", &self.state.to_json()) {
            self.log(Level::Error, &format!("État non enregistré : {e}"));
        }
    }

    /// Dossier de données réservé aux administrateurs : empêche un utilisateur standard d'y
    /// déposer des fichiers (le journal reste lisible par tous).
    fn init_data_root(&self) {
        let p = paths();
        for dir in [&p.data_root, &p.backup_root] {
            let _ = fs::create_dir_all(dir);
        }
        let icacls = win::system32("icacls.exe");
        let root_protected = dacl_protected(&p.data_root).unwrap_or(false);
        let root = p.data_root.to_string_lossy().into_owned();
        if !root_protected {
            let (code, out) = win::run_hidden(
                &icacls,
                &[&root, "/inheritance:r", "/grant:r", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX", "/C", "/Q"],
            );
            if code != 0 {
                append_log(Level::Debug, &format!("Sécurisation du dossier de données impossible : {out}"));
            }
        }
        // Le contenu doit hériter de ces droits (corrige aussi un dossier sécurisé par une version antérieure)
        let mut children = Vec::new();
        let mut stack = vec![p.data_root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                if children.len() >= 200 {
                    break;
                }
                let path = e.path();
                if path.is_dir() {
                    stack.push(path.clone());
                }
                children.push(path);
            }
        }
        let broken = children.iter().any(|c| dacl_protected(c).unwrap_or(true));
        if (broken || !root_protected) && !children.is_empty() {
            let all = format!("{root}\\*");
            let _ = win::run_hidden(&icacls, &[&all, "/reset", "/T", "/C", "/Q"]);
        }
    }

    // ── Registre suivi ──

    /// Mémorise les sous-clés qui n'existent pas encore, pour pouvoir les supprimer à la restauration.
    fn register_created_keys(&mut self, module: &str, hive: &str, key: &str) {
        let parts: Vec<&str> = key.split('\\').collect();
        for i in 1..=parts.len() {
            if reg::key_exists(hive, &parts[..i].join("\\")) {
                continue;
            }
            for j in i..=parts.len() {
                let path = parts[..j].join("\\");
                let known = self
                    .state
                    .created_keys
                    .iter()
                    .any(|c| c.hive.eq_ignore_ascii_case(hive) && c.key.eq_ignore_ascii_case(&path));
                if !known {
                    self.state.created_keys.push(CreatedKey { module: module.into(), hive: hive.into(), key: path });
                }
            }
            break;
        }
    }

    /// Écrit une valeur en mémorisant l'état d'origine (une seule fois, à la première modification).
    fn set_tracked(&mut self, module: &str, key: &str, name: &str, value: Value) -> Result<(), String> {
        let hive = "HKLM";
        self.register_created_keys(module, hive, key);
        if self.state.find_entry(hive, key, name).is_none() {
            let existed = reg::has_value(hive, key, name);
            let current = reg::get(hive, key, name);
            let (kind, data) = match (&current, existed) {
                (Some(v), true) => (v.kind().to_string(), v.data()),
                (None, true) => ("String".to_string(), String::new()),
                _ => (String::new(), String::new()),
            };
            self.state.registry.push(RegEntry {
                module: module.into(),
                hive: hive.into(),
                key: key.into(),
                name: name.into(),
                existed,
                kind,
                data,
            });
        }
        reg::set(hive, key, name, &value)
    }

    /// Remet les valeurs d'origine des modules indiqués (ordre inverse des modifications).
    fn restore_registry(&mut self, modules: &[&str]) -> Result<usize, String> {
        let concerned = |m: &str| modules.iter().any(|x| x.eq_ignore_ascii_case(m));
        let mut count = 0;
        let indices: Vec<usize> = (0..self.state.registry.len()).filter(|&i| concerned(&self.state.registry[i].module)).collect();
        for &i in indices.iter().rev() {
            let e = self.state.registry[i].clone();
            if !allowed_key(&e.key) {
                self.log(Level::Warn, &format!("Entrée ignorée (hors périmètre autorisé) : {}", e.key));
                self.state.registry.remove(i);
                continue;
            }
            if reg::key_exists(&e.hive, &e.key) {
                if e.existed {
                    reg::set_existing(&e.hive, &e.key, &e.name, &Value::from_saved(&e.kind, &e.data))?;
                } else {
                    reg::delete_value(&e.hive, &e.key, &e.name)?;
                }
                count += 1;
            }
            self.state.registry.remove(i);
        }
        let mut keys: Vec<CreatedKey> = self.state.created_keys.iter().filter(|c| concerned(&c.module)).cloned().collect();
        keys.sort_by_key(|c| std::cmp::Reverse(c.key.len()));
        for c in &keys {
            if allowed_key(&c.key) {
                reg::delete_key_if_empty(&c.hive, &c.key);
            }
        }
        self.state.created_keys.retain(|c| !concerned(&c.module));
        Ok(count)
    }

    // ── Module 1 : stratégies de groupe ──

    fn apply_policies(&mut self) -> Result<String, String> {
        let defs = policy_definitions();
        for (key, name, value) in &defs {
            self.set_tracked("Policies", key, name, Value::DWord(*value))?;
        }
        Ok(format!("{} stratégies appliquées (installation et mises à jour d'Edge bloquées, WebView2 préservé)", defs.len()))
    }

    fn undo_policies(&mut self, fallback: bool) -> Result<String, String> {
        let mut n = self.restore_registry(&["Policies"])?;
        if fallback {
            for (key, name, value) in policy_definitions() {
                if policy_in_place(key, &name, value) && reg::delete_value("HKLM", key, &name)? {
                    n += 1;
                }
            }
            for k in [EDGE_POLICY_KEY, EDGE_UPDATE_POLICY_KEY] {
                reg::delete_key_if_empty("HKLM", k);
            }
        }
        Ok(format!("{n} stratégie(s) retirée(s) ou rétablie(s)"))
    }

    // ── Module 2 : blocage de l'exécution (IFEO) ──

    fn install_redirector(&self, source: &Path) -> Result<PathBuf, String> {
        if !source.exists() {
            return Err(format!("Fichier introuvable : {}", source.display()));
        }
        let source = fs::canonicalize(source).map(|p| strip_verbatim(&p)).unwrap_or_else(|_| source.to_path_buf());
        let dir = &paths().redirector_dir;
        let dest = dir.join("EdgeManager.exe");
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        if !source.to_string_lossy().eq_ignore_ascii_case(&dest.to_string_lossy()) {
            let same = dest.exists() && fs::read(&dest).ok() == fs::read(&source).ok();
            if !same {
                if let Err(e) = fs::copy(&source, &dest) {
                    if dest.exists() {
                        self.log(Level::Warn, "Redirecteur en cours d'utilisation : la version installée est conservée.");
                    } else {
                        return Err(e.to_string());
                    }
                }
            }
        }
        // Retire la marque « fichier téléchargé » héritée de la copie
        win::unblock_file(&dest);
        Ok(dest)
    }

    fn uninstall_redirector(&self) {
        let dir = &paths().redirector_dir;
        let exe = dir.join("EdgeManager.exe");
        if exe.exists() && fs::remove_file(&exe).is_err() {
            self.log(
                Level::Warn,
                &format!("Le redirecteur est en cours d'utilisation et n'a pas pu être supprimé : {}", exe.display()),
            );
            return;
        }
        if fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none()) {
            let _ = fs::remove_dir(dir);
        }
    }

    fn stop_edge(&self) -> usize {
        let ids = win::process_ids("msedge.exe");
        for &pid in &ids {
            win::kill_process(pid);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while !win::process_ids("msedge.exe").is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(250));
        }
        ids.len()
    }

    fn apply_block(&mut self) -> Result<String, String> {
        let mut debugger = String::new();
        let mut mode = "";
        if let Some(source) = self.options.redirector_source.clone() {
            match self.install_redirector(&source) {
                Ok(exe) => {
                    debugger = format!("\"{}\" --edge-redirect", exe.display());
                    mode = "liens redirigés vers le navigateur par défaut";
                    self.state.redirector = Some(RedirectorEntry { path: exe.display().to_string() });
                    let engine = if self.options.search_engine.is_empty() { "bing" } else { &self.options.search_engine };
                    set_marker("SearchEngine", engine)?;
                }
                Err(e) => self.log(Level::Warn, &format!("Redirection indisponible ({e}) : blocage silencieux utilisé.")),
            }
        }
        if debugger.is_empty() {
            let blocker = &paths().silent_blocker;
            if !blocker.exists() {
                return Err(format!("Composant Windows introuvable : {}", blocker.display()));
            }
            debugger = format!("\"{}\"", blocker.display());
            mode = "blocage silencieux";
            if self.state.redirector.is_some() {
                self.uninstall_redirector();
                self.state.redirector = None;
            }
        }

        for key in ifeo_keys() {
            let kind = debugger_kind(&reg::get_text("HKLM", &key, "Debugger"));
            let tracked = self.state.find_entry("HKLM", &key, "Debugger").is_some();
            if matches!(kind, "Silent" | "Redirect" | "LegacyV2") && !tracked {
                // Résidu d'une exécution précédente sans état mémorisé : ce n'est pas une valeur d'origine
                reg::delete_value("HKLM", &key, "Debugger")?;
            } else if kind == "Foreign" && !tracked {
                self.log(
                    Level::Warn,
                    "Un autre outil avait défini un débogueur pour msedge.exe : il sera rétabli à la restauration.",
                );
            }
            self.set_tracked("Block", &key, "Debugger", Value::Str(debugger.clone()))?;
        }

        let stopped = self.stop_edge();
        let mut msg = format!("msedge.exe ne peut plus démarrer ({mode})");
        if stopped > 0 {
            msg.push_str(&format!(" - {stopped} processus Edge fermé(s)"));
        }
        Ok(msg)
    }

    fn undo_block(&mut self) -> Result<String, String> {
        self.restore_registry(&["Block"])?;
        for key in ifeo_keys() {
            if matches!(debugger_kind(&reg::get_text("HKLM", &key, "Debugger")), "Silent" | "Redirect") {
                reg::delete_value("HKLM", &key, "Debugger")?;
                reg::delete_key_if_empty("HKLM", &key);
            }
        }
        if self.state.redirector.is_some() || paths().redirector_dir.join("EdgeManager.exe").exists() {
            self.uninstall_redirector();
            self.state.redirector = None;
        }
        Ok("msedge.exe peut de nouveau démarrer".into())
    }

    // ── Module 3 : raccourcis ──

    fn valid_shortcut_entry(entry: &ShortcutEntry) -> bool {
        if entry.original.is_empty() || entry.backup.is_empty() || !ends_with_ci(&entry.original, ".lnk") {
            return false;
        }
        let backup_root = format!("{}\\", paths().backup_root.display());
        if !starts_with_ci(&entry.backup, &backup_root) {
            return false;
        }
        // Seuls les dossiers de raccourcis connus sont acceptés : l'état relu du registre pourrait avoir été altéré
        let Some(parent) = Path::new(&entry.original).parent() else { return false };
        let parent = parent.to_string_lossy();
        shortcut_dirs().iter().any(|d| d.to_string_lossy().eq_ignore_ascii_case(&parent))
    }

    fn apply_shortcuts(&mut self) -> Result<String, String> {
        let dir = paths().backup_root.join("Shortcuts");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut moved = 0;
        for path in edge_shortcuts() {
            // Préfixe aléatoire : deux raccourcis de même nom (Bureau public et personnel) ne s'écrasent pas
            let leaf = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let dest = dir.join(format!("{}_{leaf}", random_prefix()));
            move_file(&path, &dest).map_err(|e| format!("{} : {e}", path.display()))?;
            self.state.shortcuts.push(ShortcutEntry { original: path.display().to_string(), backup: dest.display().to_string() });
            moved += 1;
        }
        Ok(if moved == 0 { "Aucun raccourci Edge présent".into() } else { format!("{moved} raccourci(s) retiré(s) et sauvegardé(s)") })
    }

    fn undo_shortcuts(&mut self) -> Result<String, String> {
        let mut restored = 0;
        while let Some(s) = self.state.shortcuts.first().cloned() {
            if Self::valid_shortcut_entry(&s) {
                let backup = Path::new(&s.backup);
                let original = Path::new(&s.original);
                let parent_ok = original.parent().is_some_and(Path::exists);
                if backup.exists() && !original.exists() && parent_ok {
                    move_file(backup, original).map_err(|e| format!("{} : {e}", original.display()))?;
                    restored += 1;
                } else if backup.exists() {
                    fs::remove_file(backup).map_err(|e| e.to_string())?;
                }
            }
            self.state.shortcuts.remove(0);
        }
        Ok(format!("{restored} raccourci(s) remis en place"))
    }

    // ── Module 4 : tâches planifiées ──

    fn apply_tasks(&mut self) -> Result<String, String> {
        let mut tasks = edge_tasks();
        if tasks.is_empty() {
            return Ok("Aucune tâche Edge présente".into());
        }
        let mut n = 0;
        let total = tasks.len();
        for t in &mut tasks {
            if !self.state.tasks.iter().any(|e| e.path == t.path) {
                self.state.tasks.push(TaskEntry { path: t.path.clone(), enabled: t.enabled });
            }
            if t.enabled {
                t.set_enabled(false)?;
                n += 1;
            }
        }
        Ok(format!("{n} tâche(s) désactivée(s) sur {total}"))
    }

    fn undo_tasks(&mut self, fallback: bool) -> Result<String, String> {
        let entries = self.state.tasks.clone();
        let mut n = 0;
        for mut t in edge_tasks() {
            let mut want = entries.iter().find(|e| e.path == t.path).map(|e| e.enabled);
            // Restauration de secours (aucun état mémorisé) : les tâches sont simplement réactivées
            if want.is_none() && fallback && entries.is_empty() {
                want = Some(true);
            }
            if let Some(w) = want {
                if t.enabled != w {
                    t.set_enabled(w)?;
                    n += 1;
                }
            }
        }
        self.state.tasks.clear();
        Ok(format!("{n} tâche(s) rétablie(s)"))
    }

    // ── Module 5 : services ──

    fn set_service_start_mode(name: &str, mode: &str) -> Result<(), String> {
        if !matches!(mode, "auto" | "delayed-auto" | "demand" | "disabled") {
            return Err(format!("Mode de démarrage non pris en charge : {mode}"));
        }
        let (code, output) = win::run_hidden(&win::system32("sc.exe"), &["config", name, "start=", mode]);
        if code == 0 {
            return Ok(());
        }
        // Repli : écriture directe de la configuration (services dont le gestionnaire refuse la modification)
        let start = match mode {
            "auto" | "delayed-auto" => 2,
            "demand" => 3,
            _ => 4,
        };
        let key = service_key(name);
        if !reg::key_exists("HKLM", &key) {
            return Err(format!("sc.exe config {name} a échoué ({code}) : {output}"));
        }
        let write = || -> Result<(), String> {
            reg::set_existing("HKLM", &key, "Start", &Value::DWord(start))?;
            match mode {
                "delayed-auto" => reg::set_existing("HKLM", &key, "DelayedAutostart", &Value::DWord(1)).map(|_| ()),
                "auto" => reg::set_existing("HKLM", &key, "DelayedAutostart", &Value::DWord(0)).map(|_| ()),
                _ => Ok(()),
            }
        };
        write().map_err(|e| format!("Impossible de modifier le démarrage du service {name} : {output} / {e}"))
    }

    fn restore_service_delayed(&self, name: &str, raw: &str) {
        let key = service_key(name);
        let current = reg::get("HKLM", &key, "DelayedAutostart").and_then(|v| v.as_int());
        let result = if raw.is_empty() {
            if current.is_some() { reg::delete_value("HKLM", &key, "DelayedAutostart").map(|_| ()) } else { Ok(()) }
        } else {
            let wanted: i64 = raw.trim().parse().unwrap_or(0);
            if current == Some(wanted) {
                Ok(())
            } else {
                reg::set_existing("HKLM", &key, "DelayedAutostart", &Value::DWord(wanted as i32 as u32)).map(|_| ())
            }
        };
        if let Err(e) = result {
            append_log(Level::Debug, &format!("Service {name} : indicateur de démarrage différé non rétabli ({e})"));
        }
    }

    fn apply_services(&mut self) -> Result<String, String> {
        let mut found = 0;
        let mut n = 0;
        for name in SERVICES {
            let Some(mode) = service_start_mode(name) else { continue };
            found += 1;
            if !self.state.services.iter().any(|e| e.name == name) {
                // La valeur brute DelayedAutostart est mémorisée : sc.exe la remet à zéro à chaque changement
                let delayed = reg::get("HKLM", &service_key(name), "DelayedAutostart")
                    .and_then(|v| v.as_int())
                    .map(|d| (d as i32).to_string())
                    .unwrap_or_default();
                self.state.services.push(ServiceEntry { name: name.into(), start_mode: mode.into(), delayed: Some(delayed) });
            }
            if let Err(e) = win::stop_service(name) {
                self.log(Level::Warn, &format!("Arrêt du service {name} : {e}"));
            }
            if mode != "disabled" {
                Self::set_service_start_mode(name, "disabled")?;
                n += 1;
            }
        }
        Ok(if found == 0 { "Aucun service Edge présent".into() } else { format!("{n} service(s) désactivé(s) sur {found}") })
    }

    fn undo_services(&mut self, fallback: bool) -> Result<String, String> {
        let mut n = 0;
        for name in SERVICES {
            let Some(current) = service_start_mode(name) else { continue };
            let entry = self.state.services.iter().find(|e| e.name == name).cloned();
            let mut want = entry.as_ref().map(|e| e.start_mode.clone()).filter(|m| !m.is_empty());
            if want.is_none() && fallback && current == "disabled" {
                want = Some(service_default(name).into());
            }
            if let Some(w) = want {
                if w != current && matches!(w.as_str(), "auto" | "delayed-auto" | "demand" | "disabled") {
                    Self::set_service_start_mode(name, &w)?;
                    n += 1;
                }
            }
            if let Some(d) = entry.and_then(|e| e.delayed) {
                self.restore_service_delayed(name, &d);
            }
        }
        self.state.services.clear();
        Ok(format!("{n} service(s) rétabli(s)"))
    }

    // ── Module 6 : fichier hosts ──

    fn write_hosts(&self, h: &Hosts) -> Result<(), String> {
        let file = &paths().hosts_file;
        let bytes = h.compose();
        with_writable(file, || {
            // Le fichier peut être verrouillé un court instant (antivirus, client DNS) : jusqu'à 5 tentatives
            let mut last = String::new();
            for _ in 0..5 {
                match fs::write(file, &bytes) {
                    Ok(()) => return Ok(()),
                    Err(e) => {
                        last = e.to_string();
                        std::thread::sleep(Duration::from_millis(300));
                    }
                }
            }
            Err(format!("{} : {last}", file.display()))
        })?;
        flush_dns();
        Ok(())
    }

    fn apply_hosts(&mut self) -> Result<String, String> {
        let file = paths().hosts_file.clone();
        let h = read_hosts(&file)?;
        if self.state.hosts.is_none() {
            let dir = paths().backup_root.join("Hosts");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let backup = dir.join(format!("hosts_{}.bak", win::now_stamp()));
            fs::copy(&file, &backup).map_err(|e| e.to_string())?;
            self.state.hosts = Some(HostsEntry { applied: true, backup: backup.display().to_string() });
        }
        self.write_hosts(&h.with_block())?;
        Ok(format!("{} domaines bloqués (cache DNS vidé)", hosts::DOMAINS.len()))
    }

    fn undo_hosts(&mut self) -> Result<String, String> {
        let file = paths().hosts_file.clone();
        let h = read_hosts(&file)?;
        if !h.has_block(false) {
            self.state.hosts = None;
            return Ok("Aucun bloc Edge Manager dans le fichier hosts".into());
        }
        let clean = h.without_block(false);
        let backup = self.state.hosts.as_ref().map(|x| x.backup.clone()).unwrap_or_default();
        let backup_root = format!("{}\\", paths().backup_root.display());
        let mut exact = false;
        if !backup.is_empty() && starts_with_ci(&backup, &backup_root) && Path::new(&backup).exists() {
            // Si le fichier n'a pas été modifié par ailleurs, on remet la copie d'origine à l'octet près
            let original = fs::read(&backup).map_err(|e| e.to_string())?;
            let b = Hosts::parse(&original);
            if !b.has_block(false) && !b.has_block(true) && b.without_block(false).lines == clean.lines {
                with_writable(&file, || fs::write(&file, &original).map_err(|e| e.to_string()))?;
                flush_dns();
                exact = true;
            }
        }
        if !exact {
            append_log(Level::Debug, "Hosts modifié depuis la sauvegarde : seul le bloc Edge Manager est retiré.");
            self.write_hosts(&clean)?;
        }
        self.state.hosts = None;
        Ok(if exact { "Fichier hosts d'origine rétabli à l'identique".into() } else { "Bloc Edge Manager retiré du fichier hosts".into() })
    }

    // ── Résidus de la version 2 ──

    fn legacy_repair(&mut self, explicit: bool) -> Vec<String> {
        let items = legacy_items(&self.state);
        if items.is_empty() {
            return Vec::new();
        }
        let evidence = items.iter().any(|i| !i.ambiguous);
        let has = |id: &str| items.iter().any(|i| i.id == id);
        let state = self.state.clone();
        let mut done = Vec::new();
        self.log(Level::Info, "Nettoyage des résidus de la version 2.0…");

        // Chaque étape est isolée : un refus (ex. Protection contre les falsifications de Defender)
        // n'empêche pas les autres réparations ni l'action principale.
        let mut run = |text: &str, body: &dyn Fn() -> Result<(), String>| match body() {
            Ok(()) => {
                append_log(Level::Ok, text);
                (self.sink)(Event::Log(Level::Ok, text.into()));
                done.push(text.to_string());
            }
            Err(e) => {
                let msg = format!("{text} : impossible ({e})");
                append_log(Level::Warn, &msg);
                (self.sink)(Event::Log(Level::Warn, msg));
            }
        };

        if has("IfeoV2") {
            run("Blocage v2 (cmd.exe) retiré", &|| {
                for exe in V2_IFEO_EXECUTABLES {
                    for base in [IFEO_KEY, IFEO_KEY32] {
                        let key = format!("{base}\\{exe}");
                        if debugger_kind(&reg::get_text("HKLM", &key, "Debugger")) == "LegacyV2" {
                            reg::delete_value("HKLM", &key, "Debugger")?;
                            reg::delete_key_if_empty("HKLM", &key);
                        }
                    }
                }
                Ok(())
            });
        }
        if has("HostsV2") {
            run("Bloc hosts v2 retiré (assets.msn.com de nouveau accessible)", &|| {
                let h = read_hosts(&paths().hosts_file)?;
                write_hosts_plain(&h.without_block(true))
            });
        }
        let srp_root = "SOFTWARE\\Policies\\Microsoft\\Windows\\SrpV2";
        if has("AppLockerRule") {
            run("Fausse règle AppLocker supprimée", &|| {
                reg::delete_tree("HKLM", &format!("{srp_root}\\Exe\\{{EdgeManager-Block-Rule}}"))
            });
        }
        if has("AppLockerRule") || has("AppLockerEmpty") {
            run("Collection AppLocker vide supprimée", &|| {
                reg::delete_key_if_empty("HKLM", &format!("{srp_root}\\Exe"));
                reg::delete_key_if_empty("HKLM", srp_root);
                if reg::key_exists("HKLM", &format!("{srp_root}\\Exe")) {
                    return Err("la clé est toujours présente".into());
                }
                Ok(())
            });
        }
        if has("AsrEmpty") {
            run("Stratégie ASR vide retirée", &|| {
                let asr = "SOFTWARE\\Policies\\Microsoft\\Windows Defender\\Windows Defender Exploit Guard\\ASR";
                reg::delete_value("HKLM", asr, "ExploitGuard_ASR_Rules")?;
                reg::delete_key_if_empty("HKLM", &format!("{asr}\\Rules"));
                reg::delete_key_if_empty("HKLM", asr);
                reg::delete_key_if_empty("HKLM", "SOFTWARE\\Policies\\Microsoft\\Windows Defender\\Windows Defender Exploit Guard");
                Ok(())
            });
        }
        if has("AppIdSvc") && (evidence || explicit) {
            run("AppIDSvc remis en démarrage manuel (valeur Windows par défaut)", &|| {
                Self::set_service_start_mode("AppIDSvc", "demand")
            });
        }
        if has("UpdateDefaultV2") && (evidence || explicit) {
            run(
                "Stratégies globales de la v2 retirées (UpdateDefault, InstallDefault, AutoUpdateCheckPeriodMinutes)",
                &|| {
                    for n in V2_UPDATE_VALUE_NAMES {
                        if !state.tracks(EDGE_UPDATE_POLICY_KEY, n) {
                            reg::delete_value("HKLM", EDGE_UPDATE_POLICY_KEY, n)?;
                        }
                    }
                    reg::delete_key_if_empty("HKLM", EDGE_UPDATE_POLICY_KEY);
                    Ok(())
                },
            );
        }
        if has("Wow64UpdateDefault") {
            run("Valeur UpdateDefault hors stratégie retirée", &|| {
                reg::delete_value("HKLM", "SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate", "UpdateDefault").map(|_| ())
            });
        }
        if has("EdgePreload") {
            run("Stratégie inexistante EdgePreloadEnabled retirée", &|| {
                reg::delete_value("HKLM", EDGE_POLICY_KEY, "EdgePreloadEnabled").map(|_| ())
            });
        }
        if has("LegacyEdgeRoot") {
            run("Stratégies Edge Legacy mal placées retirées", &|| {
                let k = "SOFTWARE\\Policies\\Microsoft\\MicrosoftEdge";
                reg::delete_value("HKLM", k, "AllowPrelaunch")?;
                reg::delete_value("HKLM", k, "AllowTabPreloading")?;
                reg::delete_key_if_empty("HKLM", k);
                Ok(())
            });
        }
        if has("MarkerV2") {
            // La v2 était encore active : on retire l'intégralité de ses réglages avant d'appliquer la v4
            run("Réglages de la désactivation v2 retirés (stratégies, tâches, services, marqueur)", &|| {
                for n in V2_EDGE_POLICY_NAMES {
                    if !state.tracks(EDGE_POLICY_KEY, n) {
                        reg::delete_value("HKLM", EDGE_POLICY_KEY, n)?;
                    }
                }
                for (_, guid) in CHANNELS {
                    let n = format!("Update{guid}");
                    if !state.tracks(EDGE_UPDATE_POLICY_KEY, &n) {
                        reg::delete_value("HKLM", EDGE_UPDATE_POLICY_KEY, &n)?;
                    }
                }
                for n in V2_UPDATE_VALUE_NAMES {
                    if !state.tracks(EDGE_UPDATE_POLICY_KEY, n) {
                        reg::delete_value("HKLM", EDGE_UPDATE_POLICY_KEY, n)?;
                    }
                }
                for k in [EDGE_POLICY_KEY, EDGE_UPDATE_POLICY_KEY] {
                    reg::delete_key_if_empty("HKLM", k);
                }
                for mut t in edge_tasks() {
                    if !t.enabled {
                        t.set_enabled(true)?;
                    }
                }
                for name in SERVICES {
                    if service_start_mode(name) == Some("disabled") {
                        if let Err(e) = Self::set_service_start_mode(name, service_default(name)) {
                            append_log(Level::Warn, &format!("{name} : {e}"));
                        }
                    }
                }
                for n in ["DisabledDate", "DisabledBy", "Methods", "Version"] {
                    reg::remove_value(MARKER_HIVE, MARKER_KEY, n);
                }
                reg::delete_key_if_empty(MARKER_HIVE, MARKER_KEY);
                Ok(())
            });
        }
        done
    }

    fn restore_point(&self) {
        self.log(Level::Info, "Création d'un point de restauration système…");
        let ps = win::system32("WindowsPowerShell\\v1.0\\powershell.exe");
        let script = "$w = $null; Checkpoint-Computer -Description 'Edge Manager - avant modification' \
                      -RestorePointType 'MODIFY_SETTINGS' -WarningVariable w -WarningAction SilentlyContinue \
                      -ErrorAction Stop; if ($w) { exit 2 } else { exit 0 }";
        let (code, output) = win::run_hidden(&ps, &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
        match code {
            0 => self.log(Level::Ok, "Point de restauration créé."),
            2 => self.log(Level::Warn, "Windows autorise un seul point de restauration par 24 h : le plus récent sera utilisé."),
            _ => self.log(
                Level::Warn,
                &format!("Point de restauration impossible (protection système désactivée ?) : {}", output.lines().next().unwrap_or("")),
            ),
        }
    }

    /// Désactive Microsoft Edge avec les modules indiqués.
    pub fn disable(&mut self, selected: &[String]) -> Outcome {
        let mut results = Vec::new();
        let titles: Vec<&str> = selected.iter().map(|m| title(m)).collect();
        self.log(Level::Step, &format!("Désactivation de Microsoft Edge - modules : {}", titles.join(", ")));
        self.init_data_root();
        self.progress(3, "Préparation…");

        self.load_state();
        let legacy = self.legacy_repair(false);
        if !legacy.is_empty() {
            results.push(step("Legacy", "OK", format!("{} résidu(s) de la v2 nettoyé(s)", legacy.len())));
        }
        if self.options.restore_point {
            self.progress(6, "Point de restauration…");
            self.restore_point();
        }

        for (i, m) in selected.iter().enumerate() {
            let t = title(m);
            self.progress(10 + 85 * i / selected.len().max(1), t);
            let r = match m.as_str() {
                "Policies" => self.apply_policies(),
                "Block" => self.apply_block(),
                "Shortcuts" => self.apply_shortcuts(),
                "Tasks" => self.apply_tasks(),
                "Services" => self.apply_services(),
                "Hosts" => self.apply_hosts(),
                other => Err(format!("Module inconnu : {other}")),
            };
            match r {
                Ok(msg) => {
                    if !self.state.has_module(m) {
                        self.state.modules.push(m.clone());
                    }
                    self.log(Level::Ok, &format!("{t} : {msg}"));
                    results.push(step(m, "OK", msg));
                }
                Err(e) => {
                    self.log(Level::Error, &format!("{t} : {e}"));
                    results.push(step(m, "ERROR", e));
                }
            }
            self.save_state();
        }

        let user = format!("{}\\{}", win::env("USERDOMAIN"), win::env("USERNAME"));
        let modules = self.state.modules.join(",");
        for (name, value) in [("Version", info::VERSION), ("AppliedAt", &win::now_text()), ("AppliedBy", &user), ("Modules", &modules)] {
            let _ = set_marker(name, value);
        }
        self.progress(100, "Terminé");
        outcome(results)
    }

    fn module_artifacts(module: &str) -> bool {
        match module {
            "Policies" => policy_definitions().iter().any(|(k, n, v)| policy_in_place(k, n, *v)),
            "Block" => {
                ifeo_keys()
                    .iter()
                    .any(|k| matches!(debugger_kind(&reg::get_text("HKLM", k, "Debugger")), "Silent" | "Redirect"))
                    || paths().redirector_dir.join("EdgeManager.exe").exists()
            }
            "Hosts" => read_hosts(&paths().hosts_file).is_ok_and(|h| h.has_block(false)),
            _ => false,
        }
    }

    /// Restaure Microsoft Edge : tous les modules (`full`) ou seulement ceux indiqués.
    pub fn enable(&mut self, selected: &[String], full: bool) -> Outcome {
        let mut results = Vec::new();
        let heading = if full {
            "Restauration complète de Microsoft Edge".to_string()
        } else {
            let titles: Vec<&str> = selected.iter().map(|m| title(m)).collect();
            format!("Restauration : {}", titles.join(", "))
        };
        self.log(Level::Step, &heading);
        self.init_data_root();
        self.load_state();
        let order: Vec<&str> = ["Hosts", "Services", "Tasks", "Shortcuts", "Block", "Policies"]
            .into_iter()
            .filter(|m| selected.iter().any(|s| s == m))
            .collect();

        for (i, m) in order.iter().enumerate() {
            let t = title(m);
            self.progress(5 + 80 * i / order.len().max(1), t);
            let was_applied = self.state.has_module(m);
            if full && !was_applied && !Self::module_artifacts(m) {
                continue;
            }
            let fallback = !was_applied;
            let r = match *m {
                "Policies" => self.undo_policies(fallback),
                "Block" => self.undo_block(),
                "Shortcuts" => self.undo_shortcuts(),
                "Tasks" => self.undo_tasks(fallback),
                "Services" => self.undo_services(fallback),
                _ => self.undo_hosts(),
            };
            match r {
                Ok(msg) => {
                    self.state.modules.retain(|x| x != m);
                    self.log(Level::Ok, &format!("{t} : {msg}"));
                    results.push(step(m, "OK", msg));
                }
                Err(e) => {
                    self.log(Level::Error, &format!("{t} : {e}"));
                    results.push(step(m, "ERROR", e));
                }
            }
            self.save_state();
        }

        if full {
            self.progress(90, "Nettoyage final…");
            let legacy = self.legacy_repair(false);
            if !legacy.is_empty() {
                results.push(step("Legacy", "OK", format!("{} résidu(s) de la v2 nettoyé(s)", legacy.len())));
            }
            if results.iter().all(|r| r.status != "ERROR") {
                let _ = reg::delete_tree(MARKER_HIVE, MARKER_KEY);
                self.log(Level::Ok, "Microsoft Edge est restauré dans son état d'origine.");
            }
        } else if !self.state.modules.is_empty() {
            let _ = set_marker("Modules", &self.state.modules.join(","));
        }
        if results.is_empty() {
            self.log(Level::Ok, "Aucune modification à annuler : Edge est déjà dans son état par défaut.");
            results.push(step("Policies", "OK", "Aucune modification à annuler"));
        }
        self.progress(100, "Terminé");
        outcome(results)
    }

    /// Nettoie les résidus de la version 2.0 du script.
    pub fn repair(&mut self) -> Outcome {
        self.log(Level::Step, "Réparation des résidus de la version 2.0");
        self.init_data_root();
        self.load_state();
        let done = self.legacy_repair(true);
        if done.is_empty() {
            self.log(Level::Ok, "Aucun résidu détecté : rien à réparer.");
            return outcome(vec![step("Legacy", "OK", "Aucun résidu détecté")]);
        }
        outcome(vec![step("Legacy", "OK", format!("{} élément(s) réparé(s)", done.len()))])
    }

    /// Supprime les données de navigation Edge de l'utilisateur (après confirmation dans l'interface).
    pub fn clean_user_data(&mut self) -> Outcome {
        self.log(Level::Step, "Suppression des données de navigation Edge");
        let local = PathBuf::from(win::env("LOCALAPPDATA"));
        let targets: Vec<PathBuf> = ["Edge", "Edge Beta", "Edge Dev", "Edge SxS"]
            .iter()
            .map(|c| local.join("Microsoft").join(c).join("User Data"))
            .filter(|p| p.exists())
            .collect();
        if targets.is_empty() {
            self.log(Level::Ok, "Aucune donnée de navigation Edge pour cet utilisateur.");
            return outcome(vec![step("Data", "OK", "Aucune donnée Edge trouvée")]);
        }
        self.stop_edge();
        let mut freed = 0u64;
        let mut results = Vec::new();
        for t in targets {
            let size = dir_size(&t);
            match fs::remove_dir_all(&t) {
                Ok(()) => {
                    freed += size;
                    self.log(Level::Ok, &format!("Supprimé : {}", t.display()));
                }
                Err(e) => {
                    self.log(Level::Error, &format!("Échec de la suppression de {} : {e}", t.display()));
                    results.push(step("Data", "ERROR", e.to_string()));
                }
            }
        }
        let mb = (freed as f64 / 1_048_576.0 * 10.0).round() / 10.0;
        results.push(step("Data", "OK", format!("{} Mo libérés", format_decimal(mb))));
        outcome(results)
    }
}

/// Nombre décimal à la française (virgule).
pub fn format_decimal(v: f64) -> String {
    let s = format!("{v}");
    s.replace('.', ",")
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

/// Écriture du fichier hosts sans passer par un moteur (nettoyage des résidus de la v2).
fn write_hosts_plain(h: &Hosts) -> Result<(), String> {
    let file = &paths().hosts_file;
    let bytes = h.compose();
    with_writable(file, || fs::write(file, &bytes).map_err(|e| e.to_string()))?;
    flush_dns();
    Ok(())
}

/// Chemin sans le préfixe \\?\ ajouté par canonicalize.
fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix("\\\\?\\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

/// Modules demandés en ligne de commande (« Policies,Block »), dans l'ordre d'application.
pub fn resolve_modules(list: &str) -> Result<Vec<String>, String> {
    let mut wanted = Vec::new();
    for m in list.split([',', ';', ' ', '\t']).filter(|s| !s.is_empty()) {
        match MODULES.iter().find(|x| x.eq_ignore_ascii_case(m)) {
            Some(x) => wanted.push(*x),
            None => return Err(format!("Module inconnu : « {m} ». Modules disponibles : {}", MODULES.join(", "))),
        }
    }
    Ok(MODULES.iter().filter(|m| wanted.contains(m)).map(|m| m.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_les_debogueurs() {
        assert_eq!(debugger_kind(""), "None");
        assert_eq!(debugger_kind("\"C:\\Program Files\\Edge Manager\\EdgeManager.exe\" --edge-redirect"), "Redirect");
        assert_eq!(debugger_kind("\"C:\\Windows\\System32\\systray.exe\""), "Silent");
        assert_eq!(debugger_kind("cmd.exe /c exit"), "LegacyV2");
        assert_eq!(debugger_kind("\"C:\\Windows\\System32\\cmd.exe\" /C EXIT"), "LegacyV2");
        assert_eq!(debugger_kind("cmd.exe/c exit"), "Foreign");
        assert_eq!(debugger_kind("vsjitdebugger.exe"), "Foreign");
        assert_eq!(debugger_path("\"C:\\Program Files\\Edge Manager\\EdgeManager.exe\" --edge-redirect"), "C:\\Program Files\\Edge Manager\\EdgeManager.exe");
        assert_eq!(debugger_path("C:\\x.exe -a"), "C:\\x.exe");
    }

    #[test]
    fn vingt_trois_strategies() {
        assert_eq!(policy_definitions().len(), 23);
    }

    #[test]
    fn perimetre_de_restauration() {
        assert!(allowed_key("SOFTWARE\\Policies\\Microsoft\\Edge"));
        assert!(allowed_key("software\\policies\\microsoft\\edgeupdate"));
        assert!(allowed_key(&format!("{IFEO_KEY}\\msedge.exe")));
        assert!(!allowed_key("SOFTWARE\\Policies\\Microsoft\\EdgeX"));
        assert!(!allowed_key(&format!("{IFEO_KEY}\\explorer.exe")));
        assert!(!allowed_key("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run"));
    }

    #[test]
    fn modules_de_la_ligne_de_commande() {
        assert_eq!(resolve_modules("block, policies").unwrap(), ["Policies", "Block"]);
        assert!(resolve_modules("Policies,Edge").is_err());
    }

    #[test]
    fn codes_de_sortie() {
        assert_eq!(outcome(vec![step("Policies", "OK", "")]).exit_code, 0);
        assert_eq!(outcome(vec![step("Policies", "OK", ""), step("Block", "ERROR", "")]).exit_code, 2);
        assert_eq!(outcome(vec![step("Block", "ERROR", ""), step("Legacy", "OK", "")]).exit_code, 1);
        assert_eq!(failure("Droits administrateur requis pour cette action.").exit_code, 3);
    }
}

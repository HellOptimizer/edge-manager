//! Interface graphique « console de bord » et fenêtre d'avis du redirecteur.
//!
//! Le moteur travaille toujours dans un fil séparé : l'interface reste fluide pendant les
//! opérations et reçoit le journal ligne par ligne.

mod kit;
mod schematic;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::engine::{self, Engine, Event, Level, Options, Outcome, Status};
use crate::redirect::Notice;
use crate::settings::{self, Settings};
use crate::{info, update, win};
use kit::{AMBER, BG, CARD, DANGER, DIM, FAINT, RULE, SIGNAL, TEXT, TRACK, Tone};

const MUTEX: &str = if cfg!(debug_assertions) {
    // Version de développement : verrou distinct, pour l'essayer à côté de la version installée
    "Local\\Helloptimizer.EdgeManager.Gui.Dev"
} else {
    "Local\\Helloptimizer.EdgeManager.Gui"
};
const NOTICE_TITLE: &str = "Edge Manager - avis";

const SEARCH_ENGINES: [(&str, &str); 6] = [
    ("bing", "Bing"),
    ("google", "Google"),
    ("duckduckgo", "DuckDuckGo"),
    ("qwant", "Qwant"),
    ("ecosia", "Ecosia"),
    ("brave", "Brave Search"),
];

// ─── Démarrage ──────────────────────────────────────────────────────────────

fn options(viewport: egui::ViewportBuilder) -> eframe::NativeOptions {
    let mut o = eframe::NativeOptions { viewport, centered: true, persist_window: false, ..Default::default() };
    // Carte graphique intégrée de préférence : l'interface est légère
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut o.wgpu_options.wgpu_setup {
        setup.power_preference = wgpu::PowerPreference::LowPower;
    }
    o
}

fn start_failed(error: eframe::Error) -> i32 {
    win::error_box(&format!(
        "L'interface d'Edge Manager n'a pas pu s'afficher :\n{error}\n\nLa ligne de commande reste disponible\u{a0}: EdgeManager.exe /help"
    ));
    1
}

pub fn run(args: &[String]) -> i32 {
    // Une seule fenêtre à la fois : on ramène celle qui est déjà ouverte
    if win::mutex_exists(MUTEX) {
        win::activate_window(info::NAME);
        return 0;
    }
    let no_elevate = args.iter().any(|a| a.trim_start_matches(['/', '-']).eq_ignore_ascii_case("no-elevate"));
    if !win::is_admin() && !no_elevate && win::start_elevated(&win::join_args(args)).is_some() {
        return 0;
    }
    // Élévation refusée ou non demandée : l'interface s'ouvre en lecture seule
    let mutex = win::claim_mutex(MUTEX);
    let viewport = egui::ViewportBuilder::default()
        .with_title(info::NAME)
        .with_inner_size([1240.0, 800.0])
        .with_min_inner_size([1060.0, 680.0])
        .with_icon(Arc::new(egui::IconData::default()));
    let result = eframe::run_native(info::NAME, options(viewport), Box::new(|cc| Ok(Box::new(App::new(cc)))));
    if let Some(m) = mutex {
        win::release_mutex(m);
    }
    match result {
        Ok(()) => 0,
        Err(e) => start_failed(e),
    }
}

// ─── Fenêtre principale ─────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Dashboard,
    Modules,
    Journal,
    Options,
    About,
}

struct LogLine {
    time: String,
    level: Level,
    text: String,
}

enum Msg {
    Status(Box<Status>),
    Log(Level, String),
    Progress(u8, String),
    Done { outcome: Outcome, success: String, status: Box<Status> },
    Update(Result<update::Release, String>),
}

/// Action en attente d'une confirmation.
#[derive(Clone)]
enum Pending {
    AskDisable { modules: Vec<String>, dashboard: bool },
    RunDisable { modules: Vec<String>, dashboard: bool },
    RunEnable(Option<Vec<String>>),
    RunRepair,
    RunClean,
    ApplyRedirect(bool),
    Open(&'static str),
}

struct Dialog {
    title: String,
    text: String,
    bullets: Vec<String>,
    danger: bool,
    /// Boutons de droite à gauche : le premier est l'action principale.
    buttons: Vec<(String, Tone, Option<Pending>)>,
}

struct Busy {
    label: String,
    progress: u8,
    step: String,
    module: Option<&'static str>,
}

enum UpdateState {
    Idle,
    Checking,
    Done(update::Release),
    Failed(String),
}

struct Toast {
    color: Color32,
    text: String,
    until: f64,
}

struct App {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    page: Page,
    status: Option<Status>,
    read_only: bool,
    settings: Settings,
    selection: [bool; 6],
    focus_module: Option<&'static str>,
    log: Vec<LogLine>,
    busy: Option<Busy>,
    dialog: Option<Dialog>,
    toast: Option<Toast>,
    update: UpdateState,
    frames: u32,
    /// Instant de la dernière lecture de l'état : départ de l'animation de l'instrument.
    status_since: f64,
    /// Hauteur de la colonne de droite du tableau de bord, pour aligner la carte de l'instrument.
    summary_h: f32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        kit::install_fonts(&cc.egui_ctx);
        kit::install_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let settings = Settings::load();
        let mut selection = [false; 6];
        for (i, id) in engine::MODULES.iter().enumerate() {
            selection[i] = settings.custom_modules.iter().any(|m| m == id);
        }
        let mut app = App {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            page: Page::Dashboard,
            status: None,
            read_only: !win::is_admin(),
            settings,
            selection,
            focus_module: None,
            log: Vec::new(),
            busy: None,
            dialog: None,
            toast: None,
            update: UpdateState::Idle,
            frames: 0,
            status_since: 0.0,
            summary_h: 0.0,
        };
        app.push_log(Level::Info, &format!("{} {} - session ouverte", info::NAME, info::VERSION));
        if app.read_only {
            app.push_log(Level::Warn, "Lecture seule\u{a0}: droits administrateur non accordés.");
        }
        app.refresh();
        // Version de développement : page d'ouverture choisie, pour les captures d'écran
        if cfg!(debug_assertions) {
            app.page = match std::env::var("EDGEMANAGER_PAGE").as_deref() {
                Ok("modules") => Page::Modules,
                Ok("journal") => Page::Journal,
                Ok("options") => Page::Options,
                Ok("apropos") => Page::About,
                _ => Page::Dashboard,
            };
        }
        app
    }

    fn push_log(&mut self, level: Level, text: &str) {
        let now = win::now_text();
        self.log.push(LogLine { time: now.get(11..).unwrap_or(&now).to_string(), level, text: text.to_string() });
    }

    fn toast(&mut self, color: Color32, text: impl Into<String>) {
        let now = self.ctx.input(|i| i.time);
        self.toast = Some(Toast { color, text: text.into(), until: now + 5.0 });
    }

    /// Relit l'état du poste en arrière-plan (registre, services, tâches, WMI).
    fn refresh(&self) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _com = win::Com::init();
            let _ = tx.send(Msg::Status(Box::new(engine::status())));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Status(s) => {
                    self.status = Some(*s);
                    self.status_since = self.ctx.input(|i| i.time);
                }
                Msg::Log(level, text) => self.push_log(level, &text),
                Msg::Progress(p, text) => {
                    if let Some(b) = &mut self.busy {
                        b.progress = p;
                        b.module = engine::MODULES.iter().copied().find(|id| engine::title(id) == text);
                        b.step = text;
                    }
                }
                Msg::Done { outcome, success, status } => {
                    self.busy = None;
                    self.status = Some(*status);
                    self.status_since = self.ctx.input(|i| i.time);
                    if outcome.success {
                        self.toast(SIGNAL, success);
                    } else if outcome.exit_code == 2 {
                        self.toast(AMBER, "Opération terminée avec des erreurs\u{a0}: le détail figure dans le journal.");
                    } else {
                        let why = outcome.results.iter().find(|r| r.status == "ERROR").map(|r| r.message.clone()).unwrap_or_default();
                        self.toast(DANGER, format!("L'opération a échoué. {why}"));
                    }
                }
                Msg::Update(r) => {
                    self.update = match r {
                        Ok(rel) => UpdateState::Done(rel),
                        Err(e) => UpdateState::Failed(e),
                    }
                }
            }
        }
    }

    // ─── Actions ────────────────────────────────────────────────────────────

    fn writable(&mut self) -> bool {
        if self.read_only {
            self.toast(AMBER, "Mode lecture seule\u{a0}: relancez Edge Manager en administrateur pour modifier la configuration.");
            return false;
        }
        self.busy.is_none()
    }

    fn engine_options(&self, with_redirect: bool) -> Options {
        Options {
            redirector_source: if with_redirect { std::env::current_exe().ok() } else { None },
            search_engine: self.settings.search_engine.clone(),
            restore_point: false,
        }
    }

    fn start(&mut self, label: &str, success: &str, options: Options, work: impl FnOnce(&mut Engine) -> Outcome + Send + 'static) {
        self.busy = Some(Busy { label: label.into(), progress: 0, step: String::new(), module: None });
        let (tx, ctx, success) = (self.tx.clone(), self.ctx.clone(), success.to_string());
        std::thread::spawn(move || {
            let _com = win::Com::init();
            let (sink_tx, sink_ctx) = (tx.clone(), ctx.clone());
            let sink: Box<dyn Fn(Event) + Send> = Box::new(move |e| {
                let _ = sink_tx.send(match e {
                    Event::Log(level, text) => Msg::Log(level, text),
                    Event::Progress(p, text) => Msg::Progress(p, text),
                });
                sink_ctx.request_repaint();
            });
            let mut engine = Engine::new(options, sink);
            let outcome = work(&mut engine);
            drop(engine);
            let status = Box::new(engine::status());
            let _ = tx.send(Msg::Done { outcome, success, status });
            ctx.request_repaint();
        });
    }

    fn execute(&mut self, pending: Pending) {
        match pending {
            Pending::AskDisable { modules, dashboard } => self.ask_disable(modules, dashboard, true),
            Pending::RunDisable { modules, dashboard } => {
                if !self.writable() {
                    return;
                }
                let mut options = self.engine_options(self.settings.redirect);
                options.restore_point = self.settings.restore_point;
                let success = if dashboard { "Microsoft Edge a été désactivé." } else { "Modules appliqués avec succès." };
                self.start("Désactivation de Microsoft Edge…", success, options, move |e| e.disable(&modules));
            }
            Pending::RunEnable(modules) => {
                if !self.writable() {
                    return;
                }
                let options = self.engine_options(false);
                match modules {
                    None => self.start("Restauration de Microsoft Edge…", "Microsoft Edge a été restauré dans son état d'origine.", options, |e| {
                        e.enable(&engine::MODULES.map(String::from), true)
                    }),
                    Some(m) => self.start("Restauration des modules…", "Modules restaurés.", options, move |e| e.enable(&m, false)),
                }
            }
            Pending::RunRepair => {
                if self.writable() {
                    let options = self.engine_options(false);
                    self.start("Réparation en cours…", "Résidus de la version 2.0 nettoyés.", options, |e| e.repair());
                }
            }
            Pending::RunClean => {
                if self.writable() {
                    let options = self.engine_options(false);
                    self.start("Suppression des données Edge…", "Données de navigation Edge supprimées.", options, |e| e.clean_user_data());
                }
            }
            Pending::ApplyRedirect(on) => {
                if self.writable() {
                    let options = self.engine_options(on);
                    let success = if on { "Redirection des liens activée." } else { "Blocage silencieux activé." };
                    self.start("Mise à jour du blocage…", success, options, |e| e.disable(&["Block".to_string()]));
                }
            }
            Pending::Open(target) => {
                win::shell_open(target);
            }
        }
    }

    fn ask_disable(&mut self, modules: Vec<String>, dashboard: bool, default_checked: bool) {
        if !self.writable() {
            return;
        }
        if modules.is_empty() {
            self.toast(AMBER, "Sélectionnez au moins un module.");
            return;
        }
        let Some(s) = &self.status else { return };
        let has_block = modules.iter().any(|m| m == "Block");
        if s.default_browser.is_edge && has_block && !default_checked {
            self.dialog = Some(Dialog {
                title: "Edge est votre navigateur par défaut".into(),
                text: "Une fois Edge bloqué, les liens ne pourront plus s'ouvrir automatiquement. Choisissez d'abord un autre navigateur par défaut dans les paramètres Windows.".into(),
                bullets: vec![],
                danger: false,
                buttons: vec![
                    ("Choisir un navigateur".into(), Tone::Primary, Some(Pending::Open("ms-settings:defaultapps"))),
                    ("Continuer quand même".into(), Tone::Secondary, Some(Pending::AskDisable { modules, dashboard })),
                    ("Annuler".into(), Tone::Quiet, None),
                ],
            });
            return;
        }
        let mut bullets: Vec<String> = modules
            .iter()
            .map(|m| {
                let t = engine::module_info(m).name.to_string();
                if m == "Block" && self.settings.redirect { format!("{t} (avec redirection des liens)") } else { t }
            })
            .collect();
        if s.edge_processes > 0 && has_block {
            bullets.push("!Edge est ouvert\u{a0}: il va être fermé (les onglets non enregistrés seront perdus).".into());
        }
        if modules.iter().any(|m| m == "Tasks" || m == "Services") {
            bullets.push("!Les mises à jour automatiques de WebView2 seront suspendues.".into());
        }
        if modules.iter().any(|m| m == "Hosts") {
            bullets.push("!Microsoft Defender peut signaler la modification du fichier hosts.".into());
        }
        if !s.legacy.is_empty() {
            bullets.push("Les résidus de la version 2.0 seront nettoyés au passage.".into());
        }
        if self.settings.restore_point {
            bullets.push("Un point de restauration système sera créé au préalable.".into());
        }
        self.dialog = Some(Dialog {
            title: if dashboard { "Désactiver Microsoft Edge\u{a0}?" } else { "Appliquer les modules sélectionnés\u{a0}?" }.into(),
            text: "Les protections suivantes vont être appliquées. Tout reste réversible à l'aide de «\u{a0}Restaurer Edge\u{a0}».".into(),
            bullets,
            danger: false,
            buttons: vec![
                (if dashboard { "Désactiver Edge" } else { "Appliquer" }.into(), Tone::Primary, Some(Pending::RunDisable { modules, dashboard })),
                ("Annuler".into(), Tone::Quiet, None),
            ],
        });
    }

    fn ask_enable(&mut self, modules: Option<Vec<String>>) {
        if !self.writable() {
            return;
        }
        if modules.as_ref().is_some_and(|m| m.is_empty()) {
            self.toast(AMBER, "Sélectionnez au moins un module.");
            return;
        }
        let full = modules.is_none();
        let bullets = match &modules {
            None => vec![
                "Toutes les modifications d'Edge Manager sont annulées.".to_string(),
                "Les valeurs d'origine du registre, des services et des tâches sont rétablies.".into(),
                "Les raccourcis retirés sont remis en place.".into(),
            ],
            Some(m) => m.iter().map(|id| engine::module_info(id).name.to_string()).collect(),
        };
        self.dialog = Some(Dialog {
            title: if full { "Restaurer Microsoft Edge\u{a0}?" } else { "Restaurer les modules sélectionnés\u{a0}?" }.into(),
            text: if full {
                "Edge retrouvera exactement l'état dans lequel il se trouvait avant l'intervention d'Edge Manager."
            } else {
                "Les modules suivants vont être retirés et leurs valeurs d'origine rétablies."
            }
            .into(),
            bullets,
            danger: false,
            buttons: vec![("Restaurer".into(), Tone::Primary, Some(Pending::RunEnable(modules))), ("Annuler".into(), Tone::Quiet, None)],
        });
    }

    fn ask_repair(&mut self) {
        if !self.writable() {
            return;
        }
        let Some(s) = &self.status else { return };
        if s.legacy.is_empty() {
            self.dialog = Some(Dialog {
                title: "Aucun résidu détecté".into(),
                text: "Ce poste ne contient aucun réglage hérité de la version 2.0.".into(),
                bullets: vec![],
                danger: false,
                buttons: vec![("OK".into(), Tone::Primary, None)],
            });
            return;
        }
        let bullets = s.legacy.iter().map(|l| l.description.clone()).collect();
        self.dialog = Some(Dialog {
            title: "Réparer les résidus de la version 2.0\u{a0}?".into(),
            text: "Les réglages incorrects ou inutiles suivants vont être retirés\u{a0}:".into(),
            bullets,
            danger: false,
            buttons: vec![("Réparer".into(), Tone::Primary, Some(Pending::RunRepair)), ("Annuler".into(), Tone::Quiet, None)],
        });
    }

    fn ask_clean(&mut self) {
        if !self.writable() {
            return;
        }
        let user = win::env("USERNAME");
        self.dialog = Some(Dialog {
            title: "Supprimer les données de navigation Edge\u{a0}?".into(),
            text: format!("Cette opération est irréversible. Les éléments suivants de l'utilisateur {user} seront définitivement effacés\u{a0}:"),
            bullets: vec![
                "Favoris et historique".into(),
                "Mots de passe et données de formulaires enregistrés".into(),
                "Extensions, cookies et cache".into(),
                "!Edge sera fermé s'il est ouvert.".into(),
            ],
            danger: true,
            buttons: vec![("Supprimer définitivement".into(), Tone::Danger, Some(Pending::RunClean)), ("Annuler".into(), Tone::Quiet, None)],
        });
    }

    fn relaunch_elevated(&mut self) {
        if win::start_elevated("").is_some() {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.toast(AMBER, "Élévation refusée\u{a0}: Edge Manager reste en lecture seule.");
        }
    }

    fn export_report(&mut self) {
        let name = format!("EdgeManager_rapport_{}.txt", win::now_stamp());
        let Some(path) = win::save_dialog("Exporter un rapport", &name, "Fichier texte", "*.txt") else { return };
        let mut r = String::new();
        let line = |r: &mut String, s: &str| {
            r.push_str(s);
            r.push_str("\r\n");
        };
        line(&mut r, &format!("EDGE MANAGER {} - RAPPORT DE POSTE", info::VERSION));
        let now = win::now_text();
        line(&mut r, &format!("Généré le {}/{}/{} {}", &now[8..10], &now[5..7], &now[..4], &now[11..]));
        line(&mut r, &"=".repeat(72));
        if let Some(s) = &self.status {
            let (title, _) = verdict(s);
            line(&mut r, &format!("Ordinateur            : {}", s.computer_name));
            line(&mut r, &format!("Utilisateur           : {}", s.user_name));
            line(&mut r, &format!("Système               : {}", s.os_name));
            line(&mut r, &format!("Verdict               : {title}"));
            line(&mut r, &format!("Microsoft Edge        : {}", if s.edge.installed { format!("{} ({})", s.edge.version, s.edge.channels) } else { "Non installé".into() }));
            line(&mut r, &format!("WebView2 Runtime      : {}", if s.webview2.installed { s.webview2.version.as_str() } else { "Absent" }));
            line(&mut r, &format!("Navigateur par défaut : {} [{}]", s.default_browser.name, s.default_browser.prog_id));
            line(&mut r, &format!("Processus Edge        : {}", s.edge_processes));
            line(&mut r, &format!("Dernière application  : {}", if s.last_applied.is_empty() { "-" } else { &s.last_applied }));
            line(&mut r, "");
            line(&mut r, "MODULES");
            for m in &s.modules {
                line(&mut r, &format!("  {:<26}{:<15}{}", m.title, m.state, m.detail));
            }
            if !s.legacy.is_empty() {
                line(&mut r, "");
                line(&mut r, "RÉSIDUS DE LA VERSION 2.0");
                for l in &s.legacy {
                    line(&mut r, &format!("  - {}", l.description));
                }
            }
        }
        line(&mut r, "");
        line(&mut r, "JOURNAL DE LA SESSION");
        for l in &self.log {
            line(&mut r, &format!("{} [{:<5}] {}", l.time, l.level.tag(), l.text));
        }
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(r.as_bytes());
        match std::fs::write(&path, bytes) {
            Ok(()) => self.toast(SIGNAL, format!("Rapport enregistré : {}", path.display())),
            Err(e) => self.toast(DANGER, format!("Enregistrement impossible : {e}")),
        }
    }

    fn check_update(&mut self) {
        self.update = UpdateState::Checking;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Update(update::latest()));
            ctx.request_repaint();
        });
    }

    fn open_folder(&mut self, dir: &std::path::Path) {
        if dir.exists() {
            win::shell_open(&dir.to_string_lossy());
        } else {
            self.toast(DIM, "Ce dossier n'existe pas encore\u{a0}: il sera créé à la première opération.");
        }
    }
}

/// Verdict principal et phrase d'explication (mêmes textes que la version 3).
fn verdict(s: &Status) -> (String, String) {
    let browser = if s.default_browser.name.is_empty() { "votre navigateur par défaut".to_string() } else { s.default_browser.name.clone() };
    match s.overall.as_str() {
        "Protected" => {
            let title = if s.edge.installed { "Microsoft Edge est désactivé" } else { "Microsoft Edge est bloqué" };
            let mut text = if s.edge.installed {
                "Edge ne peut plus être lancé ni mis à jour sur ce poste.".to_string()
            } else {
                "Edge n'est pas installé\u{a0}: sa réinstallation et toute exécution future sont bloquées.".to_string()
            };
            if s.block_mode == "Redirect" {
                text.push_str(&format!(" Les liens qui lui étaient destinés s'ouvrent dans {browser}."));
            }
            (title.into(), text)
        }
        "Partial" => (
            "Protection partielle".into(),
            if s.module_state("Block") == "Applied" {
                "Edge est bloqué, mais certaines stratégies ne sont pas en place. Désactivez Edge à nouveau pour compléter la protection."
            } else {
                "Certaines protections sont en place, mais Edge peut encore être lancé. Désactivez Edge pour compléter la protection."
            }
            .into(),
        ),
        _ if s.edge.installed => (
            "Microsoft Edge est actif".into(),
            "Aucune protection n'est appliquée. «\u{a0}Désactiver Edge\u{a0}» bloque son exécution et ses mises à jour, de façon entièrement réversible.".into(),
        ),
        _ => (
            "Microsoft Edge n'est pas installé".into(),
            "Windows Update ou Microsoft Edge Update peuvent toutefois le réinstaller. Appliquez la protection pour l'en empêcher.".into(),
        ),
    }
}

fn profile_name(applied: &[String]) -> &'static str {
    let has = |list: &[&str]| list.len() == applied.len() && list.iter().all(|m| applied.iter().any(|a| a == m));
    if has(&engine::MODULES) {
        "Strict"
    } else if has(&engine::RECOMMENDED) {
        "Recommandé"
    } else {
        "Personnalisé"
    }
}

/// « 2026-11-24 16:27:32 » → « 24/11/2026 à 16:27 ».
fn french_date(text: &str) -> Option<String> {
    (text.len() >= 16).then(|| format!("{}/{}/{} à {}", &text[8..10], &text[5..7], &text[..4], &text[11..16]))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        // Barre de titre et icône : appliquées dès que la fenêtre existe
        if self.frames < 3 {
            self.frames += 1;
            win::paint_title_bar(info::NAME, [0x0C, 0x0C, 0x0E], [0xA1, 0xA1, 0xA6], [0x1E, 0x1E, 0x22]);
            win::set_window_icon(info::NAME);
        }
        // Version de développement : ouvre la confirmation de désactivation dès que l'état est lu,
        // pour les captures d'écran (EDGEMANAGER_PAGE=dialogue)
        if cfg!(debug_assertions) && self.status.is_some() && std::env::var("EDGEMANAGER_PAGE").as_deref() == Ok("dialogue") {
            let id = ui.scope_id().with("apercu-dialogue");
            if !ui.ctx().data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(id), true)) {
                let read_only = std::mem::replace(&mut self.read_only, false);
                let modules = self.settings.selected_modules();
                self.ask_disable(modules, true, false);
                self.read_only = read_only;
            }
        }
        if self.busy.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }

        self.top_bar(ui);
        egui::CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).id_salt(self.page as u8).show(ui, |ui| {
                // Colonne centrée, avec au moins 40 px de marge de chaque côté
                let avail = ui.available_width();
                let width = (avail - 80.0).min(1160.0);
                let side = ((avail - width) / 2.0).floor();
                ui.add_space(26.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        match self.page {
                            Page::Dashboard => self.dashboard(ui),
                            Page::Modules => self.modules(ui),
                            Page::Journal => self.journal(ui),
                            Page::Options => self.options_page(ui),
                            Page::About => self.about(ui),
                        }
                    });
                });
                ui.add_space(28.0);
            });
        });
        self.show_dialog(ui.ctx());
        self.show_toast(ui.ctx());
    }
}

impl App {
    // ─── Barre du haut ──────────────────────────────────────────────────────

    fn top_bar(&mut self, ui: &mut Ui) {
        egui::Panel::top("barre")
            .exact_size(64.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 26, right: 22, top: 0, bottom: 0 }))
            .show(ui, |ui| {
                let bar = ui.max_rect();
                let full = ui.clip_rect();
                ui.painter().hline(full.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, Color32::from_rgb(0x1E, 0x1E, 0x22)));
                // Navigation centrée dans la fenêtre
                if let Some(page) = nav(ui, self.page, pos2(full.center().x, bar.center().y)) {
                    self.page = page;
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    // Marque : un anneau et son centre, comme l'instrument du tableau de bord
                    let (mark, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui.painter().circle_stroke(mark.center(), 9.0, Stroke::new(2.4, SIGNAL));
                    ui.painter().circle_filled(mark.center(), 3.4, SIGNAL);
                    ui.label(egui::RichText::new(info::NAME).font(kit::strong(15.5)).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if kit::button(ui, "Soutenir", Tone::Secondary, true).on_hover_text("Soutenir Hell Optimizer par un don").clicked() {
                            win::shell_open(info::DONATE_URL);
                        }
                        let (word, color) = if self.read_only { ("Lecture seule", AMBER) } else { ("Administrateur", SIGNAL) };
                        kit::pill(ui, word, color);
                    });
                });
            });
    }

    // ─── Tableau de bord ────────────────────────────────────────────────────

    fn dashboard(&mut self, ui: &mut Ui) {
        let Some(s) = self.status.clone() else {
            ui.add_space(60.0);
            ui.horizontal(|ui| {
                ui.spinner();
                kit::para(ui, "Lecture de l'état du poste…", kit::ui(15.0), DIM);
            });
            return;
        };
        self.banners(ui, &s);

        // Deux colonnes : l'instrument à gauche, le verdict et les commandes à droite
        let total = ui.available_width();
        let gap = 18.0;
        let left = (total * 0.56).floor();
        let right = total - left - gap;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left);
                let working = self.busy.as_ref().and_then(|b| b.module);
                let min_height = self.summary_h - 44.0;
                let r = block(ui, |ui| schematic::show(ui, &s, working, self.status_since, min_height));
                if let Some(id) = r.inner {
                    self.focus_module = Some(id);
                    self.page = Page::Modules;
                }
            });
            ui.add_space(gap);
            let r = ui.allocate_ui_with_layout(vec2(right, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(right);
                self.summary(ui, &s);
            });
            self.summary_h = r.response.rect.height();
        });
    }

    fn summary(&mut self, ui: &mut Ui, s: &Status) {
        ui.spacing_mut().item_spacing.y = 14.0;
        let (title, text) = verdict(s);
        block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.add(egui::Label::new(egui::RichText::new(format!("{}  ·  {}", s.computer_name, s.os_name)).font(kit::ui(12.5)).color(FAINT)).truncate());
            kit::para(ui, &title, kit::strong(24.0), TEXT);
            kit::para(ui, &text, kit::ui(14.0), DIM);
        });

        let browser = if s.default_browser.name.is_empty() { "le navigateur par défaut".to_string() } else { s.default_browser.name.clone() };
        let profile = if s.applied_modules.is_empty() {
            "aucun".to_string()
        } else {
            let date = french_date(&s.last_applied).map(|d| format!("  ·  {d}")).unwrap_or_default();
            format!("{}{date}", profile_name(&s.applied_modules))
        };
        let links = match s.block_mode.as_str() {
            "Redirect" => format!("ouverts dans {browser}"),
            "Silent" => "bloqués sans redirection".to_string(),
            _ => "—".to_string(),
        };
        let search = SEARCH_ENGINES.iter().find(|(id, _)| *id == s.search_engine).map(|(_, l)| l.to_string()).unwrap_or_else(|| "—".into());
        let mut rows: Vec<(&str, String, Color32)> = vec![
            ("Profil appliqué", profile, DIM),
            ("Liens destinés à Edge", links, if s.default_browser.is_edge { AMBER } else { DIM }),
            ("Recherche Windows", search, DIM),
            ("Microsoft Edge", if s.edge.installed { s.edge.version.clone() } else { "non installé".into() }, DIM),
            ("WebView2 Runtime", if s.webview2.installed { s.webview2.version.clone() } else { "absent".into() }, DIM),
        ];
        if s.edge_processes > 0 {
            rows.push(("Processus Edge ouverts", s.edge_processes.to_string(), AMBER));
        }
        kit::card(ui, 20, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let n = rows.len();
            for (i, (label, value, color)) in rows.into_iter().enumerate() {
                list_row(ui, label, &value, color);
                if i + 1 < n {
                    kit::separator(ui, 0.0);
                }
            }
        });
        block(ui, |ui| self.controls(ui, s));
    }

    fn controls(&mut self, ui: &mut Ui, s: &Status) {
        if let Some(b) = &self.busy {
            kit::para(ui, &b.label, kit::strong(15.0), TEXT);
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(3), TRACK);
            let filled = egui::Rect::from_min_size(r.min, vec2((r.width() * f32::from(b.progress) / 100.0).max(6.0), r.height()));
            ui.painter().rect_filled(filled, CornerRadius::same(3), SIGNAL);
            ui.add_space(4.0);
            ui.label(egui::RichText::new(format!("{}\u{a0}%  ·  {}", b.progress, b.step)).font(kit::ui(13.0)).color(DIM));
            return;
        }
        ui.spacing_mut().item_spacing.y = 8.0;
        kit::para(ui, "Profil de désactivation", kit::strong(14.5), TEXT);
        let mut preset = self.settings.preset.clone();
        if kit::segmented(ui, &[("Recommended", "Recommandé"), ("Strict", "Strict")], &mut preset, true) {
            self.settings.preset = preset;
            self.settings.save();
        }
        let hint = if self.settings.preset == "Strict" {
            "Tous les modules, y compris services, tâches et hosts. Suspend les mises à jour de WebView2."
        } else {
            "Stratégies, blocage et raccourcis. WebView2 continue de se mettre à jour."
        };
        kit::para(ui, hint, kit::ui(13.0), DIM);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let can = !self.read_only;
            if kit::button(ui, "Désactiver Edge", Tone::Primary, can).clicked() {
                let mods = self.settings.selected_modules();
                self.ask_disable(mods, true, false);
            }
            let any = !s.applied_modules.is_empty() || s.overall != "Unprotected";
            if kit::button(ui, "Restaurer Edge", Tone::Secondary, can && any).clicked() {
                self.ask_enable(None);
            }
        });
    }

    fn banners(&mut self, ui: &mut Ui, s: &Status) {
        let mut shown = false;
        let busy = self.busy.is_some();
        if self.read_only {
            shown = true;
            if kit::banner(ui, AMBER, "Mode lecture seule", "Les droits administrateur sont nécessaires pour modifier la configuration.", Some("Relancer en administrateur"), true) {
                self.relaunch_elevated();
            }
        }
        let writable = !self.read_only && !busy;
        if s.module_state("Block") == "Partial" && s.block_mode == "Broken" {
            shown = true;
            if kit::banner(
                ui,
                DANGER,
                "Le redirecteur d'Edge Manager est introuvable",
                "Windows ne peut plus traiter les liens destinés à Edge. Réappliquez le blocage pour corriger.",
                Some("Réappliquer"),
                writable,
            ) {
                self.ask_disable(vec!["Block".into()], false, false);
            }
        }
        let undone = s.undone();
        if !undone.is_empty() {
            shown = true;
            let n = undone.len();
            let names: Vec<&str> = undone.iter().map(|id| s.module(id).map(|m| m.title.as_str()).unwrap_or(id)).collect();
            let title = if n == 1 { "Un module ne protège plus ce poste".to_string() } else { format!("{n} modules ne protègent plus ce poste") };
            let text = format!(
                "Appliqué{} avec Edge Manager, {} plus en place, souvent après une mise à jour de Windows ou d'Edge\u{a0}: {}.",
                if n > 1 { "s" } else { "" },
                if n > 1 { "ils ne sont" } else { "il n'est" },
                names.join(", ")
            );
            if kit::banner(ui, AMBER, &title, &text, Some("Réappliquer"), writable) {
                self.ask_disable(undone, false, false);
            }
        }
        if !s.legacy.is_empty() {
            shown = true;
            let mut text: Vec<&str> = s.legacy.iter().take(3).map(|l| l.description.as_str()).collect();
            if s.legacy.len() > 3 {
                text.push("…");
            }
            if kit::banner(ui, AMBER, &format!("{} résidu(s) de l'ancienne version 2.0 détecté(s)", s.legacy.len()), &text.join(" · "), Some("Réparer"), writable) {
                self.ask_repair();
            }
        }
        if s.default_browser.is_edge {
            shown = true;
            if kit::banner(
                ui,
                DIM,
                "Microsoft Edge est votre navigateur par défaut",
                "Choisissez un autre navigateur avant de désactiver Edge pour que vos liens continuent de s'ouvrir.",
                Some("Choisir un navigateur"),
                true,
            ) {
                win::shell_open("ms-settings:defaultapps");
            }
        }
        if shown {
            ui.add_space(8.0);
        }
    }

    // ─── Modules ────────────────────────────────────────────────────────────

    fn modules(&mut self, ui: &mut Ui) {
        kit::heading(
            ui,
            "Modules",
            "Choisissez précisément les protections à appliquer ou à retirer. Chaque modification est mémorisée avec sa valeur d'origine et reste entièrement réversible.",
        );
        let status = self.status.clone();
        let focus = self.focus_module.take();
        let enabled = self.busy.is_none();
        let mut changed = false;
        let count = engine::MODULE_INFO.len();
        kit::card(ui, 20, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, info) in engine::MODULE_INFO.iter().enumerate() {
                let link = status.as_ref().map(|s| schematic::link_of(s, info.id)).unwrap_or(schematic::Link::Off);
                let (word, color, filled) = schematic::state_word(link);
                let detail = status.as_ref().and_then(|s| s.module(info.id)).map(|m| m.detail.clone()).unwrap_or_default();
                let row = ui.vertical(|ui| {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if kit::checkbox(ui, &mut self.selection[i], info.name, enabled).changed() {
                            changed = true;
                        }
                        if info.recommended {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new("Recommandé").font(kit::ui(12.5)).color(FAINT));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(kit::state_width(ui, word), 18.0), Sense::hover());
                            kit::state_word(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, word, color, filled);
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(36.0);
                        ui.vertical(|ui| {
                            ui.set_max_width(ui.available_width().min(820.0));
                            ui.spacing_mut().item_spacing.y = 4.0;
                            kit::para(ui, info.what, kit::ui(14.0), DIM);
                            kit::para(ui, info.note, kit::ui(13.0), FAINT);
                            if !detail.is_empty() {
                                ui.label(egui::RichText::new(&detail).font(kit::strong(13.0)).color(if link == schematic::Link::Live { SIGNAL } else { DIM }));
                            }
                        });
                    });
                    ui.add_space(16.0);
                });
                if i + 1 < count {
                    kit::separator(ui, 36.0);
                }
                if focus == Some(info.id) {
                    row.response.scroll_to_me(Some(Align::Center));
                }
            }
        });
        if changed {
            self.settings.custom_modules = engine::MODULES.iter().zip(self.selection).filter(|(_, on)| *on).map(|(m, _)| m.to_string()).collect();
            self.settings.save();
        }
        ui.add_space(14.0);
        let selected: Vec<String> = self.settings.custom_modules.clone();
        let can = !self.read_only && enabled;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if kit::button(ui, "Appliquer la sélection", Tone::Primary, can).clicked() {
                self.ask_disable(selected.clone(), false, false);
            }
            if kit::button(ui, "Restaurer la sélection", Tone::Secondary, can).clicked() {
                self.ask_enable(Some(selected.clone()));
            }
            let set = |f: &dyn Fn(&str) -> bool, app: &mut App| {
                for (i, id) in engine::MODULES.iter().enumerate() {
                    app.selection[i] = f(id);
                }
                app.settings.custom_modules = engine::MODULES.iter().filter(|m| f(m)).map(|m| m.to_string()).collect();
                app.settings.save();
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if kit::button(ui, "Aucun", Tone::Quiet, enabled).clicked() {
                    set(&|_| false, self);
                }
                if kit::button(ui, "Tout sélectionner", Tone::Quiet, enabled).clicked() {
                    set(&|_| true, self);
                }
                if kit::button(ui, "Sélection recommandée", Tone::Quiet, enabled).clicked() {
                    set(&|m| engine::RECOMMENDED.contains(&m), self);
                }
            });
        });
    }

    // ─── Journal ────────────────────────────────────────────────────────────

    fn journal(&mut self, ui: &mut Ui) {
        kit::heading(ui, "Journal", "Déroulé des opérations de cette session. Le journal complet est conservé sur le poste.");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if kit::button(ui, "Copier", Tone::Secondary, !self.log.is_empty()).clicked() {
                let text: Vec<String> = self.log.iter().map(|l| format!("{} [{:<5}] {}", l.time, l.level.tag(), l.text)).collect();
                ui.ctx().copy_text(text.join("\r\n"));
                self.toast(SIGNAL, "Journal copié dans le presse-papiers.");
            }
            if kit::button(ui, "Ouvrir le dossier des journaux", Tone::Secondary, true).clicked() {
                let dir = engine::paths().log_file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                self.open_folder(&dir);
            }
        });
        ui.add_space(10.0);
        Frame::new().fill(CARD).corner_radius(kit::R_CARD).inner_margin(Margin::symmetric(22, 18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(360.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            if self.log.is_empty() {
                kit::para(ui, "Aucune opération pour l'instant.", kit::ui(14.0), FAINT);
            }
            for l in &self.log {
                if l.level == Level::Step {
                    ui.add_space(8.0);
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.label(egui::RichText::new(&l.time).font(kit::mono(12.0)).color(FAINT));
                    let color = match l.level {
                        Level::Ok => SIGNAL,
                        Level::Warn => AMBER,
                        Level::Error => DANGER,
                        Level::Step => TEXT,
                        _ => DIM,
                    };
                    ui.label(egui::RichText::new(format!("{:<5}", l.level.tag())).font(kit::mono(12.0)).color(color));
                    let font = if l.level == Level::Step { kit::strong(14.0) } else { kit::ui(14.0) };
                    kit::para(ui, &l.text, font, if l.level == Level::Step { TEXT } else { DIM });
                });
            }
        });
    }

    // ─── Outils et options ──────────────────────────────────────────────────

    fn options_page(&mut self, ui: &mut Ui) {
        kit::heading(ui, "Outils et options", "Personnalisez le comportement d'Edge Manager et accédez aux outils de maintenance.");
        let busy = self.busy.is_some();

        kit::section(ui, "Redirection");
        let mut redirect = self.settings.redirect;
        let mut engine_id = self.settings.search_engine.clone();
        let (mut redirect_changed, mut engine_changed) = (false, false);
        let engine_enabled = self.settings.redirect && !busy;
        kit::card(ui, 20, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            redirect_changed = option_row(
                ui,
                "Redirection intelligente des liens",
                "Les liens qui forçaient l'ouverture d'Edge (recherche Windows, widgets, aide, Copilot…) s'ouvrent dans votre navigateur par défaut.",
                &mut redirect,
                !busy,
            );
            kit::separator(ui, 0.0);
            ui.add_space(16.0);
            kit::para(ui, "Moteur pour les recherches lancées depuis Windows", kit::strong(14.5), if engine_enabled { TEXT } else { FAINT });
            ui.add_space(10.0);
            engine_changed = kit::segmented(ui, &SEARCH_ENGINES, &mut engine_id, engine_enabled);
            ui.add_space(18.0);
        });
        if redirect_changed {
            self.settings.redirect = redirect;
            self.settings.save();
            if let Some(s) = &self.status {
                let mismatch = if redirect { s.block_mode != "Redirect" } else { s.block_mode == "Redirect" };
                if !self.read_only && s.module_state("Block") == "Applied" && mismatch {
                    self.dialog = Some(Dialog {
                        title: "Mettre à jour le blocage\u{a0}?".into(),
                        text: if redirect {
                            "Le blocage actuel est silencieux. Réappliquer le module pour activer la redirection des liens\u{a0}?"
                        } else {
                            "Réappliquer le module pour passer en blocage silencieux (sans redirection des liens)\u{a0}?"
                        }
                        .into(),
                        bullets: vec![],
                        danger: false,
                        buttons: vec![("Réappliquer".into(), Tone::Primary, Some(Pending::ApplyRedirect(redirect))), ("Plus tard".into(), Tone::Quiet, None)],
                    });
                }
            }
        }
        if engine_changed {
            self.settings.search_engine = engine_id.clone();
            self.settings.save();
            if !self.read_only && self.status.as_ref().is_some_and(|s| s.block_mode == "Redirect") {
                settings::write_machine_search_engine(&engine_id);
                if let Some(s) = &mut self.status {
                    s.search_engine = engine_id;
                }
                self.toast(SIGNAL, "Moteur de recherche mis à jour pour les recherches Windows.");
            }
        }

        kit::section(ui, "Sécurité");
        let mut rp = self.settings.restore_point;
        let mut rp_changed = false;
        kit::card(ui, 20, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            rp_changed = option_row(ui, "Point de restauration système", "Crée un point de restauration Windows avant chaque désactivation (ajoute 10 à 30 secondes).", &mut rp, !busy);
        });
        if rp_changed {
            self.settings.restore_point = rp;
            self.settings.save();
        }

        kit::section(ui, "Maintenance");
        let can = !self.read_only && !busy;
        let user = win::env("USERNAME");
        let backup = engine::paths().backup_root.clone();
        let has_status = self.status.is_some();
        let mut action = None;
        kit::card(ui, 20, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let tools: [(&str, String, &str, Tone, bool); 5] = [
                ("Réparer les résidus de la version 2.0", "Retire les réglages incorrects laissés par l'ancien script\u{a0}: stratégie ASR vide, fausse règle AppLocker, service AppIDSvc forcé, stratégies globales de mise à jour…".into(), "Réparer", Tone::Secondary, can),
                ("Supprimer les données de navigation Edge", format!("Efface favoris, mots de passe, historique, cookies et extensions Edge de l'utilisateur {user}. Opération irréversible."), "Supprimer…", Tone::Danger, can),
                ("Navigateur par défaut", "Ouvre les paramètres Windows pour choisir le navigateur qui reçoit les liens.".into(), "Ouvrir", Tone::Secondary, true),
                ("Dossier des sauvegardes", "Copies du fichier hosts et raccourcis Edge retirés, conservés pour la restauration.".into(), "Ouvrir", Tone::Secondary, true),
                ("Exporter un rapport", "Enregistre l'état complet du poste et le journal de la session dans un fichier texte (support, audit, inventaire).".into(), "Exporter…", Tone::Secondary, has_status),
            ];
            for (i, (title, text, label, tone, enabled)) in tools.iter().enumerate() {
                if tool_row(ui, title, text, label, *tone, *enabled) {
                    action = Some(i);
                }
                if i + 1 < tools.len() {
                    kit::separator(ui, 0.0);
                }
            }
        });
        match action {
            Some(0) => self.ask_repair(),
            Some(1) => self.ask_clean(),
            Some(2) => {
                win::shell_open("ms-settings:defaultapps");
            }
            Some(3) => self.open_folder(&backup),
            Some(4) => self.export_report(),
            _ => {}
        }

        kit::section(ui, "Ligne de commande");
        let commands = "EdgeManager.exe /status /json\nEdgeManager.exe /disable /silent\nEdgeManager.exe /disable /strict /search:duckduckgo\nEdgeManager.exe /disable /modules:Policies,Block /noredirect\nEdgeManager.exe /enable";
        let mut copied = false;
        block(ui, |ui| {
            kit::para(ui, "Automatisez le déploiement (GPO, Intune, SCCM, RMM). Codes de retour\u{a0}: 0 succès · 1 échec · 2 partiel · 3 droits insuffisants · 4 syntaxe.", kit::ui(14.0), DIM);
            ui.add_space(6.0);
            Frame::new().fill(BG).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;
                        for c in commands.lines() {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(">").font(kit::mono(13.0)).color(SIGNAL));
                                ui.label(egui::RichText::new(c).font(kit::mono(13.0)).color(TEXT));
                            });
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if kit::button(ui, "Copier", Tone::Secondary, true).clicked() {
                            ui.ctx().copy_text(commands.replace('\n', "\r\n"));
                            copied = true;
                        }
                    });
                });
            });
            ui.add_space(2.0);
            kit::para(ui, "Toutes les options\u{a0}: EdgeManager.exe /help", kit::mono(12.0), FAINT);
        });
        if copied {
            self.toast(SIGNAL, "Commandes copiées.");
        }
    }

    // ─── À propos ───────────────────────────────────────────────────────────

    fn about(&mut self, ui: &mut Ui) {
        kit::heading(ui, "À propos", "");
        block(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                // Marque en grand : un anneau et son centre
                let (mark, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
                ui.painter().rect_filled(mark, CornerRadius::same(15), TRACK);
                ui.painter().circle_stroke(mark.center(), 16.0, Stroke::new(3.6, SIGNAL));
                ui.painter().circle_filled(mark.center(), 5.8, SIGNAL);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(6.0);
                    kit::para(ui, info::NAME, kit::strong(22.0), TEXT);
                    ui.label(egui::RichText::new(format!("Version {}  ·  Licence MIT  ·  {}", info::VERSION, info::COMPANY)).font(kit::ui(13.5)).color(DIM));
                });
            });
            ui.add_space(10.0);
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width().min(760.0));
                kit::para(
                    ui,
                    "Gestionnaire avancé de Microsoft Edge pour Windows 10 et 11. Désactive Edge de façon fiable et réversible à l'aide des mécanismes officiels de Windows, sans toucher à WebView2 dont dépendent de nombreuses applications.",
                    kit::ui(14.5),
                    DIM,
                );
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                if kit::link(ui, "helloptimizer.fr").clicked() {
                    win::shell_open(info::WEBSITE);
                }
                if kit::link(ui, "Code source sur GitHub").clicked() {
                    win::shell_open(info::SOURCE_URL);
                }
                if kit::link(ui, "Page de téléchargement").clicked() {
                    win::shell_open(info::DOWNLOAD_URL);
                }
            });
        });

        kit::section(ui, "Mises à jour");
        let checking = matches!(self.update, UpdateState::Checking);
        let newer = match &self.update {
            UpdateState::Done(rel) if rel.newer => Some(rel.url.clone()),
            _ => None,
        };
        let (line, color) = match &self.update {
            UpdateState::Idle => (format!("Version installée\u{a0}: {}", info::VERSION), TEXT),
            UpdateState::Checking => ("Recherche en cours…".to_string(), DIM),
            UpdateState::Failed(e) => (format!("Recherche impossible\u{a0}: {e}"), AMBER),
            UpdateState::Done(rel) if rel.newer => (
                format!("Version {} disponible{}", rel.version, if rel.published.is_empty() { String::new() } else { format!(" (publiée le {})", rel.published) }),
                SIGNAL,
            ),
            UpdateState::Done(rel) => (format!("Edge Manager est à jour (dernière version\u{a0}: {}).", rel.version), TEXT),
        };
        let (mut check, mut notes, mut download) = (false, false, false);
        block(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 300.0).max(260.0));
                    ui.spacing_mut().item_spacing.y = 4.0;
                    kit::para(ui, &line, kit::strong(14.5), color);
                    kit::para(ui, "Edge Manager ne se connecte à Internet que si vous le demandez\u{a0}: la recherche interroge GitHub, sans rien envoyer sur ce poste.", kit::ui(13.5), DIM);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if newer.is_some() {
                        download = kit::button(ui, "Télécharger", Tone::Primary, true).clicked();
                        notes = kit::button(ui, "Nouveautés", Tone::Quiet, true).clicked();
                    } else {
                        check = kit::button(ui, "Rechercher une mise à jour", Tone::Secondary, !checking).clicked();
                    }
                });
            });
        });
        if check {
            self.check_update();
        }
        if notes {
            if let Some(url) = &newer {
                win::shell_open(url);
            }
        }
        if download {
            win::shell_open(info::DOWNLOAD_URL);
        }

        kit::section(ui, "Soutenir");
        block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            kit::para(ui, "Edge Manager est gratuit et le restera", kit::strong(16.0), TEXT);
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width().min(760.0));
                kit::para(
                    ui,
                    "Pas de publicité, pas de version payante, aucune donnée collectée. Edge Manager est développé par une seule personne, comme les guides de helloptimizer.fr. S'il vous a été utile, un don, même petit, aide à continuer.",
                    kit::ui(14.0),
                    DIM,
                );
            });
            ui.add_space(6.0);
            if kit::button(ui, "Faire un don", Tone::Primary, true).clicked() {
                win::shell_open(info::DONATE_URL);
            }
        });

        kit::section(ui, "Emplacements");
        let p = engine::paths();
        kit::card(ui, 20, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let places = [("Journal", &p.log_file), ("Sauvegardes", &p.backup_root), ("Redirecteur", &p.redirector_dir)];
            for (i, (label, path)) in places.iter().enumerate() {
                list_row(ui, label, &path.display().to_string(), DIM);
                if i + 1 < places.len() {
                    kit::separator(ui, 0.0);
                }
            }
        });
    }

    // ─── Fenêtres par-dessus ────────────────────────────────────────────────

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &self.dialog else { return };
        let mut chosen: Option<Option<Pending>> = None;
        let modal = egui::Modal::new(egui::Id::unique("dialog"))
            .backdrop_color(Color32::from_black_alpha(170))
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(0x1F, 0x1F, 0x23))
                    .corner_radius(CornerRadius::same(16))
                    .stroke(Stroke::new(1.0, RULE))
                    .inner_margin(Margin::same(26)),
            )
            .show(ctx, |ui| {
                ui.set_width(480.0);
                let accent = if dialog.danger { DANGER } else { SIGNAL };
                kit::para(ui, &dialog.title, kit::strong(19.0), TEXT);
                ui.add_space(2.0);
                kit::para(ui, &dialog.text, kit::ui(14.0), DIM);
                if !dialog.bullets.is_empty() {
                    ui.add_space(6.0);
                    for b in &dialog.bullets {
                        let (warn, text) = match b.strip_prefix('!') {
                            Some(t) => (true, t),
                            None => (false, b.as_str()),
                        };
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 19.0), Sense::hover());
                            ui.painter().circle_filled(pos2(r.left() + 4.0, r.center().y), 3.2, if warn { AMBER } else { accent });
                            kit::para(ui, text, kit::ui(14.0), if warn { AMBER } else { TEXT });
                        });
                    }
                }
                ui.add_space(18.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (label, tone, pending) in &dialog.buttons {
                        if kit::button(ui, label, *tone, true).clicked() {
                            chosen = Some(pending.clone());
                        }
                    }
                });
            });
        if modal.should_close() && chosen.is_none() {
            chosen = Some(None);
        }
        if let Some(choice) = chosen {
            self.dialog = None;
            if let Some(p) = choice {
                self.execute(p);
            }
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(t) = &self.toast else { return };
        if now > t.until {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(t.until - now));
        let (color, text) = (t.color, t.text.clone());
        egui::Area::new(egui::Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -26.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            let r = Frame::new()
                .fill(Color32::from_rgb(0x2A, 0x2A, 0x2E))
                .corner_radius(CornerRadius::same(20))
                .inner_margin(Margin { left: 16, right: 20, top: 10, bottom: 10 })
                .show(ui, |ui| {
                    ui.set_max_width(520.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                        kit::para(ui, &text, kit::ui(14.0), TEXT);
                    });
                });
            if r.response.interact(Sense::click()).clicked() {
                self.toast = None;
            }
        });
    }
}

/// Navigation principale : un contrôle segmenté centré, dont le repère glisse d'une page à l'autre.
fn nav(ui: &mut Ui, current: Page, center: egui::Pos2) -> Option<Page> {
    const PAGES: [(Page, &str); 5] = [
        (Page::Dashboard, "Tableau de bord"),
        (Page::Modules, "Modules"),
        (Page::Journal, "Journal"),
        (Page::Options, "Outils et options"),
        (Page::About, "À propos"),
    ];
    let galleys: Vec<_> = PAGES.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), kit::ui(13.5), Color32::PLACEHOLDER)).collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 30.0).collect();
    let track = egui::Rect::from_center_size(center, vec2(widths.iter().sum::<f32>() + 6.0, 36.0));
    let painter = ui.painter().clone();
    painter.rect_filled(track, CornerRadius::same(10), TRACK);
    let mut x = track.left() + 3.0;
    let rects: Vec<egui::Rect> = widths
        .iter()
        .map(|w| {
            let r = egui::Rect::from_min_size(pos2(x, track.top() + 3.0), vec2(*w, track.height() - 6.0));
            x += w;
            r
        })
        .collect();
    let selected = PAGES.iter().position(|(p, _)| *p == current).unwrap_or(0);
    let id = ui.scope_id().with("navigation");
    let left = ui.ctx().animate_value_with_time(id.with("x"), rects[selected].left(), 0.2);
    let width = ui.ctx().animate_value_with_time(id.with("w"), rects[selected].width(), 0.2);
    let marker = egui::Rect::from_min_size(pos2(left, rects[selected].top()), vec2(width, rects[selected].height()));
    painter.rect_filled(marker, CornerRadius::same(8), Color32::from_rgb(0x3E, 0x3E, 0x44));
    let mut chosen = None;
    for (i, ((page, label), galley)) in PAGES.iter().zip(galleys).enumerate() {
        let r = rects[i];
        let response = ui.interact(r, id.with(i), Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, i == selected, *label));
        let color = if i == selected || response.hovered() { TEXT } else { DIM };
        painter.galley(pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, color);
        if response.has_focus() {
            painter.rect_stroke(r.expand(2.0), CornerRadius::same(9), Stroke::new(2.0, SIGNAL), egui::StrokeKind::Outside);
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() && i != selected {
            chosen = Some(*page);
        }
    }
    chosen
}

/// Carte avec une marge intérieure uniforme.
fn block<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new().fill(CARD).corner_radius(kit::R_CARD).inner_margin(Margin::same(22)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
}

/// Ligne d'une carte de mesures : intitulé à gauche, valeur à droite.
fn list_row(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
    let label_g = kit::line(ui, label, kit::ui(14.0), TEXT, w * 0.5);
    let value_g = kit::line(ui, value, kit::ui(14.0), color, w - label_g.size().x - 24.0);
    let p = ui.painter();
    p.galley(pos2(rect.left(), rect.center().y - label_g.size().y / 2.0), label_g, TEXT);
    p.galley(pos2(rect.right() - value_g.size().x, rect.center().y - value_g.size().y / 2.0), value_g, color);
}

/// Option à interrupteur : titre, explication, interrupteur à droite. Renvoie `true` si modifiée.
fn option_row(ui: &mut Ui, title: &str, text: &str, on: &mut bool, enabled: bool) -> bool {
    let mut changed = false;
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 80.0).max(240.0));
            ui.spacing_mut().item_spacing.y = 3.0;
            kit::para(ui, title, kit::strong(14.5), TEXT);
            kit::para(ui, text, kit::ui(13.5), DIM);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = kit::switch(ui, on, title, enabled).changed();
        });
    });
    ui.add_space(16.0);
    changed
}

/// Outil : titre, explication, bouton à droite. Renvoie `true` si le bouton est cliqué.
fn tool_row(ui: &mut Ui, title: &str, text: &str, action: &str, tone: Tone, enabled: bool) -> bool {
    let mut clicked = false;
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 160.0).max(240.0));
            ui.spacing_mut().item_spacing.y = 3.0;
            kit::para(ui, title, kit::strong(14.5), TEXT);
            kit::para(ui, text, kit::ui(13.5), DIM);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked = kit::button(ui, action, tone, enabled).clicked();
        });
    });
    ui.add_space(16.0);
    clicked
}

// ─── Avis du redirecteur ────────────────────────────────────────────────────

struct NoticeApp {
    kind: Notice,
    url: Option<String>,
    frames: u32,
}

impl eframe::App for NoticeApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.frames < 3 {
            self.frames += 1;
            win::set_window_icon(NOTICE_TITLE);
            win::place_bottom_right(NOTICE_TITLE, 16);
            win::paint_title_bar(NOTICE_TITLE, [0x1A, 0x1A, 0x1D], [0xF5, 0xF5, 0xF7], [0x2E, 0x2E, 0x33]);
            win::round_corners(NOTICE_TITLE);
        }
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let (title, text) = match self.kind {
            Notice::EdgeIsDefault => (
                "Ce lien devait s'ouvrir dans Edge",
                "Microsoft Edge est désactivé sur ce poste et il est encore défini comme navigateur par défaut. Choisissez un autre navigateur par défaut pour que ces liens s'ouvrent automatiquement.",
            ),
            Notice::Unsupported => ("Microsoft Edge est désactivé", "Ce contenu nécessitait Microsoft Edge, qui a été désactivé sur ce poste par Edge Manager."),
            Notice::Launched => (
                "Microsoft Edge est désactivé",
                "Edge a été désactivé sur ce poste par Edge Manager. Utilisez votre navigateur habituel\u{a0}: les liens destinés à Edge y sont automatiquement redirigés.",
            ),
        };
        egui::CentralPanel::default().frame(Frame::new().fill(CARD).inner_margin(Margin::symmetric(22, 18))).show(ui, |ui| {
            let color = if self.kind == Notice::EdgeIsDefault { AMBER } else { SIGNAL };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(egui::RichText::new(info::NAME).font(kit::ui(12.5)).color(FAINT));
            });
            kit::para(ui, title, kit::strong(16.0), TEXT);
            kit::para(ui, text, kit::ui(13.5), DIM);
            if let Some(url) = &self.url {
                ui.add(egui::Label::new(egui::RichText::new(url).font(kit::mono(12.0)).color(DIM)).truncate());
            }
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                match self.kind {
                    Notice::EdgeIsDefault => {
                        if kit::button(ui, "Choisir un navigateur", Tone::Primary, true).clicked() {
                            win::shell_open("ms-settings:defaultapps");
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if let Some(url) = &self.url {
                            if kit::button(ui, "Copier le lien", Tone::Secondary, true).clicked() {
                                ctx.copy_text(url.clone());
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        if kit::button(ui, "Fermer", Tone::Quiet, true).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    _ => {
                        if kit::button(ui, "OK", Tone::Primary, true).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            });
        });
    }
}

/// Affiche l'avis du redirecteur dans le coin de l'écran ; renvoie le code de sortie.
pub fn notice(kind: Notice, url: Option<String>) -> i32 {
    let height = if url.is_some() { 226.0 } else { 198.0 };
    let viewport = egui::ViewportBuilder::default()
        .with_title(NOTICE_TITLE)
        .with_inner_size([460.0, height])
        .with_resizable(false)
        .with_decorations(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_icon(Arc::new(egui::IconData::default()));
    let mut o = options(viewport);
    o.centered = false;
    let result = eframe::run_native(NOTICE_TITLE, o, Box::new(move |cc| {
        kit::install_fonts(&cc.egui_ctx);
        kit::install_style(&cc.egui_ctx);
        Ok(Box::new(NoticeApp { kind, url, frames: 0 }))
    }));
    match result {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

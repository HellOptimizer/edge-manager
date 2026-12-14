//! Ligne de commande : mêmes options et mêmes codes de sortie que la version 3.
//!
//! Codes de sortie : 0 succès, 1 échec, 2 partiel, 3 droits insuffisants, 4 syntaxe.

use std::io::Write;

use crate::engine::{self, Engine, Event, Level, Options, Status};
use crate::settings::Settings;
use crate::{info, win};

const ACTIONS: [&str; 7] = ["disable", "enable", "status", "repair", "help", "?", "h"];

fn normalize(arg: &str) -> String {
    arg.trim_start_matches(['/', '-']).to_lowercase()
}

pub fn is_cli(args: &[String]) -> bool {
    args.iter().any(|a| ACTIONS.contains(&normalize(a).split(':').next().unwrap_or("")))
}

/// Sortie de la commande : console d'origine, fichier (/out:) ou rien.
struct Output(Option<Box<dyn Write>>);

impl Output {
    fn line(&mut self, text: &str) {
        if let Some(w) = &mut self.0 {
            let _ = w.write_all(text.as_bytes());
            let _ = w.write_all(b"\r\n");
            let _ = w.flush();
        }
    }

    fn raw(&mut self, text: &str) {
        if let Some(w) = &mut self.0 {
            let _ = w.write_all(text.as_bytes());
            let _ = w.flush();
        }
    }
}

fn format_log(level: Level, message: &str) -> String {
    match level {
        Level::Ok => format!("  [OK] {message}"),
        Level::Warn => format!("  [!]  {message}"),
        Level::Error => format!("  [X]  {message}"),
        Level::Step => format!("\r\n== {message}"),
        _ => format!("       {message}"),
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut action: Option<&str> = None;
    let (mut modules, mut out_file, mut search) = (None::<String>, None::<String>, None::<String>);
    let (mut strict, mut no_redirect, mut silent, mut json, mut restore_point) = (false, false, false, false, false);

    for raw in args {
        let a = normalize(raw);
        let (key, value) = match a.find(':') {
            Some(i) => (&a[..i], Some(raw.trim_start_matches(['/', '-'])[i + 1..].to_string())),
            None => (a.as_str(), None),
        };
        match key {
            "disable" => action = Some("disable"),
            "enable" => action = Some("enable"),
            "status" => action = Some("status"),
            "repair" => action = Some("repair"),
            "help" | "?" | "h" => action = Some("help"),
            "strict" => strict = true,
            "recommended" => strict = false,
            "modules" => modules = value,
            "noredirect" => no_redirect = true,
            "search" => search = value.map(|v| v.to_lowercase()),
            "restorepoint" => restore_point = true,
            "silent" | "quiet" | "q" => silent = true,
            "json" => json = true,
            "out" => out_file = value,
            "no-elevate" => {}
            _ => {
                if !silent && win::attach_parent_console() {
                    println!("\r\nArgument inconnu : {raw}  (EdgeManager.exe /help)");
                }
                return 4;
            }
        }
    }

    let mut out = match &out_file {
        Some(path) => match std::fs::File::create(path) {
            Ok(f) => Output(Some(Box::new(f))),
            Err(_) => Output(None),
        },
        None => {
            if win::attach_parent_console() {
                let mut o = Output(Some(Box::new(std::io::stdout())));
                o.line("");
                o
            } else {
                // Sortie redirigée vers un fichier par l'appelant (« > fichier ») : on y écrit quand même
                Output(Some(Box::new(std::io::stdout())))
            }
        }
    };

    let action: &'static str = match action {
        None | Some("help") => {
            print_help(&mut out);
            return 0;
        }
        Some(a) => a,
    };
    if let Some(s) = &search {
        if !engine::is_search_engine(s) {
            if !silent {
                out.line(&format!("Moteur de recherche inconnu : {s}"));
            }
            return 4;
        }
    }
    if action != "status" && !win::is_admin() {
        return run_elevated(args, &mut out, silent);
    }

    if action == "status" {
        let _com = win::Com::init();
        let s = engine::status();
        if json {
            out.line(&serde_json::to_string_pretty(&s).unwrap_or_default());
        } else {
            print_status(&mut out, &s);
        }
        return 0;
    }

    let selected = match &modules {
        Some(list) if !list.trim().is_empty() => match engine::resolve_modules(list) {
            Ok(m) => Some(m),
            Err(e) => {
                if !silent {
                    out.line(&format!("Erreur : {e}"));
                }
                return 1;
            }
        },
        _ => None,
    };

    let settings = Settings::load();
    let options = Options {
        redirector_source: if action == "disable" && !no_redirect { std::env::current_exe().ok() } else { None },
        search_engine: search.unwrap_or(settings.search_engine),
        restore_point,
    };
    // Le moteur travaille dans un fil séparé : le journal s'affiche au fur et à mesure
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let worker = std::thread::spawn(move || {
        let _com = win::Com::init();
        let sink: Box<dyn Fn(Event) + Send> = Box::new(move |e| {
            if let Event::Log(level, msg) = e {
                let _ = tx.send(format_log(level, &msg));
            }
        });
        let mut engine = Engine::new(options, sink);
        match action {
            "disable" => {
                let mods = selected.unwrap_or_else(|| {
                    let list: &[&str] = if strict { &engine::MODULES } else { &engine::RECOMMENDED };
                    list.iter().map(|m| m.to_string()).collect()
                });
                engine.disable(&mods)
            }
            "enable" => match selected {
                Some(mods) => engine.enable(&mods, false),
                None => engine.enable(&engine::MODULES.map(String::from), true),
            },
            _ => engine.repair(),
        }
    });
    for line in rx {
        if !silent {
            out.line(&line);
        }
    }
    let result = worker.join().unwrap_or_else(|_| engine::failure("Erreur interne du moteur."));
    if !silent {
        out.line("");
        out.line(if result.success {
            "Opération terminée avec succès."
        } else if result.exit_code == 2 {
            "Opération terminée avec des erreurs (voir ci-dessus)."
        } else {
            "L'opération a échoué."
        });
        for r in result.results.iter().filter(|r| r.status == "ERROR") {
            out.line(&format!("  [X] {} : {}", r.title, r.message));
        }
    }
    result.exit_code
}

/// Relance la commande avec élévation. L'instance élevée n'a pas accès à la console d'origine :
/// elle écrit dans un fichier temporaire (/out:) que l'on recopie ensuite ici.
fn run_elevated(args: &[String], out: &mut Output, silent: bool) -> i32 {
    let temp = std::env::temp_dir().join(format!("EdgeManager_{}_{}.log", std::process::id(), win::now_stamp()));
    let mut list: Vec<String> = args.iter().filter(|a| !normalize(a).starts_with("out:")).cloned().collect();
    list.push(format!("/out:{}", temp.display()));
    let code = match win::start_elevated(&win::join_args(&list)) {
        Some(p) => {
            let code = p.wait();
            if let Ok(text) = std::fs::read_to_string(&temp) {
                out.raw(&text);
            }
            code
        }
        None => {
            if !silent {
                out.line("Droits administrateur requis : élévation refusée.");
            }
            3
        }
    };
    let _ = std::fs::remove_file(&temp);
    code
}

fn print_status(o: &mut Output, s: &Status) {
    let verdict = match s.overall.as_str() {
        "Protected" => "Microsoft Edge est désactivé",
        "Partial" => "Protection partielle",
        _ if s.edge.installed => "Microsoft Edge est actif (aucune protection)",
        _ => "Microsoft Edge n'est pas installé (réinstallation possible)",
    };
    o.line(&format!("Edge Manager {} - {}", info::VERSION, s.computer_name));
    o.line("");
    o.line(&format!("  État                  : {verdict}"));
    o.line(&format!(
        "  Microsoft Edge        : {}",
        if s.edge.installed { format!("{} ({})", s.edge.version, s.edge.channels) } else { "Non installé".into() }
    ));
    o.line(&format!(
        "  WebView2 Runtime      : {}",
        if s.webview2.installed { s.webview2.version.as_str() } else { "Absent" }
    ));
    o.line(&format!(
        "  Navigateur par défaut : {}",
        if s.default_browser.name.is_empty() { "Non défini" } else { &s.default_browser.name }
    ));
    o.line("");
    for m in &s.modules {
        let st = match m.state.as_str() {
            "Applied" => "Appliqué",
            "Partial" => "Partiel",
            "NotApplicable" => "Sans objet",
            _ => "Non appliqué",
        };
        o.line(&format!("  {:<26}{:<14}{}", m.title, st, m.detail));
    }
    if !s.legacy.is_empty() {
        o.line("");
        o.line("  Résidus de la version 2.0 (EdgeManager.exe /repair) :");
        for l in &s.legacy {
            o.line(&format!("   - {}", l.description));
        }
    }
}

fn print_help(o: &mut Output) {
    o.line(&format!("Edge Manager {} - Gestionnaire avancé de Microsoft Edge ({})", info::VERSION, info::COMPANY));
    o.line("");
    o.line("Utilisation :");
    o.line("  EdgeManager.exe                      Interface graphique");
    o.line("  EdgeManager.exe /status [/json]      État détaillé (lecture seule)");
    o.line("  EdgeManager.exe /disable [options]   Désactive Microsoft Edge");
    o.line("  EdgeManager.exe /enable [/modules:]  Restaure Microsoft Edge");
    o.line("  EdgeManager.exe /repair              Nettoie les résidus de la version 2.0");
    o.line("");
    o.line("Options :");
    o.line("  /strict                Profil strict (tous les modules)");
    o.line("  /modules:A,B           Modules : Policies, Block, Shortcuts, Tasks, Services, Hosts");
    o.line("  /noredirect            Blocage silencieux, sans redirection des liens");
    o.line("  /search:moteur         bing | google | duckduckgo | qwant | ecosia | brave");
    o.line("  /restorepoint          Point de restauration système avant modification");
    o.line("  /silent                Aucune sortie (déploiement)");
    o.line("  /out:fichier           Écrit la sortie dans un fichier (UTF-8)");
    o.line("");
    o.line("Codes de sortie : 0 succès, 1 échec, 2 partiel, 3 droits insuffisants, 4 syntaxe.");
    o.line("Astuce : dans cmd.exe, utilisez « start /wait EdgeManager.exe /status » pour attendre la fin.");
}

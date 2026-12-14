//! Edge Manager : désactive Microsoft Edge de façon fiable et réversible.
//!
//! Un seul exécutable pour trois usages :
//! - sans argument, l'interface graphique ;
//! - avec /status, /disable, /enable ou /repair, la ligne de commande ;
//! - avec --edge-redirect, le redirecteur que Windows lance à la place de msedge.exe.

#![windows_subsystem = "windows"]

mod base64;
mod cli;
mod engine;
mod gui;
mod hosts;
mod info;
mod redirect;
mod reg;
mod settings;
mod state;
mod update;
mod win;

fn main() {
    // Une erreur imprévue s'affiche dans une boîte de dialogue plutôt que de disparaître en silence
    // (sauf en ligne de commande, où elle est écrite dans la console)
    std::panic::set_hook(Box::new(|info| {
        let message = format!("Edge Manager a rencontré une erreur inattendue.\n\n{info}");
        engine::append_log(engine::Level::Error, &message.replace('\n', " "));
        if win::attach_parent_console() {
            eprintln!("{message}");
        } else {
            win::error_box(&message);
        }
    }));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = if args.first().is_some_and(|a| a.eq_ignore_ascii_case("--edge-redirect")) {
        // La ligne de commande brute est nécessaire : les liens contiennent des guillemets et des espaces
        redirect::run(&win::raw_command_line())
    } else if cli::is_cli(&args) {
        cli::run(&args)
    } else {
        gui::run(&args)
    };
    std::process::exit(code);
}

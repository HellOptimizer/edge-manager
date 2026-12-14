//! Préférences de l'utilisateur (HKCU\Software\Helloptimizer\EdgeManager).

use crate::engine::{self, MODULES, RECOMMENDED};
use crate::reg::{self, Value};

const KEY: &str = "Software\\Helloptimizer\\EdgeManager";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Liens destinés à Edge ouverts dans le navigateur par défaut (sinon : blocage silencieux).
    pub redirect: bool,
    pub search_engine: String,
    pub restore_point: bool,
    /// Profil du bouton « Désactiver Edge » : « Recommended » ou « Strict ».
    pub preset: String,
    pub custom_modules: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            redirect: true,
            search_engine: "bing".into(),
            restore_point: false,
            preset: "Recommended".into(),
            custom_modules: RECOMMENDED.iter().map(|m| m.to_string()).collect(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let int = |name: &str, default: i64| reg::get("HKCU", KEY, name).and_then(|v| v.as_int()).unwrap_or(default);
        s.redirect = int("Redirect", 1) != 0;
        s.restore_point = int("RestorePoint", 0) != 0;
        let engine_id = reg::get_text("HKCU", KEY, "SearchEngine");
        if engine::is_search_engine(&engine_id) {
            s.search_engine = engine_id;
        }
        let preset = reg::get_text("HKCU", KEY, "Preset");
        if matches!(preset.as_str(), "Recommended" | "Strict") {
            s.preset = preset;
        }
        let mods = reg::get_text("HKCU", KEY, "CustomModules");
        if !mods.is_empty() {
            s.custom_modules = MODULES.iter().filter(|m| mods.split(',').any(|x| x == **m)).map(|m| m.to_string()).collect();
        }
        s
    }

    pub fn save(&self) {
        let _ = reg::set("HKCU", KEY, "Redirect", &Value::DWord(u32::from(self.redirect)));
        let _ = reg::set("HKCU", KEY, "RestorePoint", &Value::DWord(u32::from(self.restore_point)));
        let _ = reg::set("HKCU", KEY, "SearchEngine", &Value::Str(self.search_engine.clone()));
        let _ = reg::set("HKCU", KEY, "Preset", &Value::Str(self.preset.clone()));
        let _ = reg::set("HKCU", KEY, "CustomModules", &Value::Str(self.custom_modules.join(",")));
    }

    /// Modules du profil choisi, dans l'ordre d'application.
    pub fn selected_modules(&self) -> Vec<String> {
        match self.preset.as_str() {
            "Strict" => MODULES.iter().map(|m| m.to_string()).collect(),
            _ => RECOMMENDED.iter().map(|m| m.to_string()).collect(),
        }
    }
}

/// Le redirecteur (lancé sans droits) lit le moteur de recherche dans HKLM.
pub fn write_machine_search_engine(engine_id: &str) {
    let _ = reg::set_existing("HKLM", "SOFTWARE\\EdgeManager", "SearchEngine", &Value::Str(engine_id.into()));
}

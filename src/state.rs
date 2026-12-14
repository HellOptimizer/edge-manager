//! État mémorisé dans HKLM\SOFTWARE\EdgeManager (valeur « State »).
//!
//! Le format JSON est celui de la version 3 : une désactivation faite par la 3.x peut être annulée
//! par la 4.0, et inversement. À la relecture, chaque champ est retypé et les modules inconnus sont
//! écartés : l'état ne doit jamais être pris tel quel.

use serde::Serialize;
use serde_json::Value as Json;

pub const MARKER_HIVE: &str = "HKLM";
pub const MARKER_KEY: &str = "SOFTWARE\\EdgeManager";

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct RegEntry {
    pub module: String,
    pub hive: String,
    pub key: String,
    pub name: String,
    pub existed: bool,
    pub kind: String,
    pub data: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct CreatedKey {
    pub module: String,
    pub hive: String,
    pub key: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct ServiceEntry {
    pub name: String,
    pub start_mode: String,
    /// Valeur brute de DelayedAutostart (« » si elle n'existait pas, absente pour un ancien état).
    pub delayed: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct TaskEntry {
    pub path: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct ShortcutEntry {
    pub original: String,
    pub backup: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct HostsEntry {
    pub applied: bool,
    pub backup: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct RedirectorEntry {
    pub path: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct State {
    pub version: String,
    pub modules: Vec<String>,
    pub registry: Vec<RegEntry>,
    pub created_keys: Vec<CreatedKey>,
    pub services: Vec<ServiceEntry>,
    pub tasks: Vec<TaskEntry>,
    pub shortcuts: Vec<ShortcutEntry>,
    pub hosts: Option<HostsEntry>,
    pub redirector: Option<RedirectorEntry>,
}

/// Conversion d'une valeur JSON en texte, comme le transtypage [string] de PowerShell.
fn text(v: Option<&Json>) -> String {
    match v {
        None | Some(Json::Null) => String::new(),
        Some(Json::String(s)) => s.clone(),
        Some(Json::Bool(b)) => if *b { "True" } else { "False" }.into(),
        Some(other) => other.to_string(),
    }
}

/// Conversion d'une valeur JSON en booléen, comme le transtypage [bool] de PowerShell.
fn flag(v: Option<&Json>) -> bool {
    match v {
        Some(Json::Bool(b)) => *b,
        Some(Json::String(s)) => !s.is_empty(),
        Some(Json::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Json::Array(a)) => !a.is_empty(),
        Some(Json::Object(_)) => true,
        _ => false,
    }
}

/// Éléments d'un champ qui peut être une liste, un objet seul ou absent.
fn items(v: Option<&Json>) -> Vec<&Json> {
    match v {
        Some(Json::Array(a)) => a.iter().filter(|x| !x.is_null()).collect(),
        Some(Json::Null) | None => Vec::new(),
        Some(other) => vec![other],
    }
}

impl State {
    pub fn new(version: &str) -> Self {
        State { version: version.into(), ..Default::default() }
    }

    /// Relit un état enregistré ; `None` si le texte n'est pas du JSON valide.
    pub fn parse(raw: &str, version: &str, known_modules: &[&str]) -> Option<State> {
        let o: Json = serde_json::from_str(raw).ok()?;
        let mut s = State::new(version);
        for m in items(o.get("Modules")) {
            let m = text(Some(m));
            if known_modules.contains(&m.as_str()) && !s.modules.contains(&m) {
                s.modules.push(m);
            }
        }
        for e in items(o.get("Registry")) {
            s.registry.push(RegEntry {
                module: text(e.get("Module")),
                hive: text(e.get("Hive")),
                key: text(e.get("Key")),
                name: text(e.get("Name")),
                existed: flag(e.get("Existed")),
                kind: text(e.get("Kind")),
                data: text(e.get("Data")),
            });
        }
        for e in items(o.get("CreatedKeys")) {
            s.created_keys.push(CreatedKey {
                module: text(e.get("Module")),
                hive: text(e.get("Hive")),
                key: text(e.get("Key")),
            });
        }
        for e in items(o.get("Services")) {
            let delayed = match e.get("Delayed") {
                None | Some(Json::Null) => None,
                d => Some(text(d)),
            };
            s.services.push(ServiceEntry { name: text(e.get("Name")), start_mode: text(e.get("StartMode")), delayed });
        }
        for e in items(o.get("Tasks")) {
            s.tasks.push(TaskEntry { path: text(e.get("Path")), enabled: flag(e.get("Enabled")) });
        }
        for e in items(o.get("Shortcuts")) {
            s.shortcuts.push(ShortcutEntry { original: text(e.get("Original")), backup: text(e.get("Backup")) });
        }
        if let Some(h) = o.get("Hosts").filter(|h| flag(Some(h))) {
            s.hosts = Some(HostsEntry { applied: flag(h.get("Applied")), backup: text(h.get("Backup")) });
        }
        if let Some(r) = o.get("Redirector").filter(|r| flag(Some(r))) {
            s.redirector = Some(RedirectorEntry { path: text(r.get("Path")) });
        }
        Some(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn find_entry(&self, hive: &str, key: &str, name: &str) -> Option<&RegEntry> {
        self.registry.iter().find(|e| {
            e.hive.eq_ignore_ascii_case(hive) && e.key.eq_ignore_ascii_case(key) && e.name.eq_ignore_ascii_case(name)
        })
    }

    pub fn tracks(&self, key: &str, name: &str) -> bool {
        self.registry
            .iter()
            .any(|e| e.key.eq_ignore_ascii_case(key) && e.name.eq_ignore_ascii_case(name))
    }

    pub fn has_module(&self, id: &str) -> bool {
        self.modules.iter().any(|m| m == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: [&str; 6] = ["Policies", "Block", "Shortcuts", "Tasks", "Services", "Hosts"];

    /// État écrit par la version 3 (ConvertTo-Json de PowerShell : ordre des clés quelconque).
    const V3: &str = r#"{"Registry":[{"Data":"","Key":"SOFTWARE\\Policies\\Microsoft\\EdgeUpdate","Name":"Install{56EB18F8-B008-4CBD-B6D2-8C97FE7E9062}","Hive":"HKLM","Existed":false,"Module":"Policies","Kind":""},{"Data":"\"C:\\Windows\\System32\\systray.exe\"","Key":"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\msedge.exe","Name":"Debugger","Hive":"HKLM","Existed":true,"Module":"Block","Kind":"String"}],"Hosts":{"Backup":"C:\\ProgramData\\EdgeManager\\Backup\\Hosts\\hosts_20261124_162731.bak","Applied":true},"Redirector":{"Path":"C:\\Program Files\\Edge Manager\\EdgeManager.exe"},"Services":[{"Delayed":"1","StartMode":"delayed-auto","Name":"edgeupdate"},{"Delayed":"","StartMode":"demand","Name":"edgeupdatem"}],"Modules":["Policies","Block","Inconnu","Hosts"],"Version":"3.0.0","Tasks":[],"CreatedKeys":[{"Key":"SOFTWARE\\Policies\\Microsoft\\EdgeUpdate","Hive":"HKLM","Module":"Policies"}],"Shortcuts":[]}"#;

    #[test]
    fn relit_un_etat_de_la_version_3() {
        let s = State::parse(V3, "4.0.0", &KNOWN).unwrap();
        assert_eq!(s.modules, ["Policies", "Block", "Hosts"]);
        assert_eq!(s.registry.len(), 2);
        assert!(!s.registry[0].existed);
        assert_eq!(s.registry[1].kind, "String");
        assert_eq!(s.registry[1].data, "\"C:\\Windows\\System32\\systray.exe\"");
        assert_eq!(s.services[0].delayed.as_deref(), Some("1"));
        assert_eq!(s.services[1].delayed.as_deref(), Some(""));
        assert!(s.hosts.as_ref().unwrap().applied);
        assert_eq!(s.redirector.as_ref().unwrap().path, "C:\\Program Files\\Edge Manager\\EdgeManager.exe");
        assert_eq!(s.created_keys.len(), 1);
    }

    #[test]
    fn ecrit_un_etat_relisible_a_l_identique() {
        let s = State::parse(V3, "4.0.0", &KNOWN).unwrap();
        let again = State::parse(&s.to_json(), "4.0.0", &KNOWN).unwrap();
        assert_eq!(s, again);
        // Les noms de champs restent ceux de la version 3
        let j = s.to_json();
        for field in ["\"Version\"", "\"CreatedKeys\"", "\"StartMode\"", "\"Existed\"", "\"Backup\""] {
            assert!(j.contains(field), "{field} manquant");
        }
    }

    #[test]
    fn tolere_un_etat_abime() {
        assert!(State::parse("pas du json", "4.0.0", &KNOWN).is_none());
        let s = State::parse(r#"{"Modules":"Block","Registry":null,"Hosts":null}"#, "4.0.0", &KNOWN).unwrap();
        assert_eq!(s.modules, ["Block"]);
        assert!(s.registry.is_empty() && s.hosts.is_none());
    }
}

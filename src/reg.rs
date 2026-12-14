//! Registre, toujours dans sa vue 64 bits.
//!
//! Les valeurs sont lues telles qu'elles sont enregistrées (les variables d'environnement d'une
//! valeur REG_EXPAND_SZ ne sont pas développées), pour pouvoir les remettre à l'identique.

use std::io::ErrorKind;

use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ALL_ACCESS, KEY_READ, KEY_WOW64_64KEY, RegType,
};
use winreg::{RegKey, RegValue};

/// Valeur du registre, avec son type.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Expand(String),
    Multi(Vec<String>),
    DWord(u32),
    QWord(u64),
    Binary(Vec<u8>),
}

impl Value {
    /// Texte de la valeur, comme PowerShell l'écrit : un DWORD est un entier signé.
    pub fn text(&self) -> String {
        match self {
            Value::Str(s) | Value::Expand(s) => s.clone(),
            Value::Multi(v) => v.join(" "),
            Value::DWord(d) => (*d as i32).to_string(),
            Value::QWord(q) => (*q as i64).to_string(),
            Value::Binary(_) => "System.Byte[]".into(),
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::DWord(d) => Some(*d as i32 as i64),
            Value::QWord(q) => Some(*q as i64),
            Value::Str(s) | Value::Expand(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    /// Nom du type au sens de .NET (RegistryValueKind), utilisé dans l'état enregistré.
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Str(_) => "String",
            Value::Expand(_) => "ExpandString",
            Value::Multi(_) => "MultiString",
            Value::DWord(_) => "DWord",
            Value::QWord(_) => "QWord",
            Value::Binary(_) => "Binary",
        }
    }

    /// Donnée sous forme de texte, pour l'état enregistré (même codage que la version 3).
    pub fn data(&self) -> String {
        match self {
            Value::Binary(b) => crate::base64::encode(b),
            Value::Multi(v) => v.join("\0"),
            other => other.text(),
        }
    }

    /// Reconstruit une valeur à partir de son type et de sa donnée enregistrés.
    pub fn from_saved(kind: &str, data: &str) -> Value {
        match kind {
            "DWord" => Value::DWord(data.trim().parse::<i64>().unwrap_or(0) as i32 as u32),
            "QWord" => Value::QWord(data.trim().parse::<i64>().unwrap_or(0) as u64),
            "Binary" => Value::Binary(crate::base64::decode(data).unwrap_or_default()),
            "MultiString" => Value::Multi(data.split('\0').map(str::to_string).collect()),
            "ExpandString" => Value::Expand(data.to_string()),
            _ => Value::Str(data.to_string()),
        }
    }

    fn from_raw(raw: &RegValue) -> Option<Value> {
        let b = &raw.bytes;
        let text = || {
            let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        };
        Some(match raw.vtype {
            RegType::REG_SZ => Value::Str(text().trim_end_matches('\0').to_string()),
            RegType::REG_EXPAND_SZ => Value::Expand(text().trim_end_matches('\0').to_string()),
            RegType::REG_MULTI_SZ => {
                let t = text();
                let mut parts: Vec<String> = t.split('\0').map(str::to_string).collect();
                // Une liste se termine par deux zéros : les éléments vides de fin n'en font pas partie
                while parts.last().is_some_and(String::is_empty) {
                    parts.pop();
                }
                Value::Multi(parts)
            }
            RegType::REG_DWORD => {
                let mut a = [0u8; 4];
                a[..b.len().min(4)].copy_from_slice(&b[..b.len().min(4)]);
                Value::DWord(u32::from_le_bytes(a))
            }
            RegType::REG_QWORD => {
                let mut a = [0u8; 8];
                a[..b.len().min(8)].copy_from_slice(&b[..b.len().min(8)]);
                Value::QWord(u64::from_le_bytes(a))
            }
            RegType::REG_BINARY => Value::Binary(b.to_vec()),
            _ => return None,
        })
    }

    fn to_raw(&self) -> RegValue<'static> {
        let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect() };
        let (bytes, vtype) = match self {
            Value::Str(s) => (utf16(s), RegType::REG_SZ),
            Value::Expand(s) => (utf16(s), RegType::REG_EXPAND_SZ),
            Value::Multi(v) => {
                let mut b = Vec::new();
                for s in v {
                    b.extend(utf16(s));
                }
                b.extend([0, 0]);
                (b, RegType::REG_MULTI_SZ)
            }
            Value::DWord(d) => (d.to_le_bytes().to_vec(), RegType::REG_DWORD),
            Value::QWord(q) => (q.to_le_bytes().to_vec(), RegType::REG_QWORD),
            Value::Binary(b) => (b.clone(), RegType::REG_BINARY),
        };
        RegValue { bytes: bytes.into(), vtype }
    }
}

fn root(hive: &str) -> RegKey {
    RegKey::predef(if hive.eq_ignore_ascii_case("HKCU") { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE })
}

fn open(hive: &str, key: &str, write: bool) -> Option<RegKey> {
    let access = if write { KEY_ALL_ACCESS } else { KEY_READ };
    root(hive).open_subkey_with_flags(key, access | KEY_WOW64_64KEY).ok()
}

/// La clé existe (ou existe sans être lisible).
pub fn key_exists(hive: &str, key: &str) -> bool {
    match root(hive).open_subkey_with_flags(key, KEY_READ | KEY_WOW64_64KEY) {
        Ok(_) => true,
        Err(e) => e.kind() == ErrorKind::PermissionDenied,
    }
}

pub fn get(hive: &str, key: &str, name: &str) -> Option<Value> {
    let k = open(hive, key, false)?;
    let raw = k.get_raw_value(name).ok()?;
    Value::from_raw(&raw)
}

pub fn get_text(hive: &str, key: &str, name: &str) -> String {
    get(hive, key, name).map(|v| v.text()).unwrap_or_default()
}

pub fn has_value(hive: &str, key: &str, name: &str) -> bool {
    open(hive, key, false).is_some_and(|k| k.get_raw_value(name).is_ok())
}

/// Noms des valeurs et des sous-clés d'une clé ; `None` si elle n'existe pas.
pub fn key_info(hive: &str, key: &str) -> Option<(Vec<String>, Vec<String>)> {
    let k = open(hive, key, false)?;
    let values = k.enum_values().filter_map(Result::ok).map(|(n, _)| n).collect();
    let keys = k.enum_keys().filter_map(Result::ok).collect();
    Some((values, keys))
}

/// Écrit une valeur en créant la clé si besoin.
pub fn set(hive: &str, key: &str, name: &str, value: &Value) -> Result<(), String> {
    let (k, _) = root(hive)
        .create_subkey_with_flags(key, KEY_ALL_ACCESS | KEY_WOW64_64KEY)
        .map_err(|e| format!("Impossible d'ouvrir la clé {hive}\\{key} : {e}"))?;
    k.set_raw_value(name, &value.to_raw()).map_err(|e| e.to_string())
}

/// Écrit une valeur dans une clé existante uniquement ; renvoie `false` si la clé est absente.
pub fn set_existing(hive: &str, key: &str, name: &str, value: &Value) -> Result<bool, String> {
    let Some(k) = open(hive, key, true) else { return Ok(false) };
    k.set_raw_value(name, &value.to_raw()).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Supprime une valeur ; renvoie `true` si elle existait.
pub fn delete_value(hive: &str, key: &str, name: &str) -> Result<bool, String> {
    let Some(k) = open(hive, key, true) else { return Ok(false) };
    if k.get_raw_value(name).is_err() {
        return Ok(false);
    }
    k.delete_value(name).map(|_| true).map_err(|e| e.to_string())
}

/// Variante sans erreur, pour les nettoyages où un échec n'empêche pas la suite.
pub fn remove_value(hive: &str, key: &str, name: &str) -> bool {
    delete_value(hive, key, name).unwrap_or(false)
}

/// Supprime la clé si elle ne contient plus ni valeur ni sous-clé.
pub fn delete_key_if_empty(hive: &str, key: &str) -> bool {
    let Some((values, keys)) = key_info(hive, key) else { return false };
    if !values.is_empty() || !keys.is_empty() {
        return false;
    }
    root(hive).delete_subkey_with_flags(key, KEY_WOW64_64KEY).is_ok()
}

pub fn delete_tree(hive: &str, key: &str) -> Result<(), String> {
    match root(hive).delete_subkey_all(key) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

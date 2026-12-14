//! Mode « débogueur IFEO » : Windows lance `EdgeManager.exe --edge-redirect "msedge.exe" [arguments]`
//! à la place d'Edge. Les liens sont ouverts dans le navigateur par défaut.

use std::fmt;
use std::path::Path;

use crate::{engine, reg, win};

/// Variable d'environnement héritée par le navigateur lancé : si Edge nous rappelle malgré tout,
/// on s'arrête au lieu de relancer le lien en boucle.
const LOOP_GUARD: &str = "EDGEMANAGER_REDIRECTING";

/// Lancements d'Edge sans fenêtre (ouverture de session, installeur, notifications…) :
/// il n'y a rien à rediriger, on les ignore sans rien afficher.
const BACKGROUND_FLAGS: [&str; 8] = [
    "--no-startup-window",
    "--win-session-start",
    "--headless",
    "--type=",
    "--from-installer",
    "--notification-launch-id",
    "--uninstall",
    "--system-level-toast",
];

const SEARCH_TEMPLATES: [(&str, &str); 5] = [
    ("google", "https://www.google.com/search?q={q}"),
    ("duckduckgo", "https://duckduckgo.com/?q={q}"),
    ("qwant", "https://www.qwant.com/?q={q}"),
    ("ecosia", "https://www.ecosia.org/search?q={q}"),
    ("brave", "https://search.brave.com/search?q={q}"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Silent,
    OpenUrl,
    OpenWith,
    NoticeLaunched,
    NoticeUnsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub kind: Kind,
    pub target: Option<String>,
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(t) = &self.target {
            write!(f, " -> {t}")?;
        }
        Ok(())
    }
}

fn decision(kind: Kind, target: Option<String>) -> Decision {
    Decision { kind, target }
}

/// Type de notification affichée quand un lien ne peut pas être redirigé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Launched,
    EdgeIsDefault,
    Unsupported,
}

pub fn run(command_line: &str) -> i32 {
    let engine_name = reg::get_text("HKLM", "SOFTWARE\\EdgeManager", "SearchEngine");
    let d = resolve(command_line, &engine_name);
    trace(command_line, &d);
    match d.kind {
        Kind::Silent => 0,
        Kind::OpenUrl => {
            let url = d.target.unwrap_or_default();
            // Si Edge est encore le navigateur par défaut, ouvrir le lien nous relancerait aussitôt
            if std::env::var(LOOP_GUARD).as_deref() == Ok("1") || engine::default_browser().is_edge {
                return crate::gui::notice(Notice::EdgeIsDefault, Some(url));
            }
            unsafe { std::env::set_var(LOOP_GUARD, "1") };
            if win::shell_open(&url) { 0 } else { crate::gui::notice(Notice::EdgeIsDefault, Some(url)) }
        }
        // Fichier local : la boîte « Ouvrir avec » de Windows laisse choisir l'application
        Kind::OpenWith => {
            if win::open_with(&d.target.unwrap_or_default()) { 0 } else { crate::gui::notice(Notice::Launched, None) }
        }
        Kind::NoticeUnsupported => crate::gui::notice(Notice::Unsupported, d.target),
        Kind::NoticeLaunched => crate::gui::notice(Notice::Launched, None),
    }
}

/// Diagnostic : si EDGEMANAGER_TRACE contient un chemin, chaque décision y est consignée.
fn trace(command_line: &str, d: &Decision) {
    use std::io::Write;
    let Ok(path) = std::env::var("EDGEMANAGER_TRACE") else { return };
    if path.is_empty() {
        return;
    }
    let when = win::now_text().replacen(' ', "T", 1);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = write!(f, "{when}\t{d}\t{command_line}\r\n");
    }
}

fn find_ci(text: &str, needle: &str) -> Option<usize> {
    text.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len() && text.is_char_boundary(prefix.len()) && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// Décide quoi faire d'une ligne de commande destinée à msedge.exe. Sans effet de bord
/// (hormis le test d'existence d'un fichier local), ce qui permet de la tester isolément.
pub fn resolve(command_line: &str, search_engine: &str) -> Decision {
    let mut rest = command_line;
    if let Some(at) = find_ci(rest, "--edge-redirect") {
        rest = &rest[at + "--edge-redirect".len()..];
    }
    let mut rest = rest.trim().to_string();

    // Premier jeton = chemin de msedge.exe transmis par Windows (absent si l'on est appelé directement)
    let (first, remainder) = split_first(&rest);
    if first.is_some_and(|f| f.trim_matches('"').to_ascii_lowercase().ends_with(".exe")) {
        rest = remainder.trim().to_string();
    }

    if BACKGROUND_FLAGS.iter().any(|f| find_ci(&rest, f).is_some()) {
        return decision(Kind::Silent, None);
    }

    let mut target: Option<String> = None;
    if let Some(at) = find_ci(&rest, "--single-argument") {
        // Tout ce qui suit --single-argument forme un seul argument, espaces compris
        target = Some(rest[at + "--single-argument".len()..].trim().trim_matches('"').to_string());
    } else {
        for token in split_args(&rest) {
            if starts_with_ci(&token, "--app-url=") {
                target = Some(token[10..].to_string());
                break;
            }
            if starts_with_ci(&token, "--app=") {
                target = Some(token[6..].to_string());
                break;
            }
            // Autres options de msedge.exe : la cible est le premier argument qui n'en est pas une
            if token.starts_with('-') || starts_with_ci(&token, "/prefetch") {
                continue;
            }
            target = Some(token);
            break;
        }
    }

    let Some(mut target) = target.filter(|t| !t.trim().is_empty()) else {
        let pwa = find_ci(&rest, "--app-id").is_some();
        return decision(if pwa { Kind::NoticeUnsupported } else { Kind::NoticeLaunched }, None);
    };

    // Protocole microsoft-edge: utilisé par la recherche Windows et les widgets, sous deux formes :
    // microsoft-edge:?launchContext1=…&url=<adresse encodée> ou microsoft-edge:<adresse>
    if starts_with_ci(&target, "microsoft-edge:") {
        let t = target["microsoft-edge:".len()..].trim_start_matches('/');
        let t = if t.starts_with('?') || find_ci(t, "url=").is_some() {
            query_value(t.trim_start_matches('?'), "url", false).unwrap_or_default()
        } else if starts_with_ci(t, "http%3A") || starts_with_ci(t, "https%3A") {
            unescape(t)
        } else {
            t.to_string()
        };
        if t.trim().is_empty() {
            return decision(Kind::NoticeLaunched, None);
        }
        target = t;
    }

    if starts_with_ci(&target, "file:") {
        target = file_url_to_path(&target);
    }

    if looks_like_local_path(&target) {
        let p = Path::new(&target);
        if p.exists() {
            return decision(Kind::OpenWith, Some(target));
        }
        return decision(Kind::NoticeUnsupported, Some(target));
    }

    // Domaine nu (www.exemple.fr) : on suppose https
    if !target.contains("://") && !target.contains(' ') && target.contains('.') && !target.starts_with('.') {
        target = format!("https://{target}");
    }
    match normalize_url(&target) {
        Some(url) => decision(Kind::OpenUrl, Some(rewrite_search(&url, search_engine))),
        None => decision(Kind::NoticeUnsupported, Some(target)),
    }
}

/// Parties d'une adresse http(s) normalisée.
struct Url<'a> {
    host: &'a str,
    path: &'a str,
    query: &'a str,
}

fn parse_url(url: &str) -> Option<Url<'_>> {
    let after = url.split_once("://")?.1;
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let authority = &after[..end];
    let host_port = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let host = match host_port.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host_port,
    };
    let tail = &after[end..];
    let tail = tail.split('#').next().unwrap_or("");
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    Some(Url { host, path, query })
}

/// Adresse http ou https valide, sous la forme qu'utilise Windows (hôte en minuscules,
/// caractères non ASCII et espaces encodés) ; `None` pour tout autre schéma.
pub fn normalize_url(target: &str) -> Option<String> {
    let (scheme, rest) = target.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host_part = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    // Hôte : nom de domaine (lettres, chiffres, - . _ ou caractères internationaux), adresse IPv6
    // entre crochets, suivi éventuellement d'un port numérique
    let (host, port) = match host_part.strip_prefix('[') {
        Some(v6) => {
            let (h, after) = v6.split_once(']')?;
            if h.is_empty() || !h.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
                return None;
            }
            (h, after.strip_prefix(':'))
        }
        None => match host_part.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_part, None),
        },
    };
    if host.is_empty() || !host.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '.' | '_')) && !host_part.starts_with('[') {
        return None;
    }
    if port.is_some_and(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let mut out = format!("{scheme}://{}", authority.to_lowercase());
    if tail.is_empty() || tail.starts_with('?') || tail.starts_with('#') {
        out.push('/');
    }
    for c in tail.chars() {
        match c {
            c if c.is_control() => {}
            ' ' | '"' | '<' | '>' | '`' | '{' | '}' | '|' | '^' => out.push_str(&format!("%{:02X}", c as u32)),
            c if !c.is_ascii() => {
                let mut buf = [0u8; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            c => out.push(c),
        }
    }
    Some(out)
}

/// Transpose une recherche Bing (lancée depuis Windows) vers le moteur choisi.
/// Toute autre adresse, ou le moteur « bing », laisse le lien inchangé.
pub fn rewrite_search(url: &str, engine: &str) -> String {
    let Some((_, template)) = SEARCH_TEMPLATES.iter().find(|(id, _)| *id == engine) else {
        return url.to_string();
    };
    let Some(u) = parse_url(url) else { return url.to_string() };
    let host = u.host.to_ascii_lowercase();
    if (host != "www.bing.com" && host != "bing.com") || !starts_with_ci(u.path, "/search") {
        return url.to_string();
    }
    match query_value(u.query, "q", true) {
        Some(q) if !q.trim().is_empty() => template.replace("{q}", &escape_data(&q)),
        _ => url.to_string(),
    }
}

fn query_value(query: &str, key: &str, plus_is_space: bool) -> Option<String> {
    for part in query.split('&') {
        let Some((k, v)) = part.split_once('=') else { continue };
        if k.is_empty() || !k.eq_ignore_ascii_case(key) {
            continue;
        }
        let v = if plus_is_space { v.replace('+', " ") } else { v.to_string() };
        return Some(unescape(&v));
    }
    None
}

/// Décodage des séquences %XX (UTF-8) ; une séquence invalide est laissée telle quelle.
pub fn unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(b) = hex {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Encodage d'une valeur de paramètre (RFC 3986 : seuls A-Z a-z 0-9 - _ . ~ restent en clair).
fn escape_data(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn file_url_to_path(url: &str) -> String {
    let rest = &url["file:".len()..];
    let decoded = unescape(rest.trim_start_matches('/'));
    let slashes = rest.len() - rest.trim_start_matches('/').len();
    let local = decoded.replace('/', "\\");
    // file:///C:/dossier → C:\dossier ; file://serveur/partage → \\serveur\partage
    if slashes == 2 && !looks_like_local_path(&local) { format!("\\\\{local}") } else { local }
}

/// Chemin avec lettre de lecteur (C:\ ou C:/) ou chemin réseau UNC (\\serveur\partage).
fn looks_like_local_path(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) || s.starts_with("\\\\")
}

/// Sépare le premier jeton (éventuellement entre guillemets) du reste de la ligne.
fn split_first(s: &str) -> (Option<&str>, &str) {
    if s.is_empty() {
        return (None, s);
    }
    if let Some(rest) = s.strip_prefix('"') {
        return match rest.find('"') {
            Some(end) => (Some(&s[..end + 2]), &s[end + 2..]),
            None => (Some(s), ""),
        };
    }
    match s.find([' ', '\t']) {
        Some(end) => (Some(&s[..end]), &s[end + 1..]),
        None => (Some(s), ""),
    }
}

/// Découpe les arguments comme le fait Windows : les guillemets regroupent les espaces
/// et "" produit un argument vide.
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in s.chars() {
        if c == '"' {
            quoted = !quoted;
            any = true;
            continue;
        }
        if !quoted && c.is_whitespace() {
            if any || !current.is_empty() {
                out.push(std::mem::take(&mut current));
                any = false;
            }
            continue;
        }
        current.push(c);
    }
    if any || !current.is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "\"C:\\Program Files\\Edge Manager\\EdgeManager.exe\" --edge-redirect \"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe\" ";

    fn check(cmd: &str, engine: &str, kind: Kind, target: Option<&str>) {
        let d = resolve(cmd, engine);
        assert_eq!(d.kind, kind, "{cmd}");
        assert_eq!(d.target.as_deref(), target, "{cmd}");
    }

    #[test]
    fn recherche_windows() {
        let search = format!(
            "{EXE}--single-argument microsoft-edge:?launchContext1=Microsoft.Windows.Search_cw5n1h2txyewy&url=https%3A%2F%2Fwww.bing.com%2Fsearch%3Fq%3Dm%C3%A9t%C3%A9o%2Bparis%26form%3DWNSGPH"
        );
        check(&search, "bing", Kind::OpenUrl, Some("https://www.bing.com/search?q=m%C3%A9t%C3%A9o+paris&form=WNSGPH"));
        check(&search, "google", Kind::OpenUrl, Some("https://www.google.com/search?q=m%C3%A9t%C3%A9o%20paris"));
        check(
            &format!("{EXE}--single-argument microsoft-edge:?url=https%3A%2F%2Fwww.bing.com%2Fsearch%3Fq%3Dtest"),
            "qwant",
            Kind::OpenUrl,
            Some("https://www.qwant.com/?q=test"),
        );
    }

    #[test]
    fn liens_directs() {
        check(&format!("{EXE}--single-argument microsoft-edge:https://support.microsoft.com/fr-fr"), "", Kind::OpenUrl, Some("https://support.microsoft.com/fr-fr"));
        check(&format!("{EXE}microsoft-edge:https://www.msn.com/fr-fr/meteo"), "", Kind::OpenUrl, Some("https://www.msn.com/fr-fr/meteo"));
        check(&format!("{EXE}--profile-directory=Default https://www.helloptimizer.fr/"), "", Kind::OpenUrl, Some("https://www.helloptimizer.fr/"));
        check(&format!("{EXE}--app=https://outlook.office.com/mail/"), "", Kind::OpenUrl, Some("https://outlook.office.com/mail/"));
        check(&format!("{EXE}www.example.org"), "", Kind::OpenUrl, Some("https://www.example.org/"));
        check("EdgeManager.exe --edge-redirect https://example.com/a?b=c", "", Kind::OpenUrl, Some("https://example.com/a?b=c"));
    }

    #[test]
    fn lancements_sans_lien() {
        check(&format!("{EXE}--no-startup-window --win-session-start /prefetch:5"), "", Kind::Silent, None);
        check(&format!("{EXE}--type=renderer"), "", Kind::Silent, None);
        check(EXE.trim_end(), "", Kind::NoticeLaunched, None);
        check(&format!("{EXE}--profile-directory=Default"), "", Kind::NoticeLaunched, None);
        check(&format!("{EXE}--profile-directory=Default --app-id=abcdefghijklmnop"), "", Kind::NoticeUnsupported, None);
    }

    #[test]
    fn fichiers_locaux() {
        let tmp = std::env::temp_dir().join("em test.pdf");
        std::fs::write(&tmp, "x").unwrap();
        let t = tmp.to_string_lossy().to_string();
        check(&format!("{EXE}--single-argument {t}"), "", Kind::OpenWith, Some(&t));
        check(&format!("{EXE}\"{t}\""), "", Kind::OpenWith, Some(&t));
        let url = format!("file:///{}", t.replace('\\', "/").replace(' ', "%20"));
        check(&format!("{EXE}--single-argument {url}"), "", Kind::OpenWith, Some(&t));
        std::fs::remove_file(&tmp).unwrap();
        check(&format!("{EXE}\"{t}\""), "", Kind::NoticeUnsupported, Some(&t));
    }

    #[test]
    fn schemas_refuses() {
        check(&format!("{EXE}javascript:alert(1)"), "", Kind::NoticeUnsupported, Some("javascript:alert(1)"));
        check(&format!("{EXE}ms-settings:privacy"), "", Kind::NoticeUnsupported, Some("ms-settings:privacy"));
        check(&format!("{EXE}javascript:alert(document.cookie)"), "", Kind::NoticeUnsupported, Some("https://javascript:alert(document.cookie)"));
        check(&format!("{EXE}http://[::1]:8080/x"), "", Kind::OpenUrl, Some("http://[::1]:8080/x"));
    }
}

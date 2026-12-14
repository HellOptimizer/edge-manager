//! Recherche d'une nouvelle version, uniquement à la demande de l'utilisateur.
//!
//! Une seule requête vers l'API publique de GitHub (dernière version publiée du dépôt) ;
//! rien d'autre n'est envoyé.

use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

use crate::info;

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// Date de publication, au format JJ/MM/AAAA.
    pub published: String,
    pub url: String,
    pub newer: bool,
}

struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn get(host: &str, path: &str) -> Result<(u32, Vec<u8>), String> {
    let agent = crate::win::wide(&format!("EdgeManager/{}", info::VERSION));
    let host_w = crate::win::wide(host);
    let path_w = crate::win::wide(path);
    let fail = |what: &str| format!("{what} ({})", windows::core::Error::from_thread().message());
    unsafe {
        let session = Handle(WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(fail("Connexion impossible"));
        }
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000);
        let connect = Handle(WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if connect.0.is_null() {
            return Err(fail("Connexion impossible"));
        }
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(fail("Requête impossible"));
        }
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(|e| e.message())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| e.message())?;
        let mut status = 0u32;
        let mut size = 4u32;
        let _ = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut size,
            std::ptr::null_mut(),
        );
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(|e| e.message())?;
            if available == 0 || body.len() > 4 * 1024 * 1024 {
                break;
            }
            let mut chunk = vec![0u8; available as usize];
            let mut read = 0u32;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as _, available, &mut read).map_err(|e| e.message())?;
            body.extend_from_slice(&chunk[..read as usize]);
        }
        Ok((status, body))
    }
}

/// Numéros d'une version « 4.0.0 » ou « v4.0.0 ».
fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let t = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = t.split(['.', '-', '+']).map(|p| p.parse::<u32>());
    let major = parts.next()?.ok()?;
    let minor = parts.next().and_then(Result::ok).unwrap_or(0);
    let patch = parts.next().and_then(Result::ok).unwrap_or(0);
    Some((major, minor, patch))
}

/// Dernière version publiée sur GitHub.
pub fn latest() -> Result<Release, String> {
    let (status, body) = get("api.github.com", &format!("/repos/{}/releases/latest", info::REPOSITORY))?;
    if status != 200 {
        return Err(format!("GitHub a répondu {status}"));
    }
    let json: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "réponse illisible".to_string())?;
    let tag = json.get("tag_name").and_then(|v| v.as_str()).unwrap_or_default();
    let remote = parse_version(tag).ok_or("numéro de version introuvable")?;
    let local = parse_version(info::VERSION).unwrap_or((0, 0, 0));
    let date = json.get("published_at").and_then(|v| v.as_str()).unwrap_or_default();
    let published = if date.len() >= 10 { format!("{}/{}/{}", &date[8..10], &date[5..7], &date[..4]) } else { String::new() };
    Ok(Release {
        version: format!("{}.{}.{}", remote.0, remote.1, remote.2),
        published,
        url: json.get("html_url").and_then(|v| v.as_str()).unwrap_or(info::SOURCE_URL).to_string(),
        newer: remote > local,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn numeros_de_version() {
        assert_eq!(super::parse_version("v4.0.0"), Some((4, 0, 0)));
        assert_eq!(super::parse_version("3.10"), Some((3, 10, 0)));
        assert!(super::parse_version("v4.0.1") > super::parse_version("4.0.0"));
        assert_eq!(super::parse_version("version"), None);
    }
}

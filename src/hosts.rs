//! Fichier hosts : ajout et retrait du bloc Edge Manager.
//!
//! Le fichier est traité ligne à ligne, en octets : son codage (ANSI ou UTF-8 avec BOM) est
//! conservé tel quel et les lignes qui ne nous concernent pas ne sont jamais réécrites autrement.

pub const BEGIN: &str = "# >>> EdgeManager BEGIN (bloc gere par Edge Manager - ne pas modifier)";
pub const END: &str = "# <<< EdgeManager END";
pub const V2_BEGIN: &str = "# === Edge Manager Block ===";
pub const V2_END: &str = "# === End Edge Manager Block ===";

/// Serveurs de mise à jour et de services d'Edge bloqués par le module « Blocage réseau ».
pub const DOMAINS: [&str; 7] = [
    "msedge.api.cdp.microsoft.com",
    "msedge.b.tlu.dl.delivery.mp.microsoft.com",
    "msedge.f.tlu.dl.delivery.mp.microsoft.com",
    "msedge.sf.dl.delivery.mp.microsoft.com",
    "edge.microsoft.com",
    "edgeassetservice.azureedge.net",
    "edgeservices.bing.com",
];

/// Domaines bloqués par la version 2 (retirés lors du nettoyage de ses résidus).
pub const DOMAINS_V2: [&str; 8] = [
    "msedge.api.cdp.microsoft.com",
    "edge.microsoft.com",
    "edgeassetservice.azureedge.net",
    "msedgeextensions.com",
    "edgeservices.bing.com",
    "assets.msn.com",
    "edgeassetservice.azurewebsites.net",
    "iecvlist.microsoft.com",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Hosts {
    pub bom: bool,
    pub lines: Vec<Vec<u8>>,
}

const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

fn trim(line: &[u8]) -> &[u8] {
    line.trim_ascii()
}

fn starts_with_ci(text: &[u8], prefix: &str) -> bool {
    text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

impl Hosts {
    /// Découpe le fichier en lignes (fins de ligne \r\n ou \n).
    pub fn parse(bytes: &[u8]) -> Hosts {
        let bom = bytes.starts_with(&BOM);
        let body = if bom { &bytes[3..] } else { bytes };
        let mut lines: Vec<Vec<u8>> = body.split(|&b| b == b'\n').map(<[u8]>::to_vec).collect();
        let last = lines.len() - 1;
        for line in &mut lines[..last] {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        Hosts { bom, lines }
    }

    /// Texte complet : lignes séparées par \r\n, avec une fin de ligne finale.
    pub fn compose(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.bom {
            out.extend(BOM);
        }
        for line in &self.lines {
            out.extend(line);
            out.extend(b"\r\n");
        }
        out
    }

    /// Le fichier contient un bloc Edge Manager (de la version 3 et suivantes, ou de la version 2).
    pub fn has_block(&self, v2: bool) -> bool {
        self.lines.iter().any(|l| {
            let t = trim(l);
            if v2 { t.eq_ignore_ascii_case(V2_BEGIN.as_bytes()) } else { starts_with_ci(t, "# >>> EdgeManager BEGIN") }
        })
    }

    /// Retire les blocs Edge Manager. Seules les entrées connues sont supprimées : une modification
    /// manuelle à l'intérieur du bloc, ou un marqueur de fin manquant, ne fait rien perdre.
    pub fn without_block(&self, v2_only: bool) -> Hosts {
        let mut out: Vec<Vec<u8>> = Vec::with_capacity(self.lines.len());
        let mut in_block = false;
        for line in &self.lines {
            let t = trim(line);
            let v2_begin = t.eq_ignore_ascii_case(V2_BEGIN.as_bytes());
            let v2_end = t.eq_ignore_ascii_case(V2_END.as_bytes());
            let begin = starts_with_ci(t, "# >>> EdgeManager BEGIN");
            let end = starts_with_ci(t, "# <<< EdgeManager END");
            if v2_begin || (!v2_only && begin) {
                in_block = true;
                continue;
            }
            if v2_end || (!v2_only && end) {
                in_block = false;
                continue;
            }
            if in_block && is_known_entry(t) {
                continue;
            }
            out.push(line.clone());
        }
        while out.last().is_some_and(|l| trim(l).is_empty()) {
            out.pop();
        }
        Hosts { bom: self.bom, lines: out }
    }

    /// Fichier avec le bloc Edge Manager à jour en fin de fichier.
    pub fn with_block(&self) -> Hosts {
        let mut h = self.without_block(false);
        h.lines.push(Vec::new());
        h.lines.push(BEGIN.as_bytes().to_vec());
        for d in DOMAINS {
            h.lines.push(format!("0.0.0.0 {d}").into_bytes());
        }
        h.lines.push(END.as_bytes().to_vec());
        h
    }
}

/// Ligne « 0.0.0.0 domaine » ou « 127.0.0.1 domaine » visant un domaine que nous avons ajouté.
fn is_known_entry(t: &[u8]) -> bool {
    let rest = if let Some(r) = t.strip_prefix(b"0.0.0.0") {
        r
    } else if let Some(r) = t.strip_prefix(b"127.0.0.1") {
        r
    } else {
        return false;
    };
    if !rest.first().is_some_and(u8::is_ascii_whitespace) {
        return false;
    }
    let domain = rest.trim_ascii_start().split(u8::is_ascii_whitespace).next().unwrap_or_default();
    DOMAINS.iter().chain(DOMAINS_V2.iter()).any(|d| domain.eq_ignore_ascii_case(d.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &[u8] = b"# Copyright (c) 1993-2009 Microsoft Corp.\r\n#\r\n# 127.0.0.1 localhost\r\n192.168.1.10 nas.maison # \xe9t\xe9\r\n";

    #[test]
    fn ajoute_puis_retire_sans_rien_changer_d_autre() {
        let h = Hosts::parse(ORIGINAL);
        let with = h.with_block();
        assert!(with.has_block(false));
        let text = with.compose();
        assert!(text.ends_with(b"# <<< EdgeManager END\r\n"));
        assert_eq!(String::from_utf8_lossy(&text).matches("0.0.0.0 ").count(), DOMAINS.len());
        // Une seconde application ne double pas le bloc
        assert_eq!(Hosts::parse(&text).with_block().compose(), text);
        // Le retrait redonne le fichier d'origine, octet pour octet (accents ANSI compris)
        let back = Hosts::parse(&text).without_block(false).compose();
        assert_eq!(back, ORIGINAL);
    }

    #[test]
    fn garde_une_ligne_ajoutee_a_la_main_dans_le_bloc() {
        let mut h = Hosts::parse(ORIGINAL).with_block();
        let at = h.lines.len() - 1;
        h.lines.insert(at, b"0.0.0.0 publicite.example".to_vec());
        let back = h.without_block(false);
        assert!(back.lines.iter().any(|l| l == b"0.0.0.0 publicite.example"));
        assert!(!back.has_block(false));
    }

    #[test]
    fn retire_le_bloc_de_la_version_2_seul() {
        // Bloc actuel puis, plus bas, un bloc laissé par la version 2
        let mut src = Hosts::parse(ORIGINAL).with_block().compose();
        src.extend(b"# === Edge Manager Block ===\r\n0.0.0.0 assets.msn.com\r\n127.0.0.1 edge.microsoft.com\r\n# === End Edge Manager Block ===\r\n");
        let h = Hosts::parse(&src);
        assert!(h.has_block(false));
        assert!(h.has_block(true));
        let cleaned = h.without_block(true);
        assert!(!cleaned.has_block(true));
        assert!(cleaned.has_block(false));
        assert!(!String::from_utf8_lossy(&cleaned.compose()).contains("assets.msn.com"));
    }

    #[test]
    fn conserve_le_bom() {
        let mut src = BOM.to_vec();
        src.extend(b"127.0.0.1 localhost\n");
        let out = Hosts::parse(&src).with_block().without_block(false).compose();
        assert!(out.starts_with(&BOM));
        assert_eq!(&out[3..], b"127.0.0.1 localhost\r\n");
    }
}

//! Ressources Windows de l'exécutable : icône, manifeste et informations de version.
//!
//! Plutôt que de dépendre d'un compilateur de ressources (rc.exe ou windres), ce script écrit
//! lui-même un petit fichier objet COFF contenant la section .rsrc, puis le confie à l'éditeur
//! de liens. Le format est décrit dans la documentation Microsoft « PE Format », section
//! « The .rsrc Section ».

use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;
const LANG_NEUTRAL: u32 = 0x0000;
const LANG_FRENCH: u32 = 0x040C;

struct Resource {
    kind: u32,
    id: u32,
    lang: u32,
    data: Vec<u8>,
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/EdgeManager.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version: Vec<u16> = env("CARGO_PKG_VERSION").split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let v = |i: usize| version.get(i).copied().unwrap_or(0);
    let version4 = [v(0), v(1), v(2), 0];

    let mut resources = icon_resources(&std::fs::read("assets/EdgeManager.ico").expect("assets/EdgeManager.ico"));
    let manifest = std::fs::read_to_string("assets/app.manifest").expect("assets/app.manifest");
    // Le numéro de version du manifeste suit celui du paquet
    let manifest = manifest.replace(
        "version=\"0.0.0.0\" processorArchitecture=\"amd64\"",
        &format!("version=\"{}.{}.{}.0\" processorArchitecture=\"amd64\"", v(0), v(1), v(2)),
    );
    resources.push(Resource { kind: RT_MANIFEST, id: 1, lang: LANG_NEUTRAL, data: manifest.into_bytes() });
    resources.push(Resource { kind: RT_VERSION, id: 1, lang: LANG_FRENCH, data: version_info(version4) });

    let out = PathBuf::from(env("OUT_DIR")).join("edge-manager-resources.o");
    std::fs::write(&out, coff_object(&resources)).expect("écriture des ressources");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    // Pas d'horodatage dans l'en-tête PE : deux compilations des mêmes sources donnent le même fichier
    println!("cargo:rustc-link-arg-bins=-Wl,--no-insert-timestamp");
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

// ─── Icône ──────────────────────────────────────────────────────────────────

/// Découpe un fichier .ico en ressources RT_ICON (une par taille) et un RT_GROUP_ICON n° 1.
fn icon_resources(ico: &[u8]) -> Vec<Resource> {
    let u16_at = |o: usize| u16::from_le_bytes([ico[o], ico[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([ico[o], ico[o + 1], ico[o + 2], ico[o + 3]]);
    assert_eq!(u16_at(2), 1, "le fichier n'est pas une icône");
    let count = u16_at(4) as usize;
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(count as u16).to_le_bytes());
    let mut resources = Vec::new();
    for i in 0..count {
        let e = 6 + i * 16;
        let size = u32_at(e + 8) as usize;
        let offset = u32_at(e + 12) as usize;
        let id = (i + 1) as u16;
        // Entrée de groupe : les 12 premiers octets de l'entrée .ico, puis le numéro de ressource
        group.extend_from_slice(&ico[e..e + 12]);
        group.extend_from_slice(&id.to_le_bytes());
        resources.push(Resource { kind: RT_ICON, id: u32::from(id), lang: LANG_NEUTRAL, data: ico[offset..offset + size].to_vec() });
    }
    resources.push(Resource { kind: RT_GROUP_ICON, id: 1, lang: LANG_NEUTRAL, data: group });
    resources
}

// ─── Informations de version (onglet « Détails » des propriétés) ────────────

fn utf16z(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}

fn pad4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

/// Bloc générique de VS_VERSIONINFO : longueur, longueur de la valeur, type, clé, valeur, enfants.
fn block(key: &str, value: &[u8], value_length: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend_from_slice(&value_length.to_le_bytes());
    b.extend_from_slice(&u16::from(text).to_le_bytes());
    b.extend_from_slice(&utf16z(key));
    pad4(&mut b);
    b.extend_from_slice(value);
    for child in children {
        pad4(&mut b);
        b.extend_from_slice(child);
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn version_info(v: [u16; 4]) -> Vec<u8> {
    let ms = (u32::from(v[0]) << 16) | u32::from(v[1]);
    let ls = (u32::from(v[2]) << 16) | u32::from(v[3]);
    let mut fixed = Vec::new();
    for value in [
        0xFEEF_04BDu32, // signature
        0x0001_0000,    // version de la structure
        ms,
        ls,
        ms,
        ls,
        0x3F,        // masque des indicateurs
        0,           // indicateurs : version finale
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,
        0,
        0,
    ] {
        fixed.extend_from_slice(&value.to_le_bytes());
    }

    let file_version = format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]);
    let product_version = format!("{}.{}.{}", v[0], v[1], v[2]);
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "Hell Optimizer"),
        ("FileDescription", "Edge Manager"),
        ("FileVersion", file_version.as_str()),
        ("InternalName", "EdgeManager"),
        ("LegalCopyright", "© 2026 Hell Optimizer"),
        ("OriginalFilename", "EdgeManager.exe"),
        ("ProductName", "Edge Manager"),
        ("ProductVersion", product_version.as_str()),
    ]
    .iter()
    .map(|(k, val)| block(k, &utf16z(val), val.encode_utf16().count() as u16 + 1, true, &[]))
    .collect();
    let table = block("040C04B0", &[], 0, true, &strings);
    let string_info = block("StringFileInfo", &[], 0, true, &[table]);
    let mut translation = Vec::new();
    translation.extend_from_slice(&0x040Cu16.to_le_bytes());
    translation.extend_from_slice(&0x04B0u16.to_le_bytes());
    let var = block("Translation", &translation, 4, false, &[]);
    let var_info = block("VarFileInfo", &[], 0, true, &[var]);
    block("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &[string_info, var_info])
}

// ─── Objet COFF ─────────────────────────────────────────────────────────────

/// Section .rsrc : arbre type → numéro → langue, puis les données. Les adresses des données
/// sont des RVA : elles passent par des relocations IMAGE_REL_AMD64_ADDR32NB que l'éditeur
/// de liens résout.
fn coff_object(resources: &[Resource]) -> Vec<u8> {
    let mut sorted: Vec<&Resource> = resources.iter().collect();
    sorted.sort_by_key(|r| (r.kind, r.id, r.lang));
    let mut kinds: Vec<u32> = sorted.iter().map(|r| r.kind).collect();
    kinds.dedup();

    let dir_size = |entries: usize| 16 + 8 * entries;
    let ids_of = |kind: u32| {
        let mut ids: Vec<u32> = sorted.iter().filter(|r| r.kind == kind).map(|r| r.id).collect();
        ids.dedup();
        ids
    };

    // Taille de l'arbre : racine, un répertoire par type, un par (type, numéro), puis les entrées de données
    let mut tree = dir_size(kinds.len());
    for &k in &kinds {
        let ids = ids_of(k);
        tree += dir_size(ids.len());
        for &id in &ids {
            tree += dir_size(sorted.iter().filter(|r| r.kind == k && r.id == id).count());
        }
    }
    let entries_at = tree;
    let data_at = entries_at + 16 * sorted.len();

    let mut sec = Vec::new();
    let mut relocs: Vec<u32> = Vec::new();
    let dir_header = |sec: &mut Vec<u8>, count: usize| {
        sec.extend_from_slice(&[0u8; 12]);
        sec.extend_from_slice(&0u16.to_le_bytes());
        sec.extend_from_slice(&(count as u16).to_le_bytes());
    };
    let entry = |sec: &mut Vec<u8>, id: u32, target: usize, subdir: bool| {
        sec.extend_from_slice(&id.to_le_bytes());
        sec.extend_from_slice(&((target as u32) | if subdir { 0x8000_0000 } else { 0 }).to_le_bytes());
    };

    // Niveau 1 : types
    let mut next = dir_size(kinds.len());
    dir_header(&mut sec, kinds.len());
    let mut level2 = Vec::new();
    for &k in &kinds {
        entry(&mut sec, k, next, true);
        level2.push((k, next));
        let ids = ids_of(k);
        next += dir_size(ids.len());
    }
    // Niveau 2 : numéros
    let mut level3 = Vec::new();
    for &(k, _) in &level2 {
        let ids = ids_of(k);
        dir_header(&mut sec, ids.len());
        for &id in &ids {
            entry(&mut sec, id, next, true);
            let langs = sorted.iter().filter(|r| r.kind == k && r.id == id).count();
            level3.push((k, id));
            next += dir_size(langs);
        }
    }
    // Niveau 3 : langues, qui pointent vers les entrées de données
    let mut index = 0;
    for &(k, id) in &level3 {
        let langs: Vec<&&Resource> = sorted.iter().filter(|r| r.kind == k && r.id == id).collect();
        dir_header(&mut sec, langs.len());
        for r in langs {
            entry(&mut sec, r.lang, entries_at + 16 * index, false);
            index += 1;
        }
    }
    assert_eq!(sec.len(), entries_at);

    // Entrées de données, puis les données alignées sur 8 octets
    let mut offset = data_at;
    let mut offsets = Vec::new();
    for r in &sorted {
        offsets.push(offset);
        offset += r.data.len().next_multiple_of(8);
    }
    for (r, &o) in sorted.iter().zip(&offsets) {
        relocs.push(sec.len() as u32);
        sec.extend_from_slice(&(o as u32).to_le_bytes());
        sec.extend_from_slice(&(r.data.len() as u32).to_le_bytes());
        sec.extend_from_slice(&[0u8; 8]);
    }
    for r in &sorted {
        sec.extend_from_slice(&r.data);
        while !sec.len().is_multiple_of(8) {
            sec.push(0);
        }
    }

    // En-tête COFF (x64), une section, des relocations et un symbole de section
    let header = 20;
    let section_header = 40;
    let raw_at = header + section_header;
    let reloc_at = raw_at + sec.len();
    let symbols_at = reloc_at + 10 * relocs.len();
    let mut o = Vec::new();
    o.extend_from_slice(&0x8664u16.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(symbols_at as u32).to_le_bytes());
    o.extend_from_slice(&1u32.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(b".rsrc\0\0\0");
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(sec.len() as u32).to_le_bytes());
    o.extend_from_slice(&(raw_at as u32).to_le_bytes());
    o.extend_from_slice(&(reloc_at as u32).to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    // Données initialisées, lecture seule, alignement 4
    o.extend_from_slice(&(0x0000_0040u32 | 0x4000_0000 | 0x0030_0000).to_le_bytes());
    o.extend_from_slice(&sec);
    for at in relocs {
        o.extend_from_slice(&at.to_le_bytes());
        o.extend_from_slice(&0u32.to_le_bytes());
        o.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }
    o.extend_from_slice(b".rsrc\0\0\0");
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&1i16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.push(3); // IMAGE_SYM_CLASS_STATIC
    o.push(0);
    o.extend_from_slice(&4u32.to_le_bytes()); // table des chaînes vide
    o
}

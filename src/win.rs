//! Fonctions de Windows utilisées par le moteur, la ligne de commande et l'interface.
//!
//! Tout ce qui touche directement à l'API Win32 ou COM est regroupé ici, derrière des fonctions
//! simples qui renvoient des types Rust ordinaires.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SERVICE_DOES_NOT_EXIST, GetLastError, HANDLE, HWND, LPARAM,
    VARIANT_FALSE, VARIANT_TRUE, WPARAM,
};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, EOAC_NONE, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket,
    CoTaskMemFree, CoUninitialize, IPersistFile, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, STGM_READ,
};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
    SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::TaskScheduler::{IRegisteredTask, ITaskFolder, ITaskService, TASK_ENUM_HIDDEN, TaskScheduler};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenMutexW, OpenProcess, PROCESS_TERMINATE, SYNCHRONIZATION_SYNCHRONIZE,
    TerminateProcess, WaitForSingleObject,
};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4, VariantClear};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, IShellLinkW, IsUserAnAdmin, KNOWN_FOLDER_FLAG, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    SHGetKnownFolderPath, ShellExecuteExW, ShellExecuteW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, IsIconic, MB_ICONERROR, MB_OK, MessageBoxW, SW_RESTORE, SW_SHOWNORMAL,
    SetForegroundWindow, ShowWindow,
};
use windows::core::{BSTR, HSTRING, Interface, PCWSTR, w};

/// Chaîne terminée par un zéro, pour les fonctions « W » de Windows.
pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// Chemin d'un programme de System32 : on ne laisse jamais Windows le chercher ailleurs.
pub fn system32(exe: &str) -> PathBuf {
    let root = env("SystemRoot");
    let root = if root.is_empty() { "C:\\Windows".to_string() } else { root };
    Path::new(&root).join("System32").join(exe)
}

/// Date et heure locales au format du journal : 2026-12-14 09:05:00.
pub fn now_text() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Horodatage compact pour les noms de fichiers : 20261214_090500.
pub fn now_stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

// ─── Processus ──────────────────────────────────────────────────────────────

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Texte produit par un outil en console (page de code OEM).
fn oem_text(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let n = MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        if n <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut buf = vec![0u16; n as usize];
        MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut buf));
        String::from_utf16_lossy(&buf)
    }
}

/// Lance un outil de Windows sans fenêtre ; renvoie son code de sortie et ce qu'il a affiché.
pub fn run_hidden(exe: &Path, args: &[&str]) -> (i32, String) {
    match Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).output() {
        Ok(out) => {
            let mut text = oem_text(&out.stdout);
            text.push_str(&oem_text(&out.stderr));
            (out.status.code().unwrap_or(-1), text.trim().to_string())
        }
        Err(e) => (-1, e.to_string()),
    }
}

/// Identifiants des processus dont le nom d'exécutable est `name` (sans tenir compte de la casse).
pub fn process_ids(name: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return ids;
        };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut entry).is_ok();
        while ok {
            if from_wide(&entry.szExeFile).eq_ignore_ascii_case(name) {
                ids.push(entry.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    ids
}

pub fn kill_process(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
        }
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

/// Met un argument entre guillemets selon les règles de découpage de Windows.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

pub fn join_args<S: AsRef<str>>(args: &[S]) -> String {
    args.iter().map(|a| quote_arg(a.as_ref())).collect::<Vec<_>>().join(" ")
}

/// Processus lancé avec élévation : on peut attendre sa fin et lire son code de sortie.
pub struct Elevated(HANDLE);

impl Elevated {
    pub fn wait(self) -> i32 {
        unsafe {
            WaitForSingleObject(self.0, INFINITE);
            let mut code = 1u32;
            let _ = GetExitCodeProcess(self.0, &mut code);
            code as i32
        }
    }
}

impl Drop for Elevated {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Relance Edge Manager en administrateur (fenêtre du contrôle de compte d'utilisateur).
/// Renvoie `None` si l'utilisateur a refusé ou si le lancement a échoué.
pub fn start_elevated(args: &str) -> Option<Elevated> {
    let exe = std::env::current_exe().ok()?;
    let file = wide(&exe.to_string_lossy());
    let params = wide(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).ok()?;
    }
    if info.hProcess.is_invalid() { None } else { Some(Elevated(info.hProcess)) }
}

/// Ouvre une adresse, un dossier ou un fichier avec l'application associée.
pub fn shell_open(target: &str) -> bool {
    let t = wide(target);
    let r = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Boîte « Ouvrir avec » de Windows pour un fichier local.
pub fn open_with(path: &str) -> bool {
    Command::new(system32("rundll32.exe"))
        .raw_arg(format!("shell32.dll,OpenAs_RunDLL {path}"))
        .spawn()
        .is_ok()
}

pub fn error_box(text: &str) {
    let t = wide(text);
    let title = wide(crate::info::NAME);
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONERROR);
    }
}

/// Rattache la sortie à la console qui a lancé Edge Manager (ligne de commande).
pub fn attach_parent_console() -> bool {
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS).is_ok() }
}

// ─── Instance unique et fenêtre ─────────────────────────────────────────────

pub fn mutex_exists(name: &str) -> bool {
    let n = wide(name);
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(n.as_ptr())) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Crée le verrou d'instance unique ; `None` s'il est déjà détenu par une autre instance.
pub fn claim_mutex(name: &str) -> Option<isize> {
    let n = wide(name);
    unsafe {
        let h = windows::Win32::System::Threading::CreateMutexW(None, true, PCWSTR(n.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return None;
        }
        Some(h.0 as isize)
    }
}

pub fn release_mutex(handle: isize) {
    unsafe {
        let h = HANDLE(handle as *mut _);
        let _ = windows::Win32::System::Threading::ReleaseMutex(h);
        let _ = CloseHandle(h);
    }
}

fn find_window(title: &str) -> Option<HWND> {
    let t = wide(title);
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(t.as_ptr())).ok() }
}

/// Ligne de commande telle que Windows l'a transmise, sans découpage en arguments.
pub fn raw_command_line() -> String {
    unsafe { windows::Win32::System::Environment::GetCommandLineW().to_string().unwrap_or_default() }
}

/// Ramène au premier plan la fenêtre d'une instance déjà ouverte.
pub fn activate_window(title: &str) {
    if let Some(h) = find_window(title) {
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
    }
}

/// Fenêtre de ce processus portant ce titre.
pub fn own_window(title: &str) -> Option<HWND> {
    let h = find_window(title)?;
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    (pid == std::process::id()).then_some(h)
}

/// Barre de titre de la couleur du fond de l'application (Windows 11 ; sans effet ailleurs).
pub fn paint_title_bar(title: &str, caption: [u8; 3], text: [u8; 3], border: [u8; 3]) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };
    let Some(h) = own_window(title) else { return };
    let rgb = |c: [u8; 3]| u32::from(c[0]) | (u32::from(c[1]) << 8) | (u32::from(c[2]) << 16);
    unsafe {
        let dark = 1i32;
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        for (attr, value) in [(DWMWA_CAPTION_COLOR, rgb(caption)), (DWMWA_TEXT_COLOR, rgb(text)), (DWMWA_BORDER_COLOR, rgb(border))] {
            let _ = DwmSetWindowAttribute(h, attr, &value as *const _ as _, 4);
        }
    }
}

/// Coins arrondis de Windows 11 pour une fenêtre sans bordure (sans effet ailleurs).
pub fn round_corners(title: &str) {
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    let Some(h) = own_window(title) else { return };
    unsafe {
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &preference as *const _ as _, 4);
    }
}

/// Icône de l'exécutable (ressource n° 1) sur la fenêtre, en grand et en petit format.
pub fn set_window_icon(title: &str) {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON,
        SendMessageW, WM_SETICON,
    };
    let Some(h) = own_window(title) else { return };
    unsafe {
        let Ok(module) = GetModuleHandleW(PCWSTR::null()) else { return };
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let size = GetSystemMetrics(metric);
            if let Ok(icon) = LoadImageW(Some(module.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR) {
                SendMessageW(h, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }
}

/// Place la fenêtre dans le coin inférieur droit de l'écran, au-dessus des autres.
pub fn place_bottom_right(title: &str, margin: i32) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, HWND_TOPMOST, SPI_GETWORKAREA, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowPos,
        SystemParametersInfoW,
    };
    let Some(h) = own_window(title) else { return };
    unsafe {
        let mut area = RECT::default();
        let mut win = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_err()
            || GetWindowRect(h, &mut win).is_err()
        {
            return;
        }
        let x = area.right - (win.right - win.left) - margin;
        let y = area.bottom - (win.bottom - win.top) - margin;
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE);
    }
}

/// Boîte « Enregistrer sous » de Windows ; renvoie le chemin choisi.
pub fn save_dialog(title: &str, file_name: &str, filter_name: &str, pattern: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileSaveDialog, IFileSaveDialog, SIGDN_FILESYSPATH};
    let _com = Com::init();
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let name = wide(filter_name);
        let spec = wide(pattern);
        let filters = [COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetDefaultExtension(w!("txt"));
        let _ = dialog.SetTitle(&HSTRING::from(title));
        let _ = dialog.SetFileName(&HSTRING::from(file_name));
        if let Some(desktop) = desktop_dir() {
            if let Ok(item) = windows::Win32::UI::Shell::SHCreateItemFromParsingName::<_, _, windows::Win32::UI::Shell::IShellItem>(
                &HSTRING::from(desktop.as_os_str()),
                None,
            ) {
                let _ = dialog.SetFolder(&item);
            }
        }
        let owner = own_window(crate::info::NAME);
        dialog.Show(owner).ok()?;
        let item = dialog.GetResult().ok()?;
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text.map(PathBuf::from)
    }
}

// ─── Fichiers ───────────────────────────────────────────────────────────────

/// Version de produit d'un exécutable (comme l'onglet « Détails » de ses propriétés).
pub fn product_version(path: &Path) -> String {
    let p = wide(&path.to_string_lossy());
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if size == 0 {
            return String::new();
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(p.as_ptr()), Some(0), size, buf.as_mut_ptr() as _).is_err() {
            return String::new();
        }
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        let mut keys = Vec::new();
        if VerQueryValueW(buf.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len).as_bool() && len >= 4 {
            let pair = std::slice::from_raw_parts(ptr as *const u16, 2);
            keys.push(format!("{:04x}{:04x}", pair[0], pair[1]));
        }
        keys.extend(["040904b0".to_string(), "040904e4".to_string(), "04090000".to_string()]);
        for k in keys {
            let q = wide(&format!("\\StringFileInfo\\{k}\\ProductVersion"));
            if VerQueryValueW(buf.as_ptr() as _, PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() && len > 0 {
                let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
                let v = from_wide(s);
                if !v.is_empty() {
                    return v;
                }
            }
        }
        String::new()
    }
}

/// Retire la marque « fichier téléchargé d'Internet » d'un fichier.
pub fn unblock_file(path: &Path) {
    let _ = std::fs::remove_file(format!("{}:Zone.Identifier", path.display()));
}

/// Dossier « Bureau » de l'utilisateur, même s'il a été déplacé (OneDrive…).
pub fn desktop_dir() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

// ─── COM ────────────────────────────────────────────────────────────────────

/// COM initialisé pour la durée de vie de la valeur (un par fil d'exécution).
pub struct Com(bool);

impl Com {
    pub fn init() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Cible d'un raccourci .lnk (chemin complet, variables d'environnement développées).
pub fn shortcut_target(path: &Path) -> Option<String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        Some(from_wide(&buf))
    }
}

fn variant_i32(value: i32) -> VARIANT {
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_I4;
        inner.Anonymous.lVal = value;
    }
    v
}

fn variant_text(v: &VARIANT) -> Option<String> {
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_BSTR).then(|| inner.Anonymous.bstrVal.to_string())
    }
}

/// Tâche planifiée trouvée dans le Planificateur de tâches.
pub struct Task {
    pub path: String,
    pub enabled: bool,
    handle: IRegisteredTask,
}

impl Task {
    pub fn set_enabled(&mut self, on: bool) -> Result<(), String> {
        unsafe { self.handle.SetEnabled(if on { VARIANT_TRUE } else { VARIANT_FALSE }) }.map_err(|e| e.message())?;
        self.enabled = on;
        Ok(())
    }
}

/// Correspondance avec un motif à « * » (comme -like de PowerShell, sans tenir compte de la casse).
pub fn wildcard(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Tâches dont le nom correspond à l'un des motifs, dans tous les dossiers sauf \Microsoft\Windows.
pub fn find_tasks(patterns: &[&str]) -> Result<Vec<Task>, String> {
    let mut found = Vec::new();
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let empty = VARIANT::default();
        service.Connect(&empty, &empty, &empty, &empty).map_err(|e| e.message())?;
        let mut queue: std::collections::VecDeque<ITaskFolder> = Default::default();
        queue.push_back(service.GetFolder(&BSTR::from("\\")).map_err(|e| e.message())?);
        while let Some(folder) = queue.pop_front() {
            if let Ok(tasks) = folder.GetTasks(TASK_ENUM_HIDDEN.0) {
                let count = tasks.Count().unwrap_or(0);
                for i in 1..=count {
                    let Ok(task) = tasks.get_Item(&variant_i32(i)) else { continue };
                    let name = task.Name().map(|b| b.to_string()).unwrap_or_default();
                    if patterns.iter().any(|p| wildcard(p, &name)) {
                        let path = task.Path().map(|b| b.to_string()).unwrap_or_default();
                        let enabled = task.Enabled().map(|b| b.as_bool()).unwrap_or(false);
                        found.push(Task { path, enabled, handle: task });
                    }
                }
            }
            if let Ok(subs) = folder.GetFolders(0) {
                let count = subs.Count().unwrap_or(0);
                for i in 1..=count {
                    let Ok(sub) = subs.get_Item(&variant_i32(i)) else { continue };
                    let path = sub.Path().map(|b| b.to_string()).unwrap_or_default();
                    if !wildcard("\\Microsoft\\Windows*", &path) {
                        queue.push_back(sub);
                    }
                }
            }
        }
    }
    Ok(found)
}

/// Nom de Windows tel que l'affiche le système (« Windows 11 Professionnel »), via WMI.
pub fn os_caption() -> Option<(String, String)> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let empty = BSTR::new();
        let services = locator
            .ConnectServer(&BSTR::from("ROOT\\CIMV2"), &empty, &empty, &empty, 0, &empty, None)
            .ok()?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .ok()?;
        let rows = services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT Caption, BuildNumber FROM Win32_OperatingSystem"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;
        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        let _ = rows.Next(WBEM_INFINITE, &mut objects, &mut returned);
        let row = objects[0].take()?;
        let read = |name: PCWSTR| {
            let mut v = VARIANT::default();
            let text = row.Get(name, 0, &mut v, None, None).ok().and_then(|_| variant_text(&v));
            let _ = VariantClear(&mut v);
            text.unwrap_or_default()
        };
        let caption = read(w!("Caption"));
        let build = read(w!("BuildNumber"));
        (!caption.is_empty()).then_some((caption, build))
    }
}

// ─── Services ───────────────────────────────────────────────────────────────

/// Arrête un service et attend son arrêt (15 s au plus). Un service absent n'est pas une erreur.
pub fn stop_service(name: &str) -> Result<(), String> {
    let n = wide(name);
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT).map_err(|e| e.message())?;
        let svc = match OpenServiceW(scm, PCWSTR(n.as_ptr()), SERVICE_STOP | SERVICE_QUERY_STATUS) {
            Ok(s) => s,
            Err(e) => {
                let _ = CloseServiceHandle(scm);
                return if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() { Ok(()) } else { Err(e.message()) };
            }
        };
        let mut status = SERVICE_STATUS::default();
        let mut result = Ok(());
        if QueryServiceStatus(svc, &mut status).is_ok() && status.dwCurrentState != SERVICE_STOPPED {
            if let Err(e) = ControlService(svc, SERVICE_CONTROL_STOP, &mut status) {
                result = Err(e.message());
            } else {
                let deadline = Instant::now() + Duration::from_secs(15);
                loop {
                    if QueryServiceStatus(svc, &mut status).is_err() || status.dwCurrentState == SERVICE_STOPPED {
                        break;
                    }
                    if Instant::now() > deadline {
                        result = Err("le service ne s'est pas arrêté dans le délai de 15 secondes".into());
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        result
    }
}

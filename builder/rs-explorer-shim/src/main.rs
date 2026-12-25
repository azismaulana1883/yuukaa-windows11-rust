#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Lightweight Pure-Rust IFEO redirector for `explorer.exe` (`rs-explorer-shim.exe`).
//! Keeps stock Windows Explorer out of RAM permanently while routing folder opens, `/select`,
//! Recycle Bin, `ms-settings:`, and shell shortcuts safely through Rust Explorer / Rust Settings.

use std::{
    env,
    ffi::OsStr,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{
        DuplicateTokenEx, SecurityImpersonation, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
        TOKEN_QUERY, TokenPrimary,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            CREATE_UNICODE_ENVIRONMENT, CreateProcessWithTokenW, OpenProcess, OpenProcessToken,
            PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
        },
    },
    UI::{
        Shell::{IsUserAnAdmin, ShellExecuteW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RECYCLE_BIN_GUID: &str = "::{645ff040-5081-101b-9f08-00aa002f954e}";
const SHIM_DEPTH_VAR: &str = "YUUKAA_SHIM_DEPTH";
const MAX_SHIM_DEPTH: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
enum ShimAction {
    Noop,
    OpenExplorerHome,
    OpenRecycleBin,
    OpenSettings,
    OpenExplorerPath(String),
    OpenExplorerSelect(String),
    ShellOpen(String),
    DirectShellExec(String),
    LaunchUnelevated { exe: String, arg: String },
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn is_explorer_exe_token(tok: &str) -> bool {
    let t = tok.trim().trim_matches('"').to_ascii_lowercase();
    t == "explorer" || t == "explorer.exe" || t.ends_with("\\explorer.exe") || t.ends_with("/explorer.exe")
}

fn is_suppressed_uwp_exe_token(tok: &str) -> bool {
    let t = tok.trim().trim_matches('"').to_ascii_lowercase();
    const SUPPRESSED: &[&str] = &[
        "searchhost.exe",
        "shellappruntime.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "crossdeviceresume.exe",
        "widgets.exe",
        "widgetservice.exe",
        "phoneexperiencehost.exe",
    ];
    SUPPRESSED
        .iter()
        .any(|exe| t == *exe || t.ends_with(&format!("\\{exe}")) || t.ends_with(&format!("/{exe}")))
}

fn strip_prefix_args(args: &[String]) -> Vec<String> {
    let mut rest = if args.len() > 1 { &args[1..] } else { &[] };
    if let Some(first) = rest.first()
        && is_explorer_exe_token(first)
    {
        rest = &rest[1..];
    }
    rest.to_vec()
}

fn resolve_shell_folder(tok: &str) -> Option<ShimAction> {
    let low = tok.trim().to_ascii_lowercase();
    if low == RECYCLE_BIN_GUID || low == "shell:recyclebinfolder" {
        return Some(ShimAction::OpenRecycleBin);
    }
    match low.as_str() {
        "shell:mycomputerfolder" | "shell:drivesfolder" | "shell:usersfilesfolder" => {
            Some(ShimAction::OpenExplorerHome)
        }
        "shell:desktop" => env::var("USERPROFILE")
            .ok()
            .map(|p| ShimAction::OpenExplorerPath(format!("{p}\\Desktop"))),
        "shell:downloads" => env::var("USERPROFILE")
            .ok()
            .map(|p| ShimAction::OpenExplorerPath(format!("{p}\\Downloads"))),
        "shell:personal" | "shell:documents" => env::var("USERPROFILE")
            .ok()
            .map(|p| ShimAction::OpenExplorerPath(format!("{p}\\Documents"))),
        "shell:profile" => env::var("USERPROFILE").ok().map(ShimAction::OpenExplorerPath),
        _ => None,
    }
}

fn looks_like_drive_or_dir(tok: &str) -> bool {
    let s = tok.trim().trim_matches('"');
    if s.is_empty() {
        return false;
    }
    let bytes = s.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    if bytes.len() == 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    if s.starts_with("\\\\") && !s[2..].is_empty() {
        return true;
    }
    Path::new(s).is_dir()
}

fn parse_select_or_root(args: &[String]) -> Option<ShimAction> {
    let mut i = 0usize;
    while i < args.len() {
        let raw = args[i].trim();
        let low = raw.to_ascii_lowercase();
        if low == "--unelevated-exec" {
            let target = args[i + 1..].join(" ").trim().to_string();
            return Some(if target.is_empty() {
                ShimAction::Noop
            } else {
                ShimAction::DirectShellExec(target)
            });
        }
        if low == "--launch-unelevated" {
            return match args.get(i + 1) {
                Some(exe) if !exe.trim().is_empty() => {
                    let arg = args[i + 2..].iter().map(|s| quoted_arg(s)).collect::<Vec<_>>().join(" ");
                    Some(ShimAction::LaunchUnelevated {
                        exe: exe.trim().trim_matches('"').to_string(),
                        arg,
                    })
                }
                _ => Some(ShimAction::Noop),
            };
        }
        if low.starts_with("/factory") || low == "-embedding" || low == "/embedding" {
            return Some(ShimAction::Noop);
        }
        for part in raw.split(',') {
            let p_low = part.trim().to_ascii_lowercase();
            if p_low == "/select" {
                if let Some((_, after)) = raw.split_once("/select,")
                    .or_else(|| raw.split_once("/SELECT,"))
                    .or_else(|| raw.split_once("/Select,"))
                {
                    let target = after.trim().trim_matches('"').to_string();
                    if !target.is_empty() {
                        return Some(ShimAction::OpenExplorerSelect(target));
                    }
                } else if let Some(next) = args.get(i + 1) {
                    let target = next.trim().trim_matches('"').to_string();
                    if !target.is_empty() {
                        return Some(ShimAction::OpenExplorerSelect(target));
                    }
                }
            }
            if let Some((_, after)) = raw.split_once("/root,")
                .or_else(|| raw.split_once("/ROOT,"))
                .or_else(|| raw.split_once("/Root,"))
            {
                let target = after.trim().trim_matches('"').to_string();
                if !target.is_empty() {
                    return Some(ShimAction::OpenExplorerPath(target));
                }
            }
        }
        i += 1;
    }
    None
}

fn classify_args(raw_args: &[String]) -> ShimAction {
    if let Some(first) = raw_args.get(1)
        && is_suppressed_uwp_exe_token(first)
    {
        return ShimAction::Noop;
    }
    let args = strip_prefix_args(raw_args);
    if args.is_empty() {
        return ShimAction::OpenExplorerHome;
    }
    if let Some(act) = parse_select_or_root(&args) {
        return act;
    }

    let filtered: Vec<String> = args
        .iter()
        .map(|s| s.trim().trim_end_matches(',').to_string())
        .filter(|s| {
            let l = s.to_ascii_lowercase();
            !s.is_empty()
                && l != "/e"
                && l != "/e,"
                && l != "/n"
                && l != "/n,"
                && l != "/nouaccheck"
                && l != "/loadsavedwindows"
                && l != "/separate"
        })
        .collect();

    if filtered.is_empty() {
        return ShimAction::OpenExplorerHome;
    }

    let target = if filtered.len() == 1 {
        filtered[0].trim_matches('"').to_string()
    } else {
        filtered.join(" ").trim_matches('"').to_string()
    };

    if is_explorer_exe_token(&target) {
        return ShimAction::OpenExplorerHome;
    }
    if target.to_ascii_lowercase().starts_with("ms-settings:") {
        return ShimAction::OpenSettings;
    }
    if let Some(act) = resolve_shell_folder(&target) {
        return act;
    }
    if looks_like_drive_or_dir(&target) {
        return ShimAction::OpenExplorerPath(target);
    }
    ShimAction::ShellOpen(target)
}

fn program_files_dir() -> PathBuf {
    env::var_os("ProgramW6432")
        .or_else(|| env::var_os("ProgramFiles"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
}

fn resolve_rust_explorer() -> PathBuf {
    if let Ok(me) = env::current_exe()
        && let Some(dir) = me.parent()
    {
        let sibling = dir.join("rust-explorer.exe");
        if sibling.is_file() {
            return sibling;
        }
    }
    program_files_dir().join(r"rust-explorer\rust-explorer.exe")
}

fn resolve_rust_settings() -> PathBuf {
    program_files_dir().join(r"rust-settings\rust-settings.exe")
}

fn quoted_arg(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            slashes += 1;
            continue;
        }
        out.extend(std::iter::repeat_n('\\', if ch == '"' { 2 * slashes + 1 } else { slashes }));
        out.push(ch);
        slashes = 0;
    }
    out.extend(std::iter::repeat_n('\\', 2 * slashes));
    out.push('"');
    out
}

fn elevated() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

fn spawn_as_session_user(cmdline: &str) -> bool {
    const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
    unsafe {
        let mut mine = 0u32;
        ProcessIdToSessionId(std::process::id(), &mut mine);
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return false;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut donors: Vec<(u8, u32)> = Vec::new();
        let mut more = Process32FirstW(snap, &mut pe) != 0;
        while more {
            let len = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&pe.szExeFile[..len]).to_ascii_lowercase();
            let rank = match name.as_str() {
                "sihost.exe" => Some(0),
                "rs-shell.exe" => Some(1),
                "topbar.exe" => Some(2),
                _ => None,
            };
            let mut s = u32::MAX;
            if let Some(r) = rank
                && ProcessIdToSessionId(pe.th32ProcessID, &mut s) != 0
                && s == mine
            {
                donors.push((r, pe.th32ProcessID));
            }
            more = Process32NextW(snap, &mut pe) != 0;
        }
        CloseHandle(snap);
        donors.sort();
        let dir = env::var("USERPROFILE").map(|d| wide(&d)).unwrap_or_else(|_| vec![0]);
        for (_, pid) in donors {
            let proc_h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if proc_h.is_null() {
                continue;
            }
            let (mut tok, mut prim): (HANDLE, HANDLE) = (null_mut(), null_mut());
            let got = OpenProcessToken(proc_h, TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY, &mut tok) != 0;
            CloseHandle(proc_h);
            if !got {
                continue;
            }
            let dup = DuplicateTokenEx(tok, MAXIMUM_ALLOWED, null(), SecurityImpersonation, TokenPrimary, &mut prim) != 0;
            CloseHandle(tok);
            if !dup {
                continue;
            }
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = size_of::<STARTUPINFOW>() as u32;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let mut cmd = wide(cmdline);
            let ok = CreateProcessWithTokenW(
                prim,
                0,
                null(),
                cmd.as_mut_ptr(),
                CREATE_UNICODE_ENVIRONMENT,
                null(),
                dir.as_ptr(),
                &si,
                &mut pi,
            ) != 0;
            CloseHandle(prim);
            if ok {
                CloseHandle(pi.hProcess);
                CloseHandle(pi.hThread);
                return true;
            }
        }
        false
    }
}

fn spawn_exe_direct(exe: &Path, raw_arg: Option<&str>) {
    if !exe.is_file() {
        return;
    }
    if elevated() {
        let cmdline = match raw_arg {
            Some(a) if !a.is_empty() => format!("{} {a}", quoted_arg(&exe.to_string_lossy())),
            _ => quoted_arg(&exe.to_string_lossy()),
        };
        if spawn_as_session_user(&cmdline) {
            return;
        }
    }
    let mut cmd = Command::new(exe);
    if let Some(a) = raw_arg
        && !a.is_empty()
    {
        cmd.raw_arg(a);
    }
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn shell_execute_open(target: &str) {
    if target.is_empty() || is_explorer_exe_token(target) {
        return;
    }
    if let Some(ext) = Path::new(target).extension().and_then(|e| e.to_str())
        && ext.eq_ignore_ascii_case("cpl")
    {
        let verb = wide("open");
        let file = wide("control.exe");
        let args = wide(&quoted_arg(target));
        unsafe {
            ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), args.as_ptr(), null(), SW_SHOWNORMAL);
        }
        return;
    }
    let verb = wide("open");
    let file = wide(target);
    unsafe {
        ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

fn current_depth() -> u32 {
    env::var(SHIM_DEPTH_VAR).ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn bump_depth(depth: u32) {
    // Safety: single-threaded startup before spawning any child.
    unsafe { env::set_var(SHIM_DEPTH_VAR, (depth + 1).to_string()) };
}

fn main() {
    let depth = current_depth();
    if depth >= MAX_SHIM_DEPTH {
        return;
    }
    bump_depth(depth);

    let args: Vec<String> = env::args().collect();
    match classify_args(&args) {
        ShimAction::Noop => {}
        ShimAction::OpenExplorerHome => spawn_exe_direct(&resolve_rust_explorer(), None),
        ShimAction::OpenRecycleBin => spawn_exe_direct(&resolve_rust_explorer(), Some("--bin")),
        ShimAction::OpenSettings => spawn_exe_direct(&resolve_rust_settings(), None),
        ShimAction::OpenExplorerPath(p) => {
            spawn_exe_direct(&resolve_rust_explorer(), Some(&quoted_arg(&p)));
        }
        ShimAction::OpenExplorerSelect(p) => {
            spawn_exe_direct(&resolve_rust_explorer(), Some(&format!("/select,{}", quoted_arg(&p))));
        }
        ShimAction::ShellOpen(target) => {
            if elevated()
                && let Ok(me) = env::current_exe()
            {
                let cmdline = format!("{} --unelevated-exec {}", quoted_arg(&me.to_string_lossy()), quoted_arg(&target));
                if spawn_as_session_user(&cmdline) {
                    return;
                }
            }
            shell_execute_open(&target);
        }
        ShimAction::DirectShellExec(target) => shell_execute_open(&target),
        ShimAction::LaunchUnelevated { exe, arg } => {
            spawn_exe_direct(Path::new(&exe), if arg.is_empty() { None } else { Some(&arg) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn routes_plain_explorer_and_folder_args_to_rust_explorer() {
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", r"C:\Windows\explorer.exe"])),
            ShimAction::OpenExplorerHome
        );
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", r"C:\Windows\explorer.exe", r"C:\Windows"])),
            ShimAction::OpenExplorerPath(r"C:\Windows".into())
        );
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", "explorer.exe", "D:\\"])),
            ShimAction::OpenExplorerPath("D:\\".into())
        );
    }

    #[test]
    fn handles_select_recycle_settings_and_factory_flags() {
        assert_eq!(
            classify_args(&s(&[
                "rs-explorer-shim.exe",
                r"C:\Windows\explorer.exe",
                r"/select,C:\Users\azis\Downloads\test file.zip"
            ])),
            ShimAction::OpenExplorerSelect(r"C:\Users\azis\Downloads\test file.zip".into())
        );
        assert_eq!(
            classify_args(&s(&[
                "rs-explorer-shim.exe",
                r"C:\Windows\explorer.exe",
                "/e,",
                "/select",
                r"C:\foo\bar.exe"
            ])),
            ShimAction::OpenExplorerSelect(r"C:\foo\bar.exe".into())
        );
        assert_eq!(
            classify_args(&s(&[
                "rs-explorer-shim.exe",
                r"C:\Windows\explorer.exe",
                "::{645FF040-5081-101B-9F08-00AA002F954E}"
            ])),
            ShimAction::OpenRecycleBin
        );
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", r"C:\Windows\explorer.exe", "ms-settings:display"])),
            ShimAction::OpenSettings
        );
        assert_eq!(
            classify_args(&s(&[
                "rs-explorer-shim.exe",
                r"C:\Windows\explorer.exe",
                "/factory,{5BD95610-9434-43C2-886C-57852CC8A120}",
                "-Embedding"
            ])),
            ShimAction::Noop
        );
    }

    #[test]
    fn suppresses_uwp_shell_hosts_silently_without_console_flash() {
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", r"C:\Windows\System32\ShellAppRuntime.exe"])),
            ShimAction::Noop
        );
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", "StartMenuExperienceHost.exe"])),
            ShimAction::Noop
        );
    }

    #[test]
    fn routes_urls_and_internal_unelevated_exec_without_explorer() {
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", "explorer.exe", "https://example.com"])),
            ShimAction::ShellOpen("https://example.com".into())
        );
        assert_eq!(
            classify_args(&s(&["rs-explorer-shim.exe", "--unelevated-exec", "https://example.com"])),
            ShimAction::DirectShellExec("https://example.com".into())
        );
        assert_eq!(
            classify_args(&s(&[
                "rs-explorer-shim.exe",
                "--launch-unelevated",
                r"C:\Program Files\rust-explorer\rs-shell.exe"
            ])),
            ShimAction::LaunchUnelevated {
                exe: r"C:\Program Files\rust-explorer\rs-shell.exe".into(),
                arg: String::new(),
            }
        );
    }
}

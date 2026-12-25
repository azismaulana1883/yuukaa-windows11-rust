//! Win11-Yuukaa Offline ISO Builder (`windows-rust-iso.exe`)
//! Builds G:\windows-rust-iso\output\Win11-Yuukaa.iso using native DISM, Reg hives, and ADK oscdimg.
//! Created by Azis Maulana (Yuukaa Developer).

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::{
    Storage::FileSystem::GetDiskFreeSpaceExW,
    UI::Shell::IsUserAnAdmin,
};

const REQUIRED_WINRUST: &[&str] = &[
    "chrome-rs.exe",
    "debloat.exe",
    "oxid-settings.exe",
    "photoview.exe",
    "purge.exe",
    "reshell.exe",
    "rs-du.exe",
    "rs-explorer-shim.exe",
    "rs-launcher.exe",
    "rs-shell.exe",
    "rs-wallpaper.exe",
    "rs.exe",
    "rust-explorer.exe",
    "rust-settings.exe",
    "Task manager.exe",
    "topbar.exe",
    "wintools.exe",
    "wiztree.exe",
];

const REQUIRED_YUUKAA: &[&str] = &[
    "YuukaaCleaner.exe",
    "YuukaaDiskHealth.exe",
    "YuukaaGuard.exe",
    "YuukaaSnip.exe",
    "WinnYuukUI.exe",
    "rs-wallpaper.exe",
    "rust-explorer.exe",
    "yuukaa-toolbox.exe",
];

const REQUIRED_CONFIGS: &[&str] = &[
    "autounattend.xml",
    "SetupComplete.cmd",
    "UserFirstLogon.cmd",
    "hosts_append.txt",
    "remove_appx.txt",
];

const PROTECTED_APPX: &[&str] = &[
    "microsoft.windowsstore",
    "microsoft.vclibs",
    "microsoft.ui.xaml",
    "microsoft.net.native",
    "microsoft.desktopappinstaller",
    "microsoft.storepurchaseapp",
    "microsoft.sechealthui",
    "microsoft.windowsterminal",
    "microsoft.gamingservices",
    "microsoft.xboxidentityprovider",
    "microsoftedge.webview2",
    "microsoft.edge.webview2",
    "microsoft.windows.photos",
    "microsoft.windowscalculator",
];

const CAPABILITY_BLOAT: &[&str] = &[
    "app.stepsrecorder",
    "app.support.quickassist",
    "hello.face",
    "mathrecognizer",
    "browser.internetexplorer",
    "microsoft.windows.wordpad",
    "onecoreuap.onesync",
    "language.handwriting",
    "language.speech",
    "language.texttospeech",
];

const HOSTS_MARKER: &str = "# BEGIN YUUKAA NON-MICROSOFT BLOCKLIST";

struct CliOpts {
    cmd: String,
    root: PathBuf,
    iso: Option<PathBuf>,
    out: Option<PathBuf>,
    index: Option<u32>,
    edition: String,
    keep_work: bool,
    use_esd: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WimImageInfo {
    index: u32,
    name: String,
}

struct IsoMountGuard {
    iso_path: PathBuf,
    mounted: bool,
}

impl Drop for IsoMountGuard {
    fn drop(&mut self) {
        if self.mounted {
            let ps = format!(
                "Dismount-DiskImage -ImagePath '{}' -ErrorAction SilentlyContinue | Out-Null",
                ps_escape(&self.iso_path)
            );
            let _ = run_cmd("powershell", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]);
        }
    }
}

struct RegHiveGuard {
    key_name: String,
    loaded: bool,
}

impl RegHiveGuard {
    fn load(key_name: &str, hive_file: &Path) -> Result<Self, String> {
        run_checked("reg", &["load", key_name, &hive_file.to_string_lossy()])?;
        Ok(Self {
            key_name: key_name.to_string(),
            loaded: true,
        })
    }

    fn unload(mut self) -> Result<(), String> {
        if self.loaded {
            self.loaded = false;
            run_checked("reg", &["unload", &self.key_name])?;
        }
        Ok(())
    }
}

impl Drop for RegHiveGuard {
    fn drop(&mut self) {
        if self.loaded {
            let _ = run_cmd("reg", &["unload", &self.key_name]);
            self.loaded = false;
        }
    }
}

struct WimMountGuard {
    mount_dir: PathBuf,
    active: bool,
}

impl WimMountGuard {
    fn mount(wim_path: &Path, index: u32, mount_dir: &Path) -> Result<Self, String> {
        run_checked(
            "dism",
            &[
                "/Mount-Image",
                &format!("/ImageFile:{}", wim_path.display()),
                &format!("/Index:{index}"),
                &format!("/MountDir:{}", mount_dir.display()),
            ],
        )?;
        Ok(Self {
            mount_dir: mount_dir.to_path_buf(),
            active: true,
        })
    }

    fn commit(mut self) -> Result<(), String> {
        if self.active {
            self.active = false;
            run_checked(
                "dism",
                &[
                    "/Unmount-Image",
                    &format!("/MountDir:{}", self.mount_dir.display()),
                    "/Commit",
                ],
            )?;
        }
        Ok(())
    }
}

impl Drop for WimMountGuard {
    fn drop(&mut self) {
        if self.active {
            eprintln!("[cleanup] Unmounting WIM with /Discard after error...");
            let _ = run_cmd("reg", &["unload", r"HKLM\YUUKAA_SW"]);
            let _ = run_cmd("reg", &["unload", r"HKLM\YUUKAA_SYS"]);
            let _ = run_cmd("reg", &["unload", r"HKU\YUUKAA_DEF"]);
            let _ = run_cmd(
                "dism",
                &[
                    "/Unmount-Image",
                    &format!("/MountDir:{}", self.mount_dir.display()),
                    "/Discard",
                ],
            );
            self.active = false;
        }
    }
}

fn ps_escape(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

fn free_gb_on_path(path: &Path) -> Option<f64> {
    let w = wide(&path.to_string_lossy());
    let mut free_bytes: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free_bytes, std::ptr::null_mut(), std::ptr::null_mut()) };
    if ok != 0 {
        Some(free_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else {
        None
    }
}

fn detect_root() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors().skip(1) {
            if anc.join("config").is_dir() && anc.join("payload").is_dir() {
                return anc.to_path_buf();
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("config").is_dir() && anc.join("payload").is_dir() {
                return anc.to_path_buf();
            }
        }
    }
    PathBuf::from(r"G:\windows-rust-iso")
}

fn find_source_iso(root: &Path, explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return p.is_file().then(|| p.to_path_buf());
    }
    let input_default = root.join("input").join("Win11.iso");
    if input_default.is_file() {
        return Some(input_default);
    }
    for dir in [root.join("input"), PathBuf::from(r"G:\Download"), PathBuf::from(r"G:\Downloads")] {
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut isos: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|s| s.to_ascii_lowercase().contains("win"))
                })
                .collect();
            isos.sort();
            if let Some(best) = isos.pop() {
                return Some(best);
            }
        }
    }
    None
}

fn find_oscdimg(root: &Path) -> Option<PathBuf> {
    let candidates = [
        root.join("tools").join("oscdimg.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\x86\Oscdimg\oscdimg.exe"),
        PathBuf::from(r"C:\Program Files\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    if let Ok((true, out, _)) = run_cmd("where.exe", &["oscdimg.exe"]) {
        for line in out.lines() {
            let p = PathBuf::from(line.trim());
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn run_cmd(exe: &str, args: &[&str]) -> Result<(bool, String, String), String> {
    let out = Command::new(exe)
        .args(args)
        .output()
        .map_err(|e| format!("Failed spawning {exe}: {e}"))?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

fn run_checked(exe: &str, args: &[&str]) -> Result<String, String> {
    let (ok, stdout, stderr) = run_cmd(exe, args)?;
    if ok {
        Ok(stdout)
    } else {
        Err(format!(
            "Command failed: {exe} {}\nSTDOUT:\n{}\nSTDERR:\n{}",
            args.join(" "),
            stdout.trim(),
            stderr.trim()
        ))
    }
}

fn run_streaming(exe: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(exe)
        .args(args)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("Failed spawning {exe}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Command exited with {:?}: {exe} {}", status.code(), args.join(" ")))
    }
}

fn parse_wim_info(dism_stdout: &str) -> Vec<WimImageInfo> {
    let mut items = Vec::new();
    let mut cur_idx: Option<u32> = None;
    for raw in dism_stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Index :") {
            cur_idx = rest.trim().parse::<u32>().ok();
        } else if let Some(rest) = line.strip_prefix("Name :")
            && let Some(idx) = cur_idx
        {
            items.push(WimImageInfo {
                index: idx,
                name: rest.trim().to_string(),
            });
            cur_idx = None;
        }
    }
    items
}

fn select_wim_index(images: &[WimImageInfo], explicit_index: Option<u32>, edition_pref: &str) -> Result<WimImageInfo, String> {
    if images.is_empty() {
        return Err("No WIM images found in DISM output.".into());
    }
    if let Some(idx) = explicit_index {
        return images
            .iter()
            .find(|img| img.index == idx)
            .cloned()
            .ok_or_else(|| format!("Requested WIM index {idx} not found."));
    }
    let want = edition_pref.trim().to_ascii_lowercase();
    if let Some(exact) = images.iter().find(|i| i.name.to_ascii_lowercase() == want) {
        return Ok(exact.clone());
    }
    if let Some(partial) = images.iter().find(|i| {
        let n = i.name.to_ascii_lowercase();
        n.contains(&want) && !n.contains(" n") && !n.contains("education") && !n.contains("workstation")
    }) {
        return Ok(partial.clone());
    }
    if let Some(any_match) = images.iter().find(|i| i.name.to_ascii_lowercase().contains(&want)) {
        return Ok(any_match.clone());
    }
    Ok(images[0].clone())
}

fn parse_provisioned_appx(dism_stdout: &str) -> Vec<String> {
    let mut pkgs = Vec::new();
    for raw in dism_stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("PackageName :") {
            let pkg = rest.trim();
            if !pkg.is_empty() {
                pkgs.push(pkg.to_string());
            }
        }
    }
    pkgs
}

fn should_remove_appx(package_name: &str, bloat_patterns: &[String]) -> bool {
    let lower = package_name.to_ascii_lowercase();
    if PROTECTED_APPX.iter().any(|prot| lower.contains(prot)) {
        return false;
    }
    bloat_patterns.iter().any(|pat| {
        let p = pat.trim().to_ascii_lowercase();
        !p.is_empty() && lower.contains(&p)
    })
}

fn parse_capabilities(dism_stdout: &str) -> Vec<String> {
    let mut caps = Vec::new();
    let mut cur_id: Option<String> = None;
    for raw in dism_stdout.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Capability Identity :") {
            cur_id = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("State :")
            && let Some(id) = cur_id.take()
            && rest.trim().eq_ignore_ascii_case("Installed")
        {
            caps.push(id);
        }
    }
    caps
}

fn should_remove_capability(cap_id: &str) -> bool {
    let low = cap_id.to_ascii_lowercase();
    CAPABILITY_BLOAT.iter().any(|pat| low.contains(pat))
}

fn strip_offline_edge_and_bloat(mount_dir: &Path) {
    let remove_files = [
        mount_dir.join(r"Windows\System32\OneDriveSetup.exe"),
        mount_dir.join(r"Windows\SysWOW64\OneDriveSetup.exe"),
        mount_dir.join(r"Users\Public\Desktop\Microsoft Edge.lnk"),
        mount_dir.join(r"ProgramData\Microsoft\Windows\Start Menu\Programs\Microsoft Edge.lnk"),
    ];
    for f in remove_files {
        if f.is_file() {
            let _ = run_cmd("attrib", &["-R", "-S", "-H", &f.to_string_lossy()]);
            if fs::remove_file(&f).is_ok() {
                println!("      - Removed {}", f.display());
            }
        }
    }
    // Keep EdgeWebView & EdgeCore intact for gaming communities (Discord, Steam, EA App, Spotify).
    // Remove only the Microsoft Edge browser & EdgeUpdate binaries/dirs to save disk + ~89 MB idle RAM.
    for rel in [
        r"Program Files (x86)\Microsoft\Edge",
        r"Program Files (x86)\Microsoft\EdgeUpdate",
    ] {
        let dir = mount_dir.join(rel);
        if dir.is_dir() {
            let p = dir.to_string_lossy().into_owned();
            let _ = run_cmd("takeown", &["/F", &p, "/R", "/A", "/D", "Y"]);
            let _ = run_cmd("icacls", &[&p, "/grant", "Administrators:F", "/T", "/C", "/Q"]);
            let _ = run_cmd("attrib", &["-R", "-S", "-H", &format!("{p}\\*.*"), "/S", "/D"]);
            match fs::remove_dir_all(&dir) {
                Ok(()) => println!("      - Removed offline browser folder {rel}"),
                Err(e) => println!("      [warn] Partial cleanup on {rel}: {e}"),
            }
        }
    }
}

fn append_hosts_idempotent(existing: &str, append_block: &str) -> String {
    if existing.contains(HOSTS_MARKER) {
        return existing.to_string();
    }
    let mut out = existing.trim_end().to_string();
    out.push_str("\r\n\r\n");
    out.push_str(append_block.trim());
    out.push_str("\r\n");
    out
}

fn build_oscdimg_args(iso_dir: &Path, out_iso: &Path) -> Vec<String> {
    let etfs = iso_dir.join("boot").join("etfsboot.com");
    let efi = iso_dir.join("efi").join("microsoft").join("boot").join("efisys.bin");
    vec![
        "-m".into(),
        "-o".into(),
        "-u2".into(),
        "-udfver102".into(),
        "-lWIN11_YUUKAA".into(),
        format!("-bootdata:2#p0,e,b{}#pEF,e,b{}", etfs.display(), efi.display()),
        iso_dir.to_string_lossy().into_owned(),
        out_iso.to_string_lossy().into_owned(),
    ]
}

fn cmd_check(opts: &CliOpts) -> Result<(), String> {
    println!("=== Win11-Yuukaa ISO Builder Readiness Check ===");
    println!("Workspace root   : {}", opts.root.display());
    println!("Running as Admin : {}", if is_admin() { "YES" } else { "NO (DISM/reg load/Hyper-V VM need Admin)" });

    let free = free_gb_on_path(&opts.root).unwrap_or(0.0);
    println!("Free disk space  : {:.1} GiB (min recommended: 30 GiB)", free);

    let iso = find_source_iso(&opts.root, opts.iso.as_deref());
    match &iso {
        Some(p) => println!("Base Win11 ISO   : OK -> {}", p.display()),
        None => println!("Base Win11 ISO   : MISSING (put Win11.iso in {} or pass --iso)", opts.root.join("input").display()),
    }

    let oscdimg = find_oscdimg(&opts.root);
    match &oscdimg {
        Some(p) => println!("ADK oscdimg.exe  : OK -> {}", p.display()),
        None => println!("ADK oscdimg.exe  : MISSING (install Windows ADK Deployment Tools via scripts\\install-adk.ps1)"),
    }

    let mut missing = 0usize;
    for f in REQUIRED_WINRUST {
        if !opts.root.join("payload").join("winrust").join(f).is_file() {
            println!("  [MISSING] payload\\winrust\\{f}");
            missing += 1;
        }
    }
    for f in REQUIRED_YUUKAA {
        if !opts.root.join("payload").join("yuukaa").join(f).is_file() {
            println!("  [MISSING] payload\\yuukaa\\{f}");
            missing += 1;
        }
    }
    for f in ["yuukaadb.bin", "yuukaadb.meta"] {
        if !opts.root.join("payload").join("db").join(f).is_file() {
            println!("  [MISSING] payload\\db\\{f}");
            missing += 1;
        }
    }
    if !opts.root.join("payload").join("app.ico").is_file() {
        println!("  [MISSING] payload\\app.ico");
        missing += 1;
    }
    for f in REQUIRED_CONFIGS {
        if !opts.root.join("config").join(f).is_file() {
            println!("  [MISSING] config\\{f}");
            missing += 1;
        }
    }

    println!(
        "Payloads & Config: {}",
        if missing == 0 {
            "ALL PRESENT (18 WinRust incl. Chrome-RS + Shim, 8 YuukaaSuite, 2 DB, 5 configs, app.ico)".to_string()
        } else {
            format!("{missing} file(s) missing!")
        }
    );

    if missing > 0 || iso.is_none() || oscdimg.is_none() {
        return Err("Some prerequisites above are missing.".into());
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<usize, String> {
    fs::create_dir_all(dst).map_err(|e| format!("create dir {}: {e}", dst.display()))?;
    let mut count = 0usize;
    let entries = fs::read_dir(src).map_err(|e| format!("read dir {}: {e}", src.display()))?;
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        if p.is_file() {
            let dest_file = dst.join(entry.file_name());
            fs::copy(&p, &dest_file)
                .map_err(|e| format!("copy {} -> {}: {e}", p.display(), dest_file.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

fn inject_winrust_layout(src_dir: &Path, mount_dir: &Path) -> Result<usize, String> {
    let pf = mount_dir.join("Program Files");
    let map: &[(&str, &str, &str)] = &[
        ("topbar.exe", "topbar", "topbar.exe"),
        ("reshell.exe", "topbar", "reshell.exe"),
        ("oxid-settings.exe", "topbar", "oxid-settings.exe"),
        ("rust-explorer.exe", "rust-explorer", "rust-explorer.exe"),
        ("rs-shell.exe", "rust-explorer", "rs-shell.exe"),
        ("rs-explorer-shim.exe", "rust-explorer", "rs-explorer-shim.exe"),
        ("chrome-rs.exe", "chrome-rs", "chrome-rs.exe"),
        ("Task manager.exe", "rtaskmgr", "rtaskmgr-win32.exe"),
        ("Task manager.exe", "rtaskmgr", "Task manager.exe"),
        ("rs-du.exe", "rtaskmgr", "rs-du.exe"),
        ("debloat.exe", "rtaskmgr", "debloat.exe"),
        ("rs.exe", "rs-search", "rs.exe"),
        ("rs-launcher.exe", "rs-search", "rs-launcher.exe"),
        ("rust-settings.exe", "rust-settings", "rust-settings.exe"),
        ("rs-wallpaper.exe", "rust-settings", "rs-wallpaper.exe"),
        ("wintools.exe", "wintools", "wintools.exe"),
        ("photoview.exe", "photoview", "photoview.exe"),
        ("wiztree.exe", "winrust-disk", "wiztree.exe"),
    ];
    let mut n = 0usize;
    for &(src_name, folder, dst_name) in map {
        let src = src_dir.join(src_name);
        if src.is_file() {
            let dst_dir = pf.join(folder);
            fs::create_dir_all(&dst_dir).map_err(|e| format!("mkdir {}: {e}", dst_dir.display()))?;
            fs::copy(&src, dst_dir.join(dst_name))
                .map_err(|e| format!("copy {} -> {}: {e}", src.display(), dst_dir.display()))?;
            n += 1;
        }
    }
    n += copy_dir_all(src_dir, &pf.join("WinRust"))?;
    Ok(n)
}

fn apply_offline_registry(mount_dir: &Path) -> Result<(), String> {
    // 1. SOFTWARE Hive
    println!("[7/10] Applying offline SOFTWARE registry tweaks...");
    let sw = RegHiveGuard::load(r"HKLM\YUUKAA_SW", &mount_dir.join(r"Windows\System32\config\SOFTWARE"))?;
    let wu_policies = [
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsUpdate", "SetDisableUXWUAccess", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsUpdate", "DisableWindowsUpdateAccess", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsUpdate", "ExcludeWUDriversInQualityUpdate", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsUpdate", "DoNotConnectToWindowsUpdateInternetLocations", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsUpdate\AU", "NoAutoUpdate", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsUpdate\AU", "AUOptions", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\DataCollection", "DoNotShowFeedbackNotifications", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\CloudContent", "DisableWindowsConsumerFeatures", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\CloudContent", "DisableCloudOptimizedContent", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\CloudContent", "DisableSoftLanding", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\AdvertisingInfo", "DisabledByGroupPolicy", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\System", "EnableActivityFeed", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\System", "PublishUserActivities", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\System", "UploadUserActivities", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\GameDVR", "AllowGameDVR", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Edge", "StartupBoostEnabled", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Edge", "BackgroundModeEnabled", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\EdgeUpdate", "DoNotUpdateToEdgeWithChromium", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\EdgeUpdate", "UpdateDefault", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\EdgeUpdate", "InstallDefault", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\AppPrivacy", "LetAppsRunInBackground", "2"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Dsh", "AllowNewsAndInterests", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows\Windows Chat", "ChatIcon", "3"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender", "DisableAntiSpyware", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender", "DisableAntiVirus", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender\Real-Time Protection", "DisableRealtimeMonitoring", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender\Real-Time Protection", "DisableBehaviorMonitoring", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender\Real-Time Protection", "DisableOnAccessProtection", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender\Real-Time Protection", "DisableScanOnRealtimeEnable", "1"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender\Spynet", "SpynetReporting", "0"),
        (r"HKLM\YUUKAA_SW\Policies\Microsoft\Windows Defender\Spynet", "SubmitSamplesConsent", "2"),
    ];
    for (key, val, data) in wu_policies {
        run_checked("reg", &["add", key, "/v", val, "/t", "REG_DWORD", "/d", data, "/f"])?;
    }
    let _ = run_cmd("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows Defender\Features",
        "/v", "TamperProtection", "/t", "REG_DWORD", "/d", "0", "/f",
    ]);
    let winrust_pd = mount_dir.join("ProgramData").join("WinRust");
    let _ = fs::create_dir_all(&winrust_pd);
    let _ = fs::write(winrust_pd.join("static-ui.txt"), "1");
    run_checked("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe",
        "/v", "Debugger", "/t", "REG_SZ", "/d", r#""C:\Program Files\rtaskmgr\rtaskmgr-win32.exe""#, "/f",
    ])?;
    run_checked("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\SearchHost.exe",
        "/v", "Debugger", "/t", "REG_SZ", "/d", r#""C:\Program Files\rust-explorer\rs-explorer-shim.exe""#, "/f",
    ])?;
    run_checked("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe",
        "/v", "UseFilter", "/t", "REG_DWORD", "/d", "0", "/f",
    ])?;
    run_checked("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe",
        "/v", "WinRustUseFilter", "/t", "REG_DWORD", "/d", "1", "/f",
    ])?;
    for wt_exe in ["notepad.exe", "calc.exe", "regedit.exe", "mmc.exe", "wmplayer.exe"] {
        run_checked("reg", &[
            "add",
            &format!(r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{wt_exe}"),
            "/v", "Debugger", "/t", "REG_SZ", "/d", r#""C:\Program Files\wintools\wintools.exe""#, "/f",
        ])?;
    }
    for cls in ["Directory", "Folder", "Drive"] {
        let cmd_key = format!(r"HKLM\YUUKAA_SW\Classes\{cls}\shell\open\command");
        let _ = run_cmd("reg", &[
            "add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", r#""C:\Program Files\rust-explorer\rust-explorer.exe" "%1""#, "/f",
        ]);
        let _ = run_cmd("reg", &[
            "add", &cmd_key, "/v", "DelegateExecute", "/t", "REG_SZ", "/d", "", "/f",
        ]);
    }
    run_checked("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Winlogon",
        "/v", "AutoRestartShell", "/t", "REG_DWORD", "/d", "0", "/f",
    ])?;
    // Guarantee Location access for Wi-Fi scanning in Windows 11 24H2/26300
    for loc_key in [
        r"HKLM\YUUKAA_SW\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location",
        r"HKLM\YUUKAA_SW\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged",
    ] {
        let _ = run_cmd("reg", &["add", loc_key, "/v", "Value", "/t", "REG_SZ", "/d", "Allow", "/f"]);
    }
    let _ = run_cmd("reg", &[
        "add",
        r"HKLM\YUUKAA_SW\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}",
        "/v", "SensorPermissionState", "/t", "REG_DWORD", "/d", "1", "/f",
    ]);
    sw.unload()?;

    // 2. SYSTEM Hive (keep wuauserv/UsoSvc Manual during OOBE so ZDP returns fast; permanently disabled post-OOBE)
    println!("[7/10] Applying offline SYSTEM services, Wi-Fi/WLAN, Low-RAM, VBS-off & LabConfig tweaks...");
    let sys = RegHiveGuard::load(r"HKLM\YUUKAA_SYS", &mount_dir.join(r"Windows\System32\config\SYSTEM"))?;
    for svc in ["wuauserv", "UsoSvc", "DoSvc"] {
        let key = format!(r"HKLM\YUUKAA_SYS\ControlSet001\Services\{svc}");
        let _ = run_cmd("reg", &["add", &key, "/v", "Start", "/t", "REG_DWORD", "/d", "3", "/f"]);
    }
    for svc in ["WlanSvc", "lfsvc", "Wcmsvc", "Dhcp", "Dnscache"] {
        let key = format!(r"HKLM\YUUKAA_SYS\ControlSet001\Services\{svc}");
        let _ = run_cmd("reg", &["add", &key, "/v", "Start", "/t", "REG_DWORD", "/d", "2", "/f"]);
    }
    let _ = run_cmd("reg", &[
        "add",
        r"HKLM\YUUKAA_SYS\ControlSet001\Services\lfsvc\Service\Configuration",
        "/v", "Status", "/t", "REG_DWORD", "/d", "1", "/f",
    ]);
    for svc in ["rmsvc", "netprofm", "NlaSvc", "wcncsvc"] {
        let key = format!(r"HKLM\YUUKAA_SYS\ControlSet001\Services\{svc}");
        let _ = run_cmd("reg", &["add", &key, "/v", "Start", "/t", "REG_DWORD", "/d", "3", "/f"]);
    }
    for svc in [
        "SysMain",
        "DPS",
        "WdiServiceHost",
        "WdiSystemHost",
        "whesvc",
        "TrkWks",
        "CDPSvc",
        "DiagTrack",
        "dmwappushservice",
        "RetailDemo",
        "MapsBroker",
        "WerSvc",
        "Fax",
        "WSearch",
        "WSAIFabricSvc",
        "InventorySvc",
        "Spooler",
        "WbioSrvc",
        "edgeupdate",
        "edgeupdatem",
        "MicrosoftEdgeElevationService",
        "OneSyncSvc",
        "PimIndexMaintenanceSvc",
        "UnistoreSvc",
        "UserDataSvc",
        "MessagingService",
        "WalletService",
        "PhoneSvc",
        "SEMgrSvc",
        "WpcMonSvc",
        "RemoteRegistry",
        "RemoteAccess",
        "wisvc",
        "diagnosticshub.standardcollector.service",
        "TabletInputService",
        "WinDefend",
        "WdNisSvc",
        "Sense",
        "MDCoreSvc",
        "SecurityHealthService",
    ] {
        let key = format!(r"HKLM\YUUKAA_SYS\ControlSet001\Services\{svc}");
        let _ = run_cmd("reg", &["add", &key, "/v", "Start", "/t", "REG_DWORD", "/d", "4", "/f"]);
    }
    // Merge svchost processes, disable VBS/HVCI & Hibernate, trim NTFS overhead
    let _ = run_cmd("reg", &[
        "add", r"HKLM\YUUKAA_SYS\ControlSet001\Control", "/v", "SvcHostSplitThresholdInKB", "/t", "REG_DWORD", "/d", "67108864", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKLM\YUUKAA_SYS\ControlSet001\Control\DeviceGuard", "/v", "EnableVirtualizationBasedSecurity", "/t", "REG_DWORD", "/d", "0", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKLM\YUUKAA_SYS\ControlSet001\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity", "/v", "Enabled", "/t", "REG_DWORD", "/d", "0", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKLM\YUUKAA_SYS\ControlSet001\Control\Power", "/v", "HibernateEnabled", "/t", "REG_DWORD", "/d", "0", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKLM\YUUKAA_SYS\ControlSet001\Control\FileSystem", "/v", "NtfsDisableLastAccessUpdate", "/t", "REG_DWORD", "/d", "2147483649", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKLM\YUUKAA_SYS\ControlSet001\Control\FileSystem", "/v", "NtfsDisable8dot3NameCreation", "/t", "REG_DWORD", "/d", "1", "/f",
    ]);
    for bypass in [
        "BypassTPMCheck",
        "BypassSecureBootCheck",
        "BypassRAMCheck",
        "BypassStorageCheck",
        "BypassCPUCheck",
    ] {
        run_checked("reg", &[
            "add", r"HKLM\YUUKAA_SYS\Setup\LabConfig", "/v", bypass, "/t", "REG_DWORD", "/d", "1", "/f",
        ])?;
    }
    sys.unload()?;

    // 3. Default User NTUSER.DAT (best-effort: Win11 26xxx ACL-protects some Explorer\Advanced values)
    println!("[7/10] Applying offline Default User (NTUSER.DAT) defaults...");
    let def = RegHiveGuard::load(r"HKU\YUUKAA_DEF", &mount_dir.join(r"Users\Default\NTUSER.DAT"))?;
    let def_dwords = [
        (r"HKU\YUUKAA_DEF\Software\rs-shell", "ReplaceExplorer", "1"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects", "VisualFXSetting", "2"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideFileExt", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "ShowTaskViewButton", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Search", "SearchboxTaskbarMode", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Search", "BingSearchEnabled", "0"),
        (r"HKU\YUUKAA_DEF\Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", "1"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SilentInstalledAppsEnabled", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "PreInstalledAppsEnabled", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "OemPreInstalledAppsEnabled", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SystemPaneSuggestionsEnabled", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "RotatingLockScreenOverlayEnabled", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\DWM", "EnableAeroPeek", "0"),
        (r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\DWM", "AlwaysHibernateThumbnails", "0"),
    ];
    for (key, val, data) in def_dwords {
        if let Ok((false, _, err)) = run_cmd("reg", &["add", key, "/v", val, "/t", "REG_DWORD", "/d", data, "/f"]) {
            println!("[warn] Optional NTUSER.DAT tweak {key}\\{val} skipped: {}", err.trim());
        }
    }
    for sub in [
        "AnimateMinMax", "ComboBoxAnimation", "ControlAnimations", "CursorShadow",
        "DragFullWindows", "DropShadow", "DWMAeroPeekEnabled", "ListBoxSmoothScrolling",
        "MenuAnimation", "SelectionFade", "TaskbarAnimations", "TooltipAnimation",
    ] {
        let key = format!(r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects\{sub}");
        let _ = run_cmd("reg", &["add", &key, "/v", "DefaultApplied", "/t", "REG_DWORD", "/d", "0", "/f"]);
    }
    let _ = run_cmd("reg", &[
        "add", r"HKU\YUUKAA_DEF\Control Panel\Desktop",
        "/v", "DragFullWindows", "/t", "REG_SZ", "/d", "0", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKU\YUUKAA_DEF\Control Panel\Desktop",
        "/v", "MenuShowDelay", "/t", "REG_SZ", "/d", "0", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKU\YUUKAA_DEF\Control Panel\Desktop",
        "/v", "UserPreferencesMask", "/t", "REG_BINARY", "/d", "9012038010000000", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKU\YUUKAA_DEF\Control Panel\Desktop\WindowMetrics",
        "/v", "MinAnimate", "/t", "REG_SZ", "/d", "0", "/f",
    ]);
    let _ = run_cmd("reg", &[
        "add", r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Run",
        "/v", "YuukaaGuard", "/t", "REG_SZ", "/d", r#""C:\Program Files\YuukaaSuite\YuukaaGuard.exe" --tray --shield"#, "/f",
    ]);
    for cls in ["Directory", "Folder", "Drive"] {
        let cmd_key = format!(r"HKU\YUUKAA_DEF\Software\Classes\{cls}\shell\open\command");
        let _ = run_cmd("reg", &[
            "add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", r#""C:\Program Files\rust-explorer\rust-explorer.exe" "%1""#, "/f",
        ]);
        let _ = run_cmd("reg", &[
            "add", &cmd_key, "/v", "DelegateExecute", "/t", "REG_SZ", "/d", "", "/f",
        ]);
    }
    let _ = run_cmd("reg", &[
        "delete", r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "OneDriveSetup", "/f",
    ]);
    for loc_key in [
        r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location",
        r"HKU\YUUKAA_DEF\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged",
    ] {
        let _ = run_cmd("reg", &["add", loc_key, "/v", "Value", "/t", "REG_SZ", "/d", "Allow", "/f"]);
    }
    def.unload()?;

    Ok(())
}

fn cmd_build(opts: &CliOpts) -> Result<(), String> {
    if !is_admin() {
        return Err("DISM /Mount-Image and reg load require Administrator privileges. Run an elevated PowerShell (Run as Administrator) or scripts\\build-iso.ps1.".into());
    }
    cmd_check(opts)?;

    let free = free_gb_on_path(&opts.root).unwrap_or(0.0);
    if free < 24.0 {
        return Err(format!("Insufficient free space on {} ({free:.1} GiB). Need at least 24 GiB.", opts.root.display()));
    }

    let iso_src = find_source_iso(&opts.root, opts.iso.as_deref()).ok_or("Base Win11 ISO not found")?;
    let out_iso = opts.out.clone().unwrap_or_else(|| opts.root.join("output").join("Win11-Yuukaa.iso"));
    if let Some(parent) = out_iso.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create output dir: {e}"))?;
    }

    let work_iso = opts.root.join("work").join("iso");
    let work_mount = opts.root.join("work").join("mount");

    println!("[1/9] Cleaning stale WIM mounts & work folders...");
    let _ = run_cmd("dism", &["/Cleanup-Wim"]);
    if work_mount.exists() {
        let _ = run_cmd("dism", &["/Unmount-Image", &format!("/MountDir:{}", work_mount.display()), "/Discard"]);
        let _ = fs::remove_dir_all(&work_mount);
    }
    if work_iso.exists() {
        let _ = fs::remove_dir_all(&work_iso);
    }
    fs::create_dir_all(&work_iso).map_err(|e| format!("mkdir work\\iso: {e}"))?;
    fs::create_dir_all(&work_mount).map_err(|e| format!("mkdir work\\mount: {e}"))?;

    println!("[2/9] Mounting source ISO: {}", iso_src.display());
    let mount_ps = format!(
        "$img = Mount-DiskImage -ImagePath '{}' -PassThru; ($img | Get-Volume).DriveLetter",
        ps_escape(&iso_src)
    );
    let dl_out = run_checked("powershell", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &mount_ps])?;
    let dl = dl_out.trim().chars().next().ok_or("Failed obtaining drive letter for mounted ISO")?;
    let iso_guard = IsoMountGuard {
        iso_path: iso_src.clone(),
        mounted: true,
    };
    let src_root = format!("{dl}:\\");

    println!("[3/9] Copying ISO tree from {src_root} (excluding source install.wim/esd)...");
    let (_, _, _) = {
        let out = Command::new("robocopy")
            .args([
                src_root.as_str(),
                work_iso.to_string_lossy().as_ref(),
                "/E",
                "/XF", "install.wim", "install.esd",
                "/NFL", "/NDL", "/NJH", "/NJS", "/NC", "/NS",
            ])
            .output()
            .map_err(|e| format!("robocopy failed: {e}"))?;
        let code = out.status.code().unwrap_or(99);
        if code >= 8 {
            return Err(format!("robocopy failed with exit code {code}"));
        }
        (true, String::new(), String::new())
    };
    let _ = run_cmd("attrib", &["-R", &format!("{}\\*.*", work_iso.display()), "/S", "/D"]);

    let src_wim = {
        let wim = PathBuf::from(format!(r"{dl}:\sources\install.wim"));
        let esd = PathBuf::from(format!(r"{dl}:\sources\install.esd"));
        if wim.is_file() { wim } else if esd.is_file() { esd } else { return Err("Missing sources\\install.wim or .esd on ISO".into()) }
    };

    let info_out = run_checked("dism", &["/Get-WimInfo", &format!("/WimFile:{}", src_wim.display())])?;
    let images = parse_wim_info(&info_out);
    let chosen = select_wim_index(&images, opts.index, &opts.edition)?;
    println!("[4/9] Exporting WIM index {} ('{}') -> work\\iso\\sources\\install.wim...", chosen.index, chosen.name);
    let dest_wim = work_iso.join("sources").join("install.wim");
    run_streaming(
        "dism",
        &[
            "/Export-Image",
            &format!("/SourceImageFile:{}", src_wim.display()),
            &format!("/SourceIndex:{}", chosen.index),
            &format!("/DestinationImageFile:{}", dest_wim.display()),
            "/Compress:max",
            "/CheckIntegrity",
        ],
    )?;
    drop(iso_guard);
    let _ = run_cmd("attrib", &["-R", &dest_wim.to_string_lossy()]);

    println!("[5/9] Mounting install.wim to {}...", work_mount.display());
    let wim_guard = WimMountGuard::mount(&dest_wim, 1, &work_mount)?;

    let sxs_dir = work_iso.join("sources").join("sxs");
    if sxs_dir.is_dir() {
        println!("[6/9] Enabling .NET Framework 3.5 (NetFx3) offline...");
        if let Err(e) = run_streaming(
            "dism",
            &[
                &format!("/Image:{}", work_mount.display()),
                "/Enable-Feature",
                "/FeatureName:NetFx3",
                "/All",
                "/LimitAccess",
                &format!("/Source:{}", sxs_dir.display()),
            ],
        ) {
            eprintln!("[warn] NetFx3 enable skipped: {e}");
        }
    }

    println!("[6/9] Stripping preinstalled Appx bloat (protecting Store/Gaming/Runtime packages)...");
    let appx_raw = fs::read_to_string(opts.root.join("config").join("remove_appx.txt"))
        .map_err(|e| format!("read remove_appx.txt: {e}"))?;
    let patterns: Vec<String> = appx_raw
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(ToString::to_string)
        .collect();
    let prov_out = run_checked(
        "dism",
        &[&format!("/Image:{}", work_mount.display()), "/Get-ProvisionedAppxPackages"],
    )?;
    let all_pkgs = parse_provisioned_appx(&prov_out);
    let to_remove: Vec<String> = all_pkgs
        .into_iter()
        .filter(|p| should_remove_appx(p, &patterns))
        .collect();
    println!("      Matched {} bloat Appx package(s) to remove...", to_remove.len());
    for pkg in &to_remove {
        println!("      - Removing {pkg}");
        let _ = run_cmd(
            "dism",
            &[
                &format!("/Image:{}", work_mount.display()),
                "/Remove-ProvisionedAppxPackage",
                &format!("/PackageName:{pkg}"),
            ],
        );
    }

    println!("[6/10] Stripping legacy Windows capabilities (keeping Wi-Fi, fonts, NetFx3 & WebView2)...");
    if let Ok((_, cap_out, _)) = run_cmd(
        "dism",
        &[&format!("/Image:{}", work_mount.display()), "/Get-Capabilities"],
    ) {
        let cap_remove: Vec<String> = parse_capabilities(&cap_out)
            .into_iter()
            .filter(|c| should_remove_capability(c))
            .collect();
        println!("      Matched {} unused capability package(s)...", cap_remove.len());
        for cap in &cap_remove {
            println!("      - Removing capability {cap}");
            let _ = run_cmd(
                "dism",
                &[
                    &format!("/Image:{}", work_mount.display()),
                    "/Remove-Capability",
                    &format!("/CapabilityName:{cap}"),
                ],
            );
        }
    }

    println!("[6/10] Removing offline OneDrive setup & Microsoft Edge browser (keeping EdgeWebView2)...");
    strip_offline_edge_and_bloat(&work_mount);

    println!("[7/10] Injecting WinRust (full layout + Chrome-RS + Shim), YuukaaSuite, YuukaaGuard DB, SetupComplete & Hosts...");
    let n_wr = inject_winrust_layout(&opts.root.join("payload").join("winrust"), &work_mount)?;
    let n_yk = copy_dir_all(&opts.root.join("payload").join("yuukaa"), &work_mount.join("Program Files").join("YuukaaSuite"))?;
    fs::copy(
        opts.root.join("payload").join("app.ico"),
        work_mount.join("Program Files").join("YuukaaSuite").join("app.ico"),
    )
    .map_err(|e| format!("copy app.ico: {e}"))?;
    let n_db = copy_dir_all(&opts.root.join("payload").join("db"), &work_mount.join("ProgramData").join("YuukaaGuard").join("db"))?;
    println!("      Injected WinRust={n_wr}, YuukaaSuite={n_yk}, GuardDB={n_db}");

    let scripts_dst = work_mount.join("Windows").join("Setup").join("Scripts");
    fs::create_dir_all(&scripts_dst).map_err(|e| format!("mkdir Setup\\Scripts: {e}"))?;
    fs::copy(opts.root.join("config").join("SetupComplete.cmd"), scripts_dst.join("SetupComplete.cmd"))
        .map_err(|e| format!("copy SetupComplete.cmd: {e}"))?;
    fs::copy(opts.root.join("config").join("UserFirstLogon.cmd"), scripts_dst.join("UserFirstLogon.cmd"))
        .map_err(|e| format!("copy UserFirstLogon.cmd: {e}"))?;

    let hosts_path = work_mount.join(r"Windows\System32\drivers\etc\hosts");
    let hosts_existing = fs::read_to_string(&hosts_path).unwrap_or_default();
    let hosts_block = fs::read_to_string(opts.root.join("config").join("hosts_append.txt"))
        .map_err(|e| format!("read hosts_append.txt: {e}"))?;
    fs::write(&hosts_path, append_hosts_idempotent(&hosts_existing, &hosts_block))
        .map_err(|e| format!("write hosts: {e}"))?;

    apply_offline_registry(&work_mount)?;

    println!("[8/10] Running WinSxS ResetBase cleanup (best-effort) & committing install.wim...");
    if let Err(e) = run_streaming(
        "dism",
        &[
            &format!("/Image:{}", work_mount.display()),
            "/Cleanup-Image",
            "/StartComponentCleanup",
            "/ResetBase",
        ],
    ) {
        println!("[warn] WinSxS ResetBase skipped/partial: {e}");
    }
    wim_guard.commit()?;

    let sources_dir = work_iso.join("sources");
    clean_stale_install_images(&sources_dir);
    if opts.use_esd {
        println!("[9/10] Exporting recovery-compressed sources\\install.esd...");
        let dest_esd = sources_dir.join("install.esd");
        run_streaming(
            "dism",
            &[
                "/Export-Image",
                &format!("/SourceImageFile:{}", dest_wim.display()),
                "/SourceIndex:1",
                &format!("/DestinationImageFile:{}", dest_esd.display()),
                "/Compress:recovery",
                "/CheckIntegrity",
            ],
        )?;
        if dest_esd.is_file() {
            let _ = fs::remove_file(&dest_wim);
        }
    } else {
        println!("[9/10] Splitting sources\\install.swm (<= 3,800 MB chunks for Portable FAT32 & low-RAM WinPE)...");
        let dest_swm = sources_dir.join("install.swm");
        run_streaming(
            "dism",
            &[
                "/Split-Image",
                &format!("/ImageFile:{}", dest_wim.display()),
                &format!("/SWMFile:{}", dest_swm.display()),
                "/FileSize:3800",
            ],
        )?;
        if dest_swm.is_file() {
            let _ = fs::remove_file(&dest_wim);
        }
    }

    package_work_iso(opts)
}

fn clean_stale_install_images(sources_dir: &Path) {
    let _ = fs::remove_file(sources_dir.join("install.esd"));
    if let Ok(entries) = fs::read_dir(sources_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with("install") && name.ends_with(".swm") {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

fn has_prepared_install_media(sources_dir: &Path) -> bool {
    sources_dir.join("install.swm").is_file()
        || sources_dir.join("install.esd").is_file()
        || sources_dir.join("install.wim").is_file()
}

fn package_work_iso(opts: &CliOpts) -> Result<(), String> {
    let oscdimg = find_oscdimg(&opts.root).ok_or("oscdimg.exe not found")?;
    let out_iso = opts.out.clone().unwrap_or_else(|| opts.root.join("output").join("Win11-Yuukaa.iso"));
    if let Some(parent) = out_iso.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create output dir: {e}"))?;
    }
    let work_iso = opts.root.join("work").join("iso");
    let work_mount = opts.root.join("work").join("mount");
    let sources_dir = work_iso.join("sources");
    if !has_prepared_install_media(&sources_dir) {
        return Err(format!("Missing prepared install.swm/install.esd/install.wim in {}; run 'build' first.", sources_dir.display()));
    }
    fs::copy(opts.root.join("config").join("autounattend.xml"), work_iso.join("autounattend.xml"))
        .map_err(|e| format!("copy autounattend.xml: {e}"))?;

    println!("[10/10] Packaging bootable UEFI+BIOS ISO -> {}...", out_iso.display());
    let osc_args = build_oscdimg_args(&work_iso, &out_iso);
    let osc_refs: Vec<&str> = osc_args.iter().map(String::as_str).collect();
    run_streaming(&oscdimg.to_string_lossy(), &osc_refs)?;

    if !opts.keep_work {
        println!("[cleanup] Removing temporary work folder...");
        let _ = fs::remove_dir_all(&work_mount);
        let _ = fs::remove_dir_all(&work_iso);
    }

    let size_gb = fs::metadata(&out_iso).map(|m| m.len() as f64 / (1024.0 * 1024.0 * 1024.0)).unwrap_or(0.0);
    println!("DONE! Built {} ({:.2} GiB).", out_iso.display(), size_gb);
    Ok(())
}

fn parse_args() -> Result<CliOpts, String> {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "check".into());
    if matches!(cmd.as_str(), "-h" | "--help" | "help") {
        return Err("Usage: windows-rust-iso <check|build|package> [--root DIR] [--iso PATH] [--index N] [--edition NAME] [--out PATH] [--esd] [--keep-work]".into());
    }
    let mut opts = CliOpts {
        cmd,
        root: detect_root(),
        iso: None,
        out: None,
        index: None,
        edition: "Windows 11 Pro".into(),
        keep_work: false,
        use_esd: false,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => opts.root = PathBuf::from(args.next().ok_or("--root needs a path")?),
            "--iso" => opts.iso = Some(PathBuf::from(args.next().ok_or("--iso needs a path")?)),
            "--out" => opts.out = Some(PathBuf::from(args.next().ok_or("--out needs a path")?)),
            "--index" => {
                let s = args.next().ok_or("--index needs a number")?;
                opts.index = Some(s.parse().map_err(|_| format!("invalid --index '{s}'"))?);
            }
            "--edition" => opts.edition = args.next().ok_or("--edition needs a string")?,
            "--keep-work" => opts.keep_work = true,
            "--esd" => opts.use_esd = true,
            "-h" | "--help" => return Err("Usage: windows-rust-iso <check|build|package> [--root DIR] [--iso PATH] [--index N] [--edition NAME] [--out PATH] [--esd] [--keep-work]".into()),
            other => return Err(format!("Unknown argument: {other}")),
        }
    }
    Ok(opts)
}

fn main() {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(if msg.starts_with("Usage:") { 0 } else { 2 });
        }
    };
    let res = match opts.cmd.as_str() {
        "check" => cmd_check(&opts),
        "build" => cmd_build(&opts),
        "package" => package_work_iso(&opts),
        other => Err(format!("Unknown subcommand '{other}'. Use 'check', 'build', or 'package'.")),
    };
    if let Err(e) = res {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dism_wim_info_and_prefers_pro() {
        let sample = "\
Index : 1
Name : Windows 11 Home
Index : 2
Name : Windows 11 Home N
Index : 3
Name : Windows 11 Pro
Index : 4
Name : Windows 11 Pro N
Index : 5
Name : Windows 11 Pro for Workstations";
        let imgs = parse_wim_info(sample);
        assert_eq!(imgs.len(), 5);
        let picked = select_wim_index(&imgs, None, "Windows 11 Pro").unwrap();
        assert_eq!(picked.index, 3);
        assert_eq!(picked.name, "Windows 11 Pro");
    }

    #[test]
    fn protects_critical_appx_while_stripping_bloat() {
        let patterns = vec![
            "Microsoft.BingNews".into(),
            "Microsoft.XboxGameOverlay".into(),
            "Microsoft.WindowsStore".into(),
            "TikTok".into(),
        ];
        assert!(should_remove_appx("Microsoft.BingNews_4.5.0_x64__8wekyb3d8bbwe", &patterns));
        assert!(should_remove_appx("BytedancePte.Ltd.TikTok_1.0_x64", &patterns));
        assert!(!should_remove_appx("Microsoft.WindowsStore_22408.1401_x64__8wekyb3d8bbwe", &patterns));
        assert!(!should_remove_appx("Microsoft.SecHealthUI_1000.25_x64__8wekyb3d8bbwe", &patterns));
    }

    #[test]
    fn hosts_append_is_idempotent() {
        let base = "127.0.0.1 localhost\r\n";
        let block = "# BEGIN YUUKAA NON-MICROSOFT BLOCKLIST\n0.0.0.0 ads.example.com";
        let once = append_hosts_idempotent(base, block);
        assert!(once.contains("0.0.0.0 ads.example.com"));
        let twice = append_hosts_idempotent(&once, block);
        assert_eq!(once, twice);
    }

    #[test]
    fn parses_and_filters_installed_capabilities_safely() {
        let sample = "\
Capability Identity : App.StepsRecorder~~~~0.0.1.0
State : Installed

Capability Identity : NetFx3~~~~
State : Installed

Capability Identity : Hello.Face.20134~~~~0.0.1.0
State : Not Present";
        let installed = parse_capabilities(sample);
        assert_eq!(installed, vec!["App.StepsRecorder~~~~0.0.1.0", "NetFx3~~~~"]);
        assert!(should_remove_capability(&installed[0]));
        assert!(!should_remove_capability(&installed[1]));
    }

    #[test]
    fn builds_uefi_and_bios_oscdimg_args() {
        let args = build_oscdimg_args(
            Path::new(r"G:\windows-rust-iso\work\iso"),
            Path::new(r"G:\windows-rust-iso\output\Win11-Yuukaa.iso"),
        );
        assert_eq!(args[0], "-m");
        assert!(args.iter().any(|a| a.contains("etfsboot.com") && a.contains("efisys.bin")));
        assert_eq!(args.last().unwrap(), r"G:\windows-rust-iso\output\Win11-Yuukaa.iso");
    }

    #[test]
    fn accepts_split_swm_as_valid_install_media() {
        let dir = env::temp_dir().join(format!("yuukaa_swm_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(!has_prepared_install_media(&dir));
        fs::write(dir.join("install.swm"), b"swm1").unwrap();
        fs::write(dir.join("install2.swm"), b"swm2").unwrap();
        assert!(has_prepared_install_media(&dir));
        clean_stale_install_images(&dir);
        assert!(!has_prepared_install_media(&dir));
        let _ = fs::remove_dir_all(&dir);
    }
}

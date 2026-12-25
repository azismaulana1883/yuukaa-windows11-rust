# Win11-Yuukaa (`yuukaa-windows11-rust`)

> **An Open-Source, Pure-Rust Customized Windows 11 ISO Builder**, engineered in Rust to replace heavy Windows shell & utility bloat with lightweight native Win32 apps while keeping Windows Defender and core system stability intact.
>
> **Created by Azis Maulana (Yuukaa Developer)** · Dual-licensed under **MIT OR Apache-2.0**

---

## Measured Result (Hyper-V Gen 2 VM, 8 GB RAM)

Tested on **Windows 11 Client x64 (Build `26300.9457`)** inside Hyper-V Generation 2:

| Metric | First Unoptimized Boot | Final `Win11-Yuukaa.iso` |
|---|---|---|
| **Idle Memory Used** | ~5.1 GB (64%) | **~1.9–2.2 GB (Static UI, Defender OFF)** |
| **Desktop Shell & Tools (`topbar`, `rust-explorer`, `rs-shell`, `Task Manager`, `YuukaaGuard`, `rs-launcher`)** | Stock Windows shell (~366+ MB) | **~93 MB combined** (`--tray --shield`) |
| **Security Architecture** | Heavy background `MsMpEng.exe` | **Defender OFF by default** + **`YuukaaGuard --tray --shield`** (re-enable Defender anytime in `Yuukaa Toolbox`) |
| **Hardware / OOBE Requirements** | TPM 2.0 + Secure Boot + Online MSA | **Bypassed** (`LabConfig` + `BypassNRO` + Local Account ready) |
| **Windows Update & Wi-Fi/Location** | Forced background updates | **Permanently Locked OFF** (`WlanSvc` + `lfsvc` + Location `Allow` kept ON for 24H2+ Wi-Fi) |
| **ISO Split & Low-RAM WinPE Boot** | Monolithic `.esd` (needs NTFS + high WinPE RAM) | **Portable FAT32 `install.swm` (`<= 3,800 MB`)** — copy-pasteable directly or flashed with `YuukaaUSBWriter.exe` |

---

## Philosophy: Fast Like Ghost Spectre, Without Breaking Windows

Many aggressive custom ISOs strip out `explorer.exe`, Windows Defender, Microsoft Store runtimes, or `.NET`, which breaks games, anti-cheats, and daily software. **Win11-Yuukaa** takes a **non-destructive, Pure-Rust replacement** approach:

1. **Full Rust Environment Out-of-the-Box:**
   - **Desktop, Taskbar & File Manager**: `topbar.exe` replaces the stock taskbar (`reshell.exe` + `oxid-settings.exe`), `rust-explorer.exe` + `rs-shell.exe --overlay` draw the desktop and handle `Win+E`, folders, and drives (`DelegateExecute = ""`, `AutoRestartShell = 0`, while keeping `explorer.exe` safely on disk as fallback).
   - **Task Manager (`Ctrl+Shift+Esc`)**: `taskmgr.exe` redirected via IFEO to native Rust **`rtaskmgr-win32.exe`**.
   - **Instant Search (`Alt+Space`)**: `WSearch` service disabled and `SearchHost.exe` muted via IFEO; **`rs.exe` + `rs-launcher.exe`** index NTFS MFT directly.
   - **Settings (`Win+I`) & Daily Tools**: `rust-settings.exe`, `wintools.exe` (Notepad, Calculator, Regedit, Event Viewer, Device Manager, Disk Management, Media Player via IFEO), `photoview.exe`, `wiztree.exe`, and `rs-du.exe`.
2. **YuukaaSuite Built-In** (from companion repo **[azismaulana1883/yuukaawinrust-project](https://github.com/azismaulana1883/yuukaawinrust-project)**):
   - **`Yuukaa Toolbox`** — Pure-Rust post-install control center (`+crt-static`, zero `VCRUNTIME140.dll` needed): 1-click **Windows Update Lock**, **Wi-Fi/WLAN & Location** fix, **Static UI Mode (`DragFullWindows=0`)**, **Drivers & Hardware** auto-scan + Catalog/Temp-WU WHQL driver installer + `.inf` backup, **Tamper-aware Defender** toggle, Shell switcher, Power Plan, Hibernation toggle, App Launcher, and `winget` Quick Install.
   - **`YuukaaUSBWriter.exe` ("Rufus Versi Adem")** — Built-in Pure-Rust USB bootable flasher with `Dual (32 GB FAT32 Boot + NTFS Data/Games)` / `Single FAT32`, thermal speed throttling (`Adem` / `Seimbang` / `Cepat`) for USB SSD enclosures, and SHA-256 verification.
   - **`YuukaaCleaner`** — Disk Cleaner, Smart Drive Analyzer, SSD TRIM / HDD Defrag, App Sleeper, Game Boost HUD Overlay, and Universal **Dynamic VRAM Focus** (NVIDIA / AMD / Intel).
   - **`YuukaaGuard`** — Default active tray Live Shield (`--tray --shield`), preloaded `yuukaadb.bin` + `<= 8 MB` Bloom filter, PE/Script heuristics, XOR Quarantine.
   - **`Chrome-RS` & `rs-explorer-shim.exe`** — Lightweight native Rust browser (`+crt-static`) and IFEO silent shell redirector keeping `EdgeWebView2` intact for third-party game launchers.
   - **`YuukaaDiskHealth`**, **`YuukaaSnip`**, and **`WinnYuuk Custom UI`** (Live Video & Scene wallpapers).
3. **Aggressive Yet Safe RAM & Bloat Reduction:**
   - Strips 23+ preinstalled consumer Appx bloat packages via [remove_appx.txt](config/remove_appx.txt) while **protecting** `Microsoft.WindowsStore`, `VCLibs`, `UI.Xaml`, `.NET`, `DesktopAppInstaller`, `XboxIdentityProvider`, `GamingServices`, and `SecHealthUI`.
   - Consolidates `Service host` processes (`SvcHostSplitThresholdInKB = 67108864`), disables `SysMain`, `Edge` background/startup boost, `AppPrivacy` background apps, `Copilot`, `Recall`, `GameDVR` capture, `CDPSvc`, `DiagTrack`, and appends a non-Microsoft ad/tracker blocklist ([hosts_append.txt](config/hosts_append.txt)) so Windows Defender never alerts on hosts hijacking.
   - Enables **`.NET Framework 3.5` (`NetFx3`)** offline from `sources\sxs` so legacy PC games work immediately.

---

## Offline Build Pipeline (`windows-rust-iso.exe`)

```mermaid
flowchart LR
    A["Official Win11 ISO"] --> B["Mount & Copy (except install.wim)"]
    B --> C["Export Single Edition (dism /Export-Image)"]
    C --> D["Mount WIM + Enable NetFx3 + Strip Appx Bloat"]
    D --> E["Inject WinRust Layout + YuukaaSuite + Guard DB"]
    E --> F["Drop-Guarded Offline Reg Hives (SW / SYS / NTUSER)"]
    F --> G["Commit WIM + Inject autounattend.xml"]
    G --> H["oscdimg.exe (UEFI + BIOS) -> Win11-Yuukaa.iso"]
```

---

## Real Windows 11 Build 26300 Challenges Solved Here

Building this against a real Windows 11 `26300` ISO in Hyper-V surfaced several real-world OS quirks that are already solved in this repository:

- **OOBE `"Checking for Windows updates"` Deadlock:** Disabling `UsoSvc` / `wuauserv` (`Start = 4`) offline causes OOBE to hang waiting on `CloudExperienceHost` COM calls when internet is attached. We keep `wuauserv`/`UsoSvc` at `Manual` (`Start = 3`) behind policy blocks (`DoNotConnectToWindowsUpdateInternetLocations = 1`) so OOBE finishes in seconds, then [UserFirstLogon.cmd](config/UserFirstLogon.cmd) disables them permanently after OOBE completes.
- **`NTUSER.DAT` `Access is denied` (`TaskbarDa` ACL):** Modern Windows 11 builds protect `Explorer\Advanced\TaskbarDa` inside `NTUSER.DAT`. We moved Widgets/Chat suppression cleanly to `SOFTWARE\Policies\Microsoft\Dsh` and guarded optional default-user tweaks gracefully.
- **No `VCRUNTIME140.dll` on Fresh Windows:** Configured [builder/.cargo/config.toml](builder/.cargo/config.toml) with `+crt-static` so `yuukaa-toolbox.exe` and `windows-rust-iso.exe` run immediately on clean Windows 10/11 without VC++ Redistributables installed.
- **PowerShell 5.1 UTF-8 Without BOM Pitfall & `Start-Process` Quoting:** All automation scripts under [scripts/](scripts/) are verified pure ASCII (`non-ASCII = 0`) and properly quote spaced arguments like `"Windows 11 Pro"`.
- **Hyper-V Gen 2 Unattended Boot:** [setup-vm.ps1](scripts/setup-vm.ps1) uses Hyper-V's `Msvm_Keyboard` WMI interface (`TypeKey(32)`) to automatically pass `"Press any key to boot from CD or DVD..."` without window-focus failures.

---

## Quick Start (Build Your Own `Win11-Yuukaa.iso`)

### Prerequisites
- **Windows 10 / 11 (x64)** host with Administrator privileges (required by `dism`, `reg load`, and Hyper-V).
- **Rust toolchain** (`stable-x86_64-pc-windows-msvc`).
- **Windows ADK — Deployment Tools** (`oscdimg.exe` only — installed automatically by `scripts\install-adk.ps1` via `winget`).
- An official **Windows 11 x64 ISO** placed in `input\Win11.iso` (or `G:\Download\Windows11*.iso`, or pass `--iso PATH`).
- Payload executables in `payload\winrust\` & `payload\yuukaa\` (see step 2 below).

### 1. Build the Pure-Rust Builder & Toolbox

```powershell
cd builder
cargo test --workspace
cargo build --release --workspace
Copy-Item -Force target\release\windows-rust-iso.exe ..\windows-rust-iso.exe
Copy-Item -Force target\release\yuukaa-toolbox.exe ..\payload\yuukaa\yuukaa-toolbox.exe
```

### 2. Populate WinRust & YuukaaSuite Payloads

If you cloned **[azismaulana1883/yuukaawinrust-project](https://github.com/azismaulana1883/yuukaawinrust-project)** alongside this repo (or want to fetch official release binaries via `gh`):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\sync-payload.ps1
.\windows-rust-iso.exe check
```

### 3. Build `Win11-Yuukaa.iso` & Launch Hyper-V Test VM

Double-click **[BUILD-AND-TEST-VM.bat](BUILD-AND-TEST-VM.bat)** (or run as Admin):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-all.ps1
```

Helper launchers included at repo root:
- **`BUILD-ISO-ONLY.bat`** — Builds `output\Win11-Yuukaa.iso` (`split install.swm <= 3,800 MB`, Portable FAT32) without launching Hyper-V VM.
- **`YuukaaUSBWriter.exe`** — Thermal-safe GUI USB writer (`Dual 32GB FAT32 Boot + NTFS Data`, `Single FAT32`, `Copy/Verify Only`) built from `builder\yuukaa-usb-writer`.
- **`BUILD-AND-TEST-VM.bat`** — Checks/installs ADK `oscdimg.exe`, builds `output\Win11-Yuukaa.iso`, resets `Win11-Rust-Test` VM cleanly (`-Fresh`), and boots into Windows Setup.
- **`TEST-IN-VM.bat`** — Boots/installs an existing `output\Win11-Yuukaa.iso` inside Hyper-V Gen 2 (`8 GB` RAM, `6` vCPU, `60 GB` dynamic VHDX).
- **`START-VM.bat`** — Detaches the setup DVD and boots your already-installed `Win11-Rust-Test` VM straight to the Rust Desktop without entering setup/partition screens.
- **`FINISH-ISO-AND-RESET-VM.bat`** — Repackages a committed `work\iso` folder (`windows-rust-iso.exe package`) and resets the test VM cleanly.

---

## Repository Structure

```text
windows-rust-iso/
├── builder/
│   ├── .cargo/config.toml         # +crt-static (zero VCRUNTIME140.dll runtime needed)
│   ├── Cargo.toml                 # Cargo workspace
│   ├── windows-rust-iso/          # Rust CLI builder (split .swm / --esd / check / build / package + unit tests)
│   ├── rs-explorer-shim/          # Pure-Rust IFEO redirector (routes explorer & silences UWP hosts)
│   ├── yuukaa-usb-writer/         # Pure-Rust "Rufus Versi Adem" GUI flasher + SHA-256 verifier
│   └── yuukaa-toolbox/            # Standalone Win32 Control Center (Switches + Drivers/GPU tab) + tests
├── config/
│   ├── autounattend.xml           # LabConfig bypasses, BypassNRO, Yuukaa admin AutoLogon
│   ├── SetupComplete.cmd          # SYSTEM setup: rs.exe, IFEO, OpenWith, shortcuts
│   ├── UserFirstLogon.cmd         # Disables Update post-OOBE + starts Full Rust shell
│   ├── remove_appx.txt            # Appx bloat list (Store/Gaming/VCLibs protected)
│   └── hosts_append.txt           # Non-Microsoft ad & telemetry hosts blocklist
├── payload/
│   ├── db/                        # Pre-seeded YuukaaGuard signature DB (yuukaadb.bin)
│   └── app.ico                    # Yuukaa application icon
├── scripts/
│   ├── install-adk.ps1            # Installs ADK Deployment Tools (oscdimg.exe)
│   ├── build-iso.ps1              # Elevated ISO builder wrapper
│   ├── setup-vm.ps1               # Hyper-V Gen 2 VM creator + Msvm_Keyboard auto-Space
│   ├── start-vm.ps1               # Boot already-installed VM straight to desktop
│   ├── finish-and-reset-vm.ps1    # Resume Step 9/9 packaging + clean VM reset
│   ├── sync-payload.ps1           # Syncs binaries from yuukaawinrust-project or GH Release
│   └── run-all.ps1                # End-to-end ADK + Build ISO + Hyper-V VM runner
├── BUILD-AND-TEST-VM.bat
├── TEST-IN-VM.bat
├── START-VM.bat
└── FINISH-ISO-AND-RESET-VM.bat
```

---

## Credits & License

- Created and maintained by **Azis Maulana (Yuukaa Developer)**.
- Desktop & core Rust utilities come from **[yuukaawinrust-project](https://github.com/azismaulana1883/yuukaawinrust-project)** (forked from and inspired by **[Lemxy/WinRust](https://github.com/Lemxy/WinRust)**).
- Licensed under **MIT OR Apache-2.0** (see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)).

@echo off
REM SetupComplete.cmd - Win11-Yuukaa Post-Setup Optimization (runs as SYSTEM)
REM Customized by Azis Maulana (Yuukaa Developer)

REM 1. Disable Windows Update, EdgeUpdate & telemetry scheduled tasks
schtasks /Change /TN "\Microsoft\Windows\WindowsUpdate\Scheduled Start" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\UpdateOrchestrator\Schedule Scan" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\UpdateOrchestrator\Schedule Scan Static Task" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\UpdateOrchestrator\UpdateModelTask" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\UpdateOrchestrator\USO_UxBroker" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\WaaSMedic\PerformRemediation" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Application Experience\ProgramDataUpdater" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Application Experience\StartupAppTask" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Customer Experience Improvement Program\Consolidator" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Feedback\Siuf\DmClient" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload" /Disable >nul 2>&1
schtasks /Change /TN "\Microsoft\Windows\Windows Error Reporting\QueueReporting" /Disable >nul 2>&1
schtasks /Change /TN "MicrosoftEdgeUpdateTaskMachineCore" /Disable >nul 2>&1
schtasks /Change /TN "MicrosoftEdgeUpdateTaskMachineUA" /Disable >nul 2>&1

REM 1b. Disable hibernation for low-spec SSDs (System Managed pagefile stays active for 2-4 GB RAM stability)
powercfg /hibernate off >nul 2>&1

REM 1c. Ensure Wi-Fi, WLAN & Location permissions are enabled out-of-the-box for Windows 11 24H2/26300
for %%S in (WlanSvc lfsvc Wcmsvc Dhcp Dnscache) do (
  sc config %%S start= auto >nul 2>&1
  sc start %%S >nul 2>&1
)
for %%S in (rmsvc netprofm wcncsvc) do (
  sc config %%S start= demand >nul 2>&1
  sc start %%S >nul 2>&1
)
reg add "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location" /v Value /t REG_SZ /d Allow /f >nul 2>&1
reg add "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged" /v Value /t REG_SZ /d Allow /f >nul 2>&1
reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}" /v SensorPermissionState /t REG_DWORD /d 1 /f >nul 2>&1
reg add "HKLM\SYSTEM\CurrentControlSet\Services\lfsvc\Service\Configuration" /v Status /t REG_DWORD /d 1 /f >nul 2>&1

REM 2. IFEO Replacements (Task Manager, SearchHost silent GUI shim, Notepad, Calc, Regedit, MMC, Media Player)
reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe" /v Debugger /t REG_SZ /d "\"C:\Program Files\rtaskmgr\rtaskmgr-win32.exe\"" /f >nul 2>&1
reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\SearchHost.exe" /v Debugger /t REG_SZ /d "\"C:\Program Files\rust-explorer\rs-explorer-shim.exe\"" /f >nul 2>&1

if exist "C:\Program Files\wintools\wintools.exe" (
  reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe" /v UseFilter /t REG_DWORD /d 0 /f >nul 2>&1
  reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\notepad.exe" /v WinRustUseFilter /t REG_DWORD /d 1 /f >nul 2>&1
  for %%E in (notepad.exe calc.exe regedit.exe mmc.exe wmplayer.exe) do (
    reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\%%E" /v Debugger /t REG_SZ /d "\"C:\Program Files\wintools\wintools.exe\"" /f >nul 2>&1
  )
)

REM 3. Register rs.exe NTFS Search Windows Service
if exist "C:\Program Files\rs-search\rs.exe" (
  "C:\Program Files\rs-search\rs.exe" --install >nul 2>&1
)

REM 4. Register OpenWithProgids for WinRust Notepad, Player, and Photo Viewer
if exist "C:\Program Files\wintools\wintools.exe" (
  reg add "HKLM\SOFTWARE\Classes\WinRustText" /ve /d "Text file" /f >nul 2>&1
  reg add "HKLM\SOFTWARE\Classes\WinRustText\shell\open\command" /ve /d "\"C:\Program Files\wintools\wintools.exe\" notepad \"%%1\"" /f >nul 2>&1
  for %%X in (txt log ini cfg md env) do (
    reg add "HKLM\SOFTWARE\Classes\.%%X\OpenWithProgids" /v WinRustText /t REG_SZ /d "" /f >nul 2>&1
  )
  reg add "HKLM\SOFTWARE\Classes\WinRustMedia" /ve /d "Media file" /f >nul 2>&1
  reg add "HKLM\SOFTWARE\Classes\WinRustMedia\shell\open\command" /ve /d "\"C:\Program Files\wintools\wintools.exe\" player \"%%1\"" /f >nul 2>&1
  for %%X in (mp3 wav m4a flac ogg mp4 mkv avi mov webm) do (
    reg add "HKLM\SOFTWARE\Classes\.%%X\OpenWithProgids" /v WinRustMedia /t REG_SZ /d "" /f >nul 2>&1
  )
)
if exist "C:\Program Files\photoview\photoview.exe" (
  reg add "HKLM\SOFTWARE\Classes\WinRustPhoto" /ve /d "WinRust Photo Viewer" /f >nul 2>&1
  reg add "HKLM\SOFTWARE\Classes\WinRustPhoto\shell\open\command" /ve /d "\"C:\Program Files\photoview\photoview.exe\" \"%%1\"" /f >nul 2>&1
  for %%X in (jpg jpeg png bmp gif tif tiff webp heic avif) do (
    reg add "HKLM\SOFTWARE\Classes\.%%X\OpenWithProgids" /v WinRustPhoto /t REG_SZ /d "" /f >nul 2>&1
  )
)

REM 5. Create Start Menu and Public Desktop shortcuts
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$sh = New-Object -ComObject WScript.Shell;" ^
  "$smRoot = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs';" ^
  "$sm = Join-Path $smRoot 'YuukaaSuite';" ^
  "New-Item -ItemType Directory -Force -Path $sm | Out-Null;" ^
  "$ico = 'C:\Program Files\YuukaaSuite\app.ico';" ^
  "$apps = @(" ^
  "  @('Yuukaa Toolbox','C:\Program Files\YuukaaSuite\yuukaa-toolbox.exe','', $true)," ^
  "  @('YuukaaCleaner','C:\Program Files\YuukaaSuite\YuukaaCleaner.exe','', $true)," ^
  "  @('YuukaaGuard','C:\Program Files\YuukaaSuite\YuukaaGuard.exe','', $true)," ^
  "  @('YuukaaDiskHealth','C:\Program Files\YuukaaSuite\YuukaaDiskHealth.exe','', $true)," ^
  "  @('YuukaaSnip','C:\Program Files\YuukaaSuite\YuukaaSnip.exe','', $true)," ^
  "  @('WinnYuuk Custom UI','C:\Program Files\YuukaaSuite\WinnYuukUI.exe','', $true)," ^
  "  @('Rust Explorer','C:\Program Files\rust-explorer\rust-explorer.exe','', $false)," ^
  "  @('Chrome-RS (Rust Browser)','C:\Program Files\chrome-rs\chrome-rs.exe','', $false)," ^
  "  @('Task manager','C:\Program Files\rtaskmgr\rtaskmgr-win32.exe','', $false)," ^
  "  @('WinRust Settings','C:\Program Files\rust-settings\rust-settings.exe','', $false)," ^
  "  @('WinRust Disk','C:\Program Files\winrust-disk\wiztree.exe','', $false)," ^
  "  @('WinRust Photo Viewer','C:\Program Files\photoview\photoview.exe','', $false)," ^
  "  @('WinRust Notepad','C:\Program Files\wintools\wintools.exe','notepad', $false)," ^
  "  @('WinRust Calculator','C:\Program Files\wintools\wintools.exe','calc', $false)," ^
  "  @('WinRust Registry Editor','C:\Program Files\wintools\wintools.exe','regedit', $false)," ^
  "  @('WinRust Event Viewer','C:\Program Files\wintools\wintools.exe','events', $false)," ^
  "  @('WinRust Device Manager','C:\Program Files\wintools\wintools.exe','devices', $false)," ^
  "  @('WinRust Disk Management','C:\Program Files\wintools\wintools.exe','disks', $false)," ^
  "  @('WinRust Player','C:\Program Files\wintools\wintools.exe','player', $false)" ^
  ");" ^
  "foreach ($a in $apps) { if (Test-Path $a[1]) { $dir = if ($a[3]) { $sm } else { $smRoot }; $l = $sh.CreateShortcut((Join-Path $dir ($a[0]+'.lnk'))); $l.TargetPath = $a[1]; $l.Arguments = $a[2]; if ($a[3] -and (Test-Path $ico)) { $l.IconLocation = $ico }; $l.Save() } };" ^
  "$desk = Join-Path $env:PUBLIC 'Desktop';" ^
  "foreach ($d in @('Yuukaa Toolbox','YuukaaCleaner','YuukaaGuard')) {" ^
  "  $src = Join-Path $sm ($d + '.lnk'); if (Test-Path $src) { Copy-Item -Force $src (Join-Path $desk ($d + '.lnk')) }" ^
  "};" ^
  "$crSrc = Join-Path $smRoot 'Chrome-RS (Rust Browser).lnk'; if (Test-Path $crSrc) { Copy-Item -Force $crSrc (Join-Path $desk 'Chrome-RS.lnk') };" ^
  "Remove-Item -Force (Join-Path $desk 'Microsoft Edge.lnk') -ErrorAction SilentlyContinue" >nul 2>&1

REM 6. Set High Performance plan, Static UI flag, and Default Defender-OFF (YuukaaGuard runs instead; toggleable in YuukaaToolbox)
powercfg /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c >nul 2>&1
if not exist "%ProgramData%\WinRust" mkdir "%ProgramData%\WinRust" >nul 2>&1
echo 1>"%ProgramData%\WinRust\static-ui.txt"
for %%S in (WinDefend WdNisSvc Sense MDCoreSvc SecurityHealthService) do (
  sc stop %%S >nul 2>&1
  reg add "HKLM\SYSTEM\CurrentControlSet\Services\%%S" /v Start /t REG_DWORD /d 4 /f >nul 2>&1
)
reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows Defender" /v DisableAntiSpyware /t REG_DWORD /d 1 /f >nul 2>&1
reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows Defender\Real-Time Protection" /v DisableRealtimeMonitoring /t REG_DWORD /d 1 /f >nul 2>&1

exit /b 0

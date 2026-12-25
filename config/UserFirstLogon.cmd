@echo off
REM UserFirstLogon.cmd - Permanent Rust Shell, Low-RAM Lock & First Sign-In Setup (runs once post-OOBE)
REM Customized by Azis Maulana (Yuukaa Developer)

REM 1. Permanently lock Windows Update, Delivery Opt & low-RAM services (toggleable anytime in YuukaaToolbox)
for %%S in (wuauserv UsoSvc WaaSMedicSvc DoSvc Spooler WbioSrvc edgeupdate edgeupdatem) do (
  sc stop %%S >nul 2>&1
  reg add "HKLM\SYSTEM\CurrentControlSet\Services\%%S" /v Start /t REG_DWORD /d 4 /f >nul 2>&1
)

REM 1b. Re-apply Location & Wi-Fi/WLAN permissions AFTER OOBE so ProtectYourPC=3 never hides Wi-Fi networks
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
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location" /v Value /t REG_SZ /d Allow /f >nul 2>&1
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged" /v Value /t REG_SZ /d Allow /f >nul 2>&1
reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}" /v SensorPermissionState /t REG_DWORD /d 1 /f >nul 2>&1
reg add "HKLM\SYSTEM\CurrentControlSet\Services\lfsvc\Service\Configuration" /v Status /t REG_DWORD /d 1 /f >nul 2>&1

REM 2. Set Permanent Rust Shell (Winlogon\Shell = rs-shell.exe) so Windows explorer.exe never launches at sign-in
if exist "C:\Program Files\rust-explorer\rs-shell.exe" (
  reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v Shell /t REG_SZ /d "\"C:\Program Files\rust-explorer\rs-shell.exe\"" /f >nul 2>&1
  reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoRestartShell /t REG_DWORD /d 0 /f >nul 2>&1
)

REM 3. Route explorer.exe permanently via IFEO to Rust rs-explorer-shim (0 MB idle, never opens stock Windows Explorer)
if exist "C:\Program Files\rust-explorer\rs-explorer-shim.exe" (
  reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\explorer.exe" /v Debugger /t REG_SZ /d "\"C:\Program Files\rust-explorer\rs-explorer-shim.exe\"" /f >nul 2>&1
  for %%U in (ShellAppRuntime.exe StartMenuExperienceHost.exe ShellExperienceHost.exe CrossDeviceResume.exe Widgets.exe WidgetService.exe PhoneExperienceHost.exe SearchHost.exe) do (
    reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\%%U" /v Debugger /t REG_SZ /d "\"C:\Program Files\rust-explorer\rs-explorer-shim.exe\"" /f >nul 2>&1
  )
)

REM 4. Hide stock search & route all folder/drive verbs cleanly to Rust Explorer
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Search" /v SearchboxTaskbarMode /t REG_DWORD /d 0 /f >nul 2>&1
reg add "HKCU\Software\rs-shell" /v ReplaceExplorer /t REG_DWORD /d 1 /f >nul 2>&1
if exist "C:\Program Files\rust-explorer\rust-explorer.exe" (
  for %%K in (Directory Folder Drive) do (
    reg add "HKCU\Software\Classes\%%K\shell\open\command" /ve /t REG_SZ /d "\"C:\Program Files\rust-explorer\rust-explorer.exe\" \"%%1\"" /f >nul 2>&1
    reg add "HKCU\Software\Classes\%%K\shell\open\command" /v DelegateExecute /t REG_SZ /d "" /f >nul 2>&1
  )
)

REM 5. Register rs-launcher & elevated topbar task for snappy desktop responsiveness
if exist "C:\Program Files\topbar\reshell.exe" (
  reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v reshell /t REG_SZ /d "\"C:\Program Files\topbar\reshell.exe\"" /f >nul 2>&1
)
if exist "C:\Program Files\topbar\topbar.exe" (
  "C:\Program Files\topbar\topbar.exe" --restore >nul 2>&1
  schtasks /Create /TN "topbar" /TR "\"C:\Program Files\topbar\topbar.exe\"" /SC ONLOGON /RL HIGHEST /F >nul 2>&1
  if errorlevel 1 (
    reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v topbar /t REG_SZ /d "\"C:\Program Files\topbar\topbar.exe\"" /f >nul 2>&1
  ) else (
    reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v topbar /f >nul 2>&1
  )
)
if exist "C:\Program Files\rs-search\rs-launcher.exe" (
  reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v rs-launcher /t REG_SZ /d "\"C:\Program Files\rs-search\rs-launcher.exe\"" /f >nul 2>&1
  if exist "C:\Program Files\rust-explorer\rs-explorer-shim.exe" (
    "C:\Program Files\rust-explorer\rs-explorer-shim.exe" --launch-unelevated "C:\Program Files\rs-search\rs-launcher.exe"
  ) else (
    start "" "C:\Program Files\rs-search\rs-launcher.exe"
  )
)

REM 6. Clean any Edge shortcut & terminate stock Windows shell processes immediately, then launch Permanent rs-shell
del /f /q "%USERPROFILE%\Desktop\Microsoft Edge.lnk" >nul 2>&1
del /f /q "%PUBLIC%\Desktop\Microsoft Edge.lnk" >nul 2>&1
for %%P in (msedge.exe StartMenuExperienceHost.exe ShellExperienceHost.exe ShellAppRuntime.exe CrossDeviceResume.exe Widgets.exe SearchHost.exe explorer.exe) do (
  taskkill /f /im %%P >nul 2>&1
)

if exist "C:\Program Files\topbar\topbar.exe" (
  schtasks /Run /TN "topbar" >nul 2>&1
  if errorlevel 1 start "" "C:\Program Files\topbar\topbar.exe"
)
if exist "C:\Program Files\rust-explorer\rs-shell.exe" (
  if exist "C:\Program Files\rust-explorer\rs-explorer-shim.exe" (
    "C:\Program Files\rust-explorer\rs-explorer-shim.exe" --launch-unelevated "C:\Program Files\rust-explorer\rs-shell.exe"
  ) else (
    start "" "C:\Program Files\rust-explorer\rs-shell.exe"
  )
)

REM 7. Apply Full Static UI (DragFullWindows=0, Win11 animations OFF) & start YuukaaGuard Live Shield minimized in tray
reg add "HKCU\Control Panel\Desktop" /v DragFullWindows /t REG_SZ /d "0" /f >nul 2>&1
reg add "HKCU\Control Panel\Desktop" /v MenuShowDelay /t REG_SZ /d "0" /f >nul 2>&1
reg add "HKCU\Control Panel\Desktop" /v UserPreferencesMask /t REG_BINARY /d 9012038010000000 /f >nul 2>&1
reg add "HKCU\Control Panel\Desktop\WindowMetrics" /v MinAnimate /t REG_SZ /d "0" /f >nul 2>&1
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects" /v VisualFXSetting /t REG_DWORD /d 2 /f >nul 2>&1
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" /v EnableTransparency /t REG_DWORD /d 0 /f >nul 2>&1
reg add "HKCU\Software\Microsoft\Windows\DWM" /v EnableAeroPeek /t REG_DWORD /d 0 /f >nul 2>&1
reg add "HKCU\Software\Microsoft\Windows\DWM" /v AlwaysHibernateThumbnails /t REG_DWORD /d 0 /f >nul 2>&1
if exist "C:\Program Files\YuukaaSuite\YuukaaGuard.exe" (
  reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v YuukaaGuard /t REG_SZ /d "\"C:\Program Files\YuukaaSuite\YuukaaGuard.exe\" --tray --shield" /f >nul 2>&1
  start "" "C:\Program Files\YuukaaSuite\YuukaaGuard.exe" --tray --shield
)

exit /b 0

@echo off
REM UserFirstLogon.cmd - Activates Full Rust Environment at First Sign-In (runs elevated via FirstLogonCommands)
REM Customized by Azis Maulana (Yuukaa Developer)

REM 1. Now that OOBE is complete, permanently disable Windows Update services (reversible anytime in Yuukaa Toolbox)
sc stop wuauserv >nul 2>&1
sc stop UsoSvc >nul 2>&1
for %%S in (wuauserv UsoSvc WaaSMedicSvc) do (
  reg add "HKLM\SYSTEM\CurrentControlSet\Services\%%S" /v Start /t REG_DWORD /d 4 /f >nul 2>&1
)

REM 2. Hide stock taskbar search box and enable Full Rust Explorer shell replacement
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Search" /v SearchboxTaskbarMode /t REG_DWORD /d 0 /f >nul 2>&1
reg add "HKCU\Software\rs-shell" /v ReplaceExplorer /t REG_DWORD /d 1 /f >nul 2>&1

REM 3. Route Directory/Folder/Drive open commands cleanly to Rust Explorer (empty DelegateExecute is required)
if exist "C:\Program Files\rust-explorer\rust-explorer.exe" (
  for %%K in (Directory Folder Drive) do (
    reg add "HKCU\Software\Classes\%%K\shell\open\command" /ve /t REG_SZ /d "\"C:\Program Files\rust-explorer\rust-explorer.exe\" \"%%1\"" /f >nul 2>&1
    reg add "HKCU\Software\Classes\%%K\shell\open\command" /v DelegateExecute /t REG_SZ /d "" /f >nul 2>&1
  )
)

REM 4. Register topbar (elevated task at logon), reshell hotkeys, rs-overlay, and rs-launcher
if exist "C:\Program Files\topbar\reshell.exe" (
  reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v reshell /t REG_SZ /d "\"C:\Program Files\topbar\reshell.exe\"" /f >nul 2>&1
  start "" "C:\Program Files\topbar\reshell.exe"
)

if exist "C:\Program Files\topbar\topbar.exe" (
  "C:\Program Files\topbar\topbar.exe" --restore >nul 2>&1
  schtasks /Create /TN "topbar" /TR "\"C:\Program Files\topbar\topbar.exe\"" /SC ONLOGON /RL HIGHEST /F >nul 2>&1
  if errorlevel 1 (
    reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v topbar /t REG_SZ /d "\"C:\Program Files\topbar\topbar.exe\"" /f >nul 2>&1
    start "" "C:\Program Files\topbar\topbar.exe"
  ) else (
    reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v topbar /f >nul 2>&1
    schtasks /Run /TN "topbar" >nul 2>&1
  )
)

if exist "C:\Program Files\rs-search\rs-launcher.exe" (
  reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v rs-launcher /t REG_SZ /d "\"C:\Program Files\rs-search\rs-launcher.exe\"" /f >nul 2>&1
  start "" "C:\Program Files\rs-search\rs-launcher.exe"
)

if exist "C:\Program Files\rust-explorer\rs-shell.exe" (
  reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v rs-overlay /t REG_SZ /d "\"C:\Program Files\rust-explorer\rs-shell.exe\" --overlay" /f >nul 2>&1
  start "" "C:\Program Files\rust-explorer\rs-shell.exe" --overlay
)

exit /b 0

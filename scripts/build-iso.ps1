param(
    [string]$Iso = "",
    [int]$Index = 0,
    [string]$Edition = "Windows 11 Pro",
    [switch]$KeepWork
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "windows-rust-iso.exe"
if (-not (Test-Path $exe)) {
    throw "windows-rust-iso.exe belum dibuild di $exe"
}

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator untuk DISM mount & offline ISO build..." -ForegroundColor Cyan
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $PSCommandPath)
    if ($Iso) { $argList += @("-Iso", "`"$Iso`"") }
    if ($Index -gt 0) { $argList += @("-Index", "$Index") }
    if ($Edition) { $argList += @("-Edition", "`"$Edition`"") }
    if ($KeepWork) { $argList += "-KeepWork" }
    Start-Process -FilePath "$PSHOME\powershell.exe" -Verb RunAs -Wait -ArgumentList $argList
    exit $LASTEXITCODE
}

$buildArgs = @("build", "--root", $root, "--edition", $Edition)
if ($Iso) { $buildArgs += @("--iso", $Iso) }
if ($Index -gt 0) { $buildArgs += @("--index", "$Index") }
if ($KeepWork) { $buildArgs += "--keep-work" }

Write-Host "[*] Menjalankan: $exe $($buildArgs -join ' ')" -ForegroundColor Cyan
& $exe @buildArgs
$code = $LASTEXITCODE
if ($code -eq 0) {
    Write-Host "[OK] Build selesai -> $(Join-Path $root 'output\Win11-Yuukaa.iso')" -ForegroundColor Green
} else {
    Write-Host "[!] Build gagal (exit $code)" -ForegroundColor Red
}
Read-Host "Tekan Enter untuk menutup"
exit $code

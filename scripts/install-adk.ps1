# Install Windows ADK Deployment Tools ONLY (provides oscdimg.exe)
# Triggers standard Windows UAC prompt if not elevated.

$ErrorActionPreference = 'Stop'

$adkPaths = @(
    "${env:ProgramFiles(x86)}\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe",
    "${env:ProgramFiles(x86)}\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\x86\Oscdimg\oscdimg.exe",
    "$env:ProgramFiles\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe"
)

foreach ($p in $adkPaths) {
    if (Test-Path $p) {
        Write-Host "[OK] oscdimg.exe sudah terpasang di: $p" -ForegroundColor Green
        exit 0
    }
}

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator untuk menginstal Windows ADK Deployment Tools..." -ForegroundColor Cyan
    $psExe = "$PSHOME\powershell.exe"
    Start-Process -FilePath $psExe -Verb RunAs -Wait -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $PSCommandPath)
    exit $LASTEXITCODE
}

Write-Host "[*] Mengunduh & menginstal Microsoft.WindowsADK (OptionId.DeploymentTools saja)..." -ForegroundColor Cyan
winget install --id Microsoft.WindowsADK --exact --accept-package-agreements --accept-source-agreements --override "/features OptionId.DeploymentTools /quiet /norestart"
if ($LASTEXITCODE -ne 0) {
    Write-Host "[!] winget gagal (kode $LASTEXITCODE). Coba tanpa /quiet agar tampilan installer ADK terlihat:" -ForegroundColor Yellow
    winget install --id Microsoft.WindowsADK --exact --accept-package-agreements --accept-source-agreements --override "/features OptionId.DeploymentTools /norestart"
}

foreach ($p in $adkPaths) {
    if (Test-Path $p) {
        Write-Host "[OK] oscdimg.exe siap dipakai di: $p" -ForegroundColor Green
        exit 0
    }
}
Write-Host "[!] oscdimg.exe belum ditemukan setelah instalasi." -ForegroundColor Red
exit 1

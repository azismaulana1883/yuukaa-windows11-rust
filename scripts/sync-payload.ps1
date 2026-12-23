param(
    [string]$WinRustRepo = "G:\winrustyuukaa",
    [string]$Tag = "v2.2.0"
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$wrDst = Join-Path $root "payload\winrust"
$ykDst = Join-Path $root "payload\yuukaa"
New-Item -ItemType Directory -Force -Path $wrDst, $ykDst | Out-Null

$wrPort = Join-Path $WinRustRepo "dist\TravelPack\WinRust-Apps-Portable-x64"
$wrCustom = Join-Path $WinRustRepo "dist\Installer\WinRust-Custom.exe"
$ykPort = Join-Path $WinRustRepo "dist\TravelPack\YuukaaSuite-Portable-x64"
$wuPort = Join-Path $WinRustRepo "dist\TravelPack\WinnYuukUI-Travel-x64"
$tbPort = Join-Path $WinRustRepo "dist\TravelPack\YuukaaToolbox-Travel-x64\YuukaaToolbox.exe"

if ((Test-Path $wrPort) -and (Test-Path $ykPort)) {
    Write-Host "[*] Syncing payload binaries from local repo: $WinRustRepo" -ForegroundColor Cyan
    Copy-Item -Force (Join-Path $wrPort "*.exe") $wrDst
    if (Test-Path $wrCustom) { Copy-Item -Force $wrCustom (Join-Path $wrDst "WinRust-Custom.exe") }
    Copy-Item -Force (Join-Path $ykPort "*.exe") $ykDst
    if (Test-Path $wuPort) { Copy-Item -Force (Join-Path $wuPort "*.exe") $ykDst }
    if (Test-Path $tbPort) { Copy-Item -Force $tbPort (Join-Path $ykDst "yuukaa-toolbox.exe") }
} else {
    Write-Host "[*] Local repo not found at $WinRustRepo - downloading assets from GitHub Release $Tag..." -ForegroundColor Cyan
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        throw "GitHub CLI (gh) is required to download release assets automatically. Install gh or place binaries manually into payload\winrust and payload\yuukaa."
    }
    $tmp = Join-Path $root "work\_dl"
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    try {
        gh release download $Tag -R azismaulana1883/yuukaawinrust-project -D $tmp --pattern "*.zip" --pattern "WinRust-Custom.exe" --clobber
        Expand-Archive -Force (Join-Path $tmp "WinRust-Apps-Portable-x64.zip") $wrDst -ErrorAction SilentlyContinue
        if (Test-Path (Join-Path $tmp "WinRust-Custom.exe")) {
            Copy-Item -Force (Join-Path $tmp "WinRust-Custom.exe") (Join-Path $wrDst "WinRust-Custom.exe")
        }
        Expand-Archive -Force (Join-Path $tmp "YuukaaSuite-Portable-x64.zip") $ykDst
        Expand-Archive -Force (Join-Path $tmp "WinnYuukUI-Travel-x64.zip") $ykDst
        $tbZip = Join-Path $tmp "YuukaaToolbox-Travel-x64.zip"
        if (Test-Path $tbZip) {
            Expand-Archive -Force $tbZip $tmp
            if (Test-Path (Join-Path $tmp "YuukaaToolbox.exe")) {
                Copy-Item -Force (Join-Path $tmp "YuukaaToolbox.exe") (Join-Path $ykDst "yuukaa-toolbox.exe")
            }
        }
    } finally {
        if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }
    }
}

Write-Host "[OK] Payloads synced. Run 'windows-rust-iso.exe check' to verify." -ForegroundColor Green

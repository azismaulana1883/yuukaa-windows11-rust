param(
    [string]$Iso = "",
    [int]$Index = 0,
    [string]$Edition = "Windows 11 Pro",
    [string]$VmName = "Win11-Rust-Test",
    [switch]$SkipVm,
    [switch]$KeepVmDisk,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator (1x untuk ADK + Build ISO + Hyper-V VM)..." -ForegroundColor Cyan
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"")
    if ($Iso) { $argList += @("-Iso", "`"$Iso`"") }
    if ($Index -gt 0) { $argList += @("-Index", "$Index") }
    if ($Edition) { $argList += @("-Edition", "`"$Edition`"") }
    if ($VmName) { $argList += @("-VmName", "`"$VmName`"") }
    if ($SkipVm) { $argList += "-SkipVm" }
    if ($KeepVmDisk) { $argList += "-KeepVmDisk" }
    if ($NoPause) { $argList += "-NoPause" }
    $p = Start-Process -FilePath "$PSHOME\powershell.exe" -Verb RunAs -Wait -PassThru -ArgumentList $argList
    exit $p.ExitCode
}

$logPath = Join-Path $root "last-run.log"
try { Start-Transcript -Path $logPath -Force | Out-Null } catch {}

try {
    Write-Host "==========================================================" -ForegroundColor Cyan
    Write-Host "  Win11-Yuukaa End-to-End ISO Builder & Hyper-V Launcher" -ForegroundColor Cyan
    Write-Host "==========================================================" -ForegroundColor Cyan

    $outIso = Join-Path $root "output\Win11-Yuukaa.iso"
    Write-Host "`n[Step 0/3] Melepas kunci VM / mount pada Win11-Yuukaa.iso lama (jika aktif)..." -ForegroundColor Yellow
    try { Dismount-DiskImage -ImagePath $outIso -ErrorAction SilentlyContinue | Out-Null } catch {}
    try {
        Get-VM -ErrorAction SilentlyContinue | ForEach-Object {
            $vm = $_
            $dvds = Get-VMDvdDrive -VM $vm -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $outIso }
            if ($dvds) {
                if ($vm.State -ne 'Off') {
                    Write-Host "      Mematikan VM '$($vm.Name)' yang sedang mengunci ISO..." -ForegroundColor Yellow
                    Stop-VM -VM $vm -TurnOff -Force
                }
                $dvds | Set-VMDvdDrive -Path $null
            }
        }
    } catch {}

    Write-Host "`n[Step 1/3] Mengecek / Menginstal Windows ADK Deployment Tools (oscdimg.exe)..." -ForegroundColor Yellow
    & (Join-Path $PSScriptRoot "install-adk.ps1")
    if ($LASTEXITCODE -ne 0) {
        throw "Gagal memasang oscdimg.exe (exit $LASTEXITCODE)."
    }

    Write-Host "`n[Step 2/3] Membangun ISO Win11-Yuukaa.iso..." -ForegroundColor Yellow
    $exe = Join-Path $root "windows-rust-iso.exe"
    $buildArgs = @("build", "--root", $root, "--edition", $Edition)
    if ($Iso) { $buildArgs += @("--iso", $Iso) }
    if ($Index -gt 0) { $buildArgs += @("--index", "$Index") }
    & $exe @buildArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Build ISO gagal (exit $LASTEXITCODE)."
    }

    if (-not $SkipVm) {
        Write-Host "`n[Step 3/3] Menyiapkan & membuka Hyper-V VM '$VmName'..." -ForegroundColor Yellow
        $vmArgs = @{ VmName = $VmName; IsoPath = $outIso; Fresh = (-not $KeepVmDisk) }
        & (Join-Path $PSScriptRoot "setup-vm.ps1") @vmArgs
    } else {
        Write-Host "`n[OK] Win11-Yuukaa.iso siap di: $outIso" -ForegroundColor Green
        if (-not $NoPause) { Read-Host "Tekan Enter untuk menutup" }
    }
} catch {
    Write-Host "`n[ERROR] $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace -ForegroundColor DarkRed
    Write-Host "Log lengkap tersimpan di: $logPath" -ForegroundColor Yellow
    try { Stop-Transcript | Out-Null } catch {}
    Read-Host "Tekan Enter untuk menutup"
    exit 1
}
try { Stop-Transcript | Out-Null } catch {}

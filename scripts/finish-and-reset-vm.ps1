param(
    [string]$VmName = "Win11-Rust-Test"
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator untuk melepas kunci ISO, menyelesaikan Step 9/9, & reset VM..." -ForegroundColor Cyan
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"", "-VmName", "`"$VmName`"")
    $p = Start-Process -FilePath "$PSHOME\powershell.exe" -Verb RunAs -Wait -PassThru -ArgumentList $argList
    exit $p.ExitCode
}

$logPath = Join-Path $root "last-finish.log"
try { Start-Transcript -Path $logPath -Force | Out-Null } catch {}

try {
    $outIso = Join-Path $root "output\Win11-Yuukaa.iso"
    Write-Host "[1/3] Mematikan VM lama '$VmName' & melepas kunci file Win11-Yuukaa.iso..." -ForegroundColor Yellow
    try { Dismount-DiskImage -ImagePath $outIso -ErrorAction SilentlyContinue | Out-Null } catch {}
    Get-VM -ErrorAction SilentlyContinue | ForEach-Object {
        $vm = $_
        $dvds = Get-VMDvdDrive -VM $vm -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $outIso }
        if ($dvds -or $vm.Name -eq $VmName) {
            if ($vm.State -ne 'Off') {
                Stop-VM -VM $vm -TurnOff -Force
            }
            if ($dvds) {
                $dvds | Set-VMDvdDrive -Path $null
            }
        }
    }

    Write-Host "`n[2/3] Menyelesaikan Step 9/9 (oscdimg -> Win11-Yuukaa.iso & hapus folder work)..." -ForegroundColor Yellow
    $exe = Join-Path $root "windows-rust-iso.exe"
    & $exe package --root $root
    if ($LASTEXITCODE -ne 0) {
        throw "Packaging ISO gagal (exit $LASTEXITCODE)."
    }

    Write-Host "`n[3/3] Reset bersih VM '$VmName' & boot ke Win11-Yuukaa.iso..." -ForegroundColor Yellow
    & (Join-Path $PSScriptRoot "setup-vm.ps1") -VmName $VmName -IsoPath $outIso -Fresh
} catch {
    Write-Host "`n[ERROR] $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace -ForegroundColor DarkRed
    Write-Host "Log lengkap tersimpan di: $logPath" -ForegroundColor Yellow
    try { Stop-Transcript | Out-Null } catch {}
    Read-Host "Tekan Enter untuk menutup"
    exit 1
}
try { Stop-Transcript | Out-Null } catch {}

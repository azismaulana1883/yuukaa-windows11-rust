param(
    [string]$VmName = "Win11-Rust-Test"
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator untuk menyalakan VM terinstal '$VmName'..." -ForegroundColor Cyan
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"", "-VmName", "`"$VmName`"")
    $p = Start-Process -FilePath "$PSHOME\powershell.exe" -Verb RunAs -Wait -PassThru -ArgumentList $argList
    exit $p.ExitCode
}

$logPath = Join-Path $root "last-start-vm.log"
try { Start-Transcript -Path $logPath -Force | Out-Null } catch {}

try {
    $vm = Get-VM -Name $VmName -ErrorAction SilentlyContinue
    if (-not $vm) {
        throw "VM '$VmName' tidak ditemukan. Jika baru pertama kali, jalankan TEST-IN-VM.bat untuk menginstal dari ISO."
    }

    if ($vm.State -eq 'Off') {
        $mem = Get-VMMemory -VMName $VmName -ErrorAction SilentlyContinue
        if ($mem -and ($mem.DynamicMemoryEnabled -or $mem.Startup -lt 8GB)) {
            Write-Host "[*] Mengunci RAM statis VM menjadi 8 GB..." -ForegroundColor Cyan
            Set-VMMemory -VMName $VmName -DynamicMemoryEnabled $false -StartupBytes 8GB
        }
        $dvd = Get-VMDvdDrive -VMName $VmName -ErrorAction SilentlyContinue
        if ($dvd) {
            Write-Host "[*] Melepas DVD installer agar langsung boot ke Windows di hard disk virtual..." -ForegroundColor Cyan
            $dvd | Set-VMDvdDrive -Path $null
        }
        $fw = Get-VMFirmware -VMName $VmName
        $bootFile = $fw.BootOrder | Where-Object { $_.BootType -eq 'File' } | Select-Object -First 1
        if ($bootFile) {
            Set-VMFirmware -VMName $VmName -FirstBootDevice $bootFile
        } else {
            $hdd = Get-VMHardDiskDrive -VMName $VmName | Select-Object -First 1
            if ($hdd) {
                Set-VMFirmware -VMName $VmName -FirstBootDevice $hdd
            }
        }
        Write-Host "[*] Menyalakan VM '$VmName' langsung ke Desktop..." -ForegroundColor Green
        Start-VM -Name $VmName
    } elseif ($vm.State -eq 'Paused') {
        Resume-VM -Name $VmName
    } elseif ($vm.State -eq 'Saved') {
        Start-VM -Name $VmName
    } else {
        Write-Host "[*] VM '$VmName' sudah menyala ($($vm.State)) - membuka jendela vmconnect.exe..." -ForegroundColor Green
    }

    Start-Process -FilePath "vmconnect.exe" -ArgumentList @("localhost", $VmName)
    try { Stop-Transcript | Out-Null } catch {}
    Read-Host "Tekan Enter untuk menutup"
} catch {
    Write-Host "`n[ERROR Start VM] $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace -ForegroundColor DarkRed
    Write-Host "Log tersimpan di: $logPath" -ForegroundColor Yellow
    try { Stop-Transcript | Out-Null } catch {}
    Read-Host "Tekan Enter untuk menutup"
    exit 1
}

param(
    [string]$VmName = "Win11-Rust-Test",
    [string]$IsoPath = "",
    [int]$MemoryGB = 8,
    [int]$CpuCount = 6,
    [int]$DiskGB = 60,
    [switch]$Fresh
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $IsoPath) {
    $IsoPath = Join-Path $root "output\Win11-Yuukaa.iso"
}

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator untuk membuat & menyalakan Hyper-V VM '$VmName'..." -ForegroundColor Cyan
    $argList = @(
        "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"",
        "-VmName", "`"$VmName`"", "-IsoPath", "`"$IsoPath`"",
        "-MemoryGB", "$MemoryGB", "-CpuCount", "$CpuCount", "-DiskGB", "$DiskGB"
    )
    if ($Fresh) { $argList += "-Fresh" }
    $p = Start-Process -FilePath "$PSHOME\powershell.exe" -Verb RunAs -Wait -PassThru -ArgumentList $argList
    exit $p.ExitCode
}

$logPath = Join-Path $root "last-vm.log"
try { Start-Transcript -Path $logPath -Force | Out-Null } catch {}

try {
    if (-not (Test-Path $IsoPath)) {
        throw "ISO tidak ditemukan di $IsoPath - jalankan scripts\build-iso.ps1 dulu."
    }

    $vmDir = Join-Path $root "vm\$VmName"
    $vhdPath = Join-Path $vmDir "$VmName.vhdx"

    $existing = Get-VM -Name $VmName -ErrorAction SilentlyContinue
    if ($existing -and $Fresh) {
        Write-Host "[*] Menghapus VM & disk virtual lama '$VmName' agar instalasi bersih tanpa numpuk..." -ForegroundColor Yellow
        if ($existing.State -ne 'Off') {
            Stop-VM -Name $VmName -TurnOff -Force
        }
        Remove-VM -Name $VmName -Force
        Start-Sleep -Milliseconds 500
        if (Test-Path $vmDir) {
            Remove-Item -Recurse -Force $vmDir -ErrorAction SilentlyContinue
        }
        $existing = $null
    }

    New-Item -ItemType Directory -Force -Path $vmDir | Out-Null

    if ($existing) {
        Write-Host "[*] VM '$VmName' sudah ada - mematikan dulu untuk boot ulang bersih..." -ForegroundColor Yellow
        if ($existing.State -ne 'Off') {
            Stop-VM -Name $VmName -TurnOff -Force
        }
        Set-VMMemory -VMName $VmName -DynamicMemoryEnabled $false -StartupBytes ($MemoryGB * 1GB)
        Set-VM -VM $existing -ProcessorCount $CpuCount -StaticMemory -MemoryStartupBytes ($MemoryGB * 1GB) -AutomaticCheckpointsEnabled:$false
        if (-not (Get-VMHardDiskDrive -VMName $VmName -ErrorAction SilentlyContinue)) {
            if (-not (Test-Path $vhdPath)) {
                New-VHD -Path $vhdPath -SizeBytes ($DiskGB * 1GB) -Dynamic | Out-Null
            }
            Add-VMHardDiskDrive -VMName $VmName -Path $vhdPath
            $switch = (Get-VMSwitch -SwitchType External -ErrorAction SilentlyContinue | Select-Object -First 1)
            if (-not $switch) { $switch = (Get-VMSwitch -Name "Default Switch" -ErrorAction SilentlyContinue) }
            if ($switch) {
                Get-VMNetworkAdapter -VMName $VmName | Connect-VMNetworkAdapter -VMSwitch $switch
            }
        }
        $dvd = Get-VMDvdDrive -VMName $VmName | Select-Object -First 1
        if ($dvd) {
            Set-VMDvdDrive -VMDvdDrive $dvd -Path $IsoPath
        } else {
            $dvd = Add-VMDvdDrive -VMName $VmName -Path $IsoPath -Passthru
        }
        Set-VMFirmware -VMName $VmName -EnableSecureBoot Off -FirstBootDevice $dvd
    } else {
        Write-Host "[*] Membuat VM Hyper-V Generation 2 '$VmName' ($MemoryGB GB Static RAM, $CpuCount vCPU, $DiskGB GB VHDX)..." -ForegroundColor Cyan
        if (Test-Path $vhdPath) { Remove-Item -Force $vhdPath }
        New-VHD -Path $vhdPath -SizeBytes ($DiskGB * 1GB) -Dynamic | Out-Null
        $vm = New-VM -Name $VmName -MemoryStartupBytes ($MemoryGB * 1GB) -Generation 2 -Path (Join-Path $root "vm")
        Set-VM -VM $vm -ProcessorCount $CpuCount -StaticMemory -MemoryStartupBytes ($MemoryGB * 1GB) -AutomaticCheckpointsEnabled:$false
        Set-VMMemory -VMName $VmName -DynamicMemoryEnabled $false -StartupBytes ($MemoryGB * 1GB)
        Add-VMHardDiskDrive -VM $vm -Path $vhdPath
        $dvd = Add-VMDvdDrive -VM $vm -Path $IsoPath -Passthru
        Set-VMFirmware -VM $vm -EnableSecureBoot Off -FirstBootDevice $dvd
        $switch = (Get-VMSwitch -SwitchType External -ErrorAction SilentlyContinue | Select-Object -First 1)
        if (-not $switch) { $switch = (Get-VMSwitch -Name "Default Switch" -ErrorAction SilentlyContinue) }
        if ($switch) {
            Get-VMNetworkAdapter -VM $vm | Connect-VMNetworkAdapter -VMSwitch $switch
        }
    }

    Write-Host "[*] Membuka vmconnect.exe dan menyalakan VM..." -ForegroundColor Cyan
    Start-Process -FilePath "vmconnect.exe" -ArgumentList @("localhost", $VmName)
    Start-Sleep -Milliseconds 600
    Start-VM -Name $VmName

    Write-Host "[*] Mengirim tombol Space otomatis ke firmware UEFI agar melewati 'Press any key'..." -ForegroundColor Cyan
    $sent = 0
    for ($i = 0; $i -lt 14; $i++) {
        try {
            $cs = Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_ComputerSystem -Filter "ElementName='$VmName'" -ErrorAction Stop
            $kbd = Get-CimAssociatedInstance -InputObject $cs -ResultClassName Msvm_Keyboard -ErrorAction Stop
            if ($kbd) {
                $null = Invoke-CimMethod -InputObject $kbd -MethodName TypeKey -Arguments @{ KeyCode = [uint32]32 } -ErrorAction SilentlyContinue
                $sent++
            }
        } catch {}
        Start-Sleep -Milliseconds 450
    }

    Write-Host "[OK] VM '$VmName' berjalan (auto-Space terkirim $sent kali)! Cek jendela vmconnect.exe." -ForegroundColor Green
    try { Stop-Transcript | Out-Null } catch {}
    Read-Host "Tekan Enter untuk menutup"
} catch {
    Write-Host "`n[ERROR Hyper-V VM] $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace -ForegroundColor DarkRed
    Write-Host "Log VM tersimpan di: $logPath" -ForegroundColor Yellow
    try { Stop-Transcript | Out-Null } catch {}
    Read-Host "Tekan Enter untuk menutup"
    exit 1
}

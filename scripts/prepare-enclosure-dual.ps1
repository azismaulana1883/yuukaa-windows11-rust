param(
    [string]$IsoPath = "G:\windows-rust-iso\output\Win11-Yuukaa.iso",
    [int]$BootPartGB = 30,
    [int]$ChunkMB = 4,
    [int]$ChunkSleepMs = 120,
    [int]$FlushEveryMB = 256,
    [int]$FlushRestMs = 1500,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "[*] Meminta UAC Administrator 1x untuk shrink aman partisi SSD USB & salin ISO (H:\Megaxus tetap aman)..." -ForegroundColor Cyan
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"", "-IsoPath", "`"$IsoPath`"", "-BootPartGB", "$BootPartGB")
    if ($NoPause) { $argList += "-NoPause" }
    $p = Start-Process -FilePath "$PSHOME\powershell.exe" -Verb RunAs -Wait -PassThru -ArgumentList $argList
    exit $p.ExitCode
}

$logPath = Join-Path $root "last-enclosure.log"
try { Start-Transcript -Path $logPath -Force | Out-Null } catch {}

function Get-CoolSha256([string]$Path, [int]$SleepEveryMB = 32, [int]$SleepMs = 10) {
    $sha = [System.Security.Cryptography.IncrementalHash]::CreateHash([System.Security.Cryptography.HashAlgorithmName]::SHA256)
    $buf = New-Object byte[] (4MB)
    $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)
    try {
        $readTotal = 0L
        $nextSleep = [int64]$SleepEveryMB * 1MB
        while (($n = $fs.Read($buf, 0, $buf.Length)) -gt 0) {
            $sha.AppendData($buf, 0, $n)
            $readTotal += $n
            if ($SleepMs -gt 0 -and $readTotal -ge $nextSleep) {
                Start-Sleep -Milliseconds $SleepMs
                $nextSleep = $readTotal + ([int64]$SleepEveryMB * 1MB)
            }
        }
        return ([BitConverter]::ToString($sha.GetHashAndReset())).Replace("-", "")
    } finally {
        $fs.Dispose()
        $sha.Dispose()
    }
}

function Copy-FileCool([string]$Src, [string]$Dst, [string]$Label, [int]$ChunkSizeMB, [int]$PerChunkMs, [int]$BurstMB, [int]$RestMs) {
    $dir = Split-Path -Parent $Dst
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    if (Test-Path $Dst) {
        Set-ItemProperty -Path $Dst -Name IsReadOnly -Value $false -ErrorAction SilentlyContinue
        Remove-Item -Force $Dst
    }
    $total = [int64](Get-Item $Src).Length
    $buf = New-Object byte[] ($ChunkSizeMB * 1MB)
    $burstBytes = [int64]$BurstMB * 1MB
    $sinceFlush = 0L
    $copied = 0L
    $sw = [System.Diagnostics.Stopwatch]::StartNew()

    $inFs = [System.IO.File]::Open($Src, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)
    $outFs = [System.IO.File]::Open($Dst, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
    try {
        while (($n = $inFs.Read($buf, 0, $buf.Length)) -gt 0) {
            $outFs.Write($buf, 0, $n)
            $copied += $n
            $sinceFlush += $n
            if ($PerChunkMs -gt 0) { Start-Sleep -Milliseconds $PerChunkMs }
            if ($sinceFlush -ge $burstBytes) {
                $outFs.Flush()
                $sinceFlush = 0L
                $pct = [math]::Round(($copied * 100.0) / $total, 1)
                $mbps = [math]::Round(($copied / 1MB) / [math]::Max($sw.Elapsed.TotalSeconds, 0.1), 1)
                Write-Host ("    {0}: {1,5:N1}% ({2:N0}/{3:N0} MB @ {4:N1} MB/s) - cooling pause..." -f $Label, $pct, ($copied / 1MB), ($total / 1MB), $mbps)
                Start-Sleep -Milliseconds $RestMs
            }
        }
        $outFs.Flush()
    } finally {
        $outFs.Dispose()
        $inFs.Dispose()
    }
    $sw.Stop()
    Write-Host ("    {0} selesai ditulis dalam {1:N1} detik (rata-rata {2:N1} MB/s)." -f $Label, $sw.Elapsed.TotalSeconds, (($total / 1MB) / [math]::Max($sw.Elapsed.TotalSeconds, 0.1))) -ForegroundColor Green
}

try {
    if (-not (Test-Path $IsoPath)) { throw "ISO tidak ditemukan: $IsoPath" }

    Write-Host "===================================================================" -ForegroundColor Cyan
    Write-Host "  Win11-Yuukaa Safe Non-Destructive USB Enclosure Setup" -ForegroundColor Cyan
    Write-Host "===================================================================" -ForegroundColor Cyan

    $usbDisks = @(Get-Disk | Where-Object { $_.BusType -eq 'USB' -and -not $_.IsSystem -and -not $_.IsBoot })
    if ($usbDisks.Count -ne 1) {
        throw "Harus ada tepat 1 disk USB non-sistem yang tercolok (ditemukan: $($usbDisks.Count))."
    }
    $disk = $usbDisks[0]
    $dn = $disk.Number
    Write-Host "[1/5] USB Enclosure terdeteksi: Disk $dn - $($disk.FriendlyName) ($([math]::Round($disk.Size/1GB,2)) GB, $($disk.PartitionStyle))" -ForegroundColor Green

    $parts = @(Get-Partition -DiskNumber $dn | Sort-Object PartitionNumber)
    $bootPart = $null
    $dataPart = $null

    foreach ($p in $parts) {
        $v = Get-Volume -Partition $p -ErrorAction SilentlyContinue
        if ($v -and $v.FileSystem -eq 'FAT32' -and $p.Size -ge 10GB) {
            $bootPart = $p
        } elseif ($v -and $v.FileSystem -eq 'NTFS' -and $p.Size -ge 20GB) {
            $dataPart = $p
        }
    }

    if (-not $bootPart) {
        if (-not $dataPart) {
            throw "Struktur partisi pada Disk $dn tidak terduga (tidak ada partisi NTFS Data >= 20 GB)."
        }
        $dataLetter = $dataPart.DriveLetter
        if (-not $dataLetter) { throw "Partisi data NTFS pada Disk $dn belum punya huruf drive." }
        Write-Host "[2/5] Menjaga isi data di ${dataLetter}:\ (termasuk folder Megaxus) dan menyiapkan partisi FAT32 $BootPartGB GB..." -ForegroundColor Yellow

        # Remove only leftover <= 64 MB RUFUS_BOOT helper partition if present
        foreach ($p in $parts) {
            if ($p.PartitionNumber -eq $dataPart.PartitionNumber) { continue }
            $v = Get-Volume -Partition $p -ErrorAction SilentlyContinue
            if ($p.Size -le 64MB -and (-not $v -or $v.FileSystemLabel -eq 'RUFUS_BOOT')) {
                Write-Host "    Menghapus partisi sisa Rufus kecil (Part $($p.PartitionNumber), $([math]::Round($p.Size/1MB,2)) MB)..." -ForegroundColor DarkGray
                Remove-Partition -DiskNumber $dn -PartitionNumber $p.PartitionNumber -Confirm:$false
            }
        }

        # Relabel data drive cleanly so Windows Setup clearly distinguishes Data vs WIN11_YUUKAA Boot
        $volData = Get-Volume -DriveLetter $dataLetter
        if ($volData.FileSystemLabel -ne 'YUUKAA_DATA') {
            Set-Volume -DriveLetter $dataLetter -NewFileSystemLabel 'YUUKAA_DATA'
            Write-Host "    Label ${dataLetter}:\ diubah ke 'YUUKAA_DATA'." -ForegroundColor DarkGray
        }

        $sup = Get-PartitionSupportedSize -DiskNumber $dn -PartitionNumber $dataPart.PartitionNumber
        $wantBytes = [int64]$BootPartGB * 1GB
        $targetDataSize = $dataPart.Size - $wantBytes
        if ($targetDataSize -lt $sup.SizeMin) {
            throw "Ruang kosong di ${dataLetter}:\ tidak cukup untuk shrink $BootPartGB GB (SizeMin=$([math]::Round($sup.SizeMin/1GB,2)) GB)."
        }
        Write-Host "    Melakukan shrink ${dataLetter}:\ dari $([math]::Round($dataPart.Size/1GB,2)) GB -> $([math]::Round($targetDataSize/1GB,2)) GB (NON-DESTRUCTIVE)..." -ForegroundColor Yellow
        Resize-Partition -DiskNumber $dn -PartitionNumber $dataPart.PartitionNumber -Size $targetDataSize

        Write-Host "    Membuat partisi FAT32 baru ('WIN11_YUUKAA')..." -ForegroundColor Yellow
        $bootPart = New-Partition -DiskNumber $dn -UseMaximumSize -AssignDriveLetter
        Start-Sleep -Seconds 2
        $bootPart = Get-Partition -DiskNumber $dn -PartitionNumber $bootPart.PartitionNumber
        if (-not $bootPart.DriveLetter) {
            $bootPart | Add-PartitionAccessPath -AssignDriveLetter
            Start-Sleep -Seconds 1
            $bootPart = Get-Partition -DiskNumber $dn -PartitionNumber $bootPart.PartitionNumber
        }
        $null = Format-Volume -DriveLetter $bootPart.DriveLetter -FileSystem FAT32 -NewFileSystemLabel 'WIN11_YUUKAA' -Confirm:$false
    } else {
        Write-Host "[2/5] Partisi FAT32 boot sudah ada (Part $($bootPart.PartitionNumber), Drive $($bootPart.DriveLetter):) — mode resume/verify aman!" -ForegroundColor Green
        if (-not $bootPart.DriveLetter) {
            $bootPart | Add-PartitionAccessPath -AssignDriveLetter
            Start-Sleep -Seconds 1
            $bootPart = Get-Partition -DiskNumber $dn -PartitionNumber $bootPart.PartitionNumber
        }
    }

    $bootLetter = $bootPart.DriveLetter
    if (-not $bootLetter) { throw "Gagal mendapatkan huruf drive untuk partisi FAT32 WIN11_YUUKAA." }
    $dstRoot = "${bootLetter}:\"
    Write-Host "    Partisi Boot siap di ${dstRoot} (FAT32, $([math]::Round($bootPart.Size/1GB,2)) GB)" -ForegroundColor Green

    Write-Host "[3/5] Mounting $IsoPath (read-only)..." -ForegroundColor Yellow
    $img = Mount-DiskImage -ImagePath $IsoPath -PassThru
    try {
        Start-Sleep -Milliseconds 500
        $isoLetter = ($img | Get-Volume).DriveLetter
        if (-not $isoLetter) { throw "Gagal mendapatkan huruf drive ISO." }
        $srcRoot = "${isoLetter}:\"

        $oversized = @(Get-ChildItem $srcRoot -Recurse -File | Where-Object { $_.Length -gt 4294967295 })
        if ($oversized.Count -gt 0) {
            throw "File melebihi batas 4 GiB FAT32: $($oversized[0].FullName)"
        }

        Write-Host "[4/5] Menyalin file boot/setup dengan robocopy /IPG:10 (kecuali chunk install*.swm)..." -ForegroundColor Yellow
        & robocopy $srcRoot $dstRoot /E /XF "install*.swm" "install.esd" "install.wim" /R:3 /W:5 /IPG:10 /NP /NDL /NFL
        if ($LASTEXITCODE -ge 8) { throw "Robocopy gagal dengan exit code $LASTEXITCODE" }

        $swmFiles = @(Get-ChildItem (Join-Path $srcRoot "sources") -Filter "install*.swm" | Sort-Object Name)
        if ($swmFiles.Count -eq 0) { throw "Tidak ditemukan sources\install*.swm di dalam ISO!" }

        foreach ($sf in $swmFiles) {
            $dstSwm = Join-Path (Join-Path $dstRoot "sources") $sf.Name
            Write-Host "    Memeriksa / menyalin sources\$($sf.Name) ($([math]::Round($sf.Length/1MB,1)) MB)..." -ForegroundColor Cyan
            $srcHash = Get-CoolSha256 $sf.FullName 128 0
            $needWrite = $true
            if ((Test-Path $dstSwm) -and ((Get-Item $dstSwm).Length -eq $sf.Length)) {
                $dstHash = Get-CoolSha256 $dstSwm 32 15
                if ($dstHash -eq $srcHash) {
                    Write-Host "    [OK] sources\$($sf.Name) sudah 100% cocok (SHA-256 identical)." -ForegroundColor Green
                    $needWrite = $false
                }
            }
            if ($needWrite) {
                Copy-FileCool $sf.FullName $dstSwm "sources\$($sf.Name)" $ChunkMB $ChunkSleepMs $FlushEveryMB $FlushRestMs
                Start-Sleep -Seconds 2
                $verHash = Get-CoolSha256 $dstSwm 32 15
                if ($verHash -ne $srcHash) {
                    throw "Verifikasi SHA-256 GAGAL pada $($sf.Name)! ISO=$srcHash vs USB=$verHash"
                }
                Write-Host "    [OK] SHA-256 Verified: $verHash" -ForegroundColor Green
            }
        }

        Write-Host "[5/5] Verifikasi akhir kelengkapan boot + keamanan H:\Megaxus..." -ForegroundColor Yellow
        foreach ($req in @("autounattend.xml", "bootmgr.efi", "efi\boot\bootx64.efi", "sources\boot.wim", "sources\install.swm")) {
            if (-not (Test-Path (Join-Path $dstRoot $req))) {
                throw "File boot wajib hilang di ${dstRoot}: $req"
            }
        }
        $isoCnt = (Get-ChildItem $srcRoot -Recurse -File).Count
        $usbCnt = 0
        foreach ($it in (Get-ChildItem $dstRoot -Force | Where-Object { $_.Name -notin @('$RECYCLE.BIN', 'System Volume Information') })) {
            if ($it.PSIsContainer) {
                $usbCnt += (Get-ChildItem $it.FullName -Recurse -File -Force -ErrorAction SilentlyContinue).Count
            } else {
                $usbCnt++
            }
        }
        Write-Host "    Jumlah file di ${dstRoot}: $usbCnt (ISO: $isoCnt)" -ForegroundColor Cyan
        if ($usbCnt -lt $isoCnt) { throw "Jumlah file di ${dstRoot} kurang dari ISO ($usbCnt < $isoCnt)" }

        if ($dataPart) {
            $dl = (Get-Partition -DiskNumber $dn -PartitionNumber $dataPart.PartitionNumber).DriveLetter
            Write-Host "    Cek data game di ${dl}:\ -> exists Megaxus: $(Test-Path "${dl}:\Megaxus")" -ForegroundColor Cyan
        }
        Write-Host "`n[DONE] SSD Enclosure SIAP! Partisi Data (Megaxus) aman & Partisi Boot (${dstRoot}) terverifikasi SHA-256!" -ForegroundColor Green
    } finally {
        Dismount-DiskImage -ImagePath $IsoPath -ErrorAction SilentlyContinue | Out-Null
    }
    if (-not $NoPause) { Read-Host "Tekan Enter untuk menutup" }
} catch {
    Write-Host "`n[ERROR] $($_.Exception.Message)" -ForegroundColor Red
    Write-Host "Log: $logPath" -ForegroundColor Yellow
    try { Stop-Transcript | Out-Null } catch {}
    if (-not $NoPause) { Read-Host "Tekan Enter untuk menutup" }
    exit 1
}
try { Stop-Transcript | Out-Null } catch {}

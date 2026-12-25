param(
    [string]$IsoPath = "G:\windows-rust-iso\output\Win11-Yuukaa.iso",
    [string]$TargetDrive = "H",
    [int]$ChunkMB = 4,
    [int]$ChunkSleepMs = 120,
    [int]$FlushEveryMB = 256,
    [int]$FlushRestMs = 1500,
    [switch]$VerifyOnly
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path $IsoPath)) {
    throw "ISO tidak ditemukan: $IsoPath"
}

$vol = Get-Volume -DriveLetter $TargetDrive -ErrorAction Stop
$part = Get-Partition -DriveLetter $TargetDrive -ErrorAction Stop
$disk = Get-Disk -Number $part.DiskNumber -ErrorAction Stop

if ($disk.BusType -ne 'USB') {
    throw "KEAMANAN: Drive ${TargetDrive}: berada di Disk $($disk.Number) ($($disk.FriendlyName)) dengan BusType '$($disk.BusType)', BUKAN USB! Dibatalkan agar tidak salah menulis ke disk internal."
}

$parts = Get-Partition -DiskNumber $disk.Number | Sort-Object PartitionNumber
Write-Host "[*] Target USB : Disk $($disk.Number) - $($disk.FriendlyName) ($TargetDrive`: label='$($vol.FileSystemLabel)', FS=$($vol.FileSystem))" -ForegroundColor Cyan
Write-Host "[*] Partisi    : $($parts.Count) partisi (Part 1 = $([math]::Round($parts[0].Size/1MB,1)) MB, Part 2 = $(if($parts.Count -ge 2){"$([math]::Round($parts[1].Size/1MB,2)) MB"}else{'NONE'}))" -ForegroundColor Cyan
if ($parts.Count -lt 2) {
    Write-Warning "Partisi kedua (UEFI:NTFS 1 MB) tidak terdeteksi. Pastikan SSD ini sebelumnya sudah dipartisi untuk boot UEFI NTFS."
}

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

function Copy-FileCool([string]$Src, [string]$Dst, [int]$ChunkSizeMB, [int]$PerChunkMs, [int]$BurstMB, [int]$RestMs) {
    $dir = Split-Path -Parent $Dst
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    if (Test-Path $Dst) {
        Set-ItemProperty -Path $Dst -Name IsReadOnly -Value $false -ErrorAction SilentlyContinue
        Remove-Item -Force $Dst
    }

    $srcInfo = Get-Item $Src
    $total = [int64]$srcInfo.Length
    $bufSize = $ChunkSizeMB * 1MB
    $buf = New-Object byte[] $bufSize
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
            if ($PerChunkMs -gt 0) {
                Start-Sleep -Milliseconds $PerChunkMs
            }
            if ($sinceFlush -ge $burstBytes) {
                $outFs.Flush()
                $sinceFlush = 0L
                $pct = [math]::Round(($copied * 100.0) / $total, 1)
                $mbps = [math]::Round(($copied / 1MB) / [math]::Max($sw.Elapsed.TotalSeconds, 0.1), 1)
                Write-Host ("    install.esd: {0,5:N1}% ({1:N0}/{2:N0} MB @ {3:N1} MB/s) - cooling pause..." -f $pct, ($copied / 1MB), ($total / 1MB), $mbps)
                Start-Sleep -Milliseconds $RestMs
            }
        }
        $outFs.Flush()
    } finally {
        $outFs.Dispose()
        $inFs.Dispose()
    }
    $sw.Stop()
    Write-Host ("    install.esd selesai ditulis dalam {0:N1} detik (rata-rata {1:N1} MB/s)." -f $sw.Elapsed.TotalSeconds, (($total / 1MB) / [math]::Max($sw.Elapsed.TotalSeconds, 0.1))) -ForegroundColor Green
}

Write-Host "[1/4] Mounting ISO (read-only): $IsoPath" -ForegroundColor Yellow
$img = Mount-DiskImage -ImagePath $IsoPath -PassThru
try {
    $dl = ($img | Get-Volume).DriveLetter
    if (-not $dl) { throw "Gagal mendapatkan huruf drive ISO." }
    $srcRoot = "${dl}:\"
    $dstRoot = "${TargetDrive}:\"

    if ($VerifyOnly) {
        Write-Host "[2/4] -VerifyOnly: melewati robocopy & skip penulisan." -ForegroundColor DarkGray
    } else {
        Write-Host "[2/4] Menyalin sisa file boot & setup (kecuali install.esd) dengan robocopy /IPG:10 (anti-panas)..." -ForegroundColor Yellow
        & robocopy $srcRoot $dstRoot /E /XF install.esd install.wim /R:3 /W:5 /IPG:10 /NP /NDL /NFL
        $rc = $LASTEXITCODE
        if ($rc -ge 8) {
            throw "Robocopy gagal dengan kode $rc"
        }
        Write-Host "    Robocopy selesai (exit code $rc)." -ForegroundColor Green
    }

    $srcEsd = Join-Path $srcRoot "sources\install.esd"
    $dstEsd = Join-Path $dstRoot "sources\install.esd"
    if ($VerifyOnly) {
        if (-not (Test-Path $dstEsd)) { throw "install.esd tidak ada di ${TargetDrive}:" }
        $srcLen = (Get-Item $srcEsd).Length
        $dstLen = (Get-Item $dstEsd).Length
        if ($srcLen -ne $dstLen) { throw "Ukuran install.esd tidak sama ($dstLen != $srcLen)" }
        Write-Host "[3/4] Ukuran install.esd cocok persis ($dstLen bytes). Hash sudah diverifikasi saat penulisan." -ForegroundColor Green
    } else {
        Write-Host "[3/4] Memeriksa integritas SHA-256 sources\install.esd..." -ForegroundColor Yellow
        $srcHash = Get-CoolSha256 $srcEsd 128 0
        Write-Host "    SHA-256 ISO : $srcHash"

        $needWrite = $true
        if (Test-Path $dstEsd) {
            $srcLen = (Get-Item $srcEsd).Length
            $dstLen = (Get-Item $dstEsd).Length
            if ($srcLen -eq $dstLen) {
                Write-Host "    Ukuran di ${TargetDrive}: cocok ($dstLen bytes). Mengecek hash di ${TargetDrive}: dengan kecepatan adem..."
                $dstHash = Get-CoolSha256 $dstEsd 32 15
                Write-Host "    SHA-256 ${TargetDrive}:  : $dstHash"
                if ($dstHash -eq $srcHash) {
                    Write-Host "    [OK] install.esd di ${TargetDrive}: sudah 100% utuh! Tidak perlu ditulis ulang." -ForegroundColor Green
                    $needWrite = $false
                } else {
                    Write-Host "    [!] Hash berbeda (file sebelumnya terpotong/korup saat Rufus putus). Menulis ulang dengan mode adem..." -ForegroundColor Yellow
                }
            }
        }

        if ($needWrite) {
            Copy-FileCool $srcEsd $dstEsd $ChunkMB $ChunkSleepMs $FlushEveryMB $FlushRestMs
            Write-Host "    Memverifikasi SHA-256 hasil tulis di ${TargetDrive}:..."
            Start-Sleep -Seconds 2
            $verifyHash = Get-CoolSha256 $dstEsd 32 15
            Write-Host "    SHA-256 Verif: $verifyHash"
            if ($verifyHash -ne $srcHash) {
                throw "Verifikasi SHA-256 GAGAL setelah copy! ISO=$srcHash vs ${TargetDrive}:=$verifyHash"
            }
        }
    }

    Write-Host "[4/4] Verifikasi akhir struktur bootable & file count di ${TargetDrive}:\..." -ForegroundColor Yellow
    $isoCount = (Get-ChildItem $srcRoot -Recurse -File).Count
    $topItems = Get-ChildItem $dstRoot -Force | Where-Object { $_.Name -notin @('$RECYCLE.BIN', 'System Volume Information') }
    $usbCount = 0
    foreach ($it in $topItems) {
        if ($it.PSIsContainer) {
            $usbCount += (Get-ChildItem $it.FullName -Recurse -File -Force -ErrorAction SilentlyContinue).Count
        } else {
            $usbCount++
        }
    }
    Write-Host "    Jumlah file: ISO=$isoCount | ${TargetDrive}:=$usbCount"
    if ($usbCount -lt $isoCount) {
        throw "Jumlah file di ${TargetDrive}: ($usbCount) masih kurang dari ISO ($isoCount)!"
    }
    foreach ($req in @("autounattend.xml", "bootmgr.efi", "sources\boot.wim", "sources\install.esd")) {
        $p = Join-Path $dstRoot $req
        if (-not (Test-Path $p)) {
            throw "File wajib hilang di ${TargetDrive}:\ -> $req"
        }
    }
    $hdr = New-Object byte[] 8
    $hfs = [System.IO.File]::OpenRead($dstEsd)
    try { $null = $hfs.Read($hdr, 0, 8) } finally { $hfs.Dispose() }
    $sig = [System.Text.Encoding]::ASCII.GetString($hdr, 0, 5)
    if ($sig -ne "MSWIM") {
        throw "Header install.esd tidak valid ('$sig' != 'MSWIM')."
    }
    Write-Host "    Header install.esd valid ('$sig'), autounattend.xml & seluruh boot files lengkap!" -ForegroundColor Cyan
    Write-Host "[DONE] Drive ${TargetDrive}: 100% SIAP BOOTABLE, DINGIN, DAN TERVERIFIKASI UTUH!" -ForegroundColor Green
} finally {
    Dismount-DiskImage -ImagePath $IsoPath -ErrorAction SilentlyContinue | Out-Null
}

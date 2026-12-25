# Writes the Cartridge Shelf card image to the SD card in the reader and verifies every 4 MB block by
# reading the disk back with Windows' cache bypassed (a sector-aligned unbuffered read through the
# Windows API; this reader corrupts about one block in 4000). If any block differs, the whole image is
# written again (up to 4 writes). Then the GAMES partition (exFAT) 8 GB after the start of STORAGE,
# the card layout, and sgdb.txt on CARTRIDGE. Run as administrator:
#   Start-Process powershell -Verb RunAs -ArgumentList '-ExecutionPolicy Bypass -File flash-verify.ps1 -Disk 4'
# -SkipWrite: the image is already on the card; verify first, write only if it differs.
param([int]$Disk = 4, [string]$Image = "D:\claude_projectes\rg40xxv-image\cartridge-shelf-rg40xxv.img", [string]$SgdbKey = "D:\claude_projectes\cartridge-rg40xxv\console-sim\data\sgdb-key.txt", [int]$MinGB = 15, [int]$MaxGB = 300, [switch]$SkipWrite)
$ErrorActionPreference = 'Stop'
$log = "D:\claude_projectes\rg40xxv-image\flash-verify.log"
function Say($m) { $line = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $line; Add-Content -Path $log -Value $line }
Set-Content -Path $log -Value ''
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class RawDisk {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr sec, uint disp, uint flags, IntPtr tmpl);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadFile(IntPtr h, IntPtr buf, uint n, out uint read, IntPtr ov);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool SetFilePointerEx(IntPtr h, long dist, out long np, uint method);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr VirtualAlloc(IntPtr addr, UIntPtr size, uint type, uint prot);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool VirtualFree(IntPtr addr, UIntPtr size, uint type);
  static IntPtr h = IntPtr.Zero; static IntPtr buf = IntPtr.Zero; static int bufSize = 0;
  public static void Open(string path, int blockSize) {
    h = CreateFileW(path, 0x80000000, 3, IntPtr.Zero, 3, 0x20000000, IntPtr.Zero);
    if (h == new IntPtr(-1)) throw new Exception("open failed, error " + Marshal.GetLastWin32Error());
    buf = VirtualAlloc(IntPtr.Zero, (UIntPtr)blockSize, 0x3000, 4); bufSize = blockSize;
  }
  public static byte[] Read(long offset, int n) {
    long np; if (!SetFilePointerEx(h, offset, out np, 0)) throw new Exception("seek failed, error " + Marshal.GetLastWin32Error());
    uint got; if (!ReadFile(h, buf, (uint)n, out got, IntPtr.Zero)) throw new Exception("read failed, error " + Marshal.GetLastWin32Error());
    byte[] r = new byte[got]; Marshal.Copy(buf, r, 0, (int)got); return r;
  }
  public static void Close() { if (h != IntPtr.Zero) CloseHandle(h); if (buf != IntPtr.Zero) VirtualFree(buf, UIntPtr.Zero, 0x8000); h = IntPtr.Zero; buf = IntPtr.Zero; }
}
"@
try {
    $d = Get-Disk -Number $Disk
    Say "disk $Disk is '$($d.FriendlyName)' on $($d.BusType), $([math]::Round($d.Size/1GB,1)) GB"
    if ($d.BusType -ne 'USB') { throw "disk $Disk is not on USB; refusing" }
    if ($d.Size -lt ($MinGB * 1GB) -or $d.Size -gt ($MaxGB * 1GB)) { throw "disk $Disk is $([math]::Round($d.Size/1GB,1)) GB, outside $MinGB..$MaxGB GB; refusing" }
    if ($d.IsBoot -or $d.IsSystem) { throw "disk $Disk is the system disk; refusing" }
    if (-not (Test-Path $Image)) { throw "image not found: $Image" }
    $size = (Get-Item $Image).Length
    Say "image $Image, $([math]::Round($size/1MB)) MB"
    $BS = 4MB
    $blocks = [int][math]::Ceiling($size / $BS)
    $src = [System.IO.File]::OpenRead($Image)
    $buf = New-Object byte[] $BS
    function Read-Block($i) { $src.Seek([long]$i * $BS, 'Begin') | Out-Null; $n = $src.Read($buf, 0, $BS); if ($n % 512 -ne 0) { [Array]::Clear($buf, $n, $BS - $n); $n = [int]([math]::Ceiling($n / 512) * 512) }; return $n }
    function Write-Image {
        Say "removing the card's partitions"
        Set-Disk -Number $Disk -IsReadOnly $false
        Clear-Disk -Number $Disk -RemoveData -RemoveOEM -Confirm:$false
        Start-Sleep -Seconds 2
        Say "writing $blocks blocks of 4 MB"
        $dst = New-Object System.IO.FileStream("\\.\PhysicalDrive$Disk", [System.IO.FileMode]::Open, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite, 1)
        for ($i = 0; $i -lt $blocks; $i++) { $n = Read-Block $i; $dst.Seek([long]$i * $BS, 'Begin') | Out-Null; $dst.Write($buf, 0, $n); if ($i % 128 -eq 0) { Say "  $($i * 4) MB" } }
        $dst.Flush($true); $dst.Dispose()
        Start-Sleep -Seconds 3
    }
    function Verify-Image {
        [RawDisk]::Open("\\.\PhysicalDrive$Disk", $BS)
        $bad = New-Object System.Collections.Generic.List[int]
        for ($i = 0; $i -lt $blocks; $i++) {
            $n = Read-Block $i
            $rb = [RawDisk]::Read([long]$i * $BS, $n)
            $same = $false
            if ($rb.Length -eq $n) { if ($n -eq $BS) { $same = [System.Linq.Enumerable]::SequenceEqual([byte[]]$buf, [byte[]]$rb) } else { $same = $true; for ($k = 0; $k -lt $n; $k++) { if ($buf[$k] -ne $rb[$k]) { $same = $false; break } } } }
            if (-not $same) { $bad.Add($i) }
        }
        [RawDisk]::Close()
        return $bad
    }
    $writes = 0
    if (-not $SkipWrite) { Write-Image; $writes++ }
    while ($true) {
        $bad = Verify-Image
        Say "verify: $($bad.Count) of $blocks blocks differ from the image"
        if ($bad.Count -eq 0) { break }
        Say ("  bad blocks: " + (($bad | Select-Object -First 16) -join ', '))
        if ($writes -ge 4) { throw "the card still reads back different after $writes writes" }
        Write-Image; $writes++
    }
    $src.Dispose()
    Say "VERIFIED: the whole image reads back identical from the card (unbuffered)"
    Update-Disk -Number $Disk
    Update-HostStorageCache -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
    $parts = Get-Partition -DiskNumber $Disk | Sort-Object PartitionNumber
    foreach ($p in $parts) { Say "  partition $($p.PartitionNumber): offset $([math]::Round($p.Offset/1MB)) MB, size $([math]::Round($p.Size/1MB)) MB, type $($p.MbrType)" }
    $p2 = $parts | Where-Object PartitionNumber -eq 2
    if (-not $p2) { throw "the image's second partition is missing after the write" }
    if ($parts | Where-Object PartitionNumber -eq 3) { Say "GAMES partition already there" } else {
        $gamesOffset = $p2.Offset + 8GB
        if ($gamesOffset + 1GB -gt $d.Size) { throw "no room for a GAMES partition on a card this size" }
        Say "making the GAMES partition at $([math]::Round($gamesOffset/1MB)) MB"
        $gp = New-Partition -DiskNumber $Disk -Offset $gamesOffset -UseMaximumSize -MbrType IFS -AssignDriveLetter
        Start-Sleep -Seconds 2
        $vol = Format-Volume -Partition $gp -FileSystem exFAT -NewFileSystemLabel GAMES -Confirm:$false
    }
    $letter = (Get-Partition -DiskNumber $Disk -PartitionNumber 3).DriveLetter
    Say "GAMES is $($letter): $([math]::Round((Get-Partition -DiskNumber $Disk -PartitionNumber 3).Size/1GB,1)) GB exFAT"
    foreach ($f in 'gb','gbc','gba','nes','snes','md','n64','nds','psx','segacd','pcecd','neogeo','arcade','psp','dreamcast') { New-Item -ItemType Directory -Path "${letter}:\roms\$f" -Force | Out-Null }
    foreach ($f in 'bios','ports','music','videos','pictures','books','models') { New-Item -ItemType Directory -Path "${letter}:\$f" -Force | Out-Null }
    $readme = "Cartridge Shelf: your games card.`r`n`r`nroms\      your games, one folder per console (gb, gbc, gba, nes, snes, md, n64, nds, psx...). Any subfolders are fine; discs and zips must sit inside the folder named after their console (psx, segacd, pcecd, neogeo, arcade, n64, psp, dreamcast).`r`nbios\      the BIOS files some consoles need (the shelf says which when one is missing).`r`nports\     PortMaster ports, installed from the shelf.`r`nmusic\ videos\ pictures\ books\   played, shown and read by the System apps on the shelf.`r`nmodels\    your own .glb console models for the consoles row (optional).`r`n"
    [System.IO.File]::WriteAllText("${letter}:\README.txt", $readme)
    $c = (Get-Partition -DiskNumber $Disk -PartitionNumber 1).DriveLetter
    if ($c -and (Test-Path $SgdbKey)) { Copy-Item $SgdbKey "${c}:\sgdb.txt" -Force; Say "sgdb.txt on CARTRIDGE ($c`:)" }
    Say "DONE"
} catch { Say "ERROR: $($_.Exception.Message)" }

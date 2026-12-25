# Copies files to the card with direct writes (no Windows cache, write-through, sector-aligned 4 MB
# pieces through the Windows API), then verifies each with an unbuffered read; re-copies what differs.
#   copy-direct.ps1 -Games K [-Only models|music|roms|all]
param([string]$Games = "K", [string]$Only = "all")
$ErrorActionPreference = 'Continue'
$log = "D:\claude_projectes\rg40xxv-image\copy-direct.log"
function Say($m) { $line = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $line; Add-Content -Path $log -Value $line }
Set-Content -Path $log -Value ''
Add-Type -TypeDefinition @"
using System; using System.IO; using System.Runtime.InteropServices;
public static class DirectIO {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr sec, uint disp, uint flags, IntPtr tmpl);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadFile(IntPtr h, IntPtr buf, uint n, out uint read, IntPtr ov);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool WriteFile(IntPtr h, IntPtr buf, uint n, out uint written, IntPtr ov);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool SetFilePointerEx(IntPtr h, long dist, out long np, uint method);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool SetEndOfFile(IntPtr h);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr VirtualAlloc(IntPtr addr, UIntPtr size, uint type, uint prot);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool VirtualFree(IntPtr addr, UIntPtr size, uint type);
  const int BS = 4 * 1024 * 1024;
  static IntPtr buf = IntPtr.Zero;
  static void Need() { if (buf == IntPtr.Zero) buf = VirtualAlloc(IntPtr.Zero, (UIntPtr)BS, 0x3000, 4); }
  // writes src to dst with NO_BUFFERING | WRITE_THROUGH, padding the last piece to a sector, then truncating
  public static void Copy(string src, string dst) {
    Need();
    byte[] data = File.ReadAllBytes(src);
    IntPtr h = CreateFileW(dst, 0xC0000000, 0, IntPtr.Zero, 2, 0x20000000 | 0x80000000, IntPtr.Zero);
    if (h == new IntPtr(-1)) throw new Exception("create failed, error " + Marshal.GetLastWin32Error() + ": " + dst);
    try {
      long off = 0;
      while (off < data.Length) {
        int n = (int)Math.Min(BS, data.Length - off);
        int padded = (n + 511) / 512 * 512;
        Marshal.Copy(data, (int)off, buf, n);
        if (padded > n) { byte[] z = new byte[padded - n]; Marshal.Copy(z, 0, buf + n, padded - n); }
        uint w; if (!WriteFile(h, buf, (uint)padded, out w, IntPtr.Zero) || w != padded) throw new Exception("write failed, error " + Marshal.GetLastWin32Error() + ": " + dst);
        off += n;
      }
    } finally { CloseHandle(h); }
    // the padding comes off with a size-only change on a normal handle (no data written through the cache)
    using (var fs = new FileStream(dst, FileMode.Open, FileAccess.Write, FileShare.None)) { fs.SetLength(data.Length); }
  }
  // reads the whole file with NO_BUFFERING and returns its MD5
  public static string Md5(string path) {
    Need();
    IntPtr h = CreateFileW(path, 0x80000000, 3, IntPtr.Zero, 3, 0x20000000, IntPtr.Zero);
    if (h == new IntPtr(-1)) throw new Exception("open failed, error " + Marshal.GetLastWin32Error() + ": " + path);
    try {
      long size = new FileInfo(path).Length;
      var md5 = System.Security.Cryptography.MD5.Create();
      byte[] tmp = new byte[BS]; long off = 0;
      while (off < size) {
        uint got; if (!ReadFile(h, buf, (uint)BS, out got, IntPtr.Zero)) throw new Exception("read failed, error " + Marshal.GetLastWin32Error() + ": " + path);
        if (got == 0) break;
        int use = (int)Math.Min((long)got, size - off);
        Marshal.Copy(buf, tmp, 0, use); md5.TransformBlock(tmp, 0, use, null, 0); off += use;
      }
      md5.TransformFinalBlock(tmp, 0, 0);
      return BitConverter.ToString(md5.Hash).Replace("-", "").ToLower();
    } finally { CloseHandle(h); }
  }
}
"@
$root = "${Games}:"
$pairs = New-Object System.Collections.Generic.List[object]
$ext = @{ gb='gb'; gbc='gbc'; gba='gba'; nes='nes'; sfc='snes'; smc='snes'; z64='n64'; n64='n64'; v64='n64'; nds='nds'; vb='vb'; md='md'; gen='md'; sms='sms'; gg='gg'; pce='pce'; ngp='ngp'; ngc='ngp'; ws='ws'; wsc='ws'; a26='a26'; a78='a78'; lnx='lynx' }
if ($Only -in 'all','roms') {
  foreach ($f in Get-ChildItem 'D:\roms' -File) { $e = $f.Extension.TrimStart('.').ToLower(); if ($ext[$e]) { $pairs.Add(@{ s = $f.FullName; d = "$root\roms\$($ext[$e])\$($f.Name)" }) } }
  foreach ($m in @(@('D:\roms\gba-collection', 'roms\gba'), @('D:\roms\nds', 'roms\nds'), @('D:\roms\vb', 'roms\vb'))) { $src = $m[0]; if (Test-Path $src) { foreach ($f in Get-ChildItem $src -File -Recurse) { $rel = $f.FullName.Substring($src.Length); $pairs.Add(@{ s = $f.FullName; d = "$root\$($m[1])$rel" }) } } }
}
if ($Only -in 'all','music') { foreach ($f in Get-ChildItem 'D:\dwld' -Filter *.m4a -File -Recurse -ErrorAction SilentlyContinue) { $pairs.Add(@{ s = $f.FullName; d = "$root\music\Playlist 1\$($f.Name)" }) } }
if ($Only -in 'all','models') { foreach ($f in Get-ChildItem 'D:\claude_projectes\cartridge-launcher\models' -Filter *.glb -File -ErrorAction SilentlyContinue) { $pairs.Add(@{ s = $f.FullName; d = "$root\models\$($f.Name)" }) } }
Say "$($pairs.Count) files, $([math]::Round(($pairs | ForEach-Object { (Get-Item $_.s).Length } | Measure-Object -Sum).Sum / 1MB)) MB, to $root ($Only)"
$srcHash = @{}
foreach ($p in $pairs) { $srcHash[$p.s] = [DirectIO]::Md5($p.s) }
# a file already on the card and identical is left alone: verify first, copy only what differs
$todo = New-Object System.Collections.Generic.List[object]; foreach ($p in $pairs) { $todo.Add($p) }
for ($pass = 1; $pass -le 6 -and $todo.Count -gt 0; $pass++) {
  if ($pass -gt 1) {
    $i = 0
    foreach ($p in $todo) { $dir = Split-Path -LiteralPath $p.d; if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }; try { [DirectIO]::Copy($p.s, $p.d) } catch { Say "  copy error: $($_.Exception.Message)" }; $i++; if ($i % 250 -eq 0) { Say "  pass $pass`: copied $i of $($todo.Count)" } }
  }
  $bad = New-Object System.Collections.Generic.List[object]
  foreach ($p in $todo) { $h = ''; if (Test-Path -LiteralPath $p.d) { try { $h = [DirectIO]::Md5($p.d) } catch { $h = 'err' } }; if ($h -ne $srcHash[$p.s]) { $bad.Add($p) } }
  Say "pass $pass`: $($todo.Count) checked, $($bad.Count) differ on read-back"
  foreach ($p in ($bad | Select-Object -First 6)) { Say "  differs: $($p.d)" }
  $todo = $bad
}
if ($todo.Count -eq 0) { Say "VERIFIED: every file on the card matches its original" } else { Say "STILL $($todo.Count) FILES WRONG" }
Say "DONE"

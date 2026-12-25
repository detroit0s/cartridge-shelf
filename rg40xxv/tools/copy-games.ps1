# Copies the games, music and console models from the PC to the GAMES card, then verifies every file
# by hashing it on the card with the Windows cache bypassed, re-copying what differs (up to 5 passes).
#   D:\roms root files by extension -> roms\<console>; gba-collection -> roms\gba; nds -> roms\nds; vb -> roms\vb
#   D:\dwld\*.m4a -> music\Playlist 1;  cartridge-launcher\models\*.glb -> models
param([string]$Games = "")
$ErrorActionPreference = 'Continue'
$log = "D:\claude_projectes\rg40xxv-image\copy-games.log"
function Say($m) { $line = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $line; Add-Content -Path $log -Value $line }
Set-Content -Path $log -Value ''
if (-not $Games) { $Games = (Get-Volume | Where-Object FileSystemLabel -eq 'GAMES' | Select-Object -First 1).DriveLetter }
if (-not $Games) { Say "no GAMES volume"; exit 1 }
$root = "${Games}:"
Say "GAMES is $root"
$NOBUF = [System.IO.FileOptions]0x20000000
function HashDev($p) { $fs = New-Object System.IO.FileStream($p, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite, 65536, $NOBUF); $md5 = [System.Security.Cryptography.MD5]::Create(); $buf = New-Object byte[] 4194304; while (($n = $fs.Read($buf, 0, $buf.Length)) -gt 0) { $md5.TransformBlock($buf, 0, $n, $null, 0) | Out-Null }; $md5.TransformFinalBlock($buf, 0, 0) | Out-Null; $fs.Close(); return (($md5.Hash | ForEach-Object { $_.ToString('x2') }) -join '') }
function HashSrc($p) { return (Get-FileHash $p -Algorithm MD5).Hash.ToLower() }
# the list of (source, destination) pairs
$pairs = New-Object System.Collections.Generic.List[object]
$ext = @{ gb='gb'; gbc='gbc'; gba='gba'; nes='nes'; sfc='snes'; smc='snes'; z64='n64'; n64='n64'; v64='n64'; nds='nds'; vb='vb'; md='md'; gen='md'; bin='md'; sms='sms'; gg='gg'; pce='pce'; ngp='ngp'; ngc='ngp'; ws='ws'; wsc='ws'; a26='a26'; a78='a78'; lnx='lynx' }
foreach ($f in Get-ChildItem 'D:\roms' -File) { $e = $f.Extension.TrimStart('.').ToLower(); if ($ext[$e]) { $pairs.Add(@{ s = $f.FullName; d = "$root\roms\$($ext[$e])\$($f.Name)" }) } }
foreach ($m in @(@('D:\roms\gba-collection', 'roms\gba'), @('D:\roms\nds', 'roms\nds'), @('D:\roms\vb', 'roms\vb'))) { $src = $m[0]; if (Test-Path $src) { foreach ($f in Get-ChildItem $src -File -Recurse) { $rel = $f.FullName.Substring($src.Length); $pairs.Add(@{ s = $f.FullName; d = "$root\$($m[1])$rel" }) } } }
foreach ($f in Get-ChildItem 'D:\dwld' -Filter *.m4a -File -Recurse -ErrorAction SilentlyContinue) { $pairs.Add(@{ s = $f.FullName; d = "$root\music\Playlist 1\$($f.Name)" }) }
foreach ($f in Get-ChildItem 'D:\claude_projectes\cartridge-launcher\models' -Filter *.glb -File -ErrorAction SilentlyContinue) { $pairs.Add(@{ s = $f.FullName; d = "$root\models\$($f.Name)" }) }
Say "$($pairs.Count) files to copy, $([math]::Round(($pairs | ForEach-Object { (Get-Item $_.s).Length } | Measure-Object -Sum).Sum / 1MB)) MB"
# copy
$i = 0
foreach ($p in $pairs) { $dir = Split-Path $p.d; if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }; if (-not (Test-Path $p.d) -or (Get-Item $p.d).Length -ne (Get-Item $p.s).Length) { [System.IO.File]::Copy($p.s, $p.d, $true) }; $i++; if ($i % 200 -eq 0) { Say "  copied $i" } }
Write-VolumeCache -DriveLetter $Games -ErrorAction SilentlyContinue
# verify, re-copy, repeat
$srcHash = @{}
for ($pass = 1; $pass -le 5; $pass++) {
    $bad = New-Object System.Collections.Generic.List[object]
    foreach ($p in $pairs) { if (-not $srcHash[$p.s]) { $srcHash[$p.s] = HashSrc $p.s }; if (-not (Test-Path $p.d) -or (HashDev $p.d) -ne $srcHash[$p.s]) { $bad.Add($p) } }
    Say "verify pass $pass`: $($bad.Count) of $($pairs.Count) files differ"
    if ($bad.Count -eq 0) { break }
    foreach ($p in $bad) { Say "  re-copy $($p.d)"; [System.IO.File]::Copy($p.s, $p.d, $true) }
    Write-VolumeCache -DriveLetter $Games -ErrorAction SilentlyContinue
    Start-Sleep 2
}
if ($bad.Count -eq 0) { Say "VERIFIED: every file on the card matches its original" } else { Say "STILL $($bad.Count) FILES WRONG" }
Say "DONE"

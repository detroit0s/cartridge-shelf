# Puts the update bundle (SYSTEM, SYSTEM.md5, VERSION) in the update folder of the card's CARTRIDGE
# partition with direct write-through writes and verifies each file unbuffered; the console installs
# it at the next start (post-flash.sh) and writes update.log there.
param([string]$Cart = "", [string]$Src = "D:\claude_projectes\rg40xxv-image\cartridge-update\cartridge-update")
$log = "D:\claude_projectes\rg40xxv-image\put-update.log"
function Say($m) { $line = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $line; Add-Content -Path $log -Value $line }
Set-Content -Path $log -Value ''
if (-not $Cart) { $Cart = (Get-Volume | Where-Object FileSystemLabel -eq 'CARTRIDGE' | Select-Object -First 1).DriveLetter }
if (-not $Cart) { Say "no CARTRIDGE volume"; exit 1 }
. { $code = (Get-Content 'D:\claude_projectes\rg40xxv-image\copy-direct.ps1' -Raw); $i = $code.IndexOf('Add-Type -TypeDefinition @"'); $j = $code.IndexOf('"@', $i) + 2; Invoke-Expression $code.Substring($i, $j - $i) }
$dst = "${Cart}:\update"
New-Item -ItemType Directory -Path $dst -Force | Out-Null
foreach ($f in 'SYSTEM', 'SYSTEM.md5', 'VERSION') {
  $want = [DirectIO]::Md5("$Src\$f"); $ok = $false
  for ($pass = 1; $pass -le 4 -and -not $ok; $pass++) { [DirectIO]::Copy("$Src\$f", "$dst\$f"); $have = [DirectIO]::Md5("$dst\$f"); $ok = ($have -eq $want -and $want.Length -eq 32); Say "$f pass $pass`: $(if ($ok) { 'ok' } else { 'differs' })" }
  if (-not $ok) { Say "FAILED: $f"; exit 1 }
}
Say ("update folder: " + ((Get-ChildItem $dst | ForEach-Object { "$($_.Name) $($_.Length)" }) -join ', '))
Say ("VERSION on card now: " + (Get-Content "${Cart}:\VERSION") + "; update: " + (Get-Content "$dst\VERSION"))
if (Test-Path "${Cart}:\update.log") { Say "previous update.log:"; Get-Content "${Cart}:\update.log" | ForEach-Object { Say "  $_" } }
Say "DONE"

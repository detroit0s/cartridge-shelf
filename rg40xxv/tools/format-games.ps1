# Formats partition 3 of the card (GAMES, exFAT) again with the card layout. Run as administrator.
param([int]$Disk = 4)
$log = "D:\claude_projectes\rg40xxv-image\format-games.log"
function Say($m) { $line = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $line; Add-Content -Path $log -Value $line }
Set-Content -Path $log -Value ''
try {
  $d = Get-Disk -Number $Disk
  if ($d.BusType -ne 'USB' -or $d.Size -lt 15GB -or $d.Size -gt 300GB) { throw "not the card" }
  $p = Get-Partition -DiskNumber $Disk -PartitionNumber 3
  Say "partition 3: offset $([math]::Round($p.Offset/1MB)) MB, $([math]::Round($p.Size/1GB,1)) GB"
  $vol = Format-Volume -Partition $p -FileSystem exFAT -NewFileSystemLabel GAMES -Confirm:$false
  Start-Sleep 2
  $letter = (Get-Partition -DiskNumber $Disk -PartitionNumber 3).DriveLetter
  if (-not $letter) { $p | Set-Partition -NewDriveLetter K; $letter = 'K' }
  Say "GAMES is $letter`: $($vol.FileSystem) $([math]::Round($vol.Size/1GB,1)) GB"
  foreach ($f in 'gb','gbc','gba','nes','snes','md','n64','nds','psx','segacd','pcecd','neogeo','arcade','psp','dreamcast') { New-Item -ItemType Directory -Path "${letter}:\roms\$f" -Force | Out-Null }
  foreach ($f in 'bios','ports','music','videos','pictures','books','models') { New-Item -ItemType Directory -Path "${letter}:\$f" -Force | Out-Null }
  $readme = "Cartridge Shelf: your games card.`r`n`r`nroms\      your games, one folder per console (gb, gbc, gba, nes, snes, md, n64, nds, psx...). Any subfolders are fine; discs and zips must sit inside the folder named after their console (psx, segacd, pcecd, neogeo, arcade, n64, psp, dreamcast).`r`nbios\      the BIOS files some consoles need (the shelf says which when one is missing).`r`nports\     PortMaster ports, installed from the shelf.`r`nmusic\ videos\ pictures\ books\   played, shown and read by the System apps on the shelf.`r`nmodels\    your own .glb console models for the consoles row (optional).`r`n"
  [System.IO.File]::WriteAllText("${letter}:\README.txt", $readme)
  Say "DONE"
} catch { Say "ERROR: $($_.Exception.Message)" }

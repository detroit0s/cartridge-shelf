@echo off
rem Cartridge Shelf OS simulator: the console's shelf with the RG35XX Pro's buttons around it, on this PC.
rem Builds the backend if needed, starts it in console mode (its own games in console-sim\roms) and opens the page.
cd /d "%~dp0\.."
if not exist native\target\release\cartridge-shelf.exe (
  echo Building the backend...
  pushd native && cargo build --release && popd
)
if not exist rg40xxv\player\target\release\cartridge-play.exe (
  echo Building the game player...
  pushd rg40xxv\player && cargo build --release && popd
  if exist rg40xxv\shelf\win\SDL2.dll copy /y rg40xxv\shelf\win\SDL2.dll rg40xxv\player\target\release\ >nul
)
start "" "native\target\release\cartridge-shelf.exe" --console-sim --serve 47912
timeout /t 2 /nobreak >nul
start "" http://127.0.0.1:47912/handheld-sim.html

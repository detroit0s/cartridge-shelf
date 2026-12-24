# Cartridge Shelf OS for the Anbernic RG35XX Pro / RG40XX V: install

Both consoles are the same Allwinner H700 board behind a 640×480 screen (3.5" on the Pro, 4" on the V),
so one system runs on both; only the device tree the bootloader hands the kernel differs. The build makes
the RG35XX Pro image by default; start the workflow by hand with device `rg40xx-v` (or run
`DEVICE=rg40xx-v rg40xxv/build-image.sh …`) for the RG40XX V. Both trees are on the CARTRIDGE drive
under `device_trees/`, so an image can also be switched by copying the other one over `dtb.img`.

The console turns on straight into the Cartridge Shelf. Nothing on the console itself is changed: the system
lives on the microSD card in the first slot (TF1); take the card out and the console is as before.

## What you need

- The image: GitHub → Actions → "RG40XX V image" → latest successful run → download
  `cartridge-shelf-rg40xxv` (a zip holding `cartridge-shelf-rg40xxv.img.xz`, about 300 MB).
- **Card 1 (system):** a microSD of 4 GB or more (16–32 GB recommended), goes in slot **TF1**.
- **Games:** the **GAMES** drive of the system card (exFAT, made by the console at first boot or by the
  flash script, shown by Windows and macOS when the card is in a PC), or any second microSD formatted
  FAT32 or exFAT in slot **TF2**. The card is laid out like this (the first boot and the flash script make
  the folders, and a README on the card repeats it): `roms\<console>\` for the games (gb, gbc, gba, nes,
  snes, md, n64, nds, psx…; any subfolders, but discs and zips must sit under the folder named after their
  console), `bios\`, `ports\`, `music\`, `videos\`, `pictures\`, `books\` for the System apps, and
  `models\` for your own .glb console models.
- [Raspberry Pi Imager](https://www.raspberrypi.com/software/) or [balenaEtcher](https://etcher.balena.io/) on the PC.

## Flash

1. Unzip the download (you get the `.img.xz`; no need to unpack that too).
2. Raspberry Pi Imager: *Choose Device* → "No filtering", *Choose OS* → "Use custom" → the `.img.xz`,
   *Choose Storage* → card 1 → *Next* → "No" to customisation → *Yes* to erase.
   (balenaEtcher: Flash from file → card 1 → Flash.)
3. Optional, before ejecting: on the card's **CARTRIDGE** drive
   - Wi-Fi: create `wifi.txt` with two lines: the network name, then the password.
   - Developer access: put your SSH public key in a file called `authorized_keys` (root login by key only).
4. Card 1 in TF1 (a games card in TF2 is optional), power on.

The first start takes longer: the storage partition grows to fill the card.

## Try it on the PC first: the simulator

`rg40xxv\sim.cmd` starts the shelf in console mode on this PC and opens the console's screen with the
RG40XX V's buttons drawn around it (`app/handheld-sim.html`). Click or hold the buttons, drag the stick,
or use the keyboard (arrows = D-pad, X/Z = A/B, S/A = X/Y, Q/W = L1/R1, E/R = L2/R2, Enter = Start,
Shift = Select, M = Menu, I/J/K/L = stick, +/− = volume, P = power). The shelf and the games see them as
the console's built-in controls, with the same A-confirms/B-backs layout.

**Test ROMs**: put them in `console-sim\roms` (any subfolders; `.gb`, `.gbc`, `.nes`, `.gba`, `.nds` and the
other systems' extensions, as on a card), then MENU → Look for new games. Game Boy, Game Boy Color, NES and
GBA games play in the real native player, in a 640×480 window on the PC (`rg40xxv\player`, built by
`sim.cmd`; keyboard: arrows, X = A, Z = B, S = X, A = Y, Q / W = L1 / R1, Enter = Start, right Shift =
Select, Tab = fast-forward, Backspace = rewind, Esc = quit; F5 / F7 quick save / load) with the pause
menu, save states, cheats, rewind and achievements exactly as on the console. Other systems play in the
PC web player inside the frame. Saves and states live in `console-sim\data`. Your `.glb` console models
go in `console-sim\roms\models` (the PC app's `models` folder works too) and show in the consoles row.
Wi-Fi, battery, brightness and the stick light use made-up values there.

The simulator also runs on its own, with a pretend backend (sample games with drawn covers, made-up
Wi-Fi, Bluetooth, battery, update and online-play answers): `python rg40xxv/tools/build_phone_sim.py`
builds `rg40xxv/phone-sim/` (plain files; `app/mock-backend.js` answers the shelf's calls in the page),
which works from any web server or as a claude.ai artifact, on a phone too (the console fills the
width; tap the buttons, drag the stick; tapping the screen is Start). The web shelf has all the console
menus too (Wi-Fi, Bluetooth, copy games, join a game, RetroAchievements, updates), so the two match.

- **Rewind**: hold L2 in a game (Backspace on a PC) to go back through the last half minute or so
  at 3x, silently; let go to carry on from there. The player keeps a state every other frame, as
  many as fit in about 40 MB. Off in online play.
- **Cheats**: open a cartridge → Cheats. Add a code with the on-screen keyboard (name optional),
  switch each on or off, remove. GB / GBC: GameShark `01VVLLHH`, Game Genie `ABC-DEF(-GHI)`;
  NES: Game Genie 6 or 8 letters; GBA: CodeBreaker `3AAAAAAA 00VV` (8-bit) and `8AAAAAAA VVVV`
  (16-bit); any system: `address:value` in hex, several joined with `+`. Stored next to the save
  states as `<id>.cheats` (`on|name|code` per line) and also toggled in the game's pause menu.
  RAM codes are written after every frame; Game Genie codes patch the ROM in memory (undone when
  switched off). While any cheat is on, achievements are paused for that session; online play
  starts with every cheat off.
- **Your own console models**: the same `.glb` files the PC app uses (`models/<system>.glb`:
  nes, snes, md, n64, gb, gbc, gba, nds) work on the console. Put them in a `models` folder on
  the games card, next to the games (`~/roms/models`), or drop them on the Copy games page
  (`.glb` files land there). The native shelf reads them on a thread (binary glTF: triangles, base
  colour and its texture; textures shrunk to 512 px), turns them the way the PC app does
  (handhelds: thinnest side to the front, GB / GBC upright, GBA wide; home consoles: flattest side
  down), scales them to the built-in console's width and stands them on the floor; the built-in
  block shows until the file is read. The cartridge flies into the model's top (handhelds: a bit
  behind the front edge; NES: the front). Skins, animations and other glTF extras are ignored.
  The models themselves are not in the image: copy yours over (check their licences).
- **Stick light** (MENU): the RGB ring around the left stick. Effect (off, solid, breathe,
  rainbow), colour (eight presets) and brightness, kept in `config.json` under `led` and set
  again at every start. On this family the ring is driven by the board's controller chip
  through the ROCKNIX kernel's `led_anbernic` sysfs class; the backend writes whichever of the
  driver's known files exist (`max_scale_lr`, `effect_rgb_hex_lr`, `effect_enable_lr`, …) and
  `led-status` reports what it found. The effect numbers are the driver's; the first boot on
  the real console confirms them. A plain kernel RGB LED (`multi_intensity`) works too.

Offline copies, committed in `rg40xxv/offline/` (`python rg40xxv/tools/build_offline.py`):
`rg40xxv-page.html` (the page with the 3D model, no internet needed) and `rg40xxv-simulator.html`
(the handheld simulator with its pretend backend, works from a double-click, phone-friendly).

## If something goes wrong

- **Factory reset** (keeps the system, forgets settings and saves stored on the console): create an empty
  file `reset-system` on the CARTRIDGE drive.
- The console's own system is untouched; remove card 1 to use it as before.
- Newer screen revision (RG40XX V only): if the screen stays black but the console lights up, copy
  `device_trees/sun50i-h700-anbernic-rg40xx-v-v2-panel.dtb` to `dtb.img` on the CARTRIDGE drive
  (replace the file) and try again. The RG35XX Pro has a single tree, `sun50i-h700-anbernic-rg35xx-pro.dtb`.
- Stick light on the RG35XX Pro: its device tree has no RGB LED, so MENU → Stick light has nothing to
  drive there; the menu stays harmless.

## What's in it (first version)

ROCKNIX's H700 kernel, U-Boot and drivers; our own Debian trixie system with the Cartridge Shelf backend,
the shelf in a WPE web view under cage, the Cartridge boot screen and chime, games from the second card,
Wi-Fi (iwd), Bluetooth, zram swap. Settings and saves live in a writable layer on the STORAGE partition,
so updating the system (replacing the `SYSTEM` file) never touches them.

Controls: the built-in buttons and stick work as a standard gamepad in the shelf and games (tested with a virtual gamepad).
In the shelf the buttons follow their labels: A (right) confirms, B (bottom) goes back, X (top) and Y (left)
as printed; a plugged-in controller keeps its own layout.

Games: Game Boy / Color, NES, Game Boy Advance and DS games open in the native player
(`player/`, installed as `/opt/cartridge-shelf/cartridge-play`): our own Rust cores running directly on
the four CPU cores, full screen through SDL2, paced by the sound card. Battery saves go to
`data/saves/<game id>.sav` (every 5 seconds when they change, and on quit), the same files the PC uses.

| Button | In a game |
|---|---|
| MENU (tap) | pause menu: resume, save / load state, cheats, scaling (pixel-perfect, fit, stretch), filter (sharp, smooth), overlay (scanlines, LCD grid), quit |
| L2 (hold) | rewind, 3x backwards |
| SELECT + START held 1 s | save and return to the shelf |
| R2 (hold) | fast-forward (4x, no sound) |
| MENU held + R1 | save a state (green flash) |
| MENU held + L1 | load that state (blue flash; red = nothing to load) |

Save states hold the whole console: leaving a game keeps an "auto" state, and the cartridge menu then
offers **Continue** (where you left off) or **Start over**. States are in `data/states/<game id>.*.state`,
one format for all four cores (`cores/src/state.rs`); each core's state round-trips bit for bit in
`cargo test --test states`.

GB, NES and DS are scaled by whole pixels; GBA is smoothed to fill the screen evenly. Tested in CI with a
generated Game Boy program, a virtual gamepad and SDL's dummy screen and sound; not yet on the console.
For a speed check over SSH: `/opt/cartridge-shelf/cartridge-play --rom <game> --bench 600`.

Wi-Fi: MENU → Wi-Fi lists the networks in range (connected first, with signal bars and the console's
address). Pick one and type its password on the on-screen keyboard (D-pad to move, A to type, B to delete,
X for capitals, Y for a space, START when done); saved networks connect without it, and can be
disconnected or forgotten. It talks to iwd over D-Bus (`busctl`) and connects with `iwctl`; the user
`cartridge` may do that through `/etc/dbus-1/system.d/cartridge-iwd.conf`. Tested in the PC console
simulator with made-up networks; not yet on the console. `wifi.txt` on the card still works too.

Battery, brightness, volume, sleep: the battery level sits in the shelf's top corner (red under 15 %,
a bolt while charging). The volume rocker sets the volume; with MENU held it sets the brightness instead,
in the shelf and in games. MENU → Brightness steps through 20-100 %; MENU → Sleep, or a short press of the
power button, sleeps the console (power button wakes it; 5 s on the power button turns it off). After 2½
minutes without a press the screen goes dark; any button brings it back. Reads the kernel's usual files
(`/sys/class/power_supply`, `/sys/class/backlight`) and the sound server (`wpctl`), so tested only with
made-up values on the PC; the real battery, backlight, keys and sleep are first checked on the console.

System updates: every build also makes a `cartridge-shelf-rg40xxv-update` download (the new SYSTEM,
its checksum and a VERSION). Unzip it, copy the folder to the games card as `cartridge-update`, put the
card in and pick MENU → System update → Install. The shelf copies it to the system card (checksums
first) and the next restart installs it (`flash/post-flash.sh`; the previous system stays as
`SYSTEM.old` on the CARTRIDGE drive, rename it back to SYSTEM if a build misbehaves). Games, saves and
settings are untouched: they live on the STORAGE partition. The same files dropped into an `update`
folder on the CARTRIDGE drive from a PC work too. The version is shown in MENU → System update
(`/etc/cartridge-version`, e.g. 20261222-a2a01bc). Tested in the simulator with a pretend update.

The native shelf (`shelf/`, installed as `/opt/cartridge-shelf/cartridge-shelf-ui`): the screen itself is now a
Rust program drawing with SDL2 and OpenGL ES, no browser. The same room as the PC: game cases on the shelf
with the cover on the lid (the selected one opens to show the cartridge, one shape per console), the
consoles row below (D-pad down, pick a console to show only its games), the game's SteamGridDB artwork
as the background, the four room floors (neon grid, wood, arcade carpet, night), the pixel-font header
and key-cap hints, the panels in the terminal font, the insert animation (the cartridge flies into its
console) and chip-style sounds. Menus, Wi-Fi with the on-screen keyboard, brightness, sleep, updates and
Continue / Start over all talk to the same backend. Fonts: Press Start 2P and VT323 (SIL OFL, `shelf/fonts`).

Art by itself: with a SteamGridDB key the console fetches covers and backgrounds for games that lack
them whenever it is online, a few at a time in the background (nudged by a scan, a new key or a Wi-Fi
connection, otherwise every two minutes), so the shelf fills in on its own. The key goes in as a file
`sgdb.txt` on the CARTRIDGE drive (read once at start, then removed) or by typing it in MENU → SteamGridDB. `cartridge-kiosk` starts it when it is installed;
an empty file `/storage/.web-shelf` brings the web shelf back. On a PC: `rg40xxv\shelf\win\SDL2.dll`
next to the exe, the backend started as `cartridge-shelf.exe --console-sim --serve 47912`, then
`cartridge-shelf-ui.exe --window` with `CARTRIDGE_BACKEND=http://127.0.0.1:47912` (keys: arrows, X = A,
Z = B, S/A = X/Y, Q/W = L1/R1, Enter = Start, Shift = Select, M = Menu, Esc quits). `--shot out.png
--frames N --script start@30,down@60` renders a screenshot for tests; CI does that under Xvfb.

The web shelf is still there as the fallback: it runs with `?handheld=1` on the console, which gives it a compact layout
for the 4" 640×480 screen (menus show 14 items instead of 8, smaller header and hints, the cartridge
panel fits beside the cart) and a lighter 3D scene for the Mali-G31: no shadows, plain materials instead
of clearcoat/iridescence, 1:1 pixels, 30 fps once the shelf has settled and no 3D at all while a native
game has the screen. `cartridge-tune.service` keeps the CPU and GPU at full clock and raises the card
read-ahead. The games themselves, the controls, Wi-Fi, battery and updates are native (Rust/SDL2);
the shelf's own screen stays a web page in WPE, which is what makes the 3D room and the PC app one code.

More, all in the native shelf's menu:
- **Bluetooth**: pair and connect controllers (they then work in the shelf and games) and headphones or
  speakers (sound goes there), through BlueZ; forget them again. PipeWire's Bluetooth plugin is in the image.
- **Copy games over Wi-Fi**: the console serves a page on the local network (port 47901, address and a
  4-digit code shown on the screen); drop ROM files on it from any phone or PC and they land in the games
  folder, sorted by system, and appear on the shelf by themselves. On only while the screen is open.
- **Stats & achievements**: the shelf's own achievements, the same 15 as on the PC.
- **PC game ports**: a launch script (`.sh`) inside a `ports` folder on a card shows up as a "PC port"
  and runs on the console's screen when played. **Get ports** (MENU) is a built-in downloader: it reads
  PortMaster's public catalogue (1500+ ports; ready-to-run ones first, search, all ports), downloads the
  one you pick over Wi-Fi into `~/roms/ports/` with a progress line, fetches PortMaster's own runtime
  (control.txt, gptokeyb, libs) the first time plus any extra runtime the port lists, unpacks it and
  rescans; the port is then on the shelf as a PC port. `/roms` is a link to the games folder so the
  ports' scripts find `/roms/ports/PortMaster`. Experimental: Cartridge Shelf OS is not a system
  PortMaster knows, so each port may or may not run; no gl4es / box86 layer is bundled.
- Video settings are kept per game next to its save states (`<game id>.video`).

- **Online play on the local network**: in a game's menu, Play online hosts it; on the other console
  (or a PC running the player) MENU → Join a game nearby lists the hosts found on the Wi-Fi and joins one.
  The host sends the game and its state over the link, then both run the same core in lockstep, swapping
  buttons 3 frames ahead (checksums every 2 s; the host puts the guest right if they drift). NES: the
  guest is controller 2; other consoles share the controls. Not compatible with the PC app's WebRTC
  online play (that one pastes invite codes between PCs); this is console ↔ console or console ↔ PC player.
  CI runs a host and a guest in lockstep for 300 frames.

- **RetroAchievements**: MENU → RetroAchievements → Log in (user name and password on the on-screen
  keyboard; the password is used once, the site's token is kept in `data/ra.json`). From then on every
  Game Boy, Game Boy Color, NES and Game Boy Advance game is looked up by its ROM hash, its achievements
  are checked against the console's memory every frame (our own evaluator of the RA condition language:
  hit counts, delta / prior values, ResetIf / PauseIf, AddSource, AndNext, alt groups…) and each unlock
  shows a banner and is sent to retroachievements.org. Softcore mode, because save states are allowed.
  DS games are not supported (RA's DS hash needs more of the card). The evaluator has unit tests in
  `player/src/ra.rs`; the cores expose RA's memory layouts through `Core::peek`.

Everything in PLAN.md is built; what is left is the first boot on the real console (and measuring how
smooth the shelf is there: if WPE on the G31 is still not smooth, a flat 2D shelf mode is the next step).

## The December batch: thirteen more things

All in the native shelf and the native player (the web shelf has the same menus), tested in the PC
simulator; the console itself is the next test.

- **Low battery**: at 3 % (not charging) the player warns, saves the auto state and the battery save
  and quits to the shelf, so a flat battery never loses a game.
- **Buttons and turbo** (pause menu → Buttons): A, B, X, Y, L1, R1, Select and Start can each play any
  other; Y makes a button turbo (pressed every other frame while held). Kept per game in
  `data/states/<id>.buttons`.
- **ROM patches**: an `.ips` or `.bps` file next to the game (`<game>.ips`, `<game>.bps` or
  `<game>.<ext>.ips`) is applied in memory when the game loads; the file on the card is never changed.
  Translations and hacks without a patched copy. The patched game is what RetroAchievements hashes.
- **DS stylus**: the right stick moves a cursor on the bottom screen, R3 (pressing the stick in) taps.
  In the PC window a mouse works directly. DS games open in "fit" (1.25×: both screens on the 480-line
  display) and smooth by default.
- **Screenshots**: MENU + X, F12 on a PC, or Screenshot in the pause menu, into `data/shots/<id>/`.
  The cartridge menu lists them (Screenshots); pick one to see it behind the shelf, make it the cover,
  or delete it. A game with no cover shows its latest screenshot on the shelf by itself.
- **Cheats online** (Cheats → Find cheats online): the libretro cheat database on GitHub, looked up by
  the game's name (the console's folder listing is cached a week). Only codes the player understands are
  offered (GameShark, Game Genie, CodeBreaker); add one switched on, or all of them switched off.
- **Manuals**: a `.txt` or `.pdf` with the game's name next to it (or in a `manuals` folder beside it)
  shows up as Manual in the cartridge menu, a page at a time. PDFs are read with `pdftotext` on the
  console and kept as text in `data/manuals/`; a `.txt` works on a PC too.
- **Shelf** (MENU → Shelf): the plank in dark wood, light oak, brushed metal, black or holiday red, on
  the console and in the PC app.
- **Sync saves** (MENU → Sync saves): one device picks "Let the other device connect" and shows an
  address and a 4-digit code (port 47904); the other picks "Connect to the other device…" and types
  them. Battery saves, auto and quick states, cheats, button maps and video settings then go both ways,
  the newer file wins, with its time carried over; games match by console and name, so the PC app and
  the console share saves. Play on the PC, continue on the console.
- **Updates over Wi-Fi** (MENU → System update → Download the latest build): fetches the update file of
  the last successful build from GitHub Actions and stages it like an update from a card. The repository
  is private, so it needs a GitHub token: a file `github.txt` on the CARTRIDGE drive with the token on
  the first line (and `owner/repo` on a second line if it is not `detroit0s/cartridge-shelf`), read once
  at boot into `data/github.txt`.
- **Link cable** (a Game Boy game's menu → Host a link cable / Join a link cable…): both consoles run
  both Game Boys, the cable emulated between them a scanline at a time (the Game Boy core now has its
  serial port), and keep in step over Wi-Fi like online play. Each player presses the buttons of their
  own Game Boy, sees its own screen and keeps its own save; the games can differ (Red and Blue). Hosts
  show up as "link cable" in the join list. The PC app can be one end.
- **TV mode**: with a cable in the mini-HDMI port the shelf shows "TV" in its header, keeps its
  480-line layout and scales it to the screen; games scale by whole pixels as before. A Bluetooth
  controller drives both. Try the layout on a PC with `cartridge-shelf-ui --window --size 1280x960`.
  Whether the compositor puts the picture on the TV is the first thing to check on the console.

## Our Master System and Game Gear core

`cores/src/sms/`: a Z80 with the whole instruction set (`z80.rs`, with unit tests for the flags,
DAA, 16-bit arithmetic, block moves, calls, indexed addressing, bit operations, ports and
interrupts), the video chip in mode 4 (`vdp.rs`: the scrolling tile map with both scroll locks,
64 sprites of 8 x 8 or 8 x 16 with zoom, eight per line, collision and overflow, the line counter
and frame interrupts, the V and H counters), the SN76489 (`psg.rs`, with the Game Gear's stereo
port), 8 KB of RAM, the Sega mapper with cartridge RAM, the joypad ports, the pause button as an
NMI, and the Game Gear's 160 x 144 window, 12-bit colours and start button. Save states, rewind,
cheats (raw `C000-DFFF` addresses; Game Genie codes are not decoded yet), RetroAchievements (ids 11
and 15, RAM at `$0000`), online play and the phone's web player all come with it, since it is one of
ours; it runs about 29x real speed on a desktop core. Not there yet: the TMS9918 legacy modes
(SG-1000 games and a few early titles), the 224-line mode, the Codemasters mapper, FM sound.
Both systems were listed as libretro systems before; our core now takes them (genesis_plus_gx
stays the fallback if ours is ever removed from the list).

## Our PC Engine core

`cores/src/pce/`: the HuC6280 (`cpu.rs`: a 65C02 with the eight mapping registers, the T flag's
memory-to-memory logic, the block transfers TII / TDD / TIN / TIA / TAI, TST, BBR / BBS, RMB / SMB,
TRB / TSB, the register swaps and clears, ST0-ST2, the two clock speeds, decimal mode; unit tests
for the arithmetic, the T flag, the blocks, the bit tests, the mapping and the interrupts), the
HuC6270 video controller (`vdc.rs`: the tile map of 32 / 64 / 128 by 32 / 64, 16 palettes, 64
sprites of 16 / 32 by 16 / 32 / 64 with flips and priority, 16 per line, sprite 0 collision, the
raster compare and vertical blank interrupts, VRAM and SATB DMA, the display window the game
programs: 256 to 512 wide, up to 242 lines) with the HuC6260's 512 colours of 9 bits and grey
mode, the six wavetable channels with noise and direct sample modes and the two balances
(`psg.rs`; the LFO is not applied), the timer, the IRQ mask, one joypad read as a multitap's five,
8 KB of RAM, HuCards up to 1 MB (the 384 KB layout mirrored as the hardware does), 32 KB of
cartridge RAM at banks `$40-$43` for the cards that have it, and the Street Fighter II mapper.
Save states, rewind, cheats (raw `2000-3FFF` addresses), RetroAchievements (id 8, RAM at `$0000`),
online play and the phone's web player come with it; about 30x real speed on a desktop core.
Not there yet: the SuperGrafx (two VDCs, 32 KB of RAM), the CD-ROM unit (`pcecd` stays on the
beetle core), the Arcade Card, the LFO, the 6-button pad and the mouse.

## Our Neo Geo Pocket core

`cores/src/ngp/`: the TLCS-900/H (`tlcs900.rs`: four register banks plus XIX / XIY / XIZ / XSP,
8 / 16 / 32-bit operations through the register-code and memory-operand prefixes, block moves,
bit tests, multiply and divide, DAA, LINK / UNLK, MINC / MDEC, the DMA control registers, software
interrupts; unit tests for the arithmetic, memory forms, blocks, calls, DJNZ, interrupts and SWI),
the K1GE / K2GE graphics (`gfx.rs`: 160 x 152, two scroll planes, 64 chained sprites with three
priorities, the window and its outside colour, 16 palettes of 4 in colour mode and the grey shades
of the first console, negative mode, the line and vertical blank interrupts), the T6W28 with its
two stereo halves and the two DACs (`sound.rs`), a Z80 for the sound program (the Master System
core's Z80 with the shared 4 KB, the sound chip, the mailbox byte and the interrupt line), the four
timers with their chaining, the interrupt controller with its priorities, four DMA channels, the
real-time clock, 16 KB of RAM, cartridges to 4 MB. Games save by writing into the cartridge's
flash: the command sequence and the BIOS write / erase calls are honoured and the touched 256-byte
blocks become the save file. The console's BIOS is replaced by stubs at its real entry points
(shutdown, interrupt levels, the RTC, flash write and erase, the link-cable calls answering "nothing
connected"); the system font call draws nothing yet, so games that borrow the BIOS font show blank
text there. Save states, rewind, cheats (raw `4000-7FFF`), RetroAchievements (id 14, RAM at
`$0000`), online play and the phone come with it; about 48x real speed on a desktop core. Not
there yet: the system font, the link cable between two consoles, the power button and sleep.

## Our WonderSwan core

`cores/src/ws/`: the V30MZ (`v30mz.rs`: the 8086 set with the 80186 additions, segment and repeat
prefixes, the V30MZ's own cycle counts; unit tests for arithmetic, DAA, multiply and divide, memory
forms, strings, the stack, port I/O, interrupts and the divide-by-zero trap), the display
(`gfx.rs`: 224 x 144, two layers of 32 x 32 tiles in the 2bpp, 4bpp planar and 4bpp packed
formats, 128 sprites with the priority bit against the second layer, the second layer's window and
the sprite window, mono palettes through the shade pool and colour palettes from RAM, the sprite
table latched at line 142 as the hardware does, the line compare and vertical blank), the sound
(`sound.rs`: four wave channels from RAM with left / right volumes, the voice, sweep and noise
modes, the hypervoice sample port), the general and sound DMA, the two timers, the interrupt
controller with its priorities and acknowledge, the keypad rows, the real-time clock, the internal
EEPROM with an owner's name, the ROM banks and the save as the footer says (SRAM of 8 KB to 512 KB
or an EEPROM of 128 B to 2 KB). The boot ROM is not needed: the reset writes the ports it leaves
behind. Games flagged vertical in the footer come out turned (144 x 224) with the pad turned to
match. Save states, rewind, cheats (raw `0000-FFFF`), RetroAchievements (id 53, RAM at `$0000`),
online play and the phone come with it. Not there yet: the link cable, the mono console's own
screen colour (every game runs as on a Color), the 60 Hz pacing option (the WonderSwan runs at 75 Hz).

## Our Virtual Boy core

`cores/src/vb/`: the V810 (`v810.rs`: the 32 registers and system registers, every instruction
including the bit strings and the single-precision floats with their faults, the five interrupt
levels, trap / invalid / zero-division / duplexed exceptions; unit tests for arithmetic, multiply
and divide, SETF, memory, bit strings, floats, jumps, interrupts, traps and the system registers),
the VIP (`vip.rs`: the two framebuffers per eye in the console's column layout, 2048 characters,
16 maps, the 32 worlds drawn back to front in the normal, line-offset, affine and object modes
with their parallax, the four object groups, the palettes, the brightness registers with the
column table's repeat counts, and the frame of 397,824 clocks: display regions, frame-start,
game-start, drawing with its 125,440-clock span and status bits, the interrupts), the VSU
(`vsu.rs`: five 6-bit waves and the noise register with its eight taps, envelopes, interval
timers, sweep and modulation on channel 5, at the CPU clock / 4), the timer, the game pad read
through its 16-bit serial shift, the wait control register, 64 KB of work RAM and 64 KB of save
RAM (saved once the game writes it), cartridges to 16 MB mirrored. The left eye is shown in red
on black. Save states, rewind, cheats (raw addresses in the 0x05000000 RAM window or `0000-FFFF`),
RetroAchievements (id 28, RAM then cartridge RAM), online play and the phone come with it; about
10x real speed on a desktop core, the heaviest of ours (a 20 MHz CPU). Not there yet: the right
eye (an anaglyph or side-by-side option), the link port, the CPU cache timing.

## Our Atari 2600 core

`cores/src/a26/`: the 6507 (`cpu.rs`: every documented instruction with the 6502's exact cycle
counts, page-crossing penalties, decimal mode, and the undocumented opcodes games use: LAX, SAX,
DCP, ISB, SLO, RLA, SRE, RRA, ANC, ALR, ARR, SBX and the NOPs; the bus is told the cycles before
each access so the picture is drawn up to the exact colour clock of a write; unit tests for
arithmetic, decimal mode, cycles, memory, the stack and the undocumented ones), the TIA (`tia.rs`:
228 colour clocks a line drawn one at a time, the 40-bit playfield with reflect and score modes,
two players with their NUSIZ copies and sizes, reflection and delayed graphics, two missiles, the
ball, the priority order, the fifteen collision bits, horizontal motion with its 8-pixel bar, VSYNC
and VBLANK, the joystick buttons, and the two sound channels with their 4, 5 and 9-bit polynomial
counters at 31.4 kHz; a generated 128-colour NTSC palette), the RIOT (128 bytes, the interval
timer with its underflow, the joystick and console switches: START is Game Reset, SELECT is Game
Select, both difficulty switches on B), cartridges of 2 to 32 KB with the F8, F6, F4, FA, E0 and 3F
bank switching schemes picked by size and signature, and the Superchip RAM when a cartridge's
banks start blank. The frame is whatever the program draws between two VSYNCs: 160 x 210 lines
from the top. Save states, rewind, cheats (raw `80-FF`), RetroAchievements (id 25), online play
and the phone come with it; about 16x real speed on a desktop core (every colour clock is
emulated). Not there yet: paddles, the keypad, the FE / DPC / E7 mappers, PAL colours, the late
HMOVE quirks that a few games exploit.

## Our Atari 7800 core

`cores/src/a78/`: the 2600's 6502 (with a non-maskable interrupt added for the display list
interrupt) at 1.79 MHz, MARIA (`maria.rs`: the display list list walked zone by zone with the
offset, DLI and holey-DMA flags; each zone's display list with its 4-byte headers and the 5-byte
ones for the write mode and the indirect character mode with one or two bytes per character; the
160-cell line turned into 320 pixels by the four read modes through eight palettes of three
colours plus the background; kangaroo mode; the cycles the fetches steal from the CPU; the
display list interrupt; the 256-colour palette), the TIA for the two sound channels and the
buttons, the RIOT for the timer, the joystick and the console switches (START is Pause, SELECT is
Select, both together are Reset; the one- and two-button modes the game selects), 4 KB of RAM
with its zero-page and stack shadows, and the cartridge as the .a78 header says: plain, SuperGame
banking with its RAM, extra-ROM and large variants, Absolute, Activision, and a POKEY at any of
its four addresses (`pokey.rs`: four channels off the 64 kHz, 15 kHz or 1.79 MHz clocks, 16-bit
pairs, pure tones and the 4 / 5 / 9 / 17-bit noises). No BIOS: the cartridge is mapped at reset.
320 x 224 of the 262 lines. Save states, rewind, cheats (raw `1800-27FF`), RetroAchievements
(id 51), online play and the phone come with it; very fast (only the lines' fetches cost). Not
there yet: the high-score cartridge, the light gun, the SOUPER mapper, PAL timing.

## Our Atari Lynx core

`cores/src/lynx/`: the 65C02 (`cpu.rs`: the CMOS set with its own cycle counts, unit tests),
Mikey (`mikey.rs`: the eight timers with their linking chain, timer 0 as the line and timer 2 as
the frame, the four audio channels with their 12-bit shift registers, taps, volume, integrate mode,
attenuation, pan and stereo, the interrupt flags, the system control and port bits that drive the
cartridge, a loopback UART, the display DMA of 80 bytes a line into 102 lines, the 16-colour
palette), Suzy (`suzy.rs`: the sprite control blocks chained in RAM, the four quadrants, 8.8
scaling with stretch and tilt, packed and literal data of 1 to 4 bits a pixel, the eight sprite
types with their collision rules, the collision buffer and depository, the everon bit, the
16 x 16 multiplier with accumulate and the 32 / 16 divider, the joystick with the left-handed
swap), 64 KB of RAM, the memory map register, and the cartridge addressed through its 8-bit
shifter and 11-bit counter from the .lnx header's page sizes (or guessed for bare files). No boot
ROM is needed: the console's boot code only decrypts the cartridge's first frame with a public key
and jumps to it, and that decryption (51-byte blocks cubed modulo the published 408-bit key, the
running sums) is done here directly; BLL "BS93" homebrew loads straight into RAM. Games whose
header asks for a vertical hold come out turned, 102 x 160, with the pad turned. Controls: A and B,
Option 1 on L or X, Option 2 on R or Y, Pause on START. Save states, rewind, cheats (raw
`0000-FFFF`), RetroAchievements (id 13), online play and the phone come with it. Not there yet:
the cartridge EEPROM saves, the ComLynx cable, the LCD ghosting look, PAL.

## Our Mega Drive core

`cores/src/md/`: the 68000 (`m68k.rs`: every instruction of the original chip with its
addressing modes, the user and supervisor stacks, the condition codes, the exceptions and the
seven interrupt levels with autovectors, the standard cycle counts; unit tests for arithmetic and
flags, multiply and divide, shifts, BCD, memory forms, MOVEM, the stack, DBcc, bit instructions,
traps, interrupts and privilege), the Z80 of the Master System core as the sound CPU (its 8 KB,
the FM and PSG ports, the bank register and the 32 KB window into the 68k's space, the bus
request and reset), the VDP in mode 5 (`vdp.rs`: VRAM, the 64 colours, the vertical scroll RAM,
two planes of 32 to 128 cells with full, per-cell and per-line horizontal scroll and full or
two-cell vertical scroll, the window, 80 sprites with their link list, sizes, masking and
per-line limits, the priority order and the shadow / highlight mode, the control port's two-word
commands, the data port with auto-increment, the three DMA kinds, the status register, the HV
counter, the line and frame interrupts, 256 or 320 by 224 or 240), the YM2612 (`ym2612.rs`: six
channels of four operators with the eight algorithms and feedback, envelopes with key scaling and
SSG-EG, detune and multiple, the LFO's tremolo and vibrato, channel 3's own operator frequencies,
the two timers, the DAC on channel 6, panning; the sine, power and envelope tables generated as the
chip's, checked against the public Genesis Plus GX source), the SN76489 of the Master System core,
the two controller ports with the 3- and 6-button pad protocol, 64 KB of work RAM, the cartridge
with the header's save RAM range (or the bank register choosing between ROM and RAM when they
overlap) and the 512 KB bank mapper of the largest games. No TMSS ROM. Save states, rewind,
cheats (raw `FF0000-FFFFFF`), RetroAchievements (id 1, work RAM then save RAM), online play and the
phone come with it. Not there yet: Sega CD and 32X (those stay on the libretro cores), the
interlaced double-resolution mode, the Master System mode of the VDP, EEPROM saves, PAL timing,
the exact DMA bandwidth (transfers complete at once).


## Our Super NES core

`cores/src/snes/`: the 65C816 (`cpu.rs`: every instruction and addressing mode, the 8- and 16-bit
widths of the M and X flags, the direct page and the stack in bank 0, the data and program banks,
emulation mode, decimal arithmetic, the block moves, the interrupts with their native and emulation
vectors, time counted by the bus at 6, 8 or 12 master clocks per access; unit tests), the SPC700
(`spc700.rs`: all 256 instructions with the chip's cycle counts, the bit instructions, the word
operations on YA, MUL and DIV with the original's odd quotient, decimal adjust, TCALL and PCALL;
unit tests), the sound unit (`apu.rs`: 64 KB, the three timers, the four ports, and in place of the
64-byte boot ROM a high-level version of the same upload handshake: $AA $BB, $CC with the
destination, bytes acknowledged by their index, the jump; tested with an upload), the S-DSP
(`dsp.rs`: eight voices of BRR samples with the four filters, Gaussian interpolation from the chip's
512-entry table, ADSR and GAIN envelopes stepped by the rate counter, pitch modulation, noise, the
echo buffer in the sound RAM with its 8-tap FIR and feedback, main and echo volumes, the key-on
delay; rules checked against the public snes9x source), the S-PPU (`ppu.rs`: modes 0-7 with the
offset-per-tile modes, the 512-pixel modes 5 and 6 and pseudo-hires blended down to 256, mode 7 with
EXTBG, 8x8 and 16x16 tiles, the four tilemap sizes, mosaic, 128 sprites with the 32 per line and 34
tiles per line limits and the priority rotation, the two windows with their logic on every layer
and on colour math, main and sub screens, add and subtract with halving, clip and prevent windows,
direct colour, brightness, forced blank, the H/V latch) and the machine (`mod.rs`: 128 KB of work
RAM and its port, the eight DMA channels with the transfer patterns and HDMA direct and indirect
tables, NMI and the H/V timer IRQ, the joypads by hand or auto-read, the multiplier and divider,
open bus, LoROM / HiROM / ExHiROM found from the header with its battery RAM size, ROM mirroring).
The SPC700 is kept in step with the main CPU at every port access. Save states, rewind, cheats (raw
`7E0000-7FFFFF`), RetroAchievements (id 3, work RAM then save RAM), online play and the phone come
with it. Cartridges with a coprocessor (SA-1, Super FX, DSP-1..4, Cx4, S-DD1, SPC7110, ST01x) are
refused by the core and the player falls back to snes9x. Not there yet: interlace, the sprite
vertical hires, the exact per-dot timing (the picture is drawn line by line, DMA completes at the
bus rate but without the PPU in between), PAL.

## Our PlayStation core

`cores/src/psx/`: the R3000A (`cpu.rs`: the MIPS I instructions with the branch delay slot and the
load delay slot, the multiplier and divider, COP0 with the status, cause, EPC and bad-address
registers and every exception, cache isolation; unit tests), the GTE (`gte.rs`: the 64 registers
with their widths and FIFOs, every command with the documented formulas, the chip's Newton-Raphson
division from its table, the 44-bit accumulator overflow flags and all the saturation flags, the
MVMVA quirks; unit test), the GPU (`gpu.rs`: 1 MB of VRAM, flat and Gouraud polygons textured in
4, 8 or 15 bits through the palette, modulated or raw, the four semi-transparency modes, dithering,
lines and polylines, rectangles and sprites with the flips, fills and copies in both directions,
texture window, drawing area and offset, mask bits, the display area and ranges, every resolution,
15 and 24-bit colour), the SPU (`spu.rs`: 24 ADPCM voices with the four filters, Gaussian
interpolation from the chip's table, ADSR with the documented step and counter rules, pitch
modulation, noise, the reverb unit with its formula at 22050 Hz, CD audio with the volume matrix,
the capture buffers, manual and DMA transfers, the IRQ address), the CD-ROM controller (`cdrom.rs`:
the four ports and the index, parameter, result and data FIFOs, the interrupt flags and their
acknowledgement, every command with its first and second responses at the documented delays, data
sectors in 800h or 924h form at single or double speed, XA-ADPCM decoded and resampled to the SPU,
CD-DA, GetID as a licensed disc; discs from a .cue with its tracks, a bare .bin / .img or a .iso,
read from the file as the game asks), the MDEC (`mdec.rs`: the quantisation and scale tables,
run-length decoding, the documented IDCT, YUV to RGB in 15 or 24 bits, monochrome 4 and 8 bits) and
the machine (`mod.rs`: 2 MB of RAM and the scratchpad, the interrupt controller, the seven DMA
channels with the linked lists and the ordering table, the three timers with their clocks and sync
modes, the controller port with the digital pad protocol and a memory card with the read, write and
ID commands, the memory card as the game's save). The BIOS comes from the bios folder on the games
card (`scph1001.bin`, `scph5501.bin`, `scph7001.bin` or any other SCPH dump); nothing of it is in
the image or the repository. A PS-X EXE runs without a BIOS (the test sample is one). The CPU runs
through a recompiler (`jit/`): basic blocks of R3000A code become native code, x86-64 on the PC and
AArch64 on the console, from one compiler over two small backends. Registers stay in memory, RAM
reads and writes have their fast path inline (stores check the cache-isolation bit and a table of
pages holding code, whose blocks a write throws away), the load delay slot is exact (the value waits
in a register, and across blocks in the CPU's own delay fields), branches carry their delay slot,
exceptions report the exact address, and the GTE, COP0, divisions and everything outside RAM go
through small helpers. The interpreter stays for the web build, for code outside RAM and the BIOS,
and as `CARTRIDGE_PSX_INTERP=1`. A test runs 200 random instruction streams on both and compares
registers and memory. On a desktop core the recompiler runs the bench loop at about 30x real speed
(the interpreter 6x), and the run on GitHub's ARM machine confirmed the AArch64 backend: all 200
random programs agree there too, 2693% against 438% interpreted. The player now picks our core first
for PlayStation discs and pcsx_rearmed when ours refuses the image (.chd, .pbp); until the console
has shown it with a real disc, `CARTRIDGE_PSX_LIBRETRO=1` in the player's environment puts pcsx_rearmed
first again (over SSH: `CARTRIDGE_PSX_LIBRETRO=1 cartridge-play ...`). Save states,
rewind, cheats (raw `80000000-801FFFFF`), RetroAchievements (id 12) and the phone come with it.
Not there yet: .chd and .pbp images (they fall back to pcsx_rearmed), the analog pad, the second
port and multitaps, the CD-ROM's exact seek times, per-pixel GPU timing (polygons draw at once), the
24-bit display is only from VRAM transfers, PAL timing is approximate, the sweep volume mode of the
SPU.
## The other consoles: libretro cores in our player

Our own cores play Game Boy, Game Boy Color, NES, Game Boy Advance, DS, Master System, Game
Gear, PC Engine, Neo Geo Pocket, WonderSwan, Virtual Boy, Atari 2600, Atari 7800, Lynx, Mega Drive, Super NES and PlayStation. For the rest the native
player is also a **libretro host** (`player/src/libretro.rs`): the backend hands it a core file
(`--core x_libretro.so`) and the player runs the core with its own screen, sound, buttons and menus,
so save states, rewind, cheats, screenshots, the Buttons page, online play (lockstep) and
achievements work the same way. Cores that render with the GPU (`SET_HW_RENDER`: N64, PSP,
Dreamcast) get an OpenGL ES window, a framebuffer of ours to draw into and their `context_reset`;
the player then composes that framebuffer's texture like any picture. The player's drawing goes
through a canvas (`player/src/canvas.rs`) with two backends, SDL's renderer and OpenGL ES 2
(`--gl` forces the latter for any core, which the CI test does under Xvfb).

| System (folder, extensions) | Core | From |
|---|---|---|
| Super NES (`snes`: .sfc .smc) runs on our own core; cartridges with a coprocessor (SA-1, Super FX, DSP, Cx4, S-DD1, SPC7110) fall back to the libretro core | snes9x (stays as the fallback) | Debian package |
| Sega CD (`segacd`: .cue .chd); Mega Drive (`md`: .md .gen .bin), Master System (`sms`) and Game Gear (`gg`) run on our own cores | genesis_plus_gx (stays as the fallback) | Debian package |
| WonderSwan (`ws`: .ws .wsc) and Virtual Boy (`vb`: .vb) run on our own cores | beetle wswan / vb stay installed as fallbacks | Debian packages |
| PlayStation (`psx`: .cue .chd .pbp .m3u) runs on our own core from a .cue/.bin, .bin or .iso image with the BIOS from the bios folder; .chd and .pbp images fall back to the libretro core | pcsx_rearmed (stays as the fallback) | Libretro cores workflow |
| PC Engine CD (`pcecd`: .cue .chd; HuCards `pce` run on our own core) | beetle pce fast | Libretro cores workflow |
| Atari 2600 (`a26`), 7800 (`a78`), Lynx (`lynx`: .lnx) and Neo Geo Pocket (`ngp`: .ngp .ngc) all run on our own cores | stella2014, prosystem, handy and beetle ngp stay built as fallbacks | Libretro cores workflow |
| Sega 32X (`32x`) | picodrive | Libretro cores workflow |
| Nintendo 64 (`n64`: .n64 .z64 .v64) | mupen64plus-next (GLES) | Libretro cores workflow |
| PSP (`psp`: .cso .iso .pbp) | PPSSPP (GLES) | Libretro cores workflow |
| Neo Geo (`neogeo`: .zip), arcade (`arcade`: .zip) | fbneo | Libretro cores workflow |
| MSX (`msx`: .mx1 .mx2 .cas, or a folder msx), Amiga (`amiga`: .adf .hdf .lha .ipf .uae), Commodore 64 (`c64`: .d64 .t64 .prg .crt .g64), ZX Spectrum (`zx`: .tzx .z80 .sna .szx .trd), DOS (a folder dos), Saturn (a folder saturn: .cue .chd; slow on this chip), ColecoVision (`coleco`: .col), Intellivision (`intv`: .int), Vectrex (`vectrex`: .vec), Pokémon Mini (`pokemini`: .min), Game & Watch (`gw`: .mgw), Odyssey² (a folder o2), Atari 5200 (`a5200`: .a52), Atari 8-bit (`a800`: .xex .atr), Channel F (a folder channelf), Supervision (`supervision`: .sv) | bluemsx / fmsx, puae, vice_x64, fuse, dosbox_pure, yabause, gearcoleco, freeintv, vecx, pokemini, gw, o2em, a5200 / atari800, freechaf, potator | Libretro cores workflow |

The cores live in `/opt/cartridge-shelf/cores/` on the console (`CARTRIDGE_CORES` overrides; a PC
checkout uses `rg40xxv/cores-bin/`, git-ignored). Debian's cores are installed by the image build;
the others are cross-built by `.github/workflows/libretro-cores.yml` (`tools/build_cores.sh`) and
kept on the repository's `cores-arm64` release, from which the image build fetches them. A system
whose core is not there simply plays nowhere, as before.

**BIOS files** some systems need go in a `bios` folder on the games card: PlayStation `scph1001.bin`
(or 5501 / 5500 / 7001), Sega CD `bios_CD_U.bin` / `_E` / `_J`, PC Engine CD `syscard3.pce`, MSX `MSX.ROM` and `MSX2.ROM`,
Amiga `kick34005.A500` / `kick40068.A1200`, Saturn `saturn_bios.bin` (or `sega_101.bin` / `mpr-17933.bin`),
ColecoVision `colecovision.rom`, Intellivision `exec.bin` and `grom.bin`, Odyssey² `o2rom.bin`, Atari 5200 `5200.rom`,
Atari 8-bit `ATARIXL.ROM` and `ATARIBAS.ROM`, Channel F `sl31253.bin` and `sl31254.bin`,
Neo Geo `neogeo.zip`. The shelf says which file is missing when a game needs one; none ship with
the image. Discs and zips are filed by their folder name, so a `.cue` under `psx` is a PlayStation
game and one under `segacd` a Sega CD game.

Buttons: the console's A/B/X/Y map to libretro's, L1/R1 to L/R, and L2/R2 go to the game on
PlayStation, N64, PSP, Dreamcast, Neo Geo and arcade (hold MENU with L2 to rewind and with R2 to
fast-forward there); elsewhere L2/R2 stay rewind and fast-forward. Both sticks reach cores that read
analog controls. Cheats for these systems are passed to the core as typed (Game Genie, Action Replay,
Pro Action Replay… whatever the core decodes). RetroAchievements work for the cartridge systems whose
RA memory layout starts at work RAM (SNES, Mega Drive, SMS, Game Gear, 32X, PC Engine, NGP,
WonderSwan, Virtual Boy, Atari); discs, N64 and arcade hash their games differently on RA and are
left out until that is written. Core options: the pause menu's **Core options** page lists the
useful settings first (resolution, frame skip, region, CPU core, renderer, BIOS, controller kinds,
dip switches; "All settings…" shows the rest), each with its description, the current value and
how many there are; left / right
cycles it and the core picks it up at its next frame; changes are kept per core in
`data/libretro/<core>.opt`. Underneath: a few speed-first defaults in `libretro.rs`, then
`<core>.opt` next to the core (the console's own tuning), then the user's file.
`cartridge-play --options` prints a core's options, changes the first and saves (tests).

The DS core's 3D rasteriser runs on a second core: at vblank the polygon list, the registers and a
copy of the textures go to a thread, and the frame is joined before the first line that reads it
(and at the end of every frame), so save states and pictures are exactly what one core would give.
`CARTRIDGE_3D_SYNC=1` keeps it on one core, for comparisons. `cores/src/samples.rs` holds a 3D
sample (a green triangle every frame) used by the state tests and `emu-bench` (`nds3d`).

CI test (`test-player.sh`): a Master System program made in the script paints the screen red; the
player runs it through Debian's genesis_plus_gx on the x86 runner and checks the picture's colour.

## Everything the stock firmware has

The console's own firmware (and the community images) offer a few things beyond games. Since the
24 December builds the shelf has them all:

- **Favourites.** A game's menu adds it to (or takes it out of) the favourites; the consoles row
  then starts with a Favourites shelf. The web shelf has the same item.
- **Search.** MENU → Search types a name on the on-screen keyboard; the shelf shows the matching
  games and the count in the corner says `12 · "mario"`. An empty search clears it.
- **The System apps shelf.** The consoles row starts with a System apps entry, left of All games:
  pick it and the shelf shows five cases, Music, Videos, Pictures, Books and Files. A opens the app.
- **Media.** The Music, Videos, Pictures and Books apps list the files on the games cards, from
  folders named `music`, `videos`, `pictures` and `books` (subfolders too; the French, Dutch,
  German and Spanish names work as well). Music and videos play with mpv on top of the shelf,
  driven by the pad: A pauses, left and right seek 10 s (L2 / R2 a minute), L and R change track,
  up and down set the volume, X cycles subtitles, Y the audio track, B or START leaves. Music plays
  the whole folder from the chosen track and loops; a video resumes where it was left. Pictures
  show behind the shelf with next and previous. Text and PDF books open in the manual reader.
- **Files.** The Files app browses the games cards: folders first, sizes, `..`, a new folder from the
  keyboard. On a file or folder: open, move to another folder of its card (across cards a file is
  copied then removed), or delete after a confirmation. Only empty folders can be deleted, and the
  backend refuses any path outside the cards.
- **Languages.** MENU → Language cycles English, Français, Nederlands, Deutsch, Español. The
  menus, notes, titles and messages are translated as they are drawn (`shelf/src/lang.rs`); a
  text without a translation stays in English, so a new feature never shows a blank.
- **The systems.** The home computers and classic consoles the stock firmware has (MSX, Amiga,
  C64, ZX Spectrum, DOS, Saturn, ColecoVision, Intellivision, Vectrex, Pokémon Mini, Game & Watch,
  Odyssey², Atari 5200 and 8-bit, Channel F, Supervision) come as libretro cores, see the table
  above.

What the stock firmware has that we do not: nothing we know of. What we have that it does not:
the 3D shelf, our own cores with the recompiler, link cables and online play, achievements,
cheats, the manual reader, save sync, PortMaster, the update from a card, and the Android app.

## The same shelf as an Android app

`android/` wraps this branch's backend (built for arm64 Android as `libcartridge.so`) and web shelf
in a WebView; the "Android app build" workflow makes `CartridgeShelf.apk` on every push that touches
`android/`, `app/`, `native/` or `cores/` (Actions → Android app build → latest run → download
`cartridge-shelf-android`). Install it from the phone's browser or file manager (allow installs from
that app when asked), put ROMs in a `ROMs` folder in the phone's storage (any subfolders) or on an
SD card, and let it manage all files when it asks. Game Boy, Game Boy Color, NES, Super NES, Mega
Drive, Game Boy Advance and N64 play in the shelf's own web player; DS, PlayStation, PSP, GameCube,
Wii, Wii U and 3DS open in an emulator app if one is installed (melonDS, DuckStation, PPSSPP,
Dolphin, Cemu, Azahar). Phones get the touch layout; a Bluetooth controller works as on the console.
The web player has caught up with the console's player: cheats (the shelf's list, including
"Find cheats online"), rewind (hold the rewind key or the controller's left trigger), turbo buttons
(Options → Turbo buttons), screenshots into the same gallery as on the console (the shelf's
cartridge menu shows them and can make one the cover), ROM patches (`.ips` / `.bps` next to the
game, applied in memory), manuals from the cartridge menu, Sync saves, and the DS touch screen under
your finger. With no controller connected the app shows on-screen controls, on the shelf (slide,
L/R to jump, A opens, B back, MENU) and in games (D-pad, A/B, X/Y on DS, L/R, Start/Select, menu,
rewind, fast-forward); they hide as soon as a controller connects. Options → On-screen controls
switches the game pad between the shelf's style and the look of the game's own console (Game Boy,
Game Boy Color, NES, Game Boy Advance, DS shell colours and button shapes). Still console-only: the native player itself, the stick light, the link cable and
online play through the player.

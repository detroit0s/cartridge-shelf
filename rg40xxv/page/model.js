// Cartridge Shelf OS on the RG35XX Pro: page content and the 3D model (Three.js r128). Units = mm.
{
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// ------------------------------------------------------------------ page content
const LAYERS = [
  ['Your games', 'The GAMES drive of the system card (exFAT, shown by Windows) or a second microSD in TF2: roms by console, bios, ports, music, videos, pictures, books, models', 1],
  ['Cartridge Shelf', 'The shelf drawn natively (Rust, SDL2, OpenGL ES): the 3D room, menus, Wi-Fi, updates, art; our Rust emulator cores in the native player', 1],
  ['Our system', 'Debian trixie: boot screen and chime, controls bridge, Wi-Fi, sound, saves on a separate layer', 1],
  ['Linux kernel 7.2 + drivers', 'Screen, buttons, GPU (Panfrost), sound, Wi-Fi, battery, HDMI. From ROCKNIX', 0],
  ['Bootloader', 'Mainline U-Boot for the H700 (LPDDR4). From ROCKNIX', 0],
];
$('layers').innerHTML = LAYERS.map(([t, d, ours]) =>
  `<div class="${ours ? 'ours' : ''}"><strong>${esc(t)}</strong><span>${esc(d)}<small>${ours ? 'ours' : 'reused, tested on this console'}</small></span></div>`).join('');

const FEATS = [
  ['Everything the stock firmware has', 'A System apps shelf (first in the consoles row: Music, Videos, Pictures, Books, Files as cases), favourites and a search, music and videos played by mpv on top of the shelf with the pad, pictures behind the shelf, text and PDF books in the manual reader, a file manager for the games cards (move, delete, new folder) and the menus in English, French, Dutch, German or Spanish. Plus the home computers and classic consoles of the stock firmware as libretro cores.'],
  ['Music player', 'System apps → Music: the songs on the cards on the left (X cycles the folders, Y searches), the playing one on a spinning record on the right with its time and a bar. A plays or pauses, left / right seek, L1 / R1 change track, SELECT shuffles, B leaves with the music on; a game stops it.'],
  ['Native 3D shelf', 'The same room as the PC, drawn with SDL2 + OpenGL ES, no browser: game cases with the cover on the lid (the selected one opens on its cartridge), the consoles row to filter by system (your own .glb console models from the PC app work here too, read from the games card), the game\'s artwork behind, four room themes, pixel fonts, the insert animation when a game starts, chip-style sounds.'],
  ['Our emulators, native', 'Game Boy, Game Boy Color, NES, Game Boy Advance, DS, Super NES, Master System, Game Gear, Mega Drive, PC Engine, Neo Geo Pocket, WonderSwan, Virtual Boy, Atari 2600, 7800 and Lynx on our own Rust cores, full screen, paced by the sound card. Pixel-perfect, fit or stretched; sharp or smooth; scanlines or LCD grid; all per game. Fast-forward on R2.'],
  ['The other consoles, same menus', 'The native player is also a libretro host: Super NES cartridges with a coprocessor (snes9x), Sega CD (genesis_plus_gx), 32X (picodrive), PC Engine CD (beetle), PlayStation discs ours refuses, .chd and .pbp (pcsx_rearmed), Neo Geo and arcade (fbneo), each with our pause menu, save states, rewind, cheats, screenshots, online play, achievements and a Core options page (every setting the core has, changed live, kept per core). BIOS files go in a bios folder on the games card; the shelf names the missing one. N64 (mupen64plus-next) and PSP (PPSSPP) render with the GPU into a framebuffer of ours, composed like any picture. Sixteen more systems through their libretro cores: MSX, Amiga, Commodore 64, ZX Spectrum, DOS, Saturn (slow on this chip), ColecoVision, Intellivision, Vectrex, Pokémon Mini, Game & Watch, Odyssey², Atari 5200 and 8-bit, Channel F, Supervision.'],
  ['Save states, rewind, cheats', 'Quick save and load in the pause menu; leaving a game keeps an auto state, so the shelf offers Continue or Start over. Hold L2 to rewind the last half minute. Cheats per game (GameShark, Game Genie, CodeBreaker, raw address:value), typed on the console, toggled in the pause menu.'],
  ['Art by itself', 'With a SteamGridDB key (a file on the card, or typed in), covers and backgrounds for games without them download in the background whenever the console is online. Browse covers and Browse backgrounds in a game\'s menu show SteamGridDB\'s choices as a grid of thumbnails, A takes one; Download all art restarts the fetch for everything still missing.'],
  ['Wi-Fi and Bluetooth', 'Wi-Fi networks with an on-screen keyboard for the password. Bluetooth: pair controllers (they work on the shelf and in games) and headphones or speakers.'],
  ['Copy games over Wi-Fi', 'MENU → Copy games shows an address and a 4-digit code; drop ROM files on that page from any phone or PC and they appear on the shelf by themselves. A second microSD card works too.'],
  ['Online play nearby', 'Play online in a game\'s menu hosts it; Join a game nearby on another console (or a PC running the player) lists it. The game comes from the host; both run in lockstep. NES: the guest is controller 2.'],
  ['RetroAchievements', 'Log in on the console; GB, GBC, NES and GBA games are looked up by ROM hash and their achievements checked every frame, with a banner on each unlock. Softcore, since save states are allowed.'],
  ['The console\'s own things', 'Battery in the corner, volume rocker, MENU + volume for brightness, sleep on the power button, screen off when idle, the stick\'s RGB ring on consoles that have one (effect, colour, brightness; the RG35XX Pro\'s sticks are unlit), mini-HDMI from the kernel, CPU and GPU kept at full clock.'],
  ['Updates from a card', 'Every build also makes an update folder: copy it to the games card, pick System update, restart. Checksums first; the previous system stays on the card for a rollback.'],
  ['PC game ports', 'MENU → Get ports reads PortMaster\'s catalogue (1500+ ports), downloads the one you pick over Wi-Fi with PortMaster\'s runtime, and it appears on the shelf as a PC port. Experimental: each port may or may not run on this OS.'],
  ['Try it before it arrives', 'A simulator with the RG35XX Pro\'s buttons and two sticks around the real shelf: on a PC, on a phone (tap the buttons), or as one offline HTML file that works from a double-click, with a pretend console behind it (sample games, Wi-Fi, ports, cheats). This page exists as an offline file too.'],
  ['Link cable over Wi-Fi', 'Host a link cable from a Game Boy game; a friend joins with their own game. Both Game Boys run on both consoles with the cable emulated between them, in step over Wi-Fi: trades, battles and two-player games, each side keeping its own save. The PC app can be one end.'],
  ['Sync saves with the PC', 'One device shows an address and a code, the other connects: saves, states, cheats and button maps go both ways, newer wins. Play on the PC, continue on the console.'],
  ['DS stylus, buttons, turbo, patches', 'The right stick is the DS stylus (R3 taps). Pause menu → Buttons remaps any button and makes it turbo, per game. An .ips or .bps next to a game patches it in memory. At 3% battery the game saves itself and closes.'],
  ['Screenshots, manuals, cheats online', 'MENU + X takes a screenshot; they show behind the shelf and can be the cover (a game without one shows its latest shot). A .txt or .pdf next to the game is its manual, read in the menu. Cheats are looked up by name in the libretro database.'],
  ['Updates over Wi-Fi, TV, shelf looks', 'System update fetches the latest build from GitHub with a token on the card. With HDMI plugged in the shelf scales to the TV. The plank comes in wood, oak, metal, black or holiday red.'],
  ['On your phone too', 'CartridgeShelf.apk (built on CI from the same branch) is the shelf as an Android app: ROMs in a ROMs folder or on the SD card, phone layout. Its player has caught up with the console\'s: cheats, rewind, turbo buttons, screenshots into the gallery, .ips/.bps patches, manuals, save sync with the console, DS touch screen under your finger, and on-screen controls on the shelf and in games (D-pad, A/B, X/Y, L/R, Start/Select, menu, rewind, fast-forward) that hide when a controller connects, in the shelf\'s style or looking like the game\'s own console (an option in the player). PlayStation, PSP, GameCube and the like open in an emulator app if installed. Console-only: the native player, the stick light, the link cable.'],
  ['Also', 'Stats & achievements of the shelf itself, factory reset from a file, SSH for development, and the web shelf kept as a fallback.'],
];
$('feats').innerHTML = FEATS.map(([t, d]) => `<div><b>${esc(t)}</b><span>${esc(d)}</span></div>`).join('');

const KEYS_SHELF = [['◀ ▶', 'slide along the shelf'], ['L1 / R1', 'jump five games'], ['A', 'open the cartridge: Play / Continue, Start over, Play online, link cable, Cheats, Add to favourites, Browse covers / backgrounds, Manual, Screenshots, Remove'], ['▼', 'the consoles row: System apps first (Music, Videos, Pictures, Books, Files as cases), then All games, Favourites and each console'], ['START or MENU', 'the main menu: Search, Sort, Room, Wi-Fi, Shelf, Language, System update, Bluetooth…'], ['B', 'back'], ['Volume keys', 'volume; with MENU held, brightness'], ['Power', 'short press: sleep; 5 s: off']];
const KEYS_GAME = [['D-pad, A, B, X, Y, L1, R1, Start, Select', 'the game (A confirms, B cancels, as printed)'], ['Left stick', 'the D-pad as well, for games that want one; the right stick is free for ports'], ['Right stick + R3', 'DS: the stylus on the bottom screen, R3 taps'], ['MENU (tap)', 'pause menu: resume, save / load state, cheats, buttons (remap, turbo), screenshot, scaling, filter, overlay, quit'], ['L2 (hold)', 'rewind, 3x backwards'], ['MENU held + R1 / L1', 'quick save / quick load'], ['MENU held + X', 'screenshot'], ['R2 (hold)', 'fast-forward, 4×'], ['SELECT + START held 1 s', 'back to the shelf'], ['L2, R2 on PlayStation, N64, Neo Geo, arcade', 'the game\'s own triggers; rewind and fast-forward move to MENU + L2 / R2'], ['Volume keys', 'volume; with MENU held, brightness']];
$('keys-shelf').innerHTML = KEYS_SHELF.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');
$('keys-game').innerHTML = KEYS_GAME.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');
const KEYS_TOUCH = [['Shelf: L · MENU · R, D-pad, A, B', 'the same as the console\'s buttons; the shelf sits above the pad in portrait, the pad lies around it in landscape'], ['Game: ◀◀ · MENU · ▶▶, D-pad, A, B (+ X, Y on DS), L, R (GBA, DS), SELECT, START', 'rewind, pause menu and fast-forward on the top row; fingers slide between buttons, short taps count, a tiny vibration on each press'], ['Options → On-screen controls', 'Shelf style, or Like the original console: grey Game Boy with magenta A/B, purple Color, grey NES with red buttons, indigo Advance, white DS'], ['A controller connects', 'the touch pad hides by itself (Bluetooth or USB-C)'], ['DS', 'the bottom screen is touched directly; the pad is for the buttons']];
$('keys-touch').innerHTML = KEYS_TOUCH.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const STATUS = [
  ['done', 'Card image builds automatically on GitHub (about 300 MB)'],
  ['done', 'GPU, joypad and screen drivers checked in every build'],
  ['done', 'Boots into the shelf with the Cartridge boot screen and chime (built, not yet run on the console)'],
  ['done', 'Built-in buttons and sticks work as a standard gamepad (tested with a virtual gamepad; the Pro\'s tree declares four stick axes)'],
  ['done', 'Games from the second card, Wi-Fi from a file, factory reset'],
  ['done', 'Native game player: our cores full screen with sound and saves (tested in CI, not yet on the console)'],
  ['done', 'Wi-Fi settings screen with an on-screen keyboard (tested in the PC simulator)'],
  ['done', 'Battery level, volume keys, brightness (MENU + volume), sleep, screen off when idle'],
  ['done', 'Save states: Continue / Start over, quick save and load in a game (all four cores, tested bit for bit)'],
  ['done', 'System updates from the games card, no reflash (old system kept for rollback)'],
  ['done', 'Native shelf: the same room as the PC (cases with opening lids, consoles row, artwork background, insert animation, pixel fonts), drawn with SDL2 + OpenGL ES, no browser'],
  ['done', 'Covers and backgrounds from SteamGridDB download by themselves when the console is online'],
  ['done', 'Pause menu in games: save/load state, scaling, filter, scanlines / LCD grid, per game'],
  ['done', 'Bluetooth controllers and headphones; copy games over Wi-Fi from any browser; PC game ports folder; stats & achievements'],
  ['done', 'Online play on the local network: host from a game, join from the menu, lockstep with checksums'],
  ['done', 'RetroAchievements: log in on the console, achievements checked every frame in GB / GBC / NES / GBA games, unlock banners'],
  ['done', 'Get ports: built-in PortMaster downloader (catalogue, search, progress, runtime fetched once)'],
  ['done', 'Stick light: the RGB ring (effect, colour, brightness), remembered across boots; for the RG40XX V, the Pro\'s sticks have no light'],
  ['done', 'Your own .glb console models (the PC app\'s models folder) on the native shelf: read from the card, turned, scaled and textured like on the PC'],
  ['done', 'Rewind (hold L2) and cheats (GameShark, Game Genie, CodeBreaker, raw), with a Cheats screen on the shelf and in the pause menu'],
  ['done', 'Handheld mode: compact 640×480 menus, lighter 3D (no shadows, plain materials, 30 fps idle), CPU/GPU tuning'],
  ['done', 'Simulator for a phone or a PC drawn as the RG35XX Pro (two draggable sticks), plus offline HTML copies of the simulator and this page in the repository'],
  ['done', 'Image 20261222-904298e built, tested in the cloud (cores, save states, cheat codes, controls, player, online play, achievements engine, shelf render): everything above is in it'],
  ['done', 'The console: an RG35XX Pro (same chip and screen resolution as the RG40XX V, ordered for 24 Dec after the V was cancelled). The image is built for it; the RG40XX V stays a build option'],
  ['done', 'This page and the simulator redrawn as the RG35XX Pro from product photos: body, screen, two sticks, side-by-side shoulders, three shell colours'],
  ['done', 'Thirteen more: low-battery save, per-game buttons and turbo, ROM patches, DS stylus, screenshots as covers, cheats from the libretro database, manuals, shelf looks, save sync with the PC, updates over Wi-Fi, link cable over Wi-Fi, TV mode (all tested in the simulator)'],
  ['done', 'Image 20261223-e5290fd for the RG35XX Pro, with everything above (the phone work included), built on CI (Pro device tree, poppler for PDF manuals, all tests green), checksums verified, downloaded; superseded the same evening by f0e848e below'],
  ['done', 'The same shelf as an Android app: CartridgeShelf.apk built on CI from this branch (web shelf + backend in a WebView), installed from the phone, ROMs from a folder or the SD card, emulator apps for the newer consoles'],
  ['done', 'The phone\'s player caught up with the console\'s: cheats, rewind, turbo buttons, screenshots into the gallery, ROM patches, manuals, save sync, DS touch (all tested in the simulator)'],
  ['done', 'Touch controls on the phone: a pad on the shelf (L, MENU, R, D-pad, A, B) and in games (plus rewind, fast-forward, X/Y on DS, L/R, Select/Start), in the shelf\'s style or looking like the game\'s own console, hidden when a controller connects. First try on a phone found the shelf pushed half off the screen; fixed, the APK rebuilt from e5290fd'],
  ['done', 'This page\'s 3D model has an Inside view: the console pulled apart in layers (front shell, screen panel, membranes, main board with its chips, slots, ports and stick modules, battery, back grip with the shoulder boards), each part named on hover; an approximation from how this console family is built'],
  ['done', 'Libretro host in the native player: sixteen more systems (SNES, Mega Drive family, PC Engine, PlayStation, Neo Geo and arcade, the small handhelds, Atari) play with our menus, saves, states, rewind, cheats and achievements. Debian\'s cores go in the image, the rest (pcsx_rearmed, beetle PCE and NGP, stella, handy, prosystem, picodrive, fbneo: all eight built first time, 17 MB) are cross-built by a Libretro cores workflow onto a release the image build fetches (tested in CI and on the PC with the real genesis_plus_gx core and a Master System program; not yet on a console)'],
  ['done', 'Our own PlayStation core: the R3000A with both delay slots, COP0 and every exception (unit tests), the GTE with the documented formulas, the chip\'s division table and all the flags (unit test), a software GPU (textured, shaded and semi-transparent polygons, lines, rectangles, fills and copies, texture window, mask bits, dithering, every display mode, 15 and 24-bit), the SPU (24 ADPCM voices with Gaussian interpolation from the chip\'s table, ADSR as documented, pitch modulation, noise, the reverb formula, CD audio), the CD-ROM controller (all commands with their timings, data and XA-ADPCM sectors, CD-DA, discs from .cue/.bin, .bin or .iso read as the game asks), the MDEC, DMA with linked lists, timers, the digital pad and a memory card as the save. The BIOS comes from the bios folder on the card, never from the image. The CPU now runs through our own recompiler: blocks of R3000A code become native code (x86-64 on the PC, AArch64 on the console) from one compiler over two small backends, with the RAM fast path inline, an exact load delay slot, branches carrying their delay slot and exceptions at the exact address; the GTE and everything outside RAM go through small helpers, and the interpreter stays behind it. A test runs 200 random instruction streams through both and compares registers and memory. On the PC the bench loop went from 6x real speed on the interpreter to 30x on the recompiler, and the ARM CI run then confirmed the AArch64 backend (all 200 random programs agree there too, 2693% against 438% interpreted), so our core is now first for PlayStation discs with pcsx_rearmed behind it for .chd and .pbp (CARTRIDGE_PSX_LIBRETRO=1 puts it first again). No real disc has run on it yet. Not yet: .chd/.pbp images, the analog pad, exact seek times'],
  ['done', 'Our own Super NES core: a complete 65C816 (unit tests), the SPC700 sound CPU with its 256 instructions and cycle counts (unit tests), timers and ports, a high-level stand-in for the boot ROM\'s upload handshake (tested with an upload), the S-DSP (BRR samples with the four filters, Gaussian interpolation from the chip\'s table, ADSR / GAIN envelopes on the rate counter, pitch modulation, noise, the FIR echo with feedback; rules checked against the public snes9x source), the S-PPU (modes 0-7 with offset-per-tile, the 512-pixel modes blended down, mode 7 with EXTBG, 16x16 tiles, mosaic, 128 sprites with the per-line limits, both windows with their logic, colour math with clip and prevent windows, direct colour, brightness), DMA and HDMA, NMI and the H/V timer IRQ, joypads, the multiplier and divider, LoROM / HiROM / ExHiROM with battery RAM. Cartridges with a coprocessor (SA-1, Super FX, DSP, Cx4, S-DD1, SPC7110) still go to snes9x. A red-screen sample in the state tests. Not yet: interlace, PAL, per-dot timing'],
  ['done', 'Our own Mega Drive core, the first of the big consoles: a complete 68000 (every instruction, the exceptions, the seven interrupt levels; unit tests), the Master System core\'s Z80 as the sound CPU with its bank window, the VDP in mode 5 (two planes with every scroll mode, the window, 80 sprites with their limits and masking, priority and shadow / highlight, the two-word control port, the three DMA kinds, the status and HV counter, line and frame interrupts, 256 or 320 by 224 or 240), the YM2612 (six channels of four operators, the eight algorithms, envelopes with SSG-EG, LFO, channel 3 mode, timers, the DAC; tables generated as the chip\'s and checked against Genesis Plus GX), the SN76489, 3- and 6-button pads, header save RAM and the 512 KB bank mapper. A red-screen sample in the state tests. Not yet: Sega CD and 32X (still on libretro), interlace, EEPROM saves, PAL'],
  ['done', 'Our own Atari Lynx core: a 65C02 (unit tests), Mikey (eight timers with their chain, four audio channels with 12-bit shift registers, taps, integrate mode, attenuation, pan and stereo, interrupts, the cartridge port bits, the display DMA and palette), Suzy (sprite control blocks chained in RAM, four quadrants, 8.8 scaling with stretch and tilt, packed and literal pixel data, the eight sprite types with their collision rules, the collision depository, the multiplier and divider), the cartridge shifter and counter from the .lnx header. No boot ROM: the console\'s boot code only decrypts the cartridge\'s first frame with a public key, and that is done here directly; BS93 homebrew loads straight in. Vertical games come out turned. Checked against the public Handy source; a red-screen sample in the state tests. Not yet: EEPROM saves, ComLynx'],
  ['done', 'Our own Atari 7800 core: the 2600\'s 6502 (with the display list interrupt added) and TIA sound, MARIA (display list lists walked zone by zone with the offset, interrupt and holey flags; display lists with 4-byte headers and the 5-byte write-mode and indirect-character ones; 160 cells to 320 pixels through the four read modes, eight palettes of three colours and the background; kangaroo mode; the cycles the fetches steal; the 256-colour palette), the RIOT timer and switches (START pause, SELECT select, both reset; one- and two-button modes), the .a78 header\'s cartridge types (SuperGame with RAM / ROM / large variants, Absolute, Activision) and a POKEY at any of its addresses. No BIOS needed. Checked against the public ProSystem source; a uniform-colour sample in the state tests, very fast (only the lines\' fetches cost). Not yet: the high-score cartridge, the light gun, PAL'],
  ['done', 'Our own Atari 2600 core: the 6507 with the exact 6502 cycle counts and the undocumented opcodes games use (unit tests), the TIA drawn one colour clock at a time (the 40-bit playfield with reflect and score modes, players with copies, sizes, reflection and delayed graphics, missiles, ball, priority, the fifteen collision bits, HMOVE with its 8-pixel bar, VSYNC and VBLANK, the two sound channels with their polynomial counters, a generated NTSC palette), the RIOT timer and switches (START = Game Reset, SELECT = Game Select), cartridges of 2 to 32 KB with the F8 / F6 / F4 / FA / E0 / 3F schemes and Superchip RAM. The frame is what the program draws between VSYNCs. A uniform-colour sample in the state tests, 16x real speed on a desktop core. Not yet: paddles, PAL colours, the rarer mappers'],
  ['done', 'Our own Virtual Boy core: the V810 (every instruction including the bit strings and the floats with their faults, five interrupt levels, the exceptions; unit tests), the VIP display (two framebuffers per eye in the console\'s column layout, 2048 characters, 16 maps, 32 worlds back to front in the normal, line-offset, affine and object modes with parallax, four object groups, the brightness registers, the frame of 397,824 clocks with its display regions, drawing span and status bits), the VSU sound (five 6-bit waves and the noise, envelopes, interval timers, sweep and modulation), timer, the pad read through its serial shift, 64 KB save RAM. The left eye in red on black. Checked against the public beetle-vb source; a red-screen sample in the state tests, 10x real speed on a desktop core: the heaviest of ours, a 20 MHz CPU. Not yet: the right eye (anaglyph or side by side), the link port'],
  ['done', 'Our own WonderSwan / Color core: the V30MZ (the 8086 set with the 80186 additions and the chip\'s own cycle counts; unit tests), the display (two tile layers in three pixel formats, 128 sprites with priority and two windows, grey pool and colour palettes, the sprite table latched a frame ahead like the hardware), four wave channels with voice, sweep and noise, sound and general DMA, two timers, the interrupt controller, keypad, clock, the owner\'s EEPROM, ROM banks and SRAM or EEPROM saves as the cartridge footer says; vertical games come out turned with the pad turned too. No BIOS needed. Checked against the public beetle-wswan source; a red-screen sample in the state tests, 100x real speed on a desktop core. Not yet: the link cable, the mono console\'s screen tint'],
  ['done', 'Our own Neo Geo Pocket / Color core: the TLCS-900/H (register banks, the register-code and memory prefixes, block moves, bit tests, multiply and divide, DMA control registers, software interrupts; unit tests), the K1GE / K2GE graphics (two planes, 64 chained sprites with three priorities, the window, colour and grey modes, negative), the T6W28 stereo sound with its two DACs, the Z80 sound CPU (our Master System one), timers with chaining, the interrupt controller, DMA, the clock, flash saves from the cartridge writes, and the BIOS replaced by stubs at its real entry points, checked against the public beetle-ngp source. A red-screen sample in the state tests, 48x real speed on a desktop core. Not yet: the BIOS system font, the link cable, sleep'],
  ['done', 'Sixteen more systems, the home computers and classic consoles the stock firmware has: MSX (blueMSX / fMSX), Amiga (PUAE), Commodore 64 (VICE), ZX Spectrum (Fuse), DOS (DOSBox Pure), Saturn (Yabause, slow on this chip), ColecoVision (Gearcoleco), Intellivision (FreeIntv), Vectrex (vecx), Pokémon Mini, Game & Watch, Odyssey² (O2EM), Atari 5200 and 8-bit (atari800), Channel F (FreeChaF), Supervision (Potator). Filed by extension or by a folder named after the system; the BIOS files they need are listed in the README; the cores are cross-built by the Libretro cores workflow (a core that fails to build is skipped and reported)'],
  ['done', 'The system card is flashed (24 Dec, 19:33): image 20261224-9b50e8b written to the 32 GB card by flash-card.ps1 (checked by reading the first megabyte back), with a 19.7 GB exFAT GAMES partition made from the PC (K:, with the bios, psx, segacd, pcecd, neogeo, arcade, n64, psp, dreamcast and ports folders and a README) and sgdb.txt on the CARTRIDGE drive (G:). One card for the OS and the games, like the stock firmware; STORAGE grows into the 8 GB gap at first boot. The system update that mounts GAMES on the console (build fdcaff5) goes in CARTRIDGE\\update, or arrives over Wi-Fi'],
  ['done', 'Image 20261224-fdcaff5 on the release: everything in 38d2b71 plus our PC Engine, Neo Geo Pocket, WonderSwan, Virtual Boy, Atari 2600, 7800, Lynx, Mega Drive, Super NES and PlayStation cores (the PlayStation one with its recompiler and first in line for discs), and the GAMES partition on the system card. Downloaded and verified: this is the one to flash a fresh card with (the earlier builds kept in old- folders)'],
  ['done', 'Favourites and search on the shelf: a game\'s menu adds it to the favourites and the consoles row starts with a Favourites shelf; MENU > Search types a name on the keyboard and the shelf shows the matching games (the count in the corner says so); an empty search clears it. The web shelf has the favourite toggle too.'],
  ['done', 'Media on the console: MENU > Media lists the music, videos, pictures and books in folders of those names on the games cards (subfolders, several spellings). Music and videos play with mpv on top of the shelf, driven by the pad (A pause, left/right seek, L/R track, up/down volume, X subtitles, Y audio, B or START leaves; music plays the folder from the chosen track, a video resumes). Pictures show behind the shelf with next and previous; .txt and .pdf books open in the manual reader. mpv joins the image.'],
  ['done', 'A file manager: MENU > Files browses the games cards (folders first, sizes, "..", a new folder from the keyboard); on a file or folder: open, move to another folder of its card (across cards a file is copied then removed) or delete after a confirmation. The backend refuses any path outside the cards; only empty folders can be deleted.'],
  ['done', 'Languages: MENU > Language cycles English, Français, Nederlands, Deutsch, Español. The menus, notes, titles, keyboard titles and messages are translated as they are drawn (shelf/src/lang.rs); a text without a translation stays in English. With the sixteen systems, that is everything the stock firmware offers.'],
  ['done', 'Image 20261224-5451bd3 on the release (24 Dec, 21:17): everything in fdcaff5 plus favourites, search, media (mpv in the image), the file manager and the five languages; CI green, the shelf test frame shows the new Search and Language entries. Downloaded and verified. The flashed card still carries 9b50e8b with the fdcaff5 update: its cartridge-update folder is to be replaced by this build\'s when the card is back in the PC, or the console installs it later. The sixteen new systems\' libretro cores are still building on their own workflow and join the next image.'],
  ['done', 'The System apps shelf: the consoles row starts with a System apps entry, left of All games (a slab with four tiles on the row); picking it shows five cases, Music, Videos, Pictures, Books and Files, and A opens the app. The same in the web shelf and the simulator (a gold stack for the Favourites, the apps slab first). Media and Files left the main menu. The sixteen new systems\' cores: 15 of 17 built on the cores workflow (Saturn / yabause and ColecoVision / gearcoleco failed); they join the next image.'],
  ['done', 'Image 20261224-2082942 on the release (24 Dec, 22:38): the System apps shelf, favourites, search, media, files, the five languages and the fifteen new libretro cores (Saturn and ColecoVision still missing). Downloaded and verified; its update replaced the one in CARTRIDGE\\update on the flashed card, checksum verified on the card (the reader dropped a 16-byte write twice; rewritten and checked). The card is ejected: it boots 9b50e8b, installs 2082942 from the card at the first start, grows STORAGE and mounts GAMES.'],
  ['done', 'The games card is organised (24 Dec, 23:15): roms\\<console> for the games (the 1593 copied games moved into it: gb, gbc, gba, nes, snes, nds, vb, n64, plus empty md, psx, segacd, pcecd, neogeo, arcade, psp, dreamcast), bios, ports, models, and music, videos, pictures, books for the System apps, with a README that says so. The first-boot script and flash-card.ps1 make the same layout on a fresh card. Card ejected.'],
  ['done', 'FIRST BOOT (25 Dec, 01:45): the console shows the ROCKNIX boot splash with our card. The DDR4 image gave no light at all: the H700 boards come with DDR3 or DDR4 memory, ROCKNIX ships a bootloader for each, and this RG35XX Pro is a DDR3 board. The DDR3 bootloader (the first 4 MB of ROCKNIX\'s DDR3 image, sector 0 kept) was written over the card\'s boot area and verified; the image build now takes the DDR3 ROCKNIX image by default (DRAM=DDR4 for the other boards). The stock card boots again after a power reset.'],
  ['done', 'The first boot, the rest of the story (25 Dec, 01:00-02:40): the shelf came up but as the base image and without games. The card update had been refused: the bundle\'s README.txt has no checksum and the installer cancelled the whole update (fixed, b688094), and the SYSTEM copies were corrupt anyway: this card reader corrupts about one 4 KB block in 4000 on writes, and Windows served the read-back from its cache so the copies looked right on the PC. The console was right to refuse. Also found: a 60 s "NEVER TOUCH boot=" wait at every start (an absolute symlink ROCKNIX\'s initramfs could not follow; fixed, ce4389f). A new card: image 20261225-b688094 (DDR3 bootloader, both fixes) written to the 128 GB card and verified block by block with the cache bypassed (0 of 525 blocks differ: tools/flash-verify.ps1), GAMES 106 GB, and the games, music and models copied from the PC originals with every file hashed back from the card (tools/copy-games.ps1). The 32 GB card is retired.'],
  ['done', 'The console runs (25 Dec, 02:40-06:00): the shelf with the games from the 128 GB card, Wi-Fi connected. Found and fixed in build 978fa39: A/B and X/Y on the shelf followed SDL\'s Xbox-style naming (the shelf now uses the printed labels, as the player did); the press that closes the pause menu reached the game; sound was nearly silent (the H700 codec starts with its DAC low and the amplifier off; the mixer is now raised at start, when a card appears and after sleep, as ROCKNIX does in its ALSA profile); the volume keys now show a bar on the shelf and in games; the art fetcher skipped nothing while offline and did 8 games per two minutes (now 16, straight on, and no round while offline); starting SSH from the first-boot script deadlocked the boot (queued now). The stock card got the same games in Roms\<SYSTEM>\My Games, verified. Still open: MENU > Turn off / Restart do nothing (to be checked over SSH), and whether covers now arrive.'],
  ['done', 'Christmas afternoon on the console (25 Dec, 12:30-16:30), over SSH after update 5acf547 had installed: the sudo fix brought Turn off, Restart and the card update back; the mixer sits at full with the amplifier on; the volume bar works. Covers had not come because the Wi-Fi joined the network but never asked for an address (no DHCP client): fixed live, then in the image (iwd does the network setup, systemd-resolved for DNS, time sync, Belgian time); the covers came within a minute, over five thousand images by the evening. Restarting the backend had left the screen with a stale session token, every menu action "forbidden": the shelf now fetches the token again and the screen restarts with the backend. New on the console: Browse covers and Browse backgrounds in a game\'s menu as a grid of SteamGridDB thumbnails like the PC (d-pad, L1 / R1 to page, A takes one; the thumbnails come through the backend, since the shelf has no TLS of its own), Download all art in the SteamGridDB menu, the consoles row drawn a fifth smaller. Four updates installed from the card today, each verified with unbuffered reads; the console runs 20261225-6481189. The stock card\'s Roms folder gave the list of what the stock firmware plays (STOCK-SYSTEMS.md): all covered except FDS, Dreamcast and its arcade boards, Neo Geo CD, Atari ST, VIC-20, ScummVM, EasyRPG, PICO-8, ONScripter, Java, OpenBOR, PGM2 and a true MAME core'],

  ['done', 'Christmas evening (25 Dec, 16:30-19:30): a picked cover never showed until a restart (the shelf built each case once; it now reloads a case whose files changed). After sleep the console woke with the backlight at 0, a black screen: a sleep hook saves the level and puts it back, and the audio hook after sleep, never executable, runs now. The Music app became a player: the songs on the left with a folder filter (X) and a search (Y), the playing one on a record that turns while it plays, its time and a bar; mpv runs without a window, driven by the backend over its IPC socket, the music goes on while the shelf is browsed and stops when a game starts (the picture on the console\'s screen below is a frame of it). The Saturn and ColecoVision cores build again (an x86-only compiler flag, a repository that did not exist) and are on the console. And a preview path: the console\'s own shelf and backend build and run on this PC, with sample songs and a pretend player, so a new screen is a screenshot away instead of a 30-minute build. Build 62f0388 installed from the card, the seventh update of the day, all verified'],

  ['done', 'Our own PC Engine core: the HuC6280 (a 65C02 with mapping registers, the T flag, block transfers and bit tests; unit tests for all of it), the HuC6270 video controller (tile map, 64 sprites with 16 a line, raster and vertical blank interrupts, VRAM and sprite table DMA, the window the game programs up to 512 x 242) with the HuC6260\'s 512 colours, the six wavetable voices with noise and sample modes, the timer, the pad read as a multitap, HuCards up to 1 MB plus the 384 KB layout, cartridge RAM and the Street Fighter II mapper. A red-screen sample in the state tests, 30x real speed on a desktop core. HuCards leave the beetle core; the CD games stay on it. Not yet: SuperGrafx, CD-ROM, Arcade Card, the 6-button pad'],
  ['done', 'Our own Master System and Game Gear core: a Z80 with the whole instruction set, the mode 4 video chip with scrolling, sprites and line interrupts, the SN76489 with the Game Gear\'s stereo, the Sega mapper, the pause button, the Game Gear window. Unit tests for the CPU, a red-screen sample in the state tests, 29x real speed on a desktop core. States, rewind, cheats, achievements, online play and the phone come with it like with the other own cores'],
  ['done', 'Core options in the pause menu: every setting a libretro core declares (genesis_plus_gx has 62), with its current value, left / right to change it, used by the core at its next frame and kept per core; our speed-first defaults underneath'],
  ['done', 'Two console-specific wins: the DS 3D rasteriser now runs on a second core (spawned at vblank, joined before its lines are read, so states and pictures stay exact; a 3D sample program with a green triangle tests it), and the cross-built cores are compiled for the Cortex-A53. N64 (mupen64plus-next, 4 MB), PSP (PPSSPP, 20 MB) and Dreamcast (flycast, 33 MB) built for arm64 on the first try: eleven cross-built cores on the release, fifteen with Debian\'s'],
  ['done', 'Measured on ARM (GitHub\'s arm64 runner, the console\'s instruction set, about five times the A53\'s speed, with every CPU running flat out), after tonight\'s speed work: Game Boy 57-71x real speed, NES 41-45x, Game Boy Advance 8.8-10.4x, DS 2.2-2.6x, DS with 3D 2.4-3.0x, our Master System core 33x (runners differ between runs), the genesis_plus_gx core through the player 124x. Divided by five for the console: GB and NES far beyond full speed, GBA about 2x, DS about 0.5x in this worst case (real games wait for the screen and should do better). Measured, not guessed; the console itself confirms tomorrow with emu-bench'],
  ['done', 'Speed work on the slow ones: the GBA core 20% faster (wait states cached, idle timers skipped, coarser sound stepping), a frame-skip option in the pause menu (drawing dropped, never emulation, when the sound runs late; on by default for the systems that may not keep up), the arm64 build tuned for the A53, speed-first settings for the PlayStation, arcade, N64, PSP and Dreamcast cores (dynarecs, native resolutions, automatic frame skip, costly accuracy options off), flycast added to the cores build. The DS core is bound by its ARM interpreter (12 ns per instruction on the PC): full speed there needs a cached-decode or JIT rewrite, a project of its own'],
  ['done', 'GPU rendering in the player: a core that asks for OpenGL ES gets a window, a framebuffer and its context reset; all drawing now goes through a canvas with SDL and OpenGL backends that give the same picture (tested on the PC and under Xvfb in CI with the Master System program; N64 and PSP cores cross-built for arm64, not yet run with a game)'],
  ['done', 'GitHub Actions storage cleaned up after the 2 GB alert: 211 old build artifacts deleted, the image built only for console changes from now on, builds kept five days (GitHub recounts usage within 12 hours; until then uploads are refused)'],
  ['done', 'Every image build now also lands on a release of the repository (Card image, latest build), and every phone build on another (Android app, latest build: the first APK is there, 11.5 MB); the Actions storage quota does not touch releases, the artifacts stay as a short-lived copy. Building the card image on this PC is not possible without WSL or Docker, so CI stays the builder'],
  ['done', 'Image 20261223-38d2b71 on the release: our six cores (Master System and Game Gear now ours), the libretro cores (about 670 MB, the arcade core alone is 88 MB), the GPU player, frame skip, the Core options page with its useful-first list, emu-bench. Downloaded and verified: this is the one to flash'],
  ['now', 'The console is in daily use with build 20261225-62f0388. Next on the console: HDMI and TV mode, stick calibration, a real link cable trade between two devices, the Wi-Fi update with a token'],
  ['', 'Emulators: the DS core\'s interpreter rewritten for speed (cached decode or a JIT); a first N64 and PSP game through the GPU path (needs a game file), Dreamcast; RetroAchievements hashing for discs, N64 and arcade; the PlayStation memory card as a file the PC app can read. On the console: speed, HDMI and TV mode, stick calibration (stock firmware snaps the sticks), the battery save at 3%, a real link cable trade between two devices, a PDF manual, the Wi-Fi update with a token. On the phone: a real game through the touch pad, the console-look skins, the DS touch screen, a Bluetooth controller hiding the pad'],
];
$('status').innerHTML = STATUS.map(([c, t]) => `<li class="${c}">${esc(t)}</li>`).join('');

const BOOT_PREP = [
  'Flash cartridge-shelf-rg40xxv.img.xz (build 20261224-fdcaff5, downloaded and verified, in rg40xxv-image on the PC; the 32 GB card already carries 9b50e8b plus the fdcaff5 update in CARTRIDGE\\update) to the system card with Raspberry Pi Imager or balenaEtcher: 16 GB or more. Keep the stock card as it is, so the stock firmware stays a fallback.',
  'With the flashed card still in the PC, on its CARTRIDGE drive, optional and read once: wifi.txt (network name, then password), sgdb.txt (the SteamGridDB key), authorized_keys (an SSH public key), github.txt (a GitHub token for updates over Wi-Fi).',
  'Games on the GAMES drive of the flashed card (K: on the PC) or on a second card, in roms\\<console>: a few ROMs, ideally one per system (GB, GBC, NES, GBA, DS), a Super NES one with a coprocessor such as Star Fox or Super Mario RPG for the libretro host (the cores are in this image), a plain Super NES, Master System, Game Gear, Mega Drive, PC Engine, Neo Geo Pocket, WonderSwan, Virtual Boy, Atari 2600, 7800 or Lynx one for our own cores (all in this image), a PlayStation game as .cue + .bin and a bios folder with its BIOS file (all the cores are in this image), and the cartridge-update folder from the same build at its root, for the card update test later.',
  'Charge the console first; the stock firmware boots once to check the hardware works at all.',
];
const BOOT_STEPS = [
  ['System card in TF1, games card in TF2, hold power', 'Boot screen, then the chime', 'Nothing on screen: swap the slot order; an unlit screen with the charge light on means U-Boot or the kernel did not start (reflash, try another card)'],
  ['First start', 'Longer than later ones: storage grows to fill the card', 'Black for more than 2 minutes: power off, reinsert, try again; still nothing → SSH, or a photo of what the screen shows'],
  ['The shelf', 'The room with the games from the games card, drawn natively', 'A web shelf instead: the native shelf failed and the fallback took over; the log says why'],
  ['D-pad, A, B, MENU', 'Slide, open a cartridge, back, main menu', 'Nothing: the controls bridge did not find the buttons. Sticks only snapping to the edges: calibration, expected'],
  ['Volume rocker; MENU + volume', 'Volume; brightness', ''],
  ['A Game Boy game', 'Full screen, sound, 60 fps', 'Slow or choppy: the speed check over SSH (cartridge-play --bench 600)'],
  ['MENU in the game', 'Pause menu: save state, cheats, buttons, scaling…', ''],
  ['SELECT + START held 1 s', 'Back to the shelf, Continue offered', ''],
  ['Power button, short press', 'Sleep; press again to wake', ''],
];
const BOOT_LATER = [
  'Wi-Fi: MENU → Wi-Fi (or wifi.txt); covers then appear by themselves if sgdb.txt was given.',
  'Battery percentage in the corner; let it reach 3% once in a game to see the automatic save.',
  'Save states, rewind (hold L2), fast-forward (hold R2), cheats, a screenshot (MENU + X), a manual.',
  'DS: a game, the right stick as the stylus, R3 taps.',
  'Bluetooth: a controller, then headphones.',
  'mini-HDMI to a TV: the shelf scales to it.',
  'Card update: MENU → System update with cartridge-update on the games card; then the rollback.',
  'Wi-Fi update with github.txt; copy games over Wi-Fi from the phone; Sync saves with the phone app.',
  'Online play and the link cable need a second device: the PC app or the phone is the other end.',
  'A Super NES game through our own core, then one with a coprocessor (Star Fox, Super Mario RPG) through the libretro host (speed, sound, save state, a cheat, the Core options page in the pause menu), a Mega Drive, a Master System, a PC Engine, a Neo Geo Pocket, a WonderSwan, a Virtual Boy, an Atari 2600, a 7800 and a Lynx game through our own cores, then a PlayStation disc (.cue with its .bin) with the BIOS file in the bios folder: first through our own core as the player picks it, then through pcsx_rearmed with CARTRIDGE_PSX_LIBRETRO=1 over SSH; the shelf must name the BIOS file when it is missing.',
  'Over SSH, the speed check on the real chip: /opt/cartridge-shelf/emu-bench 600 (the ARM runner predicted GB and NES far past full speed, GBA about 2x, DS about 0.5x in the worst case; the console decides).',
  'Over SSH (ssh root@ the address in MENU → Wi-Fi): systemctl status cartridge-shelf cartridge-kiosk; journalctl -u cartridge-shelf -u cartridge-kiosk -b. A factory reset is an empty file reset-system on CARTRIDGE.',
];
$('boot-prep').innerHTML = BOOT_PREP.map(t => `<li>${esc(t)}</li>`).join('');
$('boot-later').innerHTML = BOOT_LATER.map(t => `<li>${esc(t)}</li>`).join('');
$('boot-steps').innerHTML = '<tr><th>Step</th><th>Expect</th><th>If not</th></tr>' + BOOT_STEPS.map(([a, b, c]) => `<tr><th>${esc(a)}</th><td>${esc(b)}</td><td>${esc(c)}</td></tr>`).join('');

const SPECS = [
  ['Processor', 'Allwinner H700, 4 × Cortex-A53 at 1.5 GHz'], ['Graphics', 'Mali-G31 MP2 (open Panfrost driver)'],
  ['Memory', '1 GB LPDDR4'], ['Screen', '3.5" IPS, 640 × 480, laminated'], ['Storage', '2 microSD slots, no internal memory'],
  ['Wireless', 'Wi-Fi 5 (2.4/5 GHz), Bluetooth 4.2'], ['Video out', 'mini-HDMI'], ['Controls', 'D-pad, A/B/X/Y, L1/R1/L2/R2, Start, Select, Menu, 2 sticks (unlit), vibration'],
  ['Battery', '3200 mAh, about 7 h'], ['Size', '128 × 81 × 22 mm (a Game Boy Color footprint), 191 g'], ['Colours', 'Transparent teal, white, black'],
];
$('specs').innerHTML = SPECS.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const SPEED = [['Game Boy / Color', 100], ['NES', 100], ['Game Boy Advance', 100], ['SNES', 100], ['Mega Drive, Master System, Game Gear, Sega CD', 100], ['PC Engine', 100], ['Neo Geo Pocket, WonderSwan, Virtual Boy, Atari, Lynx', 100], ['Neo Geo, arcade', 95], ['PlayStation', 95], ['Nintendo 64', 50], ['PSP', 50], ['Nintendo DS', 45], ['Dreamcast', 30]];
$('speed').innerHTML = SPEED.map(([n, p]) => `<div style="margin:8px 0"><div style="display:flex;justify-content:space-between;font-size:15px"><span>${esc(n)}</span><span style="color:var(--dim)">${p === 100 ? 'full speed' : p >= 70 ? 'most games' : 'light games'}</span></div><div style="height:8px;border-radius:4px;background:var(--line)"><div style="height:8px;border-radius:4px;width:${p}%;background:${p === 100 ? 'var(--acc)' : 'var(--warm)'}"></div></div></div>`).join('');

// ------------------------------------------------------------------ 3D model
// Proportions and layout taken from product photos of the RG35XX Pro (128 × 81 × 22 mm); no logos.
// Origin = centre of the front body, x right, y up, z towards the viewer. The front body is 16 mm
// thick, the grip on the lower half of the back adds 6 mm.
const stage = $('stage'), tip = $('tip');
const W = 81, H = 128, D = 16, TOP = H / 2, FZ = D / 2;   // FZ = front surface
const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
renderer.outputEncoding = THREE.sRGBEncoding;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 0.9;
renderer.sortObjects = true;
stage.prepend(renderer.domElement);
const scene = new THREE.Scene();
scene.environment = new THREE.PMREMGenerator(renderer).fromScene(new THREE.RoomEnvironment(), 0.04).texture;
const camera = new THREE.PerspectiveCamera(30, 1, 1, 2000);
camera.position.set(120, 60, 320);
const controls = new THREE.OrbitControls(camera, renderer.domElement);
controls.enableDamping = true; controls.minDistance = 140; controls.maxDistance = 600; controls.enablePan = false;
const key = new THREE.DirectionalLight(0xffffff, 0.8); key.position.set(120, 200, 260); scene.add(key);
const rim = new THREE.DirectionalLight(0xffffff, 0.35); rim.position.set(-200, 80, -150); scene.add(rim);

const root = new THREE.Group(); scene.add(root);
// the console in layers, front to back; the Inside view slides each layer by its dz (mm)
const front = new THREE.Group(), panel = new THREE.Group(), membr = new THREE.Group(), board = new THREE.Group(), batt = new THREE.Group(), back = new THREE.Group();
const LAYERS3D = [[front, 46], [panel, 30], [membr, 16], [board, 0], [batt, -16], [back, -36]];
for (const [g, dz] of LAYERS3D) { g.userData.dz = dz; root.add(g); }
let cur = front;                       // where mk() puts new parts
const innerParts = [];                 // hidden behind an opaque shell unless the Inside view is on
const S = (c, o = {}) => new THREE.MeshStandardMaterial(Object.assign({ color: c, roughness: 0.5, metalness: 0 }, o));
const mk = (name, geo, mat, x = 0, y = 0, z = 0, parent = cur) => { const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); parent.add(m); return m; };
const ip = (...a) => { const m = mk(...a); innerParts.push(m); return m; };
const box = (w, h, d) => new THREE.BoxGeometry(w, h, d);
// rounded rectangle with its own radius per corner [bottom-left, bottom-right, top-right, top-left]
function rr(w, h, r, cx = 0, cy = 0) {
  const [bl, br, tr, tl] = Array.isArray(r) ? r : [r, r, r, r];
  const s = new THREE.Shape(), x0 = cx - w / 2, x1 = cx + w / 2, y0 = cy - h / 2, y1 = cy + h / 2;
  s.moveTo(x0 + bl, y0); s.lineTo(x1 - br, y0); s.quadraticCurveTo(x1, y0, x1, y0 + br); s.lineTo(x1, y1 - tr);
  s.quadraticCurveTo(x1, y1, x1 - tr, y1); s.lineTo(x0 + tl, y1); s.quadraticCurveTo(x0, y1, x0, y1 - tl);
  s.lineTo(x0, y0 + bl); s.quadraticCurveTo(x0, y0, x0 + bl, y0); return s;
}
// extrusion from z0 to z0 + d; a bevel of b rounds the edges and stays inside the outline
function slab(shapeFn, z0, d, b = 0) {
  const g = new THREE.ExtrudeGeometry(shapeFn(b), { depth: Math.max(0.01, d - 2 * b), bevelEnabled: b > 0, bevelThickness: b, bevelSize: b, bevelSegments: 5, curveSegments: 24 });
  g.translate(0, 0, z0 + b); return g;
}
const cyl = (r, h, seg = 40) => { const g = new THREE.CylinderGeometry(r, r, h, seg); g.rotateX(Math.PI / 2); return g; };
function label(text, w, h, color, px = 64, font = '600') {
  const c = document.createElement('canvas'); c.width = 256; c.height = Math.round(256 * h / w);
  const q = c.getContext('2d'); q.fillStyle = color; q.font = `${font} ${px}px Inter, sans-serif`; q.textAlign = 'center'; q.textBaseline = 'middle';
  q.fillText(text, c.width / 2, c.height / 2 + 2);
  const t = new THREE.CanvasTexture(c); t.encoding = THREE.sRGBEncoding; t.anisotropy = 8;
  return new THREE.MeshBasicMaterial({ map: t, transparent: true, depthWrite: false });
}

// materials that change with the shell colour
const shell = S(0x2e3038, { roughness: 0.18, transparent: true, opacity: 0.72 });
const keys = S(0x15161a, { roughness: 0.25 });
const recess = S(0x24262d, { roughness: 0.4, transparent: true, opacity: 0.85 });
const black = S(0x0d0e11, { roughness: 0.6 }), metal = S(0xaeb3ba, { metalness: 0.85, roughness: 0.3 });
const glass = S(0x05070a, { roughness: 0.04, metalness: 0.1, transparent: true, opacity: 0.22 });
const hole = S(0x030304, { roughness: 0.9 });
const pcb = S(0x0e2e1d, { roughness: 0.7, envMapIntensity: 0.25 });

// ---- body: square top corners, round bottom corners (a Game Boy Color footprint), with the screen
// window cut out of the front (the glass overlaps its edge by 2 mm, the panel sits behind it)
const GLASS_H = 62, GY = TOP - 1.5 - GLASS_H / 2;
const outline = (b) => { const s = rr(W - 2 * b, H - 2 * b, [9, 9, 4, 4].map((r) => Math.max(1, r - b))); s.holes.push(rr(W - 7 + 2 * b, GLASS_H - 4 + 2 * b, 1.5, 0, GY)); return s; };
mk('Shell', slab(outline, -FZ, D, 2.4), shell);
// grip on the lower half of the back, with the shoulder buttons side by side on its top edge
cur = back;
const GRIP_TOP = 0, GRIP_D = 6;
const gripShape = (b) => rr(W - 6 - 2 * b, TOP + GRIP_TOP - 1 - 2 * b, [8, 8, 3, 3].map((r) => Math.max(1, r - b)), 0, (GRIP_TOP - TOP + 1) / 2);
mk('Shell', slab(gripShape, -FZ - GRIP_D, GRIP_D + 1, 2.2), shell);
[['L2 trigger', -30], ['L1 shoulder button', -18], ['R1 shoulder button', 18], ['R2 trigger', 30]].forEach(([n, x]) =>
  mk(n, slab((b) => rr(10.5 - 2 * b, 3.4 - 2 * b, 0.9), 0, 3.2, 0.7).rotateX(-Math.PI / 2), keys, x, GRIP_TOP - 1, -FZ - 3));
[[-34, 57], [34, 57], [-34, -57], [34, -57]].forEach(([x, y]) => mk('Screw', cyl(1.3, 0.6, 16), metal, x, y, -FZ - (y < 0 ? GRIP_D : 0) - 0.05, y < 0 ? back : front));
// the shoulder boards sit in the grip, a tactile switch under each shoulder button
[['L', -24, [-30, -18]], ['R', 24, [18, 30]]].forEach(([side, x, sw]) => {
  ip(`Shoulder board (${side}1, ${side}2)`, box(26, 7, 1), pcb, x, GRIP_TOP - 4.5, -FZ - 3);
  sw.forEach((sx) => ip('Tactile switch', box(4, 2.2, 4), S(0x2a2a2e, { roughness: 0.5 }), sx, GRIP_TOP - 2.9, -FZ - 3));
});
cur = front;

// ---- screen: glass across the top, the 3.5" 640 x 480 panel inside it
mk('Screen glass', slab((b) => rr(W - 3 - 2 * b, GLASS_H - 2 * b, 2.5), FZ - 0.3, 0.9, 0.3), glass, 0, GY, 0);
{
  const cv = document.createElement('canvas'); cv.width = 640; cv.height = 480; const q = cv.getContext('2d');
  const g = q.createLinearGradient(0, 0, 0, 480); g.addColorStop(0, '#1d2433'); g.addColorStop(1, '#0d1018'); q.fillStyle = g; q.fillRect(0, 0, 640, 480);
  q.fillStyle = '#eef0f3'; q.font = '600 30px Outfit, sans-serif'; q.fillText('Cartridge', 28, 50);
  q.fillStyle = '#8b93a3'; q.font = '20px Inter, sans-serif'; q.fillText('12:30', 560, 48);
  q.fillStyle = '#7a5a3a'; q.fillRect(20, 330, 600, 14);
  const cols = ['#c0392b', '#2e86de', '#27ae60', '#8e44ad', '#f39c12', '#16a085', '#d35400'], tags = ['GBA', 'GB', 'GBC', 'NES', 'SNES', 'GB', 'PS1'];
  cols.forEach((c, i) => { const x = 40 + i * 82, sel = i === 2, h = sel ? 210 : 180, y = 330 - h; q.fillStyle = c; q.fillRect(x, y, 66, h);
    q.fillStyle = 'rgba(255,255,255,.85)'; q.fillRect(x + 8, y + 14, 50, 70); q.fillStyle = '#222'; q.font = '600 16px Inter, sans-serif'; q.fillText(tags[i], x + 12, y + 56);
    if (sel) { q.strokeStyle = '#5DCAA5'; q.lineWidth = 5; q.strokeRect(x - 4, y - 4, 74, h + 8); } });
  q.fillStyle = '#eef0f3'; q.font = '600 26px Outfit, sans-serif'; q.textAlign = 'center'; q.fillText('Pixel Quest', 320, 392);
  q.fillStyle = '#8b93a3'; q.font = '18px Inter, sans-serif'; q.fillText('Game Boy Color · card 2', 320, 420);
  const tex = new THREE.CanvasTexture(cv); tex.encoding = THREE.sRGBEncoding; tex.anisotropy = 8;
  const screenMat = new THREE.MeshBasicMaterial({ map: tex, toneMapped: false });
  mk('Screen: the native Cartridge Shelf (3.5" IPS, 640 × 480)', new THREE.PlaneGeometry(71, 53.25), screenMat, 0, GY + 0.5, FZ - 0.38, panel);
  // a real frame of the native shelf (screen.png, rendered by the program itself) replaces the drawing once loaded
  // two real frames of the native shelf (rendered by the program itself) take turns on the screen: the shelf, the music player
  const frames = [];
  const useFrame = (t) => { t.encoding = THREE.sRGBEncoding; t.anisotropy = 8; screenMat.map = t; screenMat.needsUpdate = true; };
  new THREE.TextureLoader().load('screen.png', (t) => { frames[0] = t; useFrame(t); });
  new THREE.TextureLoader().load('music.png', (t) => { frames[1] = t; });
  let fi = 0; setInterval(() => { if (frames.length < 2 || !frames[1]) return; fi = (fi + 1) % 2; useFrame(frames[fi]); }, 7000);
}

// ---- controls (positions in mm from the top edge, measured on the photos)
const Y = (fromTop) => TOP - fromTop;
const DP = [-22, Y(80)], ABXY = [23, Y(80)], STICKS = [[-21.5, Y(106)], [21.5, Y(106)]];
// round wells around the D-pad and the face buttons
for (const [x, y] of [DP, ABXY]) {
  const t = new THREE.TorusGeometry(12, 0.7, 10, 60); mk('Shell', t, recess, x, y, FZ + 0.05);
}
{ // D-pad
  const [cx, cy] = DP, a = 3.3, L = 9.5;
  const cross = (b) => { const s = new THREE.Shape(), A = a - b, M = L - b;
    s.moveTo(-A, M); s.lineTo(A, M); s.lineTo(A, A); s.lineTo(M, A); s.lineTo(M, -A); s.lineTo(A, -A); s.lineTo(A, -M); s.lineTo(-A, -M);
    s.lineTo(-A, -A); s.lineTo(-M, -A); s.lineTo(-M, A); s.lineTo(-A, A); s.lineTo(-A, M); return s; };
  mk('D-pad', slab(cross, FZ - 0.5, 2.6, 0.5), keys, cx, cy, 0);
  mk('D-pad', new THREE.SphereGeometry(2.2, 24, 12, 0, Math.PI * 2, 0, Math.PI / 2).rotateX(Math.PI / 2).scale(1, 1, -0.25), recess, cx, cy, FZ + 2.15);
}
// the face buttons carry coloured letters on every shell colour sold
const LETTERS = { color: { X: '#3b7bff', A: '#ff4b3e', B: '#ffcc1a', Y: '#2fd27a' } };
const faceLabels = {};
[['X', 0, 7], ['A', 7, 0], ['B', 0, -7], ['Y', -7, 0]].forEach(([n, dx, dy]) => {
  const g = new THREE.CylinderGeometry(3.6, 3.8, 2.4, 40); g.rotateX(Math.PI / 2);
  const m = mk(n + ' button', g, keys, ABXY[0] + dx, ABXY[1] + dy, FZ + 0.9);
  const l = mk(n + ' button', new THREE.PlaneGeometry(5.6, 5.6), label(n, 6, 6, LETTERS.color[n], 150), ABXY[0] + dx, ABXY[1] + dy, FZ + 2.12);
  faceLabels[n] = l;
});
mk('Menu button', cyl(2.4, 1.8), keys, 0, Y(72), FZ + 0.6);
[['Select button', -6.5], ['Start button', 6.5]].forEach(([n, x]) => {
  const m = mk(n, slab((b) => rr(7 - 2 * b, 2.8 - 2 * b, 1.4 - b), FZ - 0.3, 1.6, 0.35), keys, x, Y(91), 0);
  m.rotation.z = 0.5; m.position.set(x, Y(91), 0);
});
// two analog sticks in round wells, under the D-pad and the face buttons (no light ring on this model);
// the caps belong to the stick modules on the board and poke through the shell
for (const [i, [x, y]] of STICKS.entries()) {
  const n = (i ? 'Right' : 'Left') + ' analog stick';
  mk('Shell', new THREE.TorusGeometry(11, 0.8, 10, 60), recess, x, y, FZ + 0.05);
  mk(n, cyl(10.2, 0.6), black, x, y, FZ + 0.3, board);
  mk(n, cyl(4.2, 5), black, x, y, FZ + 2, board);
  mk(n, cyl(7.2, 2.2), keys, x, y, FZ + 5, board);
  mk(n, new THREE.TorusGeometry(6.6, 0.9, 12, 48), keys, x, y, FZ + 6.1, board);
}
// speaker: slanted slots in the bottom-right corner
for (let i = 0; i < 5; i++) {
  const g = new THREE.PlaneGeometry(1, 8); const m = mk('Speaker', g, hole, 27 + i * 2.2, Y(121), FZ + 0.03);
  m.rotation.z = 0.45;
}
// left edge: volume rocker (top) and the two microSD slots; right edge: power and reset; top and bottom: ports
const side = (name, len, y, x, mat = keys, depth = 1.6) => {
  const m = mk(name, slab((b) => rr(2.4 - 2 * b, len - 2 * b, 1.1 - b), 0, depth, 0.4), mat, x, y, 0);
  m.rotation.y = x > 0 ? Math.PI / 2 : -Math.PI / 2; return m;
};
side('Volume +', 5, Y(10), -W / 2 + 0.4); side('Volume −', 5, Y(17), -W / 2 + 0.4);
side('Power button', 6, Y(10), W / 2 - 0.4);
{ const g = new THREE.PlaneGeometry(1.2, 1.2); g.rotateY(Math.PI / 2); mk('Reset (pinhole)', g, hole, W / 2 + 0.05, Y(19), 0); }
[['microSD TF1: Cartridge Shelf OS', Y(78)], ['microSD TF2: your games', Y(90)]].forEach(([n, y]) => {
  const g = new THREE.PlaneGeometry(1.6, 12); g.rotateY(-Math.PI / 2); mk(n, g, hole, -W / 2 - 0.05, y, -1);
});
[['Headphone jack', -24, 4, 4], ['mini-HDMI (TV out)', -10, 7, 3], ['USB-C (OTG: controllers, data)', 12, 9, 3.2], ['Charge light', 27, 1.2, 1.2], ['Power light', 31, 1.2, 1.2]].forEach(([n, x, w, h]) => {
  const g = new THREE.PlaneGeometry(w, h); g.rotateX(-Math.PI / 2); mk(n, g, hole, x, TOP + 0.05, -1);
});
{ const g = new THREE.PlaneGeometry(9, 3.2); g.rotateX(Math.PI / 2); mk('USB-C (charging)', g, hole, 0, -TOP - 0.05, -1); }
// ---- inside: one main board the height of the body, the SoC on its back under a thermal pad, the
// battery behind its lower half, silicone membranes between the board and the front buttons
const chip = S(0x111216, { roughness: 0.45 }), can = S(0x9ea3aa, { metalness: 0.9, roughness: 0.4, envMapIntensity: 0.6 });
const BZ = -1.5, BF = BZ + 0.6, BB = BZ - 0.6;            // board centre, front face, back face
{
  const b = ip('Main board', box(74, 118, 1.2), pcb, 0, 0, BZ, board);
  // back side: the chips (they face the back shell, which spreads their heat)
  const on_back = (name, w, h, d, x, y, mat = chip) => ip(name, box(w, h, d), mat, x, y, BB - d / 2, board);
  const on_front = (name, w, h, d, x, y, mat = chip) => ip(name, box(w, h, d), mat, x, y, BF + d / 2, board);
  on_back('Allwinner H700 (4 × Cortex-A53 1.5 GHz, Mali-G31)', 14, 14, 1, 0, 30);
  ip('Thermal pad (SoC to the back shell)', box(18, 18, 1.6), S(0x6f8aa8, { roughness: 0.9 }), 0, 30, BB - 1 - 0.8, board);
  on_back('LPDDR4 RAM, 1 GB', 11, 12.5, 1, -19, 30);
  on_back('AXP717 power management', 6, 6, 1, 22, 12);
  on_back('Charger and audio chips', 4, 4, 0.8, 14, 2); on_back('Charger and audio chips', 4, 3, 0.8, -8, 6);
  on_back('Wi-Fi 5 / Bluetooth module (shielded)', 12, 10, 2, 20, 46, can);
  on_front('Wi-Fi antenna (flex on the top edge)', 22, 3, 0.3, -12, 58, S(0xb87333, { metalness: 0.6, roughness: 0.4 }));
  on_back('microSD slot TF1 (the system card)', 15, 14, 2, -29, Y(78), can);
  on_back('microSD slot TF2 (the games card)', 15, 14, 2, -29, Y(90), can);
  // ports on the top edge and the bottom edge, mounted through the board
  ip('USB-C (OTG: controllers, data)', box(9, 7.5, 3.2), can, 12, TOP - 5.5, BZ, board);
  ip('mini-HDMI (TV out)', box(7, 6, 3), can, -10, TOP - 5, BZ, board);
  { const g = new THREE.CylinderGeometry(2.3, 2.3, 7, 24); ip('Headphone jack', g, chip, -24, TOP - 5.5, BZ, board); }
  ip('USB-C (charging)', box(9, 7.5, 3.2), can, 0, -TOP + 5.5, BZ, board);
  on_back('Battery connector', 5, 3, 2, 12, -12, S(0xe8e4d8, { roughness: 0.6 }));
  on_front('Screen connector (the panel\'s flex plugs in here)', 16, 3.5, 1.4, 0, Y(67), S(0xe8e4d8, { roughness: 0.6 }));
  on_front('Speaker connector', 3, 3, 1.5, 26, -44, S(0xe8e4d8, { roughness: 0.6 }));
  // carbon contacts under every face button
  const pad = S(0xc9a227, { metalness: 0.7, roughness: 0.35 });
  const spots = [[DP[0], DP[1] + 7], [DP[0] + 7, DP[1]], [DP[0], DP[1] - 7], [DP[0] - 7, DP[1]], [ABXY[0], ABXY[1] + 7], [ABXY[0] + 7, ABXY[1]], [ABXY[0], ABXY[1] - 7], [ABXY[0] - 7, ABXY[1]], [0, Y(72)], [-6.5, Y(91)], [6.5, Y(91)]];
  spots.forEach(([x, y]) => ip('Button contact', cyl(2.4, 0.2, 20), pad, x, y, BF + 0.1, board));
  // the two stick modules stand on the board and poke through the front shell
  STICKS.forEach(([x, y], i) => {
    const n = (i ? 'Right' : 'Left') + ' analog stick module';
    ip(n, box(13, 13, 7), S(0x2b2d33, { roughness: 0.55 }), x, y, BF + 3.5, board);
    ip(n, box(15, 15, 0.5), can, x, y, BF + 7.2, board);
  });
  ip('Speaker (bottom right, behind the slots)', cyl(7, 3), chip, 27, -50, BF + 1.5, board);
  ip('Vibration motor', cyl(5, 3), chip, -26, -52, BF + 1.5, board);
}
// the battery behind the lower half, in the grip
ip('Battery, 3.7 V 3200 mAh lithium-polymer', box(62, 46, 6), S(0x3b3e45, { metalness: 0.5, roughness: 0.45, envMapIntensity: 0.5 }), 0, -34, -FZ - 2, batt);
ip('Battery, 3.7 V 3200 mAh lithium-polymer', box(50, 30, 0.2), S(0x1d1f24, { roughness: 0.8 }), 0, -34, -FZ - 2 - 3.1, batt);
// the screen panel behind the glass, its flex folding down to the board
ip('Screen panel (3.5" IPS, 640 × 480)', box(76, 58, 2.2), S(0x33363c, { metalness: 0.4, roughness: 0.5 }), 0, GY, FZ - 1.5, panel);
ip('Screen flex cable', box(18, 9, 0.3), S(0xb86b2a, { roughness: 0.6 }), 0, GY - 29 - 3.5, FZ - 2.7, panel);
// silicone membranes with a dome under each button
const sil = S(0xcdc8ba, { roughness: 0.8, transparent: true, opacity: 0.85, envMapIntensity: 0.3 });
ip('Silicone membrane (D-pad)', box(30, 30, 1.2), sil, DP[0], DP[1], -0.2, membr);
ip('Silicone membrane (A, B, X, Y)', box(30, 30, 1.2), sil, ABXY[0], ABXY[1], -0.2, membr);
ip('Silicone membrane (Start, Select)', box(22, 8, 1.2), sil, 0, Y(91), -0.2, membr);
ip('Silicone membrane (Menu)', box(9, 9, 1.2), sil, 0, Y(72), -0.2, membr);

root.rotation.x = -0.1;

// colours of the three models sold
const COLORS = [
  { name: 'Transparent teal', swatch: '#1c8f84', shell: 0x0d6b63, op: 0.78, rough: 0.18, metal: 0, keys: 0x101418, rec: 0x0a5048, letters: 'color', inner: true, env: 0.2 },
  { name: 'White', swatch: '#efede8', shell: 0xefede8, op: 1, rough: 0.45, metal: 0, keys: 0xf6f6f4, rec: 0xdedcd6, letters: 'color', inner: false, env: 1 },
  { name: 'Black', swatch: '#1b1c20', shell: 0x15161a, op: 1, rough: 0.4, metal: 0, keys: 0x101113, rec: 0x24262d, letters: 'color', inner: false, env: 0.25 },
];
function paint(c) {
  shell.color.setHex(c.shell); shell.opacity = c.op; shell.transparent = c.op < 1; shell.roughness = c.rough; shell.metalness = c.metal;
  keys.color.setHex(c.keys); recess.color.setHex(c.rec);
  for (const m of [shell, keys, recess]) m.envMapIntensity = c.env;
  for (const n in faceLabels) { const old = faceLabels[n].material; faceLabels[n].material = label(n, 6, 6, LETTERS[c.letters][n], 150); old.map.dispose(); old.dispose(); }
  curColor = c; syncInner();
  shell.needsUpdate = true;
}
let curColor = COLORS[0], inside = false, k = 0;
function syncInner() { for (const m of innerParts) m.visible = inside || curColor.inner; }
$('views').addEventListener('click', (e) => {
  const b = e.target.closest('button'); if (!b) return;
  inside = b.dataset.v === '1'; syncInner(); idle = 0;
  $('inside-note').style.display = inside ? '' : 'none';
  for (const x of $('views').children) x.setAttribute('aria-pressed', x === b);
});
$('colors').innerHTML = COLORS.map((c, i) => `<button type="button" data-i="${i}" aria-pressed="${i === 0}"><i style="background:${c.swatch}"></i>${esc(c.name)}</button>`).join('');
$('colors').addEventListener('click', (e) => {
  const b = e.target.closest('button'); if (!b) return;
  paint(COLORS[+b.dataset.i]);
  for (const x of $('colors').children) x.setAttribute('aria-pressed', x === b);
});
paint(COLORS[0]);

// hover names
const ray = new THREE.Raycaster(), mouse = new THREE.Vector2();
renderer.domElement.addEventListener('pointermove', (e) => {
  const r = renderer.domElement.getBoundingClientRect();
  mouse.set(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
  ray.setFromCamera(mouse, camera);
  const seeThrough = shell.opacity < 0.9;
  const hit = ray.intersectObjects(root.children, true).find((h) => h.object.visible && h.object.parent.visible && !h.object.userData.print && !(seeThrough && h.object.name === 'Shell'));
  if (hit && hit.object.name !== 'Shell') { tip.textContent = hit.object.name; tip.style.display = 'block'; tip.style.left = (e.clientX - r.left + 14) + 'px'; tip.style.top = (e.clientY - r.top + 10) + 'px'; }
  else tip.style.display = 'none';
});
renderer.domElement.addEventListener('pointerleave', () => { tip.style.display = 'none'; });

function size() { const w = stage.clientWidth, h = stage.clientHeight; renderer.setSize(w, h, false); camera.aspect = w / h; camera.updateProjectionMatrix(); }
const ro = new ResizeObserver(size); ro.observe(stage); size();
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
let idle = 0; controls.addEventListener('start', () => { idle = -1; });
renderer.setAnimationLoop(() => {
  if (!still && idle >= 0) { idle += 1; if (idle > 30) root.rotation.y = Math.sin(idle / 240) * 0.5; }
  // the Inside view: layers slide apart, the shells go nearly clear
  const t = inside ? 1 : 0; k += (t - k) * (still ? 1 : 0.08); if (Math.abs(t - k) < 0.001) k = t;
  for (const [g, dz] of LAYERS3D) g.position.z = dz * k;
  shell.opacity = curColor.op + (0.1 - curColor.op) * k; shell.transparent = shell.opacity < 0.999;
  recess.opacity = 0.85 + (0.15 - 0.85) * k; glass.opacity = 0.22 + (0.08 - 0.22) * k;
  controls.update(); renderer.render(scene, camera);
});
}

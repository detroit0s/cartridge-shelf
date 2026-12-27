# First boot on the RG35XX Pro

The console arrives 24 December. Everything below was tested in CI and in the PC simulator, never on
the hardware, so this is the order to try things in and what to look at when one fails.

## Before it arrives

1. Image: `D:\claude_projectes\rg40xxv-image\cartridge-shelf-rg40xxv.img.xz` (build 20261224-2082942 from the release, the latest green CI
   build of `rg40xxv-os`; `cartridge-update\VERSION` next to it says which).
2. Flash it to the **system card** with Raspberry Pi Imager (Use custom) or balenaEtcher. A 16 GB or
   larger card; the stock card can be reused once its stock firmware is backed up, but a second card
   keeps the stock firmware as a fallback.
3. With the flashed card still in the PC, on its `CARTRIDGE` drive (optional, read once and removed):
   - `wifi.txt`: network name on line 1, password on line 2.
   - `sgdb.txt`: the SteamGridDB key, for covers and backgrounds.
   - `authorized_keys`: an SSH public key, for `ssh root@<console>` (key only, no password).
   - `github.txt`: a GitHub token, for MENU → System update over Wi-Fi.
4. **Games** on the **GAMES** drive of the flashed card (`K:` on the PC; exFAT, any folders) or on a second
   card: a few ROMs, ideally one per system (GB, GBC, NES, GBA, DS), plus `cartridge-update\` from the
   same build at its root, to test the card update later. The 32 GB card was flashed on 24 Dec at 19:33
   with image 9b50e8b and the GAMES partition; the system update of build fdcaff5 (the one that mounts
   GAMES on the console) is in `CARTRIDGE\update` on the card (SYSTEM, SYSTEM.md5, VERSION, checksum verified) and installs at the
   first start; 1593 games (4.1 GB) were copied to GAMES from `D:\roms`. The update in `CARTRIDGE\update` was
   replaced twice since: build 5451bd3, then build 2082942 (24 Dec, 22:45; favourites, search, the System apps
   shelf, languages, the fifteen new libretro cores), checksum verified on the card. Note: this card reader dropped
   a 16-byte write twice (zeros in the middle of SYSTEM); the copy is always verified against SYSTEM.md5 and the
   console checks it again before installing, so a bad copy is refused rather than installed.

## What the first boot taught (25 Dec)

- The RG35XX Pro here is a **DDR3** board: the DDR4 bootloader gives no light at all. `DRAM=DDR3` is the build default now.
- **Verify every write to a card.** The USB card reader on the PC corrupts about one 4 KB block in 4000, and Windows
  serves a read-back from its cache, so a copy can look right and be wrong on the card. `tools/flash-verify.ps1`
  writes an image and reads the disk back unbuffered; `tools/copy-direct.ps1` copies the games with direct write-through
  writes (file copies through the Windows cache came out wrong on this reader, and damaged the exFAT once) and hashes
  every file back from the card unbuffered; `tools/format-games.ps1` formats the GAMES partition again with the layout. The console's own checksum check refused the corrupt updates, which was correct.
- The update bundle's README.txt made the card installer cancel the update (no checksum): fixed in b688094; the
  installer now writes `update.log` on the card.
- The 60 s "NEVER TOUCH boot=" wait at every start was a symlink ROCKNIX's initramfs could not follow: fixed in ce4389f.
- A console that hung in the bootloader needs a 15 s power hold, or the charger, before it boots anything again.
- **SSH:** `authorized_keys` on CARTRIDGE enables root login by key (the PC's key is in `rg40xxv-image\ssh`); the console
  answers to `cartridge.local`. Before build 978fa39 the first-boot script deadlocked the boot with it (the SSH start
  waited for itself); `--no-block` now.
- **Buttons:** SDL names the face buttons by position (Xbox); the console prints them the Nintendo way. The shelf swaps
  them on the console (978fa39); the player always went by position, which matches the print.
- **Sound:** the H700 codec starts nearly silent (DAC Playback Volume low, Speaker Switch off). `cartridge-audio` sets
  DAC Playback Volume 63, DAC/Speaker/Line Out/Headphone switches on, from udev, a oneshot and a sleep hook; the volume
  keys show a bar (the backend writes /tmp/cartridge-osd, the shelf and the player draw it).
- **Still open after the first night:** MENU > Turn off / Restart do nothing (sudo systemctl via the backend; check over
  SSH), and whether the covers arrive now that the art fetcher no longer burns its rounds while offline.

## The first ten minutes

| Step | Expect | If not |
|---|---|---|
| System card in **TF1**, games card in **TF2**, hold power | Boot screen, then the chime | No light at all: the bootloader is for the other memory type (H700 boards are DDR3 or DDR4; this Pro is DDR3, the build default since 25 Dec; `DRAM=DDR4` builds the other). After a failed boot the console may need a 15 s power hold or a charger plug-in before the stock card boots again. A charge light but a dark screen: U-Boot or the kernel didn't start (reflash, check the card) |
| First start | Longer than later ones: storage grows to fill the card | A black screen for more than 2 minutes: power off, reinsert, try again; still nothing → SSH or serial |
| The shelf | The room with the games from the games card, drawn natively | A web shelf instead: the native shelf failed and the fallback took over; the log says why |
| D-pad / A / B / MENU | Slide, open a cartridge, back, main menu | Nothing: the controls bridge didn't find the buttons; sticks only snapping: calibration (expected) |
| Volume rocker, MENU + volume | Volume, brightness | — |
| A Game Boy game | Full screen, sound, 60 fps | Slow or choppy: run the speed check below |
| MENU in the game | Pause menu: save state, cheats, scaling… | — |
| SELECT + START held | Back to the shelf, Continue offered | — |
| Power button short press | Sleep; press again to wake | — |

## Then, one per session

- Wi-Fi: MENU → Wi-Fi (or `wifi.txt`), then covers appear by themselves if `sgdb.txt` was given.
- Battery percentage in the corner; let it reach 3 % once in a game to see the automatic save.
- Save states, rewind (hold L2), fast-forward (hold R2), cheats, a screenshot (MENU + X).
- DS: a game, the right stick as the stylus.
- Bluetooth: a controller, then headphones.
- HDMI: mini-HDMI to a TV, the shelf should scale to it.
- Card update: MENU → System update with `cartridge-update\` on the games card; then the rollback.
- Wi-Fi update with `github.txt`.
- Copy games over Wi-Fi from the phone; Sync saves with the phone app.
- Online play and the link cable need a second device: the PC app is the other end.

## Looking inside

Over SSH (`authorized_keys` on the card, then `ssh root@<address shown in MENU → Wi-Fi>`):

```
systemctl status cartridge-shelf cartridge-kiosk cartridge-tune cartridge-chime
journalctl -u cartridge-shelf -u cartridge-kiosk -b --no-pager | tail -100
/opt/cartridge-shelf/cartridge-play --rom "/path/to/game.gb" --bench 600   # frames per second
/opt/cartridge-shelf/emu-bench            # our four cores on sample programs: the real speed of this chip
```

Services: `cartridge-firstboot` (grow storage, Wi-Fi and SSH keys from the card, runs once),
`cartridge-tune` (CPU/GPU clocks), `cartridge-shelf` (the backend), `cartridge-kiosk` (the screen),
`cartridge-chime` (the power-on sound).

Factory reset: an empty file `reset-system` on the `CARTRIDGE` drive, then start the console.

## What to report

For anything that fails: what was on screen, which step, and the `journalctl` lines above. A photo of
the screen is enough for the visual things (shelf, scaling, TV).

### Seen over SSH after update 5acf547 (25 Dec, 12:30)

- **Wi-Fi joined but no internet.** iwd connected to the access point, but nothing asked for an IP
  address: no DHCP client was configured, so the console had only an IPv6 link-local address.
  That is why covers never downloaded and why the clock stayed at the build date (April). Fix:
  `/etc/iwd/main.conf` with `EnableNetworkConfiguration=true`, `systemd-resolved` for DNS (the
  image carried the build machine's `resolv.conf`), `systemd-timesyncd` for the clock, timezone
  Europe/Brussels. Tested live on the console before the build: address, DNS, HTTPS and the
  covers all came within a minute.
- **Sound mixer** is right after `cartridge-audio`: DAC 63/63 on, Speaker on, Line Out 31/31 (the
  codec has no Headphone control; the jack is an input event device). Software volume goes
  through pipewire (`wpctl`), which runs for the cartridge user; the volume bar file is written.
- **sudo** works for cartridge (`sudo -n -l` lists poweroff/reboot/suspend/apply-update), so Turn
  off, Restart and the card update item are back.
- SSH: `ssh -i <key> root@cartridge.local` (IPv6 link-local, works even without DHCP).
- **"forbidden" on every menu action** after I restarted the backend over SSH: the backend makes a
  new session token each start and the screen kept the old one. Now the screen restarts with the
  backend (`PartOf=`) and the shelf fetches the token again when it is refused.
- The game menu on the console had no **Browse covers / Browse backgrounds** (the web shelf had
  them). Added: one image at a time behind the shelf, Next / Previous, "Use as the cover".
- The screen (cage + shelf) aborted once, exactly when I stepped the clock forward by eight
  months; it came back by itself in a second. Watch whether the first time sync at boot does the
  same.
- **Gallery tiles all "×"** on the first look (build 6426f44): the shelf's HTTP client has no TLS, so
  it could not fetch the https thumbnails itself. Now the backend fetches them (`/thumb/<token>?u=`,
  SteamGridDB hosts only) and the shelf asks it.
- **Black screen after sleep** (build 6481189): the console resumed (display enabled, backend and
  screen running) with the backlight at 0. A sleep hook now saves the level before sleep and puts
  it back after, 60% when the idle timer had already switched the screen off.
- **Music is a player now** (build after 5fd657e): the Music app shows the songs on the left (X cycles
  the folders, Y searches), the playing one on a spinning record on the right with its time and a
  bar; A plays or pauses, ◀ ▶ seek, L1 / R1 change track, SELECT shuffles, B leaves with the music
  going on. mpv runs without a window, driven by the backend over its IPC socket; a game stops it.
  Written blind: the console was asleep when it was finished.

### Previews on the PC (no 30-minute build)

Both halves build on this PC: `cargo build --release` in `native/` and in `rg40xxv/shelf/`. Then, from
the repository root, `native/target/release/cartridge-shelf.exe --console-sim --serve 47900` and
`rg40xxv/shelf/target/release/cartridge-shelf-ui.exe --window --start music --shot preview.png --frames 240`
draws the music screen and saves it. The simulator's USB stick (`console-sim/usb-sticks/Stick 1/music`)
holds sample songs; the backend pretends to play them on Windows (the record turns, the bar moves).
- **Now playing on the shelf**: while music plays and the player is closed, a strip under the header
  shows a small turning record, the song, its time and a bar; Y opens a little menu (pause, next,
  previous, open the player, stop). Previewed on the PC before the build.
- **Song covers and a see-through room**: the backend reads the picture inside a music file (MP4
  `covr`, ID3 `APIC`, FLAC PICTURE; `native/src/tags.rs`, served at `/music-art/<token>?p=`, kept in
  `data/music-art`); the list shows it per song and the playing one sits on the record. With a game's
  background shown, the wall, floor and plank go thin so the whole picture shows through the shelf.
- **A real music library**: the backend reads title, artist, album, genre and length from the files
  (kept in `data/music-art/<key>.json`), the list shows two lines per song with the length, the search
  matches all of it, X opens a filter of playlists (`.m3u` files in the music folder), genres, artists,
  albums and folders.
- **History and playlists of your own**: a HISTORY tab (the songs that played, newest first,
  `data/music-history.json`), and START on a song: add it to a playlist or a new one, remove it
  from the playlist shown, delete that playlist. Playlists are `.m3u` files in the music folder.

## Seen over SSH after update 8be70f8: the storage partition was full

- `/storage` (8 GB) was at 100 %: 8 800 art files, 7.6 GB, of which only 283 were still named by
  the library. SteamGridDB backgrounds arrive as 1920-px PNGs of up to 25 MB; the shelf shows them at
  512 px. With no space left the music history came out as an empty file, saves could not be written,
  and `library.json` (written with a plain truncating write) could be zeroed, after which every game got
  a new id and all its art was fetched again as orphans: a loop that refilled the disk.
- Fixes: the console shrinks every picture to fit 640 px (JPEG, PNG when transparent) when it arrives
  (`shrink_art`), compacts the big ones already on disk at start and removes files no game refers to
  (`compact_art`), pauses art downloads under 300 MB free, writes `library.json` to a temp file and
  renames it over the old one (`write_json`), and caps the journal at 48 MB
  (`etc/systemd/journald.conf.d/cartridge.conf`).
- On the console the orphans were removed by hand (7.7 GB freed); the key file was paused and restored.

## Bug hunt on the console (26 Dec, after 6a0f8eb)

- The shelf had restarted three times in one evening with exit 134 (abort) and no message: the kiosk unit's
  stdout and stderr went to tty1. The unit now sends both to the journal (`LIBC_FATAL_STDERR_=1`,
  `RUST_BACKTRACE=1`). The session's memory peak was 550 MB: console models from the card carry 4096-px
  textures (64 MB each decoded) and every console's model loaded at once. Models now load one at a time.
- Found by review and fixed: the case window could slice past a list that shrank under a far-right
  position (abort); FLAC tag parsing indexed unchecked bytes and ran under the state lock (a corrupt file
  would have poisoned the backend); the art loop ignored `artTried` and rewrote the library every batch
  forever; a library that did not parse was silently replaced and the orphan sweep would then have deleted
  every picture (kept as `library.json.bad`, no sweep over an empty library); media-list and music-status
  run without the state lock; the now-playing poll ran only while the shelf was not idle (history stopped
  after 20 s); playlists in other encodings or with backslashes; remove-from-playlist with an unreachable
  song wiped the other unreachable lines; empty playlists were invisible; the SteamGridDB host check could be
  fooled with `#`; percent-decoding could panic on multibyte input; the music history is written atomically;
  a video stops the background music; Copy games / Sync could only be switched on once per run; wrong
  upload codes cost 2 s; psx/psp on the console are scanned when their cores are there.
- Known and left: ROM files over 256 MB are skipped on purpose (the player reads the whole file; a 512 MB
  NDS cart on the card is dropped silently); the Wi-Fi driver logs "firmware failed to leave lps state"
  hundreds of times per boot (rtw88, harmless so far); 54 titles have no art by name.
- **Music menus, second pass (26 Dec)**: the playing song's cover turns on the record's label (the
  record texture has a see-through window variant); X opens BROWSE — all songs, history, playlists,
  artists, albums, genres, folders, each with its count — and a category opens its values with their
  song counts (the playlists one can make an empty playlist); START on a song also offers the artist's
  songs and the whole album; narrowing the list keeps the cursor on its song; the chips show only
  what is in force (ALL, HISTORY, the filter, the search) and the count reads "3 / 10 songs" when
  narrowed; the hint line is key caps; SELECT says "Shuffled". `--script` knows y, select, l1, r1.
- **First port on the console (26 Dec, Hollow Knight)**: four things stood in the way, all fixed in the
  backend after being done by hand over SSH. Port scripts are bash (`source`, `[[ ]]`): the shelf ran
  them with /bin/sh (dash), now /bin/bash. PortMaster's runtime zip carries no Unix modes and its
  Python helpers ship as pylibs.zip: the downloader now unpacks pylibs and chmods the runtime and the
  port. The setups search gamedata with `find`, which does not enter a symlink, and big games need
  gigabytes: ports now live in the card's `ports` folder (`ports_dir()`), reached through ~/roms/ports
  as a link, so the scripts still find /roms/ports/PortMaster; the scan no longer walks linked folders
  (the card's ports folder is scanned on its own) and skips everything under a PortMaster folder
  (PortMaster.sh, pylibs.zip, test resources showed up as ports). Hollow Knight's setup (Unity's
  Android player, the port's patcher converting shaders and textures) ran for real after that.
- **Hollow Knight runs (26 Dec, 54–56 fps at its menu)** after one more fix: PortMaster's `get_controls`
  does not know the console and hands every port the whole controller database as one 472 KB
  environment variable, more than Linux allows an exec (every program then fails with "Argument list
  too long"). The downloader now writes `PortMaster/mod_Cartridge Shelf OS.txt` (sourced by every
  port's script after control.txt) with a `get_controls` of its own: the "H700 Gamepad"'s GUID
  (190000004b480000df14000000010000) and mapping, two sticks. The setup took 58 minutes on the Pro.
- **Memory (26 Dec evening)**: the shelf sat at 445 MB resident two minutes after boot (190 MB this
  morning): not textures (covers 256 px, backgrounds 512 px, models 512 px, far cases dropped) but
  glibc's allocator keeping what the picture and model loader threads had freed, in per-thread arenas.
  `MALLOC_ARENA_MAX=2 MALLOC_MMAP_THRESHOLD_=1048576 MALLOC_TRIM_THRESHOLD_=4194304` in both units:
  117 MB (peak 259 MB while the models load), the console from 643 MB used to 330 MB. The shelf logs
  its frame times every 10 s ("frames: …"), and the backend's art downloads pause while a game runs.
- **The screen in a browser (27 Dec)**: `http://cartridge.local:47902/` (or the console's address) shows
  the console's screen live on any device on the Wi-Fi: `native/src/screen.rs` is a wlr-screencopy client
  of cage itself (wayland-client, dlopen), a frame being a copy into shared memory and a JPEG, about ten a
  second on the Pro, served as one MJPEG stream to every viewer (/stream.mjpg; /shot.jpg for one picture).
  Captures run only while someone watches. Always on, LAN only. The first version ran grim per picture:
  230 ms each, 3 to 4 a second, half a second behind. The kernel has a USB device controller (musb, dual
  role) with configfs NCM, ECM and RNDIS: a network link over the USB cable is possible, not set up yet.
- **MENU > Screen on the PC (27 Dec)**: the live view page has a switch on the shelf: off by default,
  remembered across restarts (`screenView` in the library's settings), the page answering 403 while
  off; the menu shows the address while on. Backend: `screen-status`, `screen-set`.
- **EPUB books (27 Dec)**: the Books app reads .epub too: the package file's spine gives the order,
  the XHTML chapters become plain lines (block tags as breaks, entities decoded; `native/src/manual.rs`,
  through unzip), kept once in data/manuals like a PDF's text, paged like a .txt. The upload page takes
  txt, pdf and epub into the books folder.
- **Books is an app (27 Dec)**: a full screen like Music (`ui.rs` `Books`): the cards' books in a list,
  a book open on the whole panel (18 lines of the 18-px font; the reader asks the backend for pages of
  `lines` × `cols`), the page it was left at remembered in data/bookmarks.json. Picture books (a .cbz, an
  EPUB of pictures, a scanned PDF: no text to speak of) come page by page as pictures on black
  (`manual.rs`: zip members in natural order, an EPUB's chapters' images in spine order, PDF pages
  through pdftoppm at 100 dpi; made on first sight under data/manuals/pages/<book>/, served at
  /covers/pages/). ◀ ▶ (L1 R1) page, B back.

## Books app: covers, progress, reading options (2026-12-27)

- The Books app is a grid of covers (4 across), last read first. The backend makes each cover once from
  the book itself (EPUB cover image, first page of a comic, page 1 of a PDF; `/book-cover/<token>?p=`),
  and `books-info` gives title/author (EPUB OPF, pdfinfo) plus where the book was left (`bookmarks.json`
  now holds `{page, pages, when}` per book). The tile shows the format and the percentage read.
- Text books: X cycles three sizes (the backend re-pages with `frac` so the place is kept), Y switches
  between the dark page and paper. Picture books: X toggles whole page / fit width (Up/Down scroll),
  Y toggles right-to-left for manga (Left turns the page forward). All three remembered in settings
  (`bookFont`, `bookPaper`, `bookRtl`).
- **Comic pages, fluid (27 Dec)**: a page used to be pulled from the archive at full size on every turn,
  decoded and shrunk on one A53 core by the shelf, with the old page already gone from the screen and
  nothing fetched ahead. Now the backend draws each page once into `data/manuals/pages/<hash>/<n>.jpg`
  at most 720x1080 (JPEG 86; PDFs via `pdftoppm -scale-to 1080`), and after each page it draws the next
  two, the one before and the one after that on a thread. `read` answers `{pictures, pages, page, book:
  <hash>, image}`; a page that does not exist yet can also be asked by URL alone
  (`/covers/pages/<hash>/<n>.jpg` draws it from `source.txt` + `list.txt` in that folder). `read` and
  `books-info` run outside the state lock. The shelf keeps pages n-1..n+2 as textures, fetches by URL
  (this page first, two at a time), turns at once and shows the previous page dimmed with dots until
  the new one is ready. Old `<n>.png` files in the cache folders are simply left; the `.jpg` is remade.
- **Reader menu (27 Dec)**: Start (or Select) in an open book opens a side menu: Go to page… (a picker
  bar at the bottom: Left/Right 1, Up/Down 10, L1/R1 50, A goes there; a manga's Left is forward),
  First page, Last page, the reader's options (whole page / fit width and reading direction for
  pictures; text size and paper / dark for text), Close book. Start on a book in the grid: Continue
  (page n / N) or Start from the beginning. Acts BookMenu/BookGoto/BookPage/BookToggle/BookClose/
  BookOpenAt; `Books.picker` holds the page being picked.
- **Swapping a binary without the card (27 Dec)**: scp it to the console, then `systemctl restart
  cartridge-shelf`, never `stop` + `start`: cartridge-kiosk (cage + the shelf UI) is `PartOf` the
  backend service, so a stop takes the screen down and a start does not bring it back (black screen;
  `systemctl start cartridge-kiosk` fixes it). A restart propagates to both. The running binary cannot
  be overwritten ("Text file busy"): copy it to a new name and `mv` it over, or restart in between.

## Updating over Wi-Fi, card left in (2026-12-27)

`scp` the bundle's SYSTEM, SYSTEM.md5 and VERSION to `/storage/cartridge-update/` on the console
(about 70 s on the home Wi-Fi), run `cartridge-apply-update /storage/cartridge-update` (checks the
checksum, stages it in `/flash/update`), delete the folder and `systemctl reboot`. post-flash.sh installs
it at that start; `/flash/VERSION` and `/flash/update.log` show the result. First done for a8efdb2.

## STRANDED (the user's own Unity game) as a port, from its Android APK (2026-12-27)

Recipe, works to the point of the game running at 640x480 (Unity 6000.3.8f1, IL2CPP, arm64-v8a):
- `ports/stranded/ua_host64` copied from the Hollow Knight port (portmaster-unity's host, MIT);
  `ports/stranded/arm64/base.apk` = the APK from itch.io, `arm64/lib/*.so` = its `lib/arm64-v8a`,
  `arm64/android_package.json` with source "apk", package, version_code 3800, version_name, min_sdk 25,
  target_sdk, unity_version, abi, scripting il2cpp, build_id (boot.config's build-guid, dashed) and
  meta_data; `ports/STRANDED.sh` = PortMaster's standard header, get_controls, then `./ua_host64 arm64`.
- The host names the APK `<name>.apk` from `UA_APK_NAME` (without the extension); without it, it uses
  the build id and finds nothing ("not enough storage space" error from Unity). `port.env`: `UA_APK_NAME=base`.
- The host derives the Android API level from target_sdk (33 here). FMOD then wants AAudio, which the
  host lacks: "FMOD failed to initialize the output device (60)", no sound. Hollow Knight runs at API 22.
  Tried `UA_SDK_INT=26` (OpenSL ES path); the console went off the network at that launch, result unknown.
- Title screen 37-42 fps; a menu state fell to 2.4 fps with the host at 115 % CPU (CPU-bound; the user's
  Light & Shadows setting is the first suspect). AXML parser for the manifest: scratchpad `stranded-apk/axml.pl`.

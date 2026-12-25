# What the stock firmware plays

Read from the stock card's `Roms` folder on 25 Dec 2026 (RG35XX Pro, Anbernic firmware): 59 folders.
"Ours" says whether Cartridge Shelf OS plays it today (own core, a libretro core, or not yet).

| Folder | System | Ours |
|---|---|---|
| FC | Nintendo NES / Famicom | yes, own core |
| FDS | Famicom Disk System | not yet |
| SFC | Super Nintendo | yes, own core (snes9x fallback) |
| N64 | Nintendo 64 | yes, mupen64plus-next |
| GB / GBC / GBA | Game Boy, Color, Advance | yes, own cores |
| NDS | Nintendo DS | yes, own core |
| VB | Virtual Boy | yes, own core |
| POKE | Pokémon Mini | yes, libretro core |
| GW | Game & Watch | yes, libretro core |
| SMS / GG | Sega Master System, Game Gear | yes, own cores |
| MD / MDCD / SEGA32X | Mega Drive, Mega CD, 32X | yes (genesis_plus_gx, picodrive) |
| SATURN | Sega Saturn | yes, libretro core (yabause; slow on this chip) |
| DREAMCAST / NAOMI / ATOMISWAVE | Sega Dreamcast and its arcade boards | not yet |
| PS | Sony PlayStation | yes, own core (pcsx_rearmed fallback) |
| PSP | Sony PSP | yes, PPSSPP |
| PCE / PCECD | PC Engine, PC Engine CD | yes |
| NEOGEO / NEOCD | Neo Geo, Neo Geo CD | Neo Geo yes (fbneo); Neo Geo CD not yet |
| NGP | Neo Geo Pocket / Color | yes, own core |
| WS | WonderSwan / Color | yes, own core |
| LYNX | Atari Lynx | yes, own core |
| A2600 / A5200 / A7800 / A800 | Atari 2600, 5200, 7800, 8-bit computers | yes |
| ATARIST | Atari ST | not yet |
| AMIGA | Commodore Amiga | yes, libretro core |
| C64 | Commodore 64 | yes, libretro core |
| VIC20 | Commodore VIC-20 | not yet |
| MSX | MSX / MSX2 | yes, libretro core |
| DOS | PC DOS games | yes, libretro core |
| SCUMMVM | ScummVM adventure games | not yet |
| EASYRPG | RPG Maker 2000/2003 games | not yet |
| PICO | PICO-8 fantasy console | not yet |
| ONS | ONScripter visual novels | not yet |
| JAVA | J2ME phone games | not yet |
| OPENBOR | OpenBOR beat 'em ups | not yet |
| MAME / HBMAME / VARCADE | MAME arcade, homebrew MAME, vertical arcade | partly: fbneo plays most arcade sets; no MAME core |
| FBNEO / CPS1 / CPS2 / CPS3 / PGM2 | Final Burn Neo, Capcom CPS boards, PolyGame Master 2 | fbneo yes; PGM2 not yet |
| PORTS | PortMaster ports | yes, PortMaster |
| APPS | the stock apps: bezel manager, clock, image browser, settings, tools, Tiny Scraper | ours: System apps shelf (Music, Videos, Pictures, Books, Files) |

Besides `Roms`, the stock card has `Music`, `Video`, `Ebook` and `PDF` folders for its media apps; ours
reads `music`, `videos`, `pictures` and `books` on the games card.

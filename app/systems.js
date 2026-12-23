/* Per-console definitions: cartridge shape on the shelf, the console model used in the
   insert animation, and the EmulatorJS core. Consoles and carts are original stylised
   drawings in each system's spirit - no official logos or brand marks. */
(() => {
  'use strict';

  // ---------------------------------------------------------------- cartridge shapes
  // w/h/d: size in shelf pixels. label/grip: [x, y, w, h]. view: extra scale on the shelf
  const CARTS = {
    pc:   { w: 240, h: 340, d: 28, label: [30, 40, 180, 270], grip: [26, 10, 188, 22],
            clip: 'polygon(16px 0, calc(100% - 16px) 0, 100% 16px, 100% 100%, 0 100%, 0 16px)' },
    nes:  { w: 300, h: 330, d: 26, label: [32, 22, 236, 196], grip: [34, 236, 232, 62],
            clip: 'polygon(6px 0, calc(100% - 6px) 0, 100% 6px, 100% 100%, 0 100%, 0 6px)' },
    snes: { w: 330, h: 240, d: 30, label: [56, 26, 218, 150], grip: [46, 188, 238, 26],
            clip: 'inset(0 round 46px 46px 8px 8px)' },
    md:   { w: 320, h: 270, d: 30, label: [24, 58, 272, 172], grip: [40, 12, 240, 30],
            clip: 'inset(0 round 12px 12px 4px 4px)' },
    gb:   { w: 200, h: 230, d: 18, label: [22, 48, 156, 146], grip: [20, 12, 136, 24], view: 1.3,
            clip: 'polygon(0 0, calc(100% - 26px) 0, 100% 26px, 100% 100%, 0 100%)' },
    gba:  { w: 260, h: 160, d: 16, label: [24, 26, 212, 108], grip: [24, 7, 212, 12], view: 1.35,
            clip: 'polygon(12px 0, calc(100% - 12px) 0, 100% 12px, 100% 100%, 0 100%, 0 12px)' },
    n64:  { w: 320, h: 220, d: 32, label: [30, 48, 260, 148], grip: [30, 10, 260, 28],
            clip: 'inset(0 round 28px 28px 6px 6px)' },
  };
  CARTS.gbc = CARTS.gb;
  // DS / 3DS game cards (small, notched corner)
  CARTS.nds = { w: 150, h: 140, d: 14, label: [12, 26, 126, 102], grip: [14, 8, 100, 10], view: 1.7,
    clip: 'polygon(0 0, calc(100% - 20px) 0, 100% 20px, 100% 100%, 0 100%)' };
  CARTS['3ds'] = { ...CARTS.nds, label: [12, 24, 126, 106] };
  // optical discs: d = diameter in shelf pixels
  CARTS.gc = { disc: true, w: 210, h: 210, d: 4, label: [0, 0, 210, 210], grip: [0, 0, 0, 0], clip: 'none' };
  CARTS.wii = { disc: true, w: 300, h: 300, d: 4, label: [0, 0, 300, 300], grip: [0, 0, 0, 0], clip: 'none' };
  CARTS.wiiu = { ...CARTS.wii };
  CARTS.psx = { ...CARTS.wii };
  CARTS.ps2 = { ...CARTS.wii };
  // PSP: a small disc in a clear caddy, shown as a card
  CARTS.psp = { w: 170, h: 150, d: 14, label: [14, 14, 142, 122], grip: [0, 0, 0, 0], view: 1.6, clip: 'inset(0 round 18px)' };

  // ---------------------------------------------------------------- console scenes
  // Scene space is 1200 x 750. "back" is drawn behind the cartridge, "front" in front of it.
  // slot: where the cartridge goes. loader: top | front | handheld
  const svg = (inner) => `<svg viewBox="0 0 1200 750" xmlns="http://www.w3.org/2000/svg">${inner}</svg>`;
  const shadow = (cx, cy, rx) => `<ellipse cx="${cx}" cy="${cy}" rx="${rx}" ry="${rx * 0.09}" fill="rgba(0,0,0,.55)"/>`;
  const led = (x, y, r = 7) => `<circle class="led" cx="${x}" cy="${y}" r="${r}"/>`;
  const port = (x, y, w = 56, h = 40) =>
    `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="10" fill="#1a1a1e"/><rect x="${x + 8}" y="${y + 10}" width="${w - 16}" height="${h - 20}" rx="5" fill="#050506"/>`;
  const grooves = (x1, x2, y, n, gap, color) =>
    Array.from({ length: n }, (_, i) => `<line x1="${x1}" y1="${y + i * gap}" x2="${x2}" y2="${y + i * gap}" stroke="${color}" stroke-width="3" stroke-linecap="round"/>`).join('');

  const CONSOLES = {
    // 8-bit front loader: grey two-tone box with a hinged door
    nes: {
      loader: 'front',
      slot: { x: 600, y: 395, w: 470 },
      zoom: { x: 600, y: 395 },
      back: svg(`
        ${shadow(600, 600, 470)}
        <polygon points="205,290 995,290 1030,335 170,335" fill="#d4d3d8"/>
        ${grooves(300, 900, 302, 3, 10, 'rgba(0,0,0,.12)')}
        <rect x="170" y="335" width="860" height="125" fill="#c3c2c8"/>
        <rect x="170" y="460" width="860" height="135" rx="4" fill="#3b3b40"/>
        <rect x="170" y="456" width="860" height="8" fill="#26262a"/>
        <rect x="360" y="355" width="480" height="82" rx="4" fill="#0c0c0f"/>
        <rect x="370" y="362" width="460" height="20" fill="#16161b"/>
        <rect x="215" y="490" width="62" height="30" rx="4" fill="#d9d8dc"/>
        <rect x="292" y="490" width="62" height="30" rx="4" fill="#d9d8dc"/>
        ${led(198, 505, 6)}
        ${port(860, 492)}${port(930, 492)}
        <rect x="170" y="585" width="860" height="10" fill="rgba(0,0,0,.35)"/>`),
      front: svg(`
        <g class="flap">
          <rect x="358" y="353" width="484" height="86" rx="4" fill="#b7b6bc"/>
          ${grooves(380, 820, 368, 6, 11, 'rgba(0,0,0,.18)')}
          <rect x="358" y="353" width="484" height="6" fill="rgba(255,255,255,.35)"/>
        </g>`),
    },

    // 16-bit grey top loader with lavender sliders
    snes: {
      loader: 'top',
      slot: { x: 600, y: 372, w: 300 },
      zoom: { x: 600, y: 420 },
      back: svg(`
        ${shadow(600, 590, 470)}
        <path d="M250,318 Q260,300 300,300 L900,300 Q940,300 950,318 L1030,430 L170,430 Z" fill="#d0cfd6"/>
        ${grooves(330, 870, 312, 2, 9, 'rgba(0,0,0,.10)')}
        <rect x="438" y="342" width="324" height="34" rx="8" fill="#a9a8b2"/>
        <rect x="450" y="350" width="300" height="22" rx="3" fill="#0b0b0e"/>
        <rect x="770" y="322" width="44" height="20" rx="5" fill="#7d6fb0"/>`),
      front: svg(`
        <path d="M206,372 L994,372 L1030,430 L170,430 Z" fill="#cfced5"/>
        <rect x="438" y="372" width="324" height="10" fill="#a9a8b2"/>
        <rect x="300" y="388" width="70" height="26" rx="6" fill="#8d80c4"/>
        <rect x="830" y="388" width="70" height="26" rx="6" fill="#8d80c4"/>
        ${led(270, 402, 6)}
        <rect x="170" y="430" width="860" height="130" rx="10" fill="#b4b3bb"/>
        <rect x="170" y="430" width="860" height="10" fill="rgba(255,255,255,.25)"/>
        ${port(330, 470)}${port(410, 470)}
        <rect x="170" y="548" width="860" height="12" rx="6" fill="rgba(0,0,0,.25)"/>`),
    },

    // 16-bit black top loader with a raised round deck
    md: {
      loader: 'top',
      slot: { x: 600, y: 368, w: 300 },
      zoom: { x: 600, y: 420 },
      back: svg(`
        ${shadow(600, 575, 480)}
        <polygon points="220,315 980,315 1035,430 165,430" fill="#202024"/>
        <ellipse cx="600" cy="372" rx="300" ry="58" fill="#2c2c32"/>
        <ellipse cx="600" cy="372" rx="300" ry="58" fill="none" stroke="#3d3d45" stroke-width="4"/>
        <rect x="440" y="346" width="320" height="30" rx="6" fill="#151518"/>
        <rect x="450" y="352" width="300" height="18" rx="3" fill="#050506"/>`),
      front: svg(`
        <defs><clipPath id="md-near"><rect x="0" y="368" width="1200" height="400"/></clipPath></defs>
        <polygon points="208,368 992,368 1035,430 165,430" fill="#202024"/>
        <g clip-path="url(#md-near)">
          <ellipse cx="600" cy="372" rx="300" ry="58" fill="#2c2c32"/>
          <ellipse cx="600" cy="372" rx="300" ry="58" fill="none" stroke="#3d3d45" stroke-width="4"/>
          <rect x="440" y="346" width="320" height="30" rx="6" fill="#151518"/>
        </g>
        <rect x="245" y="388" width="74" height="22" rx="4" fill="#0d0d10"/>
        <rect x="250" y="392" width="30" height="14" rx="3" fill="#55555f"/>
        ${led(340, 399, 6)}
        <rect x="860" y="388" width="74" height="22" rx="4" fill="#0d0d10"/>
        <rect x="165" y="430" width="870" height="110" rx="8" fill="#151518"/>
        <rect x="165" y="430" width="870" height="6" fill="rgba(255,255,255,.08)"/>
        <rect x="165" y="470" width="870" height="5" fill="#b8262c"/>
        ${port(300, 485, 60, 36)}${port(380, 485, 60, 36)}`),
    },

    // 64-bit charcoal top loader with a central hump
    n64: {
      loader: 'top',
      slot: { x: 600, y: 360, w: 290 },
      zoom: { x: 600, y: 420 },
      back: svg(`
        ${shadow(600, 585, 470)}
        <path d="M200,345 Q205,330 240,330 L960,330 Q995,330 1000,345 L1040,425 L160,425 Z" fill="#323238"/>
        <path d="M410,330 Q420,292 470,292 L730,292 Q780,292 790,330 Z" fill="#3a3a41"/>
        <rect x="440" y="326" width="320" height="38" rx="10" fill="#26262b"/>
        <rect x="455" y="338" width="290" height="22" rx="4" fill="#060607"/>`),
      front: svg(`
        <path d="M188,360 L1012,360 L1040,425 L160,425 Z" fill="#323238"/>
        <rect x="440" y="360" width="320" height="8" fill="#26262b"/>
        <rect x="310" y="376" width="80" height="26" rx="8" fill="#55555e"/>
        <rect x="810" y="376" width="80" height="26" rx="8" fill="#55555e"/>
        ${led(600, 392, 6)}
        <rect x="160" y="425" width="880" height="120" rx="14" fill="#26262b"/>
        <rect x="160" y="425" width="880" height="8" fill="rgba(255,255,255,.07)"/>
        ${port(330, 465, 64, 44)}${port(430, 465, 64, 44)}${port(706, 465, 64, 44)}${port(806, 465, 64, 44)}`),
    },

    // pocket handheld, cart slides into the top back
    gb: handheld({ body: '#c6c4cb', bezel: '#5a5b6e', off: '#59622c', on: '#9bbc0f', ink: '#1d3b12', btn: '#97234f' }),
    gbc: handheld({ body: '#6b4fb8', bezel: '#2b2440', off: '#2c3238', on: '#d9f0ff', ink: '#284fa8', btn: '#2a2a33' }),

    // wide handheld
    gba: {
      loader: 'handheld',
      slot: { x: 600, y: 300, w: 200, stickOut: 46 },
      screen: { x: 488, y: 318, w: 224, h: 150, on: '#e8f2ff', ink: '#3a3ad0' },
      zoom: { x: 600, y: 393 },
      back: svg(shadow(600, 580, 330)),
      front: svg(`
        <path d="M380,300 L820,300 Q920,300 935,380 L945,470 Q950,560 860,560 L340,560 Q250,560 255,470 L265,380 Q280,300 380,300 Z" fill="#5548c4"/>
        <path d="M300,320 Q330,300 380,300 L440,300 L440,316 L320,330 Z" fill="#463ab0"/>
        <path d="M900,320 Q870,300 820,300 L760,300 L760,316 L880,330 Z" fill="#463ab0"/>
        <rect x="462" y="300" width="276" height="196" rx="16" fill="#23233a"/>
        <rect class="screen" x="488" y="318" width="224" height="150" rx="2" fill="#1c1d2a"/>
        <g fill="#2c2c3a"><rect x="335" y="378" width="70" height="22" rx="4"/><rect x="359" y="354" width="22" height="70" rx="4"/></g>
        <circle cx="850" cy="370" r="20" fill="#2c2c3a"/><circle cx="800" cy="402" r="20" fill="#2c2c3a"/>
        <rect x="340" y="470" width="36" height="12" rx="6" fill="#2c2c3a"/><rect x="340" y="500" width="36" height="12" rx="6" fill="#2c2c3a"/>
        ${led(440, 520, 5)}
        <g stroke="rgba(0,0,0,.25)" stroke-width="3">${Array.from({ length: 4 }, (_, i) => `<line x1="${800 + i * 14}" y1="470" x2="${790 + i * 14}" y2="520"/>`).join('')}</g>`),
    },
  };

  function handheld(c) {
    return {
      loader: 'handheld',
      slot: { x: 600, y: 165, w: 210, stickOut: 40 },
      screen: { x: 520, y: 222, w: 160, h: 144, on: c.on, ink: c.ink },
      zoom: { x: 600, y: 294 },
      back: svg(shadow(600, 690, 230)),
      front: svg(`
        <path d="M455,165 L745,165 Q760,165 760,180 L760,620 Q760,680 700,680 L455,680 Q440,680 440,665 L440,180 Q440,165 455,165 Z" fill="${c.body}"/>
        <rect x="440" y="165" width="320" height="8" fill="rgba(255,255,255,.25)"/>
        <line x1="440" y1="190" x2="760" y2="190" stroke="rgba(0,0,0,.15)" stroke-width="3"/>
        <path d="M470,200 L730,200 L730,365 Q730,395 700,395 L470,395 Z" fill="${c.bezel}"/>
        <rect class="screen" x="520" y="222" width="160" height="144" fill="${c.off}"/>
        ${led(494, 290, 6)}
        <g fill="#2a2a30"><rect x="482" y="478" width="84" height="26" rx="4"/><rect x="511" y="449" width="26" height="84" rx="4"/></g>
        <circle cx="690" cy="470" r="22" fill="${c.btn}"/><circle cx="640" cy="495" r="22" fill="${c.btn}"/>
        <rect x="545" y="578" width="40" height="12" rx="6" fill="#5c5c66" transform="rotate(-25 565 584)"/>
        <rect x="605" y="578" width="40" height="12" rx="6" fill="#5c5c66" transform="rotate(-25 625 584)"/>
        <g stroke="rgba(0,0,0,.25)" stroke-width="5" stroke-linecap="round">${Array.from({ length: 6 }, (_, i) => `<line x1="${660 + i * 14}" y1="640" x2="${690 + i * 14}" y2="590"/>`).join('')}</g>`),
    };
  }

  for (const k of ['nds', '3ds', 'gc', 'wii', 'wiiu', 'psx', 'psp', 'ps2']) CONSOLES[k] = CONSOLES[k] || { loader: '3d' };

  // ---------------------------------------------------------------- systems
  const SYSTEMS = {
    pc:   { name: 'PC',               tag: 'PC',      shell: null },
    steam:{ name: 'Steam',            tag: 'STEAM',   shell: null },
    nes:  { name: 'NES',              tag: '8-BIT',   shell: 'grey',     core: 'nes' },
    snes: { name: 'SNES',             tag: '16-BIT',  shell: 'lightgrey', core: 'snes' },
    md:   { name: 'Genesis',          tag: '16-BIT',  shell: 'charcoal', core: 'segaMD' },
    gb:   { name: 'Game Boy',         tag: 'POCKET',  shell: 'grey',     core: 'gb' },
    gbc:  { name: 'Game Boy Color',   tag: 'COLOR',   shell: 'charcoal', core: 'gb' },
    gba:  { name: 'Game Boy Advance', tag: 'ADVANCE', shell: 'charcoal', core: 'gba' },
    n64:  { name: 'N64',              tag: '64-BIT',  shell: 'charcoal', core: 'n64' },
    nds:  { name: 'Nintendo DS',      tag: 'DS',      shell: 'grey',     core: 'nds' },
    '3ds':{ name: 'Nintendo 3DS',     tag: '3DS',     shell: 'grey',     external: true, emu: 'Azahar (3DS emulator)' },
    gc:   { name: 'GameCube',         tag: 'DISC',    shell: 'grey',     external: true, emu: 'Dolphin' },
    wii:  { name: 'Wii',              tag: 'DISC',    shell: 'grey',     external: true, emu: 'Dolphin' },
    wiiu: { name: 'Wii U',            tag: 'DISC',    shell: 'grey',     external: true, emu: 'Cemu' },
    psx:  { name: 'PlayStation',      tag: 'CD',      shell: 'grey',     external: true, emu: 'DuckStation' },
    psp:  { name: 'PSP',              tag: 'UMD',     shell: 'charcoal', external: true, emu: 'PPSSPP' },
    ps2:  { name: 'PlayStation 2',    tag: 'DVD',     shell: 'charcoal', external: true, emu: 'PCSX2 (NetherSX2 on Android)' },
    // played on the console by libretro cores in the native player (the web player has no core for them)
    sms:  { name: 'Master System',    tag: '8-BIT',   shell: 'charcoal' },
    gg:   { name: 'Game Gear',        tag: 'POCKET',  shell: 'charcoal' },
    segacd:{ name: 'Sega CD',         tag: 'CD',      shell: 'charcoal' },
    '32x':{ name: 'Sega 32X',         tag: '32X',     shell: 'charcoal' },
    pce:  { name: 'PC Engine',        tag: 'HUCARD',  shell: 'white' },
    pcecd:{ name: 'PC Engine CD',     tag: 'CD',      shell: 'white' },
    neogeo:{ name: 'Neo Geo',         tag: 'MVS',     shell: 'charcoal' },
    arcade:{ name: 'Arcade',          tag: 'ARCADE',  shell: 'charcoal' },
    ngp:  { name: 'Neo Geo Pocket',   tag: 'POCKET',  shell: 'charcoal' },
    ws:   { name: 'WonderSwan',       tag: 'POCKET',  shell: 'white' },
    vb:   { name: 'Virtual Boy',      tag: 'VB',      shell: 'red' },
    a26:  { name: 'Atari 2600',       tag: '2600',    shell: 'charcoal' },
    a78:  { name: 'Atari 7800',       tag: '7800',    shell: 'charcoal' },
    lynx: { name: 'Atari Lynx',       tag: 'LYNX',    shell: 'charcoal' },
    dc:   { name: 'Dreamcast',        tag: 'GD-ROM',  shell: 'white' },
  };

  window.CARTS = CARTS;
  window.CONSOLES = CONSOLES;
  window.SYSTEMS = SYSTEMS;
})();

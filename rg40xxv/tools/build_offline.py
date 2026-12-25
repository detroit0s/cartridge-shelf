"""Single-file offline HTMLs, committed in rg40xxv/offline/:
  rg40xxv-page.html       the RG35XX Pro page (3D model + everything the console does), no internet needed
  rg40xxv-simulator.html  the handheld simulator with its pretend backend, works from a double-click
    python rg40xxv/tools/build_offline.py
Vendored copies of three.js r128, OrbitControls, RoomEnvironment and the fonts come from
D:/claude_projectes/artifacts-offline/vendor (downloaded once, earlier); the module version of three
and the add-ons come from app/vendor. Everything is inlined, modules through an import map of data: URLs.
"""
import base64, os, re, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
VEN = 'D:/claude_projectes/artifacts-offline/vendor'
PAGE = os.path.join(ROOT, 'rg40xxv', 'page')
APP = os.path.join(ROOT, 'app')
SIM = os.path.join(ROOT, 'rg40xxv', 'phone-sim')
OUT = os.path.join(ROOT, 'rg40xxv', 'offline')
os.makedirs(OUT, exist_ok=True)

def read(p, mode='r'):
    with open(p, mode, encoding=None if 'b' in mode else 'utf-8') as f: return f.read()
def b64(p): return base64.b64encode(read(p, 'rb')).decode()
def script(code): return '<script>\n' + code.replace('</script', '<\\/script') + '\n</script>'
def data_js(code): return 'data:text/javascript;base64,' + base64.b64encode(code.encode('utf-8')).decode()

# ---- fonts: Google's css with the woff2 inlined (latin + latin-ext), from the earlier download
def google_fonts(families):
    css = read(os.path.join(VEN, 'fonts', 'fonts.css'))
    blocks = re.findall(r"/\* ([\w-]+) \*/\s*(@font-face \{.*?\})", css, re.S)
    out = []
    for subset, b in blocks:
        if subset not in ('latin', 'latin-ext'): continue
        if not any(f"font-family: '{fam}'" in b for fam in families): continue
        url = re.search(r"url\((https://[^)]+)\)", b).group(1)
        fn = os.path.join(VEN, 'fonts', url.rsplit('/', 1)[1])
        if os.path.exists(fn): b = b.replace(url, 'data:font/woff2;base64,' + b64(fn))
        out.append(b)
    return '<style>\n' + '\n'.join(out) + '\n</style>'

# ---- 1. the page
html = read(os.path.join(PAGE, 'index.html'))
def rep_script(m):
    src = m.group(1); base = src.rsplit('/', 1)[-1]
    if 'three.min.js' in src: return script(read(os.path.join(VEN, 'three.min.js')))
    if 'OrbitControls' in src: return script(read(os.path.join(VEN, 'OrbitControls.js')))
    if 'RoomEnvironment' in src: return script(read(os.path.join(VEN, 'RoomEnvironment.js')))
    if src == 'model.js':
        code = read(os.path.join(PAGE, 'model.js'))
        code = code.replace("load('screen.png'", "load('data:image/png;base64," + b64(os.path.join(PAGE, 'screen.png')) + "'")
        code = code.replace("load('music.png'", "load('data:image/png;base64," + b64(os.path.join(PAGE, 'music.png')) + "'")
        return script(code)
    return m.group(0)
html = re.sub(r'<script[^>]*\ssrc="([^"]+)"[^>]*>\s*</script>', rep_script, html)
html = re.sub(r'<link[^>]*href="https://fonts\.googleapis\.com/css2[^"]*"[^>]*>', lambda m: google_fonts(['Outfit', 'Inter']), html)
html = re.sub(r'<link[^>]*rel="preconnect"[^>]*>\s*', '', html)
out = os.path.join(OUT, 'rg40xxv-page.html')
with open(out, 'w', encoding='utf-8', newline='\n') as f: f.write(html)
left = sorted(set(re.findall(r'(?:src|href)="(https?://[^"]+)"', html))) or 'none'
print('rg40xxv-page.html  %d KB  external: %s' % (os.path.getsize(out) // 1024, left))

# ---- 2. the simulator: the shelf page becomes a srcdoc frame with every module inlined
if not os.path.isdir(SIM):
    sys.exit('build rg40xxv/phone-sim first (build_phone_sim.py)')
shelf = read(os.path.join(SIM, 'shelf.html'))
# modules: an import map of data: URLs, and app.js inline
def fix_search(code): return code.replace('location.search', "(location.search || window.__q || '')")
def fix_imports(code):
    return (code.replace("'./vendor/three.module.min.js'", "'three'").replace("'./gfx.js'", "'gfx'")
                .replace("'./vendor/addons/", "'addons/")
                .replace("'../utils/BufferGeometryUtils.js'", "'addons/utils/BufferGeometryUtils.js'"))
# bare names only: a key starting with ./ is resolved against the page's URL, which a srcdoc frame lacks
mods = {
    'three': read(os.path.join(APP, 'vendor', 'three.module.min.js')),
    'gfx': read(os.path.join(SIM, 'gfx.js')),
    'addons/RoundedBoxGeometry.js': read(os.path.join(APP, 'vendor', 'addons', 'RoundedBoxGeometry.js')),
    'addons/RoomEnvironment.js': read(os.path.join(APP, 'vendor', 'addons', 'RoomEnvironment.js')),
    'addons/loaders/GLTFLoader.js': read(os.path.join(APP, 'vendor', 'addons', 'loaders', 'GLTFLoader.js')),
    'addons/utils/BufferGeometryUtils.js': read(os.path.join(APP, 'vendor', 'addons', 'utils', 'BufferGeometryUtils.js')),
}
# the add-ons import 'three' and each other by relative paths: map those too
import json as _json
for name in ['errlog.js', 'console-pad.js', 'systems.js', 'lang.js', 'mock-backend.js', 'poweron.js']:
    shelf = shelf.replace(f'<script src="{name}"></script>', script(read(os.path.join(SIM, name))) if os.path.exists(os.path.join(SIM, name)) else '')
shelf = shelf.replace('<script type="module" src="app.js"></script>', '<script type="module">\n' + fix_imports(fix_search(read(os.path.join(SIM, 'app.js')))).replace('</script', '<\\/script') + '\n</script>')
css = read(os.path.join(SIM, 'style.css'))
css = css.replace("url('vendor/fonts/PressStart2P.woff2')", "url('data:font/woff2;base64," + b64(os.path.join(APP, 'vendor', 'fonts', 'PressStart2P.woff2')) + "')")
css = css.replace("url('vendor/fonts/VT323.woff2')", "url('data:font/woff2;base64," + b64(os.path.join(APP, 'vendor', 'fonts', 'VT323.woff2')) + "')")
shelf = shelf.replace('<link rel="stylesheet" href="style.css">', '<style>\n' + css + '\n</style>')
# a srcdoc frame has no query string: the scripts read window.__q instead
Q = "?console=1&handheld=1&mock=1"
mods = {k: fix_search(v) for k, v in mods.items()}
imports = {k: data_js(v) for k, v in mods.items()}
# relative specifiers inside the modules become the map's keys, so each module is embedded once
mods = {k: fix_imports(v) for k, v in mods.items()}
imports = {k: data_js(v) for k, v in mods.items()}
importmap = '<script type="importmap">' + _json.dumps({'imports': imports}) + '</script>'
shelf = re.sub(r'<script type="importmap">.*?</script>', lambda m: importmap, shelf, flags=re.S)
shelf = fix_search(shelf)
shelf = shelf.replace('<head>', '<head><script>window.__q = "' + Q + '";</script>', 1)
sim = read(os.path.join(SIM, 'index.html'))
sim = sim.replace('<iframe id="shelf" src="shelf.html?console=1&amp;handheld=1&amp;mock=1" title="Cartridge Shelf"></iframe>',
                  '<iframe id="shelf" title="Cartridge Shelf" srcdoc="' + shelf.replace('&', '&amp;').replace('"', '&quot;') + '"></iframe>')
# the console page reads ?console=1&handheld=1 from the frame's URL: srcdoc has none, so set them in the page
sim = sim.replace('<script>\n{\n  const $ = (s) => document.querySelector(s);', '<script>\n{\n  const $ = (s) => document.querySelector(s);', 1)
out = os.path.join(OUT, 'rg40xxv-simulator.html')
with open(out, 'w', encoding='utf-8', newline='\n') as f: f.write(sim)
print(f'rg40xxv-simulator.html  {os.path.getsize(out) // 1024} KB')

"""Builds the stand-alone handheld simulator: the web shelf in handheld mode plus the console frame,
with the pretend backend, as plain files that run from anywhere (a phone, a claude.ai artifact).
    python rg40xxv/tools/build_phone_sim.py          -> rg40xxv/phone-sim/
Absolute paths become relative, index.html becomes shelf.html, the console page becomes index.html.
"""
import os, re, shutil, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
APP = os.path.join(ROOT, 'app')
OUT = os.path.join(ROOT, 'rg40xxv', 'phone-sim')

FILES = ['app.js', 'gfx.js', 'style.css', 'systems.js', 'lang.js', 'errlog.js', 'console-pad.js', 'poweron.js', 'mock-backend.js',
         'vendor/three.module.min.js', 'vendor/fonts/PressStart2P.woff2', 'vendor/fonts/VT323.woff2']
DIRS = ['vendor/addons']

def rel(text):
    text = text.replace('href="/', 'href="').replace('src="/', 'src="').replace('"three": "/vendor/', '"three": "./vendor/')
    text = text.replace("url('/vendor/", "url('vendor/").replace('url("/vendor/', 'url("vendor/')
    text = text.replace("fetch('/models/models.json'", "fetch('models.json'")
    text = text.replace('src="/pi-boot/', 'src="pi-boot/')
    return text

def main():
    if os.path.isdir(OUT): shutil.rmtree(OUT)
    os.makedirs(OUT)
    for f in FILES:
        dst = os.path.join(OUT, f); os.makedirs(os.path.dirname(dst), exist_ok=True)
        src = os.path.join(APP, f)
        if not os.path.exists(src): continue
        if f.endswith(('.js', '.css', '.html')):
            with open(src, encoding='utf-8') as r: t = r.read()
            with open(dst, 'w', encoding='utf-8', newline='\n') as w: w.write(rel(t))
        else:
            shutil.copy2(src, dst)
    for d in DIRS:
        shutil.copytree(os.path.join(APP, d), os.path.join(OUT, d))
    # the shelf page: shelf.html with the pretend backend first and no token placeholder
    with open(os.path.join(APP, 'index.html'), encoding='utf-8') as r: html = r.read()
    html = rel(html).replace('<script>window.LAUNCHER_TOKEN = "__TOKEN__";</script>', '<script src="mock-backend.js"></script><script>window.LAUNCHER_TOKEN = window.LAUNCHER_TOKEN || "mock";</script>')
    with open(os.path.join(OUT, 'shelf.html'), 'w', encoding='utf-8', newline='\n') as w: w.write(html)
    # the console page becomes the entry
    with open(os.path.join(APP, 'handheld-sim.html'), encoding='utf-8') as r: sim = r.read()
    sim = sim.replace('src="/?console=1&amp;sim=1&amp;handheld=1"', 'src="shelf.html?console=1&amp;handheld=1&amp;mock=1"')
    sim = sim.replace('<title>Cartridge Shelf · handheld simulator</title>',
        '<title>RG35XX Pro simulator</title>\n<meta name="claude:search" content="A simulator of the Anbernic RG35XX Pro handheld running Cartridge Shelf OS: the console drawn around its 640x480 screen, with the cartridge shelf inside. Tap or hold the buttons, drag the sticks, open the menus, browse sample games, try the Wi-Fi, Bluetooth, update and online-play screens with made-up data. Works on a phone; nothing is sent anywhere.">')
    with open(os.path.join(OUT, 'index.html'), 'w', encoding='utf-8', newline='\n') as w: w.write(sim)
    n = sum(len(fs) for _, _, fs in os.walk(OUT))
    print(f'built {OUT}: {n} files')

if __name__ == '__main__':
    main()

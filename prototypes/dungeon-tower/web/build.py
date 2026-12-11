import base64, json, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.abspath(os.path.join(ROOT, "../.."))
DNG = os.path.join(REPO, "prototypes/dungeon")

def data_uri(path):
    with open(path, "rb") as f:
        return "data:image/png;base64," + base64.b64encode(f.read()).decode()

import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import libart
liba, libm, lib_real = libart.build()
print("美术：" + ("资产库图集" if lib_real else "色块占位（没找到资产库）"))
with open(os.path.join(ROOT, "content/tower.json"), encoding="utf-8") as f:
    data = json.load(f)
with open(os.path.join(ROOT, "locales/zh.json"), encoding="utf-8") as f:
    loc = json.load(f)
with open(os.path.join(ROOT, "web/engine.js"), encoding="utf-8") as f:
    engine_js = f.read()
with open(os.path.join(ROOT, "web/template.html"), encoding="utf-8") as f:
    tpl = f.read()

out = (
    tpl.replace("__SKINS__", "")
       .replace("__ENGINE__", engine_js)
       .replace("__DATA__", json.dumps(data, ensure_ascii=False))
       .replace("__LOCALE__", json.dumps(loc, ensure_ascii=False))
       .replace("__LIBA__", json.dumps(liba))
       .replace("__LIBM__", json.dumps(libm))
)

os.makedirs(os.path.join(ROOT, "dist"), exist_ok=True)
out_path = os.path.join(ROOT, "dist/index.html")
with open(out_path, "w", encoding="utf-8") as f:
    f.write(out)
print(f"Built {out_path} ({len(out)} bytes)")

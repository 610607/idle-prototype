import base64, json, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

def data_uri(path):
    with open(path, "rb") as f:
        return "data:image/png;base64," + base64.b64encode(f.read()).decode()

import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import court
with open(os.path.join(ROOT, "content/tower.json"), encoding="utf-8") as f:
    data = json.load(f)
liba, libm = court.build(data)
with open(os.path.join(ROOT, "locales/zh.json"), encoding="utf-8") as f:
    loc = json.load(f)
with open(os.path.join(ROOT, "web/engine.js"), encoding="utf-8") as f:
    engine_js = f.read()
with open(os.path.join(ROOT, "web/template.html"), encoding="utf-8") as f:
    tpl = f.read()

with open(os.path.join(ROOT, "art-draft/court48/party/people.json"), encoding="utf-8") as f:
    roster = json.load(f)
with open(os.path.join(ROOT, "art-draft/court48/treasury/layout.json"), encoding="utf-8") as f:
    component_layout = json.dumps(json.load(f))
party_code = []
for filename in ("party48.js", "party-layer.js"):
    with open(os.path.join(ROOT, "web", filename), encoding="utf-8") as f:
        party_code.append(f.read())

def component(name):
    with open(os.path.join(ROOT, "web", "ui", name), encoding="utf-8") as f:
        return f.read()

def bundle(names, ext):
    return "\n".join(component(name + ext) for name in names.split())

# Plain script fragments share the closure in template.html. Keep relative script order explicit.
styles = bundle("shell pages dialogs inventory responsive skin court formation collection wardrobe", ".css")
scripts = bundle(
    "atlas wardrobe descriptions stage feedback hud talents cells court-panels formation workshop "
    "collection settings region navigation actions drag rewards reports", ".js")
height = max(y + h for group in libm.values() for x, y, w, h in group)

out = (
    tpl.replace("__PAGES__", scripts)
       .replace("__ATLAS_HEIGHT__", str(height))
       .replace("__STYLE__", styles)
       .replace("__SKINS__", "")
       .replace("__COMPONENTS__", bundle("targets sparks", ".js"))
       .replace("__ENGINE__", engine_js)
       .replace("__PARTY_CODE__", "\n".join(party_code))
       .replace("__PARTY_DATA__", json.dumps(roster, ensure_ascii=False))
       .replace("__PARTY_IMG__", json.dumps(data_uri(os.path.join(ROOT, "web", "party48.png"))))
       .replace("__COURT_IMG__", json.dumps(data_uri(os.path.join(ROOT, "web", "wardrobe48.png"))))
       .replace("__LAYOUT__", component_layout)
       .replace("__FACE_IMG__", json.dumps(data_uri(os.path.join(ROOT, "web", "faces48.png"))))
       .replace("__DATA__", json.dumps(data, ensure_ascii=False))
       .replace("__LOCALE__", json.dumps(loc, ensure_ascii=False))
       .replace("__HALL__", data_uri(os.path.join(ROOT, "web", "hall.png")))
       .replace("__BATTLE__", data_uri(os.path.join(ROOT, "web", "battle.png")))
       .replace("__LIBA__", json.dumps(liba))
       .replace("__LIBM__", json.dumps(libm))
)

os.makedirs(os.path.join(ROOT, "dist"), exist_ok=True)
out_path = os.path.join(ROOT, "dist/index.html")
with open(out_path, "w", encoding="utf-8") as f:
    f.write(out)
print(f"Built {out_path} ({os.path.getsize(out_path)} bytes)")

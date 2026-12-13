import base64, gzip, json, os
from pathlib import Path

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

party_code = []
company = "--company" in sys.argv
court_dir = Path(ROOT) / "art-draft/court48"
battle = court_dir / "aurora/battle"
output = court_dir / "out/company/battle"

def read(file):
    return file.read_text(encoding="utf-8")

# Normal builds only read web/: art scripts publish the runtime files and assets
# into web/company48 (art-draft/court48/aurora/battle/release.cjs, #642).
# Only the review build (--company) reads the art sources, a fresh local art
# export and a separate, accelerated starting save.
published = Path(ROOT) / "web/company48"
if company:
    assets = output.parent
    runtime = {name: court_dir / src for name, src in (
        ("standard.js", "fitting/motion/standard.js"), ("skeleton.js", "fitting/motion/skeleton.js"),
        ("rig.js", "fitting/motion/rig.js"), ("adapter.js", "aurora/battle/adapter.js"),
        ("assemble.cjs", "aurora/studio/assemble.cjs"), ("dresser.js", "aurora/company/dresser.js"),
        ("portraits.js", "aurora/battle/portraits.js"), ("link.js", "aurora/battle/link.js"),
        ("stage.js", "aurora/battle/stage.js"), ("stage.css", "aurora/battle/stage.css"),
        ("people.json", "party/people.json"), ("layout.json", "treasury/layout.json"))}
else:
    assets = published
    runtime = {name: published / name for name in (
        "standard.js", "skeleton.js", "rig.js", "adapter.js", "assemble.cjs", "dresser.js",
        "portraits.js", "link.js", "stage.js", "stage.css", "people.json", "layout.json")}

roster = json.loads(read(runtime["people.json"]))
component_layout = json.dumps(json.loads(read(runtime["layout.json"])))
library = (read(output / "library.json") if company else
           gzip.decompress((assets / "library.json.gz").read_bytes()).decode("utf-8"))
party_code.append("const six48=(()=>{")
for src in ("standard.js", "skeleton.js", "rig.js", "adapter.js", "assemble.cjs", "dresser.js", "portraits.js"):
    party_code.append(read(runtime[src]))
party_code.append(read(runtime["link.js"])
    .replace("__SIX_CATALOG__", read(assets / "catalog.json"))
    .replace("__SIX_ART__", library)
    .replace("__SIX_PORTRAITS__", json.dumps(data_uri(assets / "bust-parts.png"))))
party_code.append("})();")
if company:
    loc["ui"].update(json.loads(read(battle / "preview.json")))
    tpl = tpl.replace("dicheng-tower-idle-v5", "dicheng-company48-preview-v1")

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
styles += "\n" + read(runtime["stage.css"])
scripts += "\n" + read(runtime["stage.js"])
if company:
    scripts = read(battle / "start.js") + scripts
height = max(y + h for group in libm.values() for x, y, w, h in group)

out = (
    tpl.replace("__PAGES__", scripts)
       .replace("__COMPANY_PREVIEW__", "true" if company else "false")
       .replace("__ATLAS_HEIGHT__", str(height))
       .replace("__STYLE__", styles)
       .replace("__SKINS__", "")
       .replace("__COMPONENTS__", bundle("targets sparks", ".js"))
       .replace("__ENGINE__", engine_js)
       .replace("__WORKSHOP__", "six48")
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
if company:
    out_path = output / "game.html"
with open(out_path, "w", encoding="utf-8") as f:
    f.write(out)
print(f"Built {out_path} ({os.path.getsize(out_path)} bytes)")

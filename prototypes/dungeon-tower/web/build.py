import base64, json, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.abspath(os.path.join(ROOT, "../.."))
DNG = os.path.join(REPO, "prototypes/dungeon")

def data_uri(path):
    with open(path, "rb") as f:
        return "data:image/png;base64," + base64.b64encode(f.read()).decode()

# Reuse prototypes/dungeon pixel art sheet, character atlas, and isometric floor/wall/surface tiles
with open(os.path.join(DNG, "web/item-art.json"), encoding="utf-8") as f:
    item_paths = json.load(f)
art_files = {path: i for i, path in enumerate(sorted(set(item_paths.values())))}
item_art = {item: art_files[path] for item, path in item_paths.items()}

with open(os.path.join(DNG, "web/atlas/items.json"), encoding="utf-8") as f:
    item_grid = json.load(f)
item_grid = {k: item_grid[k] for k in ("cols", "rows", "cell")}

with open(os.path.join(DNG, "web/atlas/atlas.json"), encoding="utf-8") as f:
    atlas = json.load(f)
atlas = {k: atlas[k] for k in ("w", "h", "per_row", "jobs", "acc", "sex")}

sprites = {
    "items": data_uri(os.path.join(DNG, "web/atlas/items.png")),
    "atlas": data_uri(os.path.join(DNG, "web/atlas/atlas.png")),
}
for scene in ("dungeon", "surface"):
    with open(os.path.join(DNG, f"web/iso-{scene}-art.json"), encoding="utf-8") as f:
        for key, rel in json.load(f).items():
            sprites[key] = data_uri(os.path.join(REPO, rel))

skins = {
    "stone": os.path.join(REPO, "web/src/assets/ui/stone.png"),
    "seal-btn": os.path.join(REPO, "web/src/assets/ui/seal-btn.png"),
    "magic": os.path.join(REPO, "art/out/icons/res-crystal.png"),
}
skin_css = "".join(f"--skin-{k}:url({data_uri(p)});" for k, p in skins.items())

with open(os.path.join(ROOT, "content/tower.json"), encoding="utf-8") as f:
    data = json.load(f)
with open(os.path.join(ROOT, "locales/zh.json"), encoding="utf-8") as f:
    loc = json.load(f)
with open(os.path.join(ROOT, "web/engine.js"), encoding="utf-8") as f:
    engine_js = f.read()
with open(os.path.join(ROOT, "web/template.html"), encoding="utf-8") as f:
    tpl = f.read()

out = (
    tpl.replace("__SKINS__", skin_css)
       .replace("__ENGINE__", engine_js)
       .replace("__DATA__", json.dumps(data, ensure_ascii=False))
       .replace("__LOCALE__", json.dumps(loc, ensure_ascii=False))
       .replace("__SPRITES__", json.dumps(sprites))
       .replace("__ITEM_ART__", json.dumps(item_art))
       .replace("__ITEM_GRID__", json.dumps(item_grid))
       .replace("__ATLAS__", json.dumps(atlas))
)

os.makedirs(os.path.join(ROOT, "dist"), exist_ok=True)
out_path = os.path.join(ROOT, "dist/index.html")
with open(out_path, "w", encoding="utf-8") as f:
    f.write(out)
print(f"Built {out_path} ({len(out)} bytes)")

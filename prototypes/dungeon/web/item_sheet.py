"""把登记的道具图裁去地图锚点留白，合成 CSS 与 Canvas 共用的透明图集。

python prototypes/dungeon/web/item_sheet.py 可重新出图（需 Pillow）。
"""
import hashlib
import json
from pathlib import Path

WEB = Path(__file__).resolve().parent
REPO = WEB.parents[2]
SHEET = WEB / 'atlas/items.png'
INDEX = WEB / 'atlas/items.json'
CELL = 48
COLS = 8


def load_sheet(paths):
    files = sorted(set(paths.values()))
    digest = hashlib.sha256()
    for path in files:
        digest.update(path.encode() + b'\0')
        digest.update((REPO / path).read_bytes())
    version = digest.hexdigest()
    if INDEX.exists() and SHEET.exists():
        index = json.loads(INDEX.read_text())
        if (index['source'] == version and index['cell'] == CELL and index['cols'] == COLS):
            return index
    from PIL import Image
    rows = (len(files) + COLS - 1) // COLS
    sheet = Image.new('RGBA', (COLS * CELL, rows * CELL))
    for i, path in enumerate(files):
        with Image.open(REPO / path) as image:
            icon = image.convert('RGBA')
        bounds = icon.getchannel('A').getbbox()
        if bounds is None:
            raise ValueError('Empty item art: ' + path)
        icon = icon.crop(bounds)
        scale = (CELL - 4) / max(icon.size)
        size = tuple(max(1, round(n * scale)) for n in icon.size)
        icon = icon.resize(size, Image.Resampling.NEAREST)
        x = (i % COLS) * CELL + (CELL - icon.width) // 2
        y = (i // COLS) * CELL + (CELL - icon.height) // 2
        sheet.paste(icon, (x, y))
    index = {'source': version, 'cell': CELL, 'cols': COLS, 'rows': rows}
    sheet.save(SHEET, optimize=True)
    INDEX.write_text(json.dumps(index, indent=2) + '\n')
    return index


if __name__ == '__main__':
    load_sheet(json.loads((WEB / 'item-art.json').read_text()))

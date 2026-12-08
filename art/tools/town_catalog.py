#!/usr/bin/env python3
"""从 art/recipes/town.json 生成小地图素材目录 web/src/assets/town/catalog.json：
每件素材是哪一层、有哪些朝向和变体、图多大、格心在图里哪一点。地图编辑器和网页按它挑图。
格式见 docs/map-layers.md。改了配方重跑：python3 art/tools/town_catalog.py
"""
import json, os, re

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
rec = json.load(open(os.path.join(ROOT, 'art', 'recipes', 'town.json')))
ids = [r['id'] for r in rec['items']]
size = {r['id']: r.get('size', rec['defaults']['size']) for r in rec['items']}
ANCHOR = {(74, 84): [37, 55], (74, 110): [37, 81], (138, 100): [69, 71], (24, 24): [12, 24]}

cat = {'cell': {'size': [74, 84], 'anchor': [37, 55], 'note': '边、柱子、挂件都是这个尺寸和锚点'}, 'ground': {}, 'edges': {}, 'posts': {}, 'mounts': {}, 'objects': {}, 'emotes': {}}


def img(i):
    w, h = size[i]
    return {'img': i, 'size': [w, h], 'anchor': ANCHOR[(w, h)]}


for i in ids:
    if i.startswith('floor-'):
        cat['ground'][i] = img(i)
    elif m := re.fullmatch(r'wall-(.+)-post(-low)?', i):
        cat['posts'].setdefault(m[1], {})['low' if m[2] else 'full'] = i
    elif m := re.fullmatch(r'(wall|door)-(.+)-([nw])(-win|-flower)?(-low)?', i):
        kind = 'door' if m[1] == 'door' else {None: 'wall', '-win': 'win', '-flower': 'flower'}[m[4]]
        e = cat['edges'].setdefault(m[2], {}).setdefault(kind, {})
        e.setdefault(m[3], {})['low' if m[5] else 'full'] = i
    elif m := re.fullmatch(r'jaildoor-([nw])(-low)?', i):
        cat['edges'].setdefault('stone', {}).setdefault('jail', {}).setdefault(m[1], {})['low' if m[2] else 'full'] = i
    elif m := re.fullmatch(r'mount-(.+)-([nw])', i):
        cat['mounts'].setdefault(m[1], {})[m[2]] = i
    elif m := re.fullmatch(r'prop-(.+?)(-[nwse]|-y)?', i):
        o = cat['objects'].setdefault(m[1], {'cells': 1, 'faces': {}})
        face = (m[2] or '')[1:] or 'x'
        o['faces'][face] = img(i)
        if size[i] == [138, 100]:
            o['cells'] = 2
    elif i.startswith('emote-'):
        cat['emotes'][i[6:]] = img(i)
# 低墙档：wall/win/flower 的矮墙都用同一张 wall-…-low
for st, kinds in cat['edges'].items():
    for k in ('win', 'flower'):
        for side, v in kinds.get(k, {}).items():
            v.setdefault('low', kinds['wall'][side]['low'])
for name, o in cat['objects'].items():
    o['hug'] = set(o['faces']) == {'n', 'w', 's', 'e'}

out = os.path.join(ROOT, 'web', 'src', 'assets', 'town', 'catalog.json')
with open(out, 'w') as fh:
    json.dump(cat, fh, ensure_ascii=False, indent=1)
    fh.write('\n')
print('素材目录 →', os.path.relpath(out, ROOT), {k: len(v) for k, v in cat.items()})

#!/usr/bin/env python3
"""从 art/recipes/town.json 生成小镇的另外两组配方（#530）：
- town-dusk.json：每件素材的傍晚版，同 id，色调换 dusk（压暗、暗部偏梅紫、亮部偏橙；发光的不压）。
- town-shadow.json：家具和户外摆设落在地上的影子，同 id，单色，网页半透明地垫在东西下面。
改了 town.json 重跑：python3 art/tools/town_variants.py && node art/tools/render.mjs <id…>
"""
import copy, json, os

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'recipes')
src = json.load(open(os.path.join(ROOT, 'town.json')))
GROUND = -3.0  # town.py 的 G
# 影子用更高的太阳：落在东西右下方一小块，不拖出图外
SUN = [-0.35, -0.9, 0.25]


def write(name, items):
    d = {'defaults': copy.deepcopy(src['defaults']), 'items': items}
    if name == 'town-dusk':
        d['defaults']['mood'] = 'dusk'
    with open(os.path.join(ROOT, name + '.json'), 'w') as fh:
        json.dump(d, fh, ensure_ascii=False, indent=1)
        fh.write('\n')
    print(name, len(items), '个配方')


write('town-dusk', [copy.deepcopy(r) for r in src['items'] if not r['id'].startswith(('emote-', 'light-', 'ao-'))])
write('town-shadow', [dict(copy.deepcopy(r), shadow=GROUND, light=SUN) for r in src['items'] if r['id'].startswith('prop-')
                      and r['id'] not in ('prop-puddle',) and not r['id'].endswith('-f2')])

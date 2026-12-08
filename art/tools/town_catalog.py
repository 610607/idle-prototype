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
ANCHOR = {(74, 84): [37, 55], (74, 110): [37, 81], (138, 100): [69, 71], (202, 116): [101, 87], (138, 132): [69, 103], (138, 116): [69, 87], (24, 24): [12, 24], (120, 64): [60, 32], (172, 92): [86, 46], (232, 122): [116, 61]}

cat = {'cell': {'size': [74, 84], 'anchor': [37, 55], 'note': '边、柱子、挂件都是这个尺寸和锚点；物件看各自的 size_cells、origin、slices；地面按 (x, y) 散列在 variants 里挑；边的 inside 是看得见那面在屋里时用的（没有就用 full）'}, 'ground': {}, 'fringes': {}, 'edges': {}, 'posts': {}, 'mounts': {}, 'objects': {}, 'emotes': {}, 'lights': {}, 'deco': {}, 'overlays': {}}


# 毛边：哪几种地面往外长这种边（地面高低：水 < 泥 < 土路 < 石路、石板 < 草，高的往低的那格里长）
FRINGE_FROM = {'grass': ['floor-grass'], 'cobble': ['floor-cobble', 'floor-flag'],
               'bank': ['floor-dirt', 'floor-path', 'floor-cobble', 'floor-flag', 'floor-grass']}


# 物件占几格（size_cells：x 向、y 向）、锚点在哪（origin：相对 at 那格的格心，单位格）、
# 大件按格切的竖条（slices：图里的 x 范围 → 跟着哪一格排序，相对 at）。素材还是一张图。
FOOT = {
    ((74, 84), False): {'size_cells': [1, 1], 'origin': [0, 0]},
    ((74, 110), False): {'size_cells': [1, 1], 'origin': [0, 0]},
    ((138, 100), False): {'size_cells': [2, 1], 'origin': [0.5, 0]},
    ((138, 100), True): {'size_cells': [1, 2], 'origin': [0, 0.5]},
    ((138, 116), False): {'size_cells': [2, 1], 'origin': [0.5, 0]},
    ((138, 116), True): {'size_cells': [1, 2], 'origin': [0, 0.5]},
    ((202, 116), False): {'size_cells': [3, 1], 'origin': [1, 0], 'slices': [[0, 85, [0, 0]], [85, 117, [1, 0]], [117, 202, [2, 0]]]},
    ((202, 116), True): {'size_cells': [1, 3], 'origin': [0, 1], 'slices': [[0, 85, [0, 2]], [85, 117, [0, 1]], [117, 202, [0, 0]]]},
    ((138, 132), False): {'size_cells': [2, 2], 'origin': [0.5, 0.5], 'slices': [[0, 53, [0, 1]], [53, 85, [1, 1]], [85, 138, [1, 0]]]},
}
for k in list(FOOT):
    FOOT.setdefault((k[0], True), FOOT[k])


def img(i):
    w, h = size[i]
    return {'img': i, 'size': [w, h], 'anchor': ANCHOR[(w, h)]}


# 动效（#532）：-f2 是同一件东西的第 2 帧，不单独进目录，记在 anim 里；fx-smoke-1..4 是烟的四帧
anim = {}
for i in ids:
    if i.endswith('-f2'):
        anim[i[:-3]] = [i[:-3], i]
        continue
    if i.startswith('fx-smoke-'):
        continue
    if m := re.fullmatch(r'(floor-.+?)(-[23])?', i):
        g = cat['ground'].setdefault(m[1], {'variants': []})
        g['variants'].append(i)
        g.update({k: v for k, v in img(i).items() if k != 'img'})
    elif m := re.fullmatch(r'fringe-(.+?)-inner-([nswe]{2})', i):
        cat['fringes'][m[1]].setdefault('inner', {})[m[2]] = [i]
    elif m := re.fullmatch(r'fringe-(.+?)-([nswe]{1,2})(-[234])?', i):
        f = cat['fringes'].setdefault(m[1], {'from': FRINGE_FROM[m[1]], 'sides': {}, 'corners': {}})
        f['sides' if len(m[2]) == 1 else 'corners'].setdefault(m[2], []).append(i)
    elif m := re.fullmatch(r'ao-wall-([nw])', i):
        cat.setdefault('ao', {'alpha': 0.3})[m[1]] = img(i)
    elif m := re.fullmatch(r'wall-(.+)-post(-low)?', i):
        cat['posts'].setdefault(m[1], {})['low' if m[2] else 'full'] = i
    elif m := re.fullmatch(r'(wall|door)-(.+)-([nw])(-win|-flower)?(-low|-in)?', i):
        kind = 'door' if m[1] == 'door' else {None: 'wall', '-win': 'win', '-flower': 'flower'}[m[4]]
        e = cat['edges'].setdefault(m[2], {}).setdefault(kind, {})
        e.setdefault(m[3], {})[{None: 'full', '-low': 'low', '-in': 'inside'}[m[5]]] = i
    elif m := re.fullmatch(r'jaildoor-([nw])(-low)?', i):
        cat['edges'].setdefault('stone', {}).setdefault('jail', {}).setdefault(m[1], {})['low' if m[2] else 'full'] = i
    elif m := re.fullmatch(r'mount-(.+)-([nw])', i):
        cat['mounts'].setdefault(m[1], {})[m[2]] = i
    elif m := re.fullmatch(r'prop-(.+?)(-[nwse]|-y)?', i):
        o = cat['objects'].setdefault(m[1], {'cells': 1, 'faces': {}})
        face = (m[2] or '')[1:] or 'x'
        o['faces'][face] = img(i)
        o['faces'][face].update(FOOT[(tuple(size[i]), face == 'y')])
        o['cells'] = o['faces'][face]['size_cells'][0] * o['faces'][face]['size_cells'][1]
    elif m := re.fullmatch(r'deco-(.+?)(-[234])?', i):
        cat['deco'].setdefault(m[1], {'variants': []})['variants'].append(i)
    elif m := re.fullmatch(r'(rug-.+)-(nw|ne|sw|se|n|s|w|e|c)', i):
        cat['overlays'].setdefault(m[1], {'nine': {}})['nine'][m[2]] = i
    elif i.startswith('mat-'):
        cat['overlays'][i] = {'one': i}
    elif m := re.fullmatch(r'light-(pool|window|door)-(.+)', i):
        cat['lights'].setdefault(m[1], {})[m[2]] = img(i)
    elif i.startswith('emote-'):
        cat['emotes'][i[6:]] = img(i)
# 地面高低：高的往相邻的低格里长毛边（只在屋外的地面之间）
for g, r in {'floor-water': 0, 'floor-dirt': 1, 'floor-path': 2, 'floor-cobble': 3, 'floor-flag': 3, 'floor-grass': 4}.items():
    cat['ground'][g]['rank'] = r
# 低墙档：wall/win/flower 的矮墙都用同一张 wall-…-low
for st, kinds in cat['edges'].items():
    for k in ('win', 'flower'):
        for side, v in kinds.get(k, {}).items():
            v.setdefault('low', kinds['wall'][side]['low'])
for name, o in cat['objects'].items():
    o['hug'] = set(o['faces']) == {'n', 'w', 's', 'e'}

# 物件画在哪一层：top = 跨街彩旗这类挂在高处的，物件那一趟之后整层画（人能从底下走过）
for name in ('bunting',):
    cat['objects'][name]['layer'] = 'top'
# 散布（#531）：地图的 scatter.auto 开着时，网页按 seed 在每种地面上撒；per_cell = 每格平均几件，室内的地面不撒
cat['scatter'] = {
    'floor-grass': {'per_cell': 0.8, 'pick': ['grass', 'grass', 'flower-yellow', 'flower-pink', 'flower-white', 'pebbles', 'leaves', 'mushroom']},
    'floor-dirt': {'per_cell': 0.3, 'pick': ['straw', 'pebbles', 'tracks', 'leaves']},
    'floor-path': {'per_cell': 0.25, 'pick': ['ruts', 'straw', 'pebbles', 'tracks']},
    'floor-cobble': {'per_cell': 0.1, 'pick': ['moss', 'pebbles', 'puddle']},
    'floor-flag': {'per_cell': 0.1, 'pick': ['moss', 'pebbles']},
    'note': '每格按 (seed, x, y) 散列：先定撒不撒、撒几件（不超过 2），再从 pick 里挑一种、挑款、给 1/8 格的偏移；有物件、毛边外角、地点门口、clear 里的格子不撒',
}
cat['overlays']['note'] = 'rug-* 按九宫格拼（nine：nw/n/ne/w/c/e/sw/s/se，一格一张，矩形一格宽时只用边那几张也行）；mat-* 单张。地面和毛边之后、散布之前，只是画面'
# 傍晚版、影子（#530）：art/tools/town_variants.py 生成配方，图在 town-dusk/、town-shadow/，同 id、同尺寸、同锚点
dusk = json.load(open(os.path.join(ROOT, 'art', 'recipes', 'town-dusk.json')))
shadow = json.load(open(os.path.join(ROOT, 'art', 'recipes', 'town-shadow.json')))
cat['dusk'] = {'dir': 'town-dusk', 'ids': sorted(r['id'] for r in dusk['items']),
               'note': '傍晚版：同 id、同尺寸、同锚点；按钟点和白天版叠化切换，光圈里的东西换回白天版'}
cat['shadows'] = {'dir': 'town-shadow', 'ids': sorted(r['id'] for r in shadow['items']), 'alpha': 0.5, 'blend': 'multiply',
                  'note': '物件落在地上的影子：同 id、同尺寸、同锚点，单色；在地面和毛边之后、边和物件之前，按 blend（正片叠底）和 alpha 贴，效果是地面暗一级。全图只有这一种影子（#554）：人脚下也用同样的颜色画小椭圆，不画黑菱形、不画软边'}
cat['lights']['note'] = '傍晚和夜里贴：地面之上、物件之下，加亮叠（lighter）一层，透明度 0.4 左右；pool 按物件的 light 档（s/m/l）贴在它的格心，window/door 贴在亮窗、开着的门那条边所在的格'
# 自己发光的东西带多大的光圈
for name, size in {'lamp': 'm', 'forge': 's', 'altar': 's', 'fireplace': 's', 'candlestand': 's'}.items():
    cat['objects'][name]['light'] = size
for name in cat['mounts']:
    if name == 'torch':
        cat['mounts'][name]['light'] = 's'
# 动效（#532）
cat['anim'] = {
    'frames': anim,
    'ms': {'floor-water': 900, 'flame': 260, 'tree': 1400, 'cloth': 700},
    'kind': {**{k: 'floor-water' for k in anim if k.startswith('floor-water')},
             **{k: 'flame' for k in anim if re.match(r'(prop-(lamp|forge|fireplace|candlestand)|mount-torch)', k)},
             **{k: 'tree' for k in anim if re.match(r'prop-(tree|pine|bush|oak)', k)},
             **{k: 'cloth' for k in anim if re.match(r'prop-(clothesline|bunting)', k)}},
    'smoke': {'frames': [f'fx-smoke-{k}' for k in range(1, 5)], 'ms': 220, 'size': [74, 84], 'anchor': [37, 75],
              'at': {f'prop-{n}-{f}': xy for n, d in {'forge': {'n': [8, -41], 'w': [-10, -41], 's': [-10, -32], 'e': [8, -32]},
                                                       'fireplace': {'n': [6, -42], 'w': [-8, -42], 's': [-14, -32], 'e': [13, -32]}}.items()
                     for f, xy in d.items()}},
    'note': 'frames：同一件东西的两帧，按 ms 来回换（kind 定用哪档），每件按 (x, y) 散列错开相位；傍晚版 town-dusk/ 里也有 -f2，影子不动。'
            'smoke：贴在物件锚点 + at 偏移（像素）处，烟图的锚点对上去，四帧循环。萤火虫、蝴蝶、人站着起伏是网页画的，不出图',
}
cat['fringes_note'] = ('sides 每条边 2–4 款，按 (x, y) 散列挑（不要用 (x*7+y*13)%款数，两款时沿边会规则交替）；'
                         'inner：这格两条相邻边（如 n 和 w）都叠了同一种毛边时，再叠 inner-<nw> 把相接的尖角填圆；corners 是外角，只在斜对角高、两条边都没叠时用')
cat['ao']['note'] = '墙根暗影：每条墙、门、窗边（含矮墙档）在地面、毛边、铺面之后、边之前，按 alpha 半透明贴 ao-wall-<n|w>，锚点同格子'
cat['fringes']['bank']['note'] = '水岸：水是最低一级（rank 0），旁边的地面不管哪种都在水那格叠土坎，不叠各自的毛边'
out = os.path.join(ROOT, 'web', 'src', 'assets', 'town', 'catalog.json')
with open(out, 'w') as fh:
    json.dump(cat, fh, ensure_ascii=False, indent=1)
    fh.write('\n')
print('素材目录 →', os.path.relpath(out, ROOT), {k: len(v) for k, v in cat.items()})

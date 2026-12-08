#!/usr/bin/env python3
"""小镇（小地图）的地板、墙、门、家具、户外摆设、表情泡部件：写到 art/parts/town/。

坐标和地块（terrain 组的 base-cliff）一样：一格的顶面是 x、z 各 ±17、y = -3（y 往下），
+x 是格子的 x 方向（画面右下），+z 是格子的 y 方向（画面左下），看得见的是 +x、+z 两面。
墙矮一截（16），从上面看得见屋里。改了这里重跑：
  python3 art/tools/town.py && node art/tools/render.mjs
"""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '..', 'parts', 'town')
G = -3.0          # 地面
H = 16.0          # 墙高
TOP = G - H       # 墙顶
C = 17.0          # 半格

parts = {}


def put(name, note, shapes, **extra):
    parts[name] = {'note': note, 'shapes': shapes, **extra}


def box(c, s, mat=None, **k):
    d = {'box': list(c), 'size': list(s)}
    if mat:
        d['mat'] = mat
    d.update(k)
    return d


def cyl(c, r, h, mat=None, **k):
    d = {'cylinder': list(c), 'r': r, 'h': h}
    if mat:
        d['mat'] = mat
    d.update(k)
    return d


def cap(a, b, r, mat=None, **k):
    d = {'capsule': [list(a), list(b)], 'r': r}
    if mat:
        d['mat'] = mat
    d.update(k)
    return d


def sph(c, r, mat=None, **k):
    d = {'sphere': list(c), 'r': r}
    if mat:
        d['mat'] = mat
    d.update(k)
    return d


def ell(c, r, mat=None, **k):
    d = {'ellipsoid': list(c), 'r': list(r)}
    if mat:
        d['mat'] = mat
    d.update(k)
    return d


def tor(c, R, r, mat=None, **k):
    d = {'torus': list(c), 'R': R, 'r': r}
    if mat:
        d['mat'] = mat
    d.update(k)
    return d


def back(shapes, dz):
    """整件往 -z 挪 dz（靠墙放的家具贴到格边）。"""
    out = []
    for t in json.loads(json.dumps(shapes)):
        for key in ('box', 'sphere', 'ellipsoid', 'cylinder', 'torus', 'octa'):
            if key in t:
                t[key][2] -= dz
        if 'capsule' in t:
            for q in t['capsule']:
                q[2] -= dz
        out.append(t)
    return out


def paint(shape, on, shade=-1, **k):
    shape = dict(shape)
    shape.update({'op': 'paint', 'on': on, 'shade': shade})
    shape.update(k)
    return shape


def sub(shape, **k):
    shape = dict(shape)
    shape['op'] = 'sub'
    shape.pop('mat', None)
    shape.update(k)
    return shape


# ------------------------------------------------------------------ 地板
# 一格一块，铺满顶面（outline: sel 让相邻两块的接缝是本色的暗级，不是墨线）。1 主料

def floor(t=0.16):
    return box([0, G - t, 0], [C, t, C], '1')


put('base-floor-plank', '木地板：八条横板、错缝的板头、几个木节。1 木', [
    floor(),
    *[paint(box([0, G - 0.3, -C + k * 4.25], [C, 0.4, 0.36]), ['1']) for k in range(1, 8)],
    *[paint(box([x, G - 0.3, -C + 2.125 + k * 4.25], [0.36, 0.4, 2.1]), ['1'])
      for k, x in enumerate([-8, 5, -2, 9, -11, 1, 12, -5])],
    *[paint(ell([x, G - 0.3, z], [0.9, 0.4, 0.5]), ['1']) for x, z in [(-4, -10.6), (10, 4.3), (-12, 8.5)]],
    paint(box([3, G - 0.3, -12.75], [14, 0.4, 2.0]), ['1'], 1),
    paint(box([-6, G - 0.3, 6.4], [11, 0.4, 2.0]), ['1'], 1),
])

put('base-floor-flag', '石板地：大块方石，有几块颜色深一点。1 石', [
    floor(),
    paint(box([0, G - 0.3, 0], [C, 0.4, C], pattern={'type': 'cobble', 'p': 5.67, 'w': 0.45, 'o': [0.3, 0, 0.3]}), ['1']),
    paint(box([-8.5, G - 0.3, -8.5], [2.5, 0.4, 2.5]), ['1']),
    paint(box([6, G - 0.3, 9], [2.5, 0.4, 2.5]), ['1'], 1),
])

put('base-floor-cobble', '街面卵石：小块错缝的石头。1 石', [
    floor(),
    paint(box([0, G - 0.3, 0], [C, 0.4, C], pattern={'type': 'cobble', 'p': 4.25, 'w': 0.5, 'o': [0.3, 0, 0.3]}), ['1']),
    *[paint(box([x, G - 0.3, z], [1.1, 0.4, 1.1]), ['1'], 1) for x, z in [(-9, -3), (4, 7), (11, -11), (-3, 12)]],
])

put('base-floor-dirt', '泥地：压实的土，几块碎石和炭灰。1 土 2 碎石', [
    floor(),
    *[paint(ell([x, G - 0.3, z], [rx, 0.4, rz]), ['1'], s) for x, z, rx, rz, s in
      [(-7, -6, 6, 4, -1), (8, 5, 5, 6, -1), (-4, 10, 4, 3, 1), (9, -9, 3, 3, 1)]],
    *[ell([x, G - 0.2, z], [r, 0.5, r * 0.8], '2') for x, z, r in [(-11, 3, 1.0), (3, -12, 0.8), (12, 12, 1.1), (-2, 2, 0.7)]],
])

put('base-floor-carpet', '神殿地：石板上铺一条长地毯，铜色边。1 石 2 毯 3 边', [
    floor(),
    paint(box([0, G - 0.3, 0], [C, 0.4, C], pattern={'type': 'cobble', 'p': 5.67, 'w': 0.45, 'o': [0.3, 0, 0.3]}), ['1']),
    box([0, G - 0.32, 0], [C, 0.16, 9.5], '3'),
    box([0, G - 0.4, 0], [C, 0.16, 8.3], '2'),
    paint(box([0, G - 0.6, 0], [C, 0.4, 5.5]), ['2'], 1),
    *[paint(box([x, G - 0.6, 0], [1.2, 0.4, 1.2], rot=[0, 45, 0]), ['2'], -1) for x in (-11, 0, 11)],
])

put('base-floor-grass', '草地：矮草，几簇深一点的草和小白花。1 草 2 花', [
    floor(),
    paint(box([0, G - 0.25, 0], [C + 0.1, 0.35, C + 0.1]), ['1'], -1),
    *[paint(ell([x, G - 0.3, z], [rx, 0.4, rz]), ['1'], sh) for x, z, rx, rz, sh in
      [(-8, -7, 5, 4, -1), (7, 6, 6, 4, -1), (-5, 9, 4, 3, 1), (10, -10, 4, 3, 1), (0, 0, 3, 3, 1)]],
    *[cap([x, G - 0.1, z], [x + 0.3, G - 1.2, z + 0.2], 0.3, '1') for x, z in ((-12, 2), (3, -13), (12, 12), (-3, 5), (6, -3))],
    *[sph([x, G - 0.5, z], 0.5, '2') for x, z in ((-10, -12), (9, 2), (-6, 13))],
])

put('base-floor-path', '土路：压实的黄土，两道车辙和碎石。1 土 2 碎石', [
    floor(),
    *[paint(box([0, G - 0.3, z], [C, 0.4, 1.0]), ['1']) for z in (-6, 6)],
    *[paint(ell([x, G - 0.3, z], [rx, 0.4, rz]), ['1'], 1) for x, z, rx, rz in ((-8, 0, 4, 2.5), (9, 11, 3, 2))],
    *[ell([x, G - 0.2, z], [r, 0.5, r * 0.8], '2') for x, z, r in ((-12, -10, 0.9), (4, 2, 0.7), (11, -3, 0.8), (-2, 13, 0.7))],
])

# 墙格底下的四分之一块：每种地板各四块（ne/nw/se/sw，e=+x、s=+y），墙格按四个角各自挨着的是屋里还是屋外来挑。
QUAD = {'ne': (1, -1), 'nw': (-1, -1), 'se': (1, 1), 'sw': (-1, 1)}
FLOORS = ['plank', 'flag', 'cobble', 'dirt', 'carpet', 'grass', 'path']

for f in FLOORS:
    base = parts[f'base-floor-{f}']
    for q, (qx, qz) in QUAD.items():
        put(f'base-floor-{f}-{q}', f'{base["note"].split("：")[0]}的 {q} 四分之一块（墙格底下用）',
            [*base['shapes'], {'op': 'isect', 'box': [qx * C / 2, G, qz * C / 2], 'size': [C / 2, 5, C / 2], 'mat': '1'}])

# ------------------------------------------------------------------ 墙
# 学 RPG Maker：墙占满一格，矮（16），墙顶是深色的一块（像 RPG Maker 的墙顶图块），四边一圈压顶，
# 屋里的家具贴着墙面放。每格一块，相邻两块接得上（outline: none，接缝不出线）。看得见的是 +x、+z 两面。
# 1 墙面 2 墙脚 3 木件/压顶
MID = (G + TOP) / 2


def wall_block(st):
    out = [
        box([0, MID, 0], [C, H / 2, C], '1'),
        box([0, G - 1.1, 0], [C + 0.15, 1.1, C + 0.15], '2'),
        box([0, TOP - 0.3, 0], [C + 0.2, 0.45, C + 0.2], '3'),
        box([0, TOP - 0.55, 0], [C - 1.6, 0.4, C - 1.6], 'cloth-black'),
        {'op': 'paint', 'box': [0, TOP - 0.9, 0], 'size': [C - 1.6, 0.4, C - 1.6], 'on': ['cloth-black'], 'mat': 'cloth-black', 'tone': 1},
    ]
    if st == 'brick':
        out.append(paint(box([0, MID + 0.4, 0], [C + 0.1, H / 2 - 1.6, C + 0.1], pattern={'type': 'bricks', 'p': 1.6, 'w': 0.3, 'L': 3.6}), ['1']))
    if st == 'stone':
        out.append(paint(box([0, MID, 0], [C + 0.1, H / 2, C + 0.1], pattern={'type': 'bricks', 'p': 3.2, 'w': 0.4, 'L': 7.0, 'o': [0, 0.5, 0]}), ['1', '2']))
    if st == 'plank':
        out.append(paint(box([0, MID, 0], [C + 0.1, H / 2, C + 0.1], pattern={'type': 'cols', 'p': 2.83, 'w': 0.3}), ['1']))
        out += both(lambda: [box([C + 0.05, -15.0, 0], [0.45, 0.5, C], '3'), box([C + 0.05, -7.5, 0], [0.45, 0.5, C], '3')])
    if st == 'timber':
        out += both(timber)
    return out


def both(f):
    """+x 面上的一组形体，再照 x↔z 对换出 +z 面上的一份。"""
    out = []
    for s in f():
        out.append(s)
        t = json.loads(json.dumps(s))
        for key in ('box', 'sphere', 'ellipsoid', 'cylinder'):
            if key in t:
                x, y, z = t[key]
                t[key] = [z, y, x]
                if key == 'box':
                    sx, sy, sz = t['size']
                    t['size'] = [sz, sy, sx]
                if key == 'ellipsoid':
                    rx, ry, rz = t['r']
                    t['r'] = [rz, ry, rx]
        if 'capsule' in t:
            t['capsule'] = [[q[2], q[1], q[0]] for q in t['capsule']]
        out.append(t)
    return out


def timber():
    m = C + 0.05
    return [
        *[box([m, MID, z], [0.5, H / 2, 0.7], '3') for z in (-C + 0.7, C - 0.7)],
        box([m, -12.2, 0], [0.5, 0.45, C], '3'),
        cap([m + 0.1, G - 2.4, -C + 1.8], [m + 0.1, -12.2, -3], 0.4, '3'),
        cap([m + 0.1, G - 2.4, C - 1.8], [m + 0.1, -12.2, 3], 0.4, '3'),
    ]


def window():
    m = C
    return [
        {'op': 'sub', 'box': [m, -11.6, 0], 'size': [1.2, 3.0, 4.2]},
        box([m - 0.8, -11.6, 0], [0.5, 3.0, 4.2], 'glow-amber'),
        box([m - 0.35, -11.6, 0], [0.35, 3.1, 0.3], '3'),
        box([m - 0.35, -11.6, 0], [0.35, 0.3, 4.3], '3'),
        box([m + 0.35, -8.3, 0], [0.75, 0.4, 4.8], '3'),
    ]


def flowers():
    m = C + 1.1
    return [
        box([m, -7.4, 0], [0.9, 0.7, 4.0], 'wood'),
        *[sph([m + 0.2, -8.4, z], 0.9, c) for z, c in [(-3, 'signal-red'), (-1, 'knit-mustard'), (1, 'signal-red'), (3, 'knit-rose')]],
        ell([m + 0.1, -8.2, 0], [0.8, 0.6, 3.8], 'knit-sage'),
    ]


STYLES = {
    'timber': '灰泥木框墙（酒馆、民居）',
    'brick': '砖墙（铁匠铺）',
    'stone': '石墙（神殿、守卫所）',
    'plank': '木板墙（杂货铺）',
}
for st, note in STYLES.items():
    put(f'body-wall-{st}', f'{note}：整格矮墙，深色墙顶。1 墙面 2 墙脚 3 木件/压顶', wall_block(st))
    put(f'body-wall-{st}-win', f'{note}：整格矮墙，+x、+z 两面各一扇亮窗。1 墙面 2 墙脚 3 木件/压顶', [*wall_block(st), *both(window)])
put('gear-flowerbox', '窗下的花箱（+x、+z 两面）', both(flowers))


# 门：一格里两头是墙垛（和邻格的墙接上）、中间门洞，门框、一扇开向 -z / -x 的门板。墙沿格子 x 走（x 门）；y 门是转过来的。

def door(st, axis, jail=False):
    k = 9.0
    def P(u, y, v):
        return [u, y, v] if axis == 'x' else [v, y, u]
    def S(su, sy, sv):
        return [su, sy, sv] if axis == 'x' else [sv, sy, su]
    out = []
    for sg in (1, -1):
        c = sg * (k + C) / 2
        h = (C - k) / 2
        out += [
            box(P(c, MID, 0), S(h, H / 2, C), '1'),
            box(P(c, G - 1.1, 0), S(h + 0.15, 1.1, C + 0.15), '2'),
            box(P(c, TOP - 0.3, 0), S(h + 0.2, 0.45, C + 0.2), '3'),
            box(P(c, TOP - 0.55, 0), S(max(h - 1.6, 0.3), 0.4, C - 1.6), 'cloth-black'),
            {'op': 'paint', 'box': P(c, TOP - 0.9, 0), 'size': S(max(h - 1.6, 0.3), 0.4, C - 1.6), 'on': ['cloth-black'], 'mat': 'cloth-black', 'tone': 1},
        ]
        if st == 'brick':
            out.append(paint(box(P(c, MID + 0.4, 0), S(h + 0.1, H / 2 - 1.6, C + 0.1), pattern={'type': 'bricks', 'p': 1.6, 'w': 0.3, 'L': 3.6}), ['1']))
        if st == 'stone':
            out.append(paint(box(P(c, MID, 0), S(h + 0.1, H / 2, C + 0.1), pattern={'type': 'bricks', 'p': 3.2, 'w': 0.4, 'L': 7.0, 'o': [0, 0.5, 0]}), ['1', '2']))
        if st == 'plank':
            out.append(paint(box(P(c, MID, 0), S(h + 0.1, H / 2, C + 0.1), pattern={'type': 'cols', 'p': 2.83, 'w': 0.3}), ['1']))
        out.append(box(P(sg * (k + 0.6), MID - 1.0, C - 1.0), S(0.8, H / 2 + 1.0, 1.0), '3'))
        out.append(box(P(sg * (k + 0.6), MID - 1.0, -C + 1.0), S(0.8, H / 2 + 1.0, 1.0), '3'))
    out.append(box(P(0, G - 0.1, 0), S(k, 0.12, C), 'stone'))
    if jail:
        out += [cyl(P(u, MID - 0.8, 0), 0.42, H / 2 + 0.6, 'steel') for u in (-6.4, -3.2, 0, 3.2, 6.4)]
        out += [box(P(0, y, 0), S(k, 0.4, 0.55), 'steel') for y in (-5.5, -17.6)]
        out.append(box(P(1.6, -11.0, 0.8), S(1.1, 1.2, 0.5), 'brass', round=0.3))
    else:
        out.append(box(P(-k + 0.4, MID + 0.6, -4.0), S(0.5, H / 2 - 1.2, 4.0), 'wood'))
        out.append(sph(P(-k + 1.1, -10.5, -7.2), 0.5, 'brass'))
    return out


for st, note in STYLES.items():
    for ax, g in (('x', 'x'), ('z', 'y')):
        put(f'body-door-{st}-{g}', f'{note}上的门，墙沿格子 {g} 方向：两头墙垛、门框、一扇开着的门板。1 墙面 2 墙脚 3 木件', door(st, ax))
for ax, g in (('x', 'x'), ('z', 'y')):
    put(f'body-jaildoor-{g}', f'牢门：石墙垛之间一排铁栅、横档、挂锁，墙沿格子 {g} 方向。1 墙面 2 墙脚 3 木件', door('stone', ax, True))

# ------------------------------------------------------------------ 家具和户外摆设
# 一件放在一格中央（床、摊位占两格：沿 x 摆，中心在两格交界上）。朝向：长边沿 x；靠墙的东西贴 -z 那边。
# 1 主料（多半是木）2 副料（布、毯）3 金属件

put('body-table', '方桌：四条腿，桌上一个铜杯、一只盘。1 木 3 杯', [
    box([0, -11.0, 0], [8.0, 0.6, 6.0], '1', round=0.3),
    *[box([x, -7.0, z], [0.6, 3.6, 0.6], '1') for x in (-6.8, 6.8) for z in (-4.8, 4.8)],
    cyl([2.6, -12.6, 1.4], 0.9, 1.0, '3'),
    cyl([-2.8, -11.75, -1.2], 2.0, 0.15, 'cloth-white'),
])
put('body-stool', '圆凳：三条腿。1 木', [
    cyl([0, -8.0, 0], 3.2, 0.5, '1', round=0.2),
    *[cap([x, -7.6, z], [x * 1.25, G, z * 1.25], 0.45, '1') for x, z in ((2.0, 0), (-1.0, 1.7), (-1.0, -1.7))],
])
put('body-counter', '吧台：长木台、深色台面、前面一根铜脚踏杆，台上两个杯子一个瓶。1 木 2 台面 3 铜', [
    box([0, -8.0, 0], [15.0, 5.0, 5.0], '1'),
    paint(box([0, -8.0, 5.0], [15.0, 4.6, 0.3], pattern={'type': 'cols', 'p': 3.0, 'w': 0.35}), ['1']),
    box([0, -13.4, 0], [15.6, 0.5, 6.0], '2', round=0.2),
    cap([-15.0, -5.0, 6.4], [15.0, -5.0, 6.4], 0.4, '3'),
    cyl([-7.0, -14.8, 1.5], 1.0, 1.0, '3'),
    cyl([-3.5, -14.8, 2.4], 1.0, 1.0, '3'),
    cyl([8.0, -16.0, 0], 1.1, 2.2, 'glass'),
    cyl([8.0, -18.8, 0], 0.45, 0.8, 'glass'),
])
put('body-keg', '酒桶：横放在木架上，两道铜箍、一个龙头。1 木 3 铜', [
    box([-4.0, -5.0, 0], [0.8, 2.0, 5.0], '1'), box([4.0, -5.0, 0], [0.8, 2.0, 5.0], '1'),
    cyl([0, -11.0, 0], 5.6, 7.0, '1', rot=[0, 0, 90], round=1.0),
    paint(cyl([0, -11.0, 0], 5.8, 7.2, rot=[0, 0, 90], pattern={'type': 'rows', 'p': 2.2, 'w': 0.3}), ['1']),
    *[tor([x, -11.0, 0], 5.6, 0.45, '3', rot=[0, 0, 90]) for x in (-4.6, 4.6)],
    cap([7.0, -9.0, 0], [8.4, -8.0, 0], 0.5, '3'),
])
put('body-forge', '炉子：砖砌炉台、通红的炭、炉罩和烟囱、一只皮风箱。1 砖 2 炭 3 风箱', [
    box([0, -7.0, -3.0], [11.0, 4.0, 9.0], '1', round=0.5),
    paint(box([0, -7.0, -3.0], [11.2, 3.8, 9.2], pattern={'type': 'bricks', 'p': 1.6, 'w': 0.3, 'L': 3.6}), ['1']),
    ell([0, -11.0, -3.0], [7.5, 0.9, 6.0], 'glow-red'),
    *[sph([x, -11.6, z], 0.8, 'glow-amber') for x, z in ((-3, -4), (2, -1), (4, -6), (-1, 1))],
    box([0, -14.0, -11.0], [11.0, 11.0, 1.6], '1'),
    paint(box([0, -14.0, -11.0], [11.2, 10.8, 1.8], pattern={'type': 'bricks', 'p': 1.6, 'w': 0.3, 'L': 3.6}), ['1']),
    box([0, -21.0, -7.5], [8.0, 2.4, 4.0], '1', rot=[20, 0, 0]),
    box([0, -29.0, -9.0], [2.8, 5.0, 2.8], '1'),
    ell([13.0, -8.0, 0], [3.0, 1.6, 2.4], '3'),
    cap([13.0, -8.0, 0], [10.5, -9.0, 0], 0.4, 'wood'),
])
put('body-anvil', '铁砧：木墩上一块钢砧，砧角朝 +x，边上靠一把锤。1 木 3 钢', [
    cyl([0, -6.5, 0], 4.4, 3.5, '1', round=0.5),
    paint(cyl([0, -10.0, 0], 4.6, 0.2), ['1'], 1),
    box([0, -10.8, 0], [2.4, 0.8, 1.8], '3'),
    box([0, -12.4, 0], [5.0, 1.0, 2.3], '3', round=0.2),
    cap([4.8, -12.6, 0], [9.0, -12.9, 0], [1.4, 0.3], '3'),
    cap([-5.0, G, 5.0], [-4.6, -9.0, 5.6], 0.4, 'wood'),
    box([-4.6, -9.4, 5.6], [1.4, 0.7, 0.8], '3'),
])
put('body-bed', '床（两格，沿 x）：床头板在 -x，枕头、褥子、被子。1 木 2 被子', [
    box([0, -5.5, 0], [24.0, 2.0, 10.0], '1', round=0.4),
    *[box([x, -4.0, z], [0.9, 1.0, 0.9], '1') for x in (-23, 23) for z in (-9, 9)],
    box([1.0, -8.4, 0], [22.6, 1.2, 9.4], 'cloth-white', round=0.8),
    box([6.0, -9.2, 0], [17.4, 1.1, 9.9], '2', round=0.9),
    paint(box([6.0, -10.4, 0], [17.6, 0.3, 10.1], pattern={'type': 'rows', 'p': 0.6, 'w': 0.6}), ['2'], 1),
    ell([-17.0, -10.2, 0], [3.2, 1.6, 6.5], 'cloth-white'),
    box([-24.2, -11.0, 0], [1.0, 7.0, 10.4], '1', round=0.3),
    box([24.2, -8.0, 0], [0.8, 4.0, 10.4], '1', round=0.3),
])
put('body-chest', '箱子：木箱、圆角盖、两道铜条、一把锁。1 木 3 铜', [
    box([0, -6.5, 0], [7.0, 3.5, 4.6], '1', round=0.3),
    box([0, -10.8, 0], [7.2, 1.3, 4.8], '1', round=1.1),
    *[box([x, -8.2, 0], [0.6, 5.0, 4.9], '3') for x in (-4.6, 4.6)],
    box([0, -8.8, 4.9], [1.0, 1.2, 0.4], '3', round=0.2),
])
put('body-altar', '祭坛（靠 -z）：石台、酒红桌布、两支蜡烛、后面一枚铜圆徽。1 石 2 布 3 铜', [
    box([0, -7.5, -6.0], [10.0, 4.5, 5.0], '1', round=0.5),
    box([0, -12.1, -6.0], [10.4, 0.25, 2.6], '2'),
    box([0, -10.0, -0.8], [2.6, 2.4, 0.2], '2'),
    *[cyl([x, -13.4, -6.0], 0.7, 1.3, 'cloth-white') for x in (-7.5, 7.5)],
    *[ell([x, -15.3, -6.0], [0.5, 0.8, 0.5], 'glow-amber') for x in (-7.5, 7.5)],
    tor([0, -21.0, -9.0], 4.2, 0.7, '3', rot=[90, 0, 0]),
    {'octa': [0, -21.0, -9.0], 'r': 2.0, 'tall': 1.4, 'mat': 'glow-amber'},
    box([0, -14.5, -9.0], [0.5, 3.0, 0.5], '3'),
])
put('body-pew', '长椅（神殿，沿 x）：坐板、靠背在 -z、两头扶手。1 木', [
    box([0, -8.5, 1.5], [14.0, 0.6, 3.4], '1'),
    box([0, -13.0, -1.6], [14.0, 4.0, 0.5], '1'),
    *[box([x, -9.0, 0.6], [0.7, 6.0, 4.4], '1') for x in (-14, 14)],
])
put('body-shelf', '货架（靠 -z）：三层木架，坛子、布袋、小盒子。1 木 2 货', [
    box([0, -14.0, -12.0], [12.0, 11.0, 3.4], '1'),
    {'op': 'sub', 'box': [0, -14.0, -10.8], 'size': [11.0, 10.2, 2.6]},
    *[box([0, y, -12.0], [11.2, 0.4, 3.0], '1') for y in (-8.0, -14.0, -20.0)],
    *[cyl([x, -10.4, -11.2], 1.4, 2.0, 'glass') for x in (-8, -4.6)],
    ell([3.0, -10.0, -11.0], [2.6, 2.0, 2.0], 'cloth-olive'),
    ell([8.0, -10.2, -11.0], [2.2, 1.8, 1.8], 'felt-cream'),
    *[box([x, -16.0, -11.0], [1.6, 1.6, 1.6], c) for x, c in ((-8, 'knit-rose'), (-4.4, '2'), (-0.8, 'knit-mustard'), (6, 'knit-sage'))],
    *[cyl([x, -22.0, -11.4], 1.1, 1.6, c) for x, c in ((-7, 'brick'), (-3, 'brick'), (2, 'cloth-teal'), (7, 'brass'))],
])
put('body-stall', '集市摊位（两格，沿 x）：木台、四根杆、条纹布篷，台上苹果、面包、木箱。1 木 2 篷布', [
    box([0, -8.0, 3.0], [26.0, 5.0, 5.0], '1'),
    paint(box([0, -8.0, 8.0], [26.0, 4.6, 0.3], pattern={'type': 'cols', 'p': 3.0, 'w': 0.35}), ['1']),
    *[box([x, -15.5, z], [0.7, 12.5, 0.7], '1') for x in (-26, 26) for z in (-6, 8)],
    box([0, -28.5, 1.0], [28.0, 0.5, 10.5], '2', rot=[-14, 0, 0]),
    *[paint(box([x, -28.5, 1.0], [2.0, 0.8, 10.8], rot=[-14, 0, 0]), ['2'], 0, mat='cloth-white') for x in range(-24, 28, 8)],
    *[sph([x, -13.8 - (0.9 if k == 2 else 0), z], 1.4, 'signal-red') for k, (x, z) in enumerate(((-18, 4), (-15.5, 3), (-16.8, 4.2), (-13.5, 5)))],
    *[ell([x, -13.6, 3.0], [2.6, 1.2, 1.6], 'wood', rot=[0, 30, 0]) for x in (-4, 0.5)],
    box([12.0, -15.0, 2.0], [4.0, 2.0, 3.2], 'wood'),
    *[sph([x, -17.4, 2.0], 1.0, c) for x, c in ((10, 'knit-sage'), (12.4, 'knit-mustard'), (14.6, 'knit-sage'))],
])
put('body-well', '井：石圈、水面、两根木柱、小坡顶、摇把和水桶。1 石 2 木 3 瓦', [
    cyl([0, -6.0, 0], 7.0, 3.0, '1', round=0.6),
    {'op': 'sub', 'cylinder': [0, -7.0, 0], 'r': 5.2, 'h': 3.0},
    cyl([0, -4.6, 0], 5.3, 0.2, 'cloth-teal'),
    *[box([0, -15.0, z], [0.7, 9.0, 0.7], '2') for z in (-6.0, 6.0)],
    *[box([0, -24.6, s * 3.6], [3.0, 0.45, 4.6], '3', rot=[s * -38, 0, 0]) for s in (1, -1)],
    cyl([0, -17.5, 0], 0.6, 6.2, '2', rot=[90, 0, 0]),
    cap([0, -17.5, 6.8], [1.8, -15.8, 7.6], 0.35, '2'),
    cyl([0, -13.0, 0], 1.3, 1.4, '2'),
    cap([0, -17.5, 0], [0, -14.4, 0], 0.12, 'stone'),
])
put('body-board', '布告板：两根柱子、一块木板、几张纸、一条小檐。板面朝 +z。1 木 2 纸', [
    *[box([x, -13.0, 0], [0.8, 10.0, 0.8], '1') for x in (-8.5, 8.5)],
    box([0, -16.0, 0], [8.0, 5.2, 0.6], '1'),
    box([0, -22.0, 0.4], [9.6, 0.5, 1.8], '1', rot=[-15, 0, 0]),
    *[box([x, y, 0.75], [w, h, 0.15], c) for x, y, w, h, c in (
        (-4.5, -17.0, 2.0, 2.6, '2'), (-0.5, -15.0, 1.6, 2.0, 'felt-cream'), (4.0, -17.5, 2.2, 2.2, '2'), (2.0, -13.2, 1.4, 1.2, 'felt-cream'))],
    *[sph([x, y, 0.95], 0.35, 'signal-red') for x, y in ((-4.5, -19.4), (-0.5, -16.8), (4.0, -19.5))],
])
put('body-bench', '长凳（户外，沿 x）：木坐板、靠背在 -z、铁脚。1 木 3 铁', [
    box([0, -8.0, 1.0], [11.0, 0.5, 2.8], '1'),
    paint(box([0, -8.0, 1.0], [11.2, 0.6, 2.9], pattern={'type': 'rows', 'p': 1.0, 'w': 0.25}), ['1']),
    box([0, -12.0, -1.6], [11.0, 2.4, 0.4], '1'),
    *[box([x, -6.0, 0], [0.5, 3.0, 2.8], '3') for x in (-9, 9)],
    *[cap([x, -8.4, -1.6], [x, -14.0, -1.7], 0.4, '3') for x in (-9, 9)],
])
put('body-lamp', '路灯：铁杆、灯笼、暖光。1 铁 2 光', [
    cyl([0, -4.0, 0], 1.6, 1.0, '1'),
    cyl([0, -16.0, 0], 0.55, 12.0, '1'),
    box([0, -29.6, 0], [2.4, 2.6, 2.4], '2'),
    *[box([x, -29.6, z], [0.35, 2.7, 0.35], '1') for x in (-2.4, 2.4) for z in (-2.4, 2.4)],
    box([0, -32.6, 0], [3.0, 0.6, 3.0], '1'),
    box([0, -27.4, 0], [2.2, 0.3, 2.2], '1'),
])
put('body-tree', '树：树干、三团树冠。1 树干 2 叶', [
    cap([0, G, 0], [0.5, -16.0, 0.3], [2.0, 1.2], '1'),
    sph([0, -22.0, 0], 8.0, '2'),
    sph([-5.0, -18.0, 3.0], 5.5, '2', blend=2.0),
    sph([4.5, -19.0, 2.5], 5.8, '2', blend=2.0),
    paint(sph([-2.0, -25.0, 3.0], 4.0), ['2'], 1),
])
put('body-barrel', '立着的木桶：两道铁箍、盖子。1 木 3 箍', [
    cyl([0, -9.0, 0], 4.6, 6.0, '1', round=1.0),
    *[tor([0, y, 0], 4.6, 0.4, '3') for y in (-5.0, -13.0)],
    cyl([0, -15.1, 0], 4.0, 0.2, '1'),
    paint(cyl([0, -9.0, 0], 4.8, 6.2, pattern={'type': 'cols', 'p': 2.4, 'w': 0.3}), ['1']),
])
put('body-crate', '木箱子（户外货堆）：木板箱，四边木框。1 木', [
    box([0, -8.0, 0], [5.0, 5.0, 5.0], '1', round=0.2),
    paint(box([0, -8.0, 0], [5.2, 5.2, 5.2], pattern={'type': 'rows', 'p': 2.5, 'w': 0.3}), ['1']),
    *[box([x, -8.0, z], [0.7, 5.2, 0.7], '1') for x in (-4.6, 4.6) for z in (-4.6, 4.6)],
    *[box([0, y, z], [5.2, 0.6, 0.7], '1') for y in (-3.6, -12.4) for z in (-4.6, 4.6)],
    *[box([x, y, 0], [0.7, 0.6, 5.2], '1') for y in (-3.6, -12.4) for x in (-4.6, 4.6)],
    box([7.0, -5.5, 3.0], [2.5, 2.5, 2.5], '1', round=0.2),
])


# ------------------------------------------------------------------ 表情泡
# 正面看（yaw 0、pitch 0）的一个白泡，尾巴朝左下，泡里一个符号。原点是泡心，z 朝观众。

def bubble(*sym):
    return [
        box([0, -1.0, 0], [9.6, 7.6, 1.6], 'cloth-white', round=1.6),
        cap([-4.0, 6.0, 0], [-6.4, 10.4, 0], [2.0, 0.6], 'cloth-white'),
        *sym,
    ]


F = 2.2  # 符号贴在泡面前
put('fx-emote-anger', '怒：红色十字青筋', bubble(
    *[c for sx in (1, -1) for sy in (1, -1) for c in (cap([sx * 1.3, sy * 4.4 - 0.8, F], [sx * 1.3, sy * 1.3 - 0.8, F], 0.8, 'signal-red'), cap([sx * 1.3, sy * 1.3 - 0.8, F], [sx * 4.4, sy * 1.3 - 0.8, F], 0.8, 'signal-red'))]))
put('fx-emote-drunk', '醉：一只歪着的酒瓶，冒两个泡', bubble(
    cyl([-0.8, 0.6, F], 2.4, 3.0, 'cloth-teal', rot=[0, 0, 35], round=0.8),
    cap([1.2, -2.4, F], [2.8, -4.8, F], 0.9, 'cloth-teal'),
    box([-0.8, 0.6, F + 1.6], [1.6, 1.4, 0.3], 'felt-cream', rot=[0, 0, 35]),
    sph([-4.4, -3.6, F], 1.0, 'knit-rose'), sph([-2.8, -5.6, F], 0.7, 'knit-rose')))
put('fx-emote-fight', '打架：一团尘土，中间迸一颗火星', bubble(
    *[sph([x, y, F - 0.4], r, 'stone') for x, y, r in ((-3, 1, 2.6), (2.6, 1.6, 2.4), (0, -2.4, 2.8), (-4.2, -2.6, 1.8), (4.4, -2.2, 1.8))],
    {'octa': [0.4, -0.6, F + 1.8], 'r': 2.4, 'tall': 1.6, 'mat': 'glow-amber'}))
put('fx-emote-steal', '偷：一只扎口的钱袋', bubble(
    ell([0, 1.2, F], [4.2, 3.8, 1.4], 'leather'),
    ell([0, -3.4, F], [2.2, 1.2, 1.0], 'leather'),
    box([0, -2.4, F + 0.6], [2.6, 0.5, 0.6], 'brass')))
put('fx-emote-coin', '付钱、罚款：一枚方孔铜钱', bubble(
    cyl([0, -0.8, F], 4.8, 0.7, 'brass', rot=[90, 0, 0]),
    {'op': 'sub', 'box': [0, -0.8, F], 'size': [1.4, 1.4, 2.0]},
    paint(tor([0, -0.8, F + 0.7], 3.2, 0.35, rot=[90, 0, 0]), ['brass'], -1)))
put('fx-emote-chain', '押走：三节铁链', bubble(
    tor([-4.4, 0.4, F], 2.0, 0.75, 'slate', rot=[90, 0, 0]),
    tor([0, -0.8, F], 2.0, 0.75, 'slate', rot=[90, 90, 0]),
    tor([4.4, -2.0, F], 2.0, 0.75, 'slate', rot=[90, 0, 0])))
put('fx-emote-alert', '看见、告发：红色感叹号', bubble(
    cap([0, -5.4, F], [0, 0.8, F], [1.6, 1.0], 'signal-red'),
    sph([0, 4.0, F], 1.2, 'signal-red')))
put('fx-emote-doubt', '起疑、改主意：问号', bubble(
    {'torus': [0, -2.8, F], 'R': 2.8, 'r': 0.95, 'rot': [90, 0, 0], 'mat': 'cloth-indigo'},
    {'op': 'sub', 'box': [-2.4, -0.4, F], 'size': [2.4, 2.4, 2.0]},
    cap([0, 0, F], [0, 1.6, F], 0.95, 'cloth-indigo'),
    sph([0, 4.3, F], 1.1, 'cloth-indigo')))
put('fx-emote-song', '唱歌：两个连着的音符', bubble(
    ell([-2.8, 3.0, F], [1.7, 1.3, 1.0], 'cloth-black', rot=[0, 0, -20]),
    ell([2.6, 2.0, F], [1.7, 1.3, 1.0], 'cloth-black', rot=[0, 0, -20]),
    cap([-1.4, 2.8, F], [-1.4, -4.4, F], 0.45, 'cloth-black'),
    cap([4.0, 1.8, F], [4.0, -5.4, F], 0.45, 'cloth-black'),
    cap([-1.4, -4.4, F], [4.0, -5.4, F], 0.75, 'cloth-black')))
put('fx-emote-cards', '打牌：两张错开的牌', bubble(
    box([-1.6, -0.4, F], [2.4, 3.4, 0.4], 'bone', rot=[0, 0, 14]),
    box([1.8, -0.8, F + 0.6], [2.4, 3.4, 0.4], 'bone', rot=[0, 0, -12]),
    sph([1.8, -0.8, F + 1.1], 1.0, 'signal-red'),
    {'octa': [-1.8, -0.2, F + 0.5], 'r': 1.1, 'tall': 1.4, 'mat': 'cloth-black'}))
put('fx-emote-heart', '和好：一颗心', bubble(
    sph([-1.8, -2.0, F], 2.3, 'knit-rose'), sph([1.8, -2.0, F], 2.3, 'knit-rose'),
    box([0, 0.6, F], [2.6, 2.6, 1.0], 'knit-rose', rot=[0, 0, 45], blend=1.0)))
put('fx-emote-sleep', '睡觉：一弯月亮、一颗小星', bubble(
    sph([-1.0, -0.4, F], 4.2, 'knit-mustard'),
    {'op': 'paint', 'cylinder': [1.6, -1.9, F], 'r': 3.4, 'h': 6.0, 'rot': [90, 0, 0], 'on': ['knit-mustard'], 'mat': 'cloth-white'},
    {'octa': [3.8, 2.2, F], 'r': 1.3, 'tall': 1.2, 'mat': 'knit-mustard'}))


# ------------------------------------------------------------------ 室外景观

put('body-pine', '松树：三层尖树冠、短树干。1 树干 2 叶', [
    cyl([0, -6.0, 0], 1.4, 3.0, '1'),
    *[{'cylinder': [0, y, 0], 'r': r, 'h': h, 'mat': '2', 'round': 0.6} for y, r, h in ()],
    *[ell([0, y, 0], [r, h, r], '2') for y, r, h in ((-12.0, 7.5, 4.0), (-18.0, 6.0, 4.0), (-23.5, 4.2, 3.6))],
    *[paint(ell([-2.0, y - 1.5, 2.0], [r * 0.6, 1.5, r * 0.6]), ['2'], 1) for y, r in ((-12.0, 7.5), (-18.0, 6.0), (-23.5, 4.2))],
])
put('body-bush', '灌木丛：两三团圆叶。1 叶 2 果', [
    sph([0, -6.5, 0], 5.0, '1'), sph([-4.5, -5.0, 3.0], 3.6, '1', blend=1.5), sph([4.0, -5.2, 2.5], 3.8, '1', blend=1.5),
    paint(sph([-1.5, -9.5, 1.5], 2.6), ['1'], 1),
    *[sph([x, y, z], 0.6, '2') for x, y, z in ((-2, -9, 4.5), (3, -8, 5), (-5, -6.5, 6))],
])
put('body-flowerbed', '花坛：矮木框里一片花。1 木 2 土 3 花', [
    box([0, -4.0, 0], [10.0, 1.2, 6.0], '1'),
    box([0, -5.0, 0], [9.2, 0.4, 5.2], '2'),
    *[sph([x, -6.0, z], 1.1, c) for x, z, c in ((-7, -3, '3'), (-4, 2, 'knit-mustard'), (-1, -2, '3'), (2, 3, 'knit-rose'), (5, -2, 'knit-mustard'), (7.5, 2, '3'), (-7, 3, 'knit-rose'), (1.5, 0, 'cloth-white'))],
    *[ell([x, -5.6, z], [1.4, 0.5, 1.0], 'knit-sage') for x, z in ((-6, 0), (0, 1), (6, 0))],
])
put('body-fence', '木篱笆（沿 x）：两根桩、两道横木。1 木', [
    *[box([x, -8.0, 0], [0.8, 5.0, 0.8], '1') for x in (-15.0, 0, 15.0)],
    *[box([0, y, 0], [16.0, 0.5, 0.4], '1') for y in (-6.0, -10.5)],
    *[box([x, -13.4, 0], [0.9, 0.4, 0.9], '1', rot=[0, 45, 0]) for x in (-15.0, 0, 15.0)],
])
put('body-rocks', '石头：一大两小。1 石 2 苔', [
    ell([0, -5.0, 0], [5.0, 3.0, 4.0], '1', rot=[0, 20, 0]),
    ell([5.5, -4.0, 3.5], [2.5, 1.6, 2.0], '1'),
    ell([-5.0, -3.8, 4.0], [2.0, 1.2, 1.8], '1'),
    paint(ell([-1.0, -8.0, -1.0], [3.0, 1.2, 2.5]), ['1'], 0, mat='2'),
])
put('body-hay', '草垛：两捆草，一把叉子。1 草', [
    cyl([0, -6.5, 0], 4.5, 3.5, '1', rot=[0, 0, 90], round=1.0),
    cyl([-2.0, -12.5, 0], 3.8, 3.0, '1', rot=[0, 0, 90], round=1.0),
    paint(cyl([0, -6.5, 0], 4.7, 3.7, rot=[0, 0, 90], pattern={'type': 'rows', 'p': 1.0, 'w': 0.3}), ['1']),
    cap([6.0, G, 4.0], [7.5, -14.0, 3.0], 0.35, 'wood'),
])
put('body-cart', '手推车：木车斗、两个轮子、两根车把，车上几袋货。1 木 2 货', [
    box([0, -10.0, 0], [8.0, 2.4, 5.0], '1'),
    {'op': 'sub', 'box': [0, -11.5, 0], 'size': [7.2, 2.0, 4.2]},
    *[{'cylinder': [-1.0, -6.0, z], 'r': 3.4, 'h': 0.5, 'rot': [90, 0, 0], 'mat': '1'} for z in (-5.6, 5.6)],
    *[cap([7.0, -9.5, z], [14.0, -6.0, z], 0.45, '1') for z in (-3.6, 3.6)],
    ell([-3.0, -12.4, 0], [3.0, 2.0, 3.2], '2'), ell([2.5, -12.0, 1.0], [2.6, 1.8, 2.6], 'felt-cream'),
])
put('body-logs', '柴堆：一摞木柴。1 木', [
    *[cyl([0, y, z], 1.6, 6.0, '1', rot=[0, 0, 90]) for y, z in ((-4.6, -3.2), (-4.6, 0), (-4.6, 3.2), (-7.4, -1.6), (-7.4, 1.6), (-10.2, 0))],
    *[paint(cyl([6.05, y, z], 1.3, 0.1, rot=[0, 0, 90]), ['1'], 2) for y, z in ((-4.6, -3.2), (-4.6, 0), (-4.6, 3.2), (-7.4, -1.6), (-7.4, 1.6), (-10.2, 0))],
    cap([-8.0, G, 7.0], [-7.0, -9.0, 8.0], 0.35, '1'),
])
put('body-puddle', '水洼：地上两摊浅水。1 水', [
    ell([-4.0, G - 0.15, -2.0], [6.0, 0.2, 4.5], '1'),
    ell([6.0, G - 0.15, 6.0], [3.5, 0.2, 2.8], '1'),
    paint(ell([-6.0, G - 0.4, -4.0], [2.0, 0.4, 0.8]), ['1'], 2),
])
put('body-signpost', '路牌：一根木桩，两块指路的木牌（不写字）。1 木', [
    box([0, -12.0, 0], [0.8, 9.0, 0.8], '1'),
    box([3.0, -18.0, 0], [3.6, 1.2, 0.4], '1', rot=[0, 20, 0]),
    box([-2.6, -15.0, 0], [3.4, 1.1, 0.4], '1', rot=[0, -30, 0]),
    {'octa': [6.6, -18.0, 1.0], 'r': 1.3, 'tall': 1.0, 'mat': '1'},
])
# 靠墙放的：整件挪到 -z 格边，背贴墙面（配方再转出 -n/-w/-s/-e 四个朝向）
for name, dz in {'body-keg': 10.0, 'body-chest': 11.0, 'body-forge': 3.8, 'body-altar': 5.0, 'body-shelf': 1.0}.items():
    parts[name]['shapes'] = back(parts[name]['shapes'], dz)
    parts[name]['note'] = parts[name]['note'].replace('（靠 -z）', '') + '。背贴 -z 格边'

with open(os.devnull, 'w'):
    pass
os.makedirs(OUT, exist_ok=True)
for f in os.listdir(OUT):
    if f.endswith('.json') and f[:-5] not in parts:
        os.remove(os.path.join(OUT, f))
for name, p in parts.items():
    with open(os.path.join(OUT, name + '.json'), 'w') as fh:
        json.dump(p, fh, ensure_ascii=False, indent=1)
print(len(parts), '个部件 → art/parts/town/')

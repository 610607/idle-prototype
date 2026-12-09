#!/usr/bin/env python3
"""小镇（小地图）的地板、墙、门、家具、户外摆设、表情泡部件：写到 art/parts/town/。

坐标和地块（terrain 组的 base-cliff）一样：一格的顶面是 x、z 各 ±17、y = -3（y 往下），
+x 是格子的 x 方向（画面右下），+z 是格子的 y 方向（画面左下），看得见的是 +x、+z 两面。
墙放在格子边上，高 22，从上面看得见屋里。改了这里重跑：
  python3 art/tools/town.py && node art/tools/render.mjs
"""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '..', 'parts', 'town')
G = -3.0          # 地面
H = 22.0          # 墙高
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
# 一格一块，铺满顶面，不描边（不留格线，#527）。每种另出 -2、-3 两款（花纹左右、前后翻过来），网页按 (x, y) 散列挑。1 主料

def floor(t=0.02):
    # 很薄不露侧面，四边多伸 0.6 拼起来不留缝；贴边那圈的色级由配方的 edge: flat 拉平，不出格线
    return box([0, G - t, 0], [C + 0.6, t, C + 0.6], '1')


put('base-floor-plank', '木地板：八条顺 x 的板，隔一条深一级，板缝和错开的板头，一两个木节。1 木', [
    floor(),
    *[paint(box([0, G - 0.3, -C + 2.125 + k * 4.25], [C, 0.4, 2.0]), ['1'], 1) for k in range(0, 8, 2)],
    *[paint(box([0, G - 0.3, -C + k * 4.25], [C, 0.4, 0.3]), ['1']) for k in range(1, 8)],
    *[paint(box([x, G - 0.3, -C + 2.125 + k * 4.25], [0.3, 0.4, 2.1]), ['1'])
      for k, x in enumerate([-8, 5, -2, 9, -11, 1, 12, -5])],
    *[paint(ell([x, G - 0.3, z], [0.9, 0.4, 0.5]), ['1']) for x, z in [(-4, -10.6), (10, 4.3)]],
])

put('base-floor-flag', '石板地：大块方砖，整体比石路暗一级，缝细。1 石', [
    floor(),
    paint(box([0, G - 0.3, 0], [C + 0.7, 0.4, C + 0.7]), ['1'], -1),
    paint(box([0, G - 0.35, 0], [C, 0.45, C], pattern={'type': 'cobble', 'p': 8.5, 'w': 0.35, 'o': [0.3, 0, 0.3]}), ['1'], -2),
    paint(box([-8.5, G - 0.4, -8.5], [3.6, 0.5, 3.6]), ['1'], 0),
])

put('base-floor-cobble', '街面卵石：中块错缝的石头，缝深一级，几块换色。1 石', [
    floor(),
    paint(box([0, G - 0.3, 0], [C, 0.4, C], pattern={'type': 'cobble', 'p': 5.67, 'w': 0.5, 'o': [0.3, 0, 0.3]}), ['1']),
    *[paint(box([x, G - 0.35, z], [1.8, 0.45, 1.3]), ['1'], 1) for x, z in [(-9, -3), (4, 7), (11, -11)]],
    *[paint(box([x, G - 0.35, z], [1.8, 0.45, 1.3]), ['1'], -1) for x, z in [(-3, 12), (8, -2)]],
])

put('base-floor-dirt', '泥地：压实的土，深浅两片、两三颗碎石。1 土 2 碎石', [
    floor(),
    *[paint(ell([x, G - 0.3, z], [rx, 0.4, rz]), ['1'], s) for x, z, rx, rz, s in
      [(-7, -6, 6, 3.5, -1), (9, 8, 5, 4, 1)]],
    *[ell([x, G - 0.2, z], [r, 0.5, r * 0.8], '2') for x, z, r in [(-11, 3, 1.0), (12, 12, 1.1), (3, -12, 0.7)]],
])

put('base-floor-carpet', '神殿地：石板上铺一条长地毯，铜色边。1 石 2 毯 3 边', [
    floor(),
    paint(box([0, G - 0.3, 0], [C, 0.4, C], pattern={'type': 'cobble', 'p': 5.67, 'w': 0.45, 'o': [0.3, 0, 0.3]}), ['1']),
    box([0, G - 0.32, 0], [C, 0.16, 9.5], '3'),
    box([0, G - 0.4, 0], [C, 0.16, 8.3], '2'),
    paint(box([0, G - 0.6, 0], [C, 0.4, 5.5]), ['2'], 1),
    *[paint(box([x, G - 0.6, 0], [1.2, 0.4, 1.2], rot=[0, 45, 0]), ['2'], -1) for x in (-11, 0, 11)],
])

put('base-floor-grass', '草地：大片深浅（亮一级、暗一级各两片，形状不一），三簇草、两朵小花。1 草 2 花', [
    floor(),
    *[paint(ell([x, G - 0.3, z], [rx, 0.4, rz]), ['1'], sh) for x, z, rx, rz, sh in
      [(-9, -8, 6.0, 3.0, 1), (8, 7, 4.5, 6.0, 1), (6, -10, 3.0, 2.2, -1), (-6, 9, 4.0, 2.4, -1)]],
    *[cap([x, G - 0.1, z], [x + 0.3, G - 1.2, z + 0.2], 0.3, '1') for x, z in ((-12, 2), (3, -13), (12, 12))],
    *[sph([x, G - 0.5, z], 0.5, '2') for x, z in ((9, 2), (-6, 13))],
])

put('base-floor-path', '土路：压实的黄土，两道浅车辙，一片亮一点的，两颗碎石。1 土 2 碎石', [
    floor(),
    *[paint(box([0, G - 0.3, z], [C, 0.4, 1.0]), ['1']) for z in (-6, 6)],
    paint(ell([-8, G - 0.3, 0], [5, 0.4, 3]), ['1'], 1),
    *[ell([x, G - 0.2, z], [r, 0.5, r * 0.8], '2') for x, z, r in ((-12, -10, 0.9), (11, -3, 0.8))],
])

def flip(shapes, ax):
    """把一组形体沿 x（ax=0）或 z（ax=2）翻过来：花纹换个位置，接缝仍对齐格边。"""
    out = []
    for sh in shapes:
        t = json.loads(json.dumps(sh))
        for key in ('box', 'sphere', 'ellipsoid', 'cylinder', 'octa'):
            if key in t:
                t[key][ax] = -t[key][ax]
        if 'capsule' in t:
            for q in t['capsule']:
                q[ax] = -q[ax]
        if 'rot' in t:
            t['rot'][1] = -t['rot'][1]
        out.append(t)
    return out


for f in ['plank', 'flag', 'cobble', 'dirt', 'carpet', 'grass', 'path']:
    base = parts[f'base-floor-{f}']
    put(f'base-floor-{f}-2', base['note'].split('：')[0] + '第 2 款（左右翻）', flip(base['shapes'], 0))
    put(f'base-floor-{f}-3', base['note'].split('：')[0] + '第 3 款（前后翻）', flip(base['shapes'], 2))


# ------------------------------------------------------------------ 墙（放在格子边上）
# 学 Elin / Project Zomboid：墙不占格子，放在格子的边上。每格只管自己的两条后边：
# 北墙 -n（-y 边，即 -z 边，沿 x 走）、西墙 -w（-x 边，沿 z 走）。房间前边（+x、+y）的墙
# 记在屋外那一格的北墙、西墙上。墙厚 T，整个落在本格那条边以内（z 在 -17 到 -17+T），
# 看得见的是朝 +z（北墙）/ +x（西墙）的那一面。屋外拐角补一根柱子 -post。
# 每件有全高（22）和矮墙 -low（只剩墙根，小队进屋后房间前边的墙换成它）两档。
# 1 墙面 2 墙脚 3 木件/压顶
MID = (G + TOP) / 2
T = 3.0                 # 墙厚
Z0 = -C + T / 2         # 北墙中心线
FACE = Z0 + T / 2       # 北墙看得见的那一面（+z）
LOW = 4.0               # 矮墙高
WY = G - H * 0.56       # 窗心高度


def swap(shapes):
    """北墙的一组形体照 x↔z 对换成西墙。"""
    out = []
    for s in shapes:
        t = json.loads(json.dumps(s))
        for key in ('box', 'sphere', 'ellipsoid', 'cylinder', 'octa'):
            if key in t:
                x, y, z = t[key]
                t[key] = [z, y, x]
                if key == 'box' or (key == 'paint' and 'size' in t):
                    sx, sy, sz = t['size']
                    t['size'] = [sz, sy, sx]
                if key == 'ellipsoid':
                    rx, ry, rz = t['r']
                    t['r'] = [rz, ry, rx]
        if 'capsule' in t:
            t['capsule'] = [[q[2], q[1], q[0]] for q in t['capsule']]
        if 'rot' in t:
            a, b, c = t['rot']
            t['rot'] = [c, -b, a]
        out.append(t)
    return out


def low(shapes):
    """削成矮墙：只留地面以上 LOW 那一截，切口压一道顶。"""
    return [
        *shapes,
        {'op': 'isect', 'box': [0, G - LOW / 2 + 1.5, 0], 'size': [C + 4, LOW / 2 + 1.5, C + 4], 'mat': '1'},
    ]


def lowcap(x0, x1):
    c, h = (x0 + x1) / 2, (x1 - x0) / 2
    return [box([c, G - LOW - 0.15, Z0], [h, 0.3, T / 2 + 0.2], '3')]


def skin(st, c, h):
    """一段北墙（x 从 c-h 到 c+h）的墙身和花纹。"""
    out = [
        box([c, MID, Z0], [h, H / 2, T / 2], '1'),
        box([c, G - 1.1, Z0], [h, 1.1, T / 2 + 0.15], '2'),
        box([c, TOP - 0.3, Z0], [h, 0.45, T / 2 + 0.25], '3'),
    ]
    face = box([c, MID, Z0], [h + 0.02, H / 2, T / 2 + 0.1])
    if st == 'brick':
        out.append(paint(box([c, MID + 0.4, Z0], [h + 0.02, H / 2 - 1.6, T / 2 + 0.1], pattern={'type': 'bricks', 'p': 1.6, 'w': 0.3, 'L': 3.6}), ['1']))
    if st == 'stone':
        out.append(paint(dict(face, pattern={'type': 'bricks', 'p': 3.2, 'w': 0.4, 'L': 7.0, 'o': [0, 0.5, 0]}), ['1', '2']))
    if st == 'plank':
        out.append(paint(dict(face, pattern={'type': 'cols', 'p': 2.83, 'w': 0.3}), ['1']))
        out += [box([c, y, FACE + 0.1], [h, 0.5, 0.4], '3') for y in (G - H * 0.75, G - H * 0.28)]
    if st == 'timber':
        out += [
            box([c, G - H * 0.58, FACE + 0.1], [h, 0.45, 0.4], '3'),
            box([c, G - 2.4, FACE + 0.1], [h, 0.35, 0.4], '3'),
        ]
    return out


def posts(st, xs):
    """木框墙的立柱（在段的两头，相邻两格的立柱正好重在一起）。"""
    if st != 'timber':
        return []
    return [box([x, MID, FACE + 0.05], [0.7, H / 2, 0.45], '3') for x in xs]


def wall_n(st):
    return [*skin(st, 0, C), *posts(st, (-C, 0, C))]


def window_n():
    return [
        {'op': 'sub', 'box': [0, WY, Z0], 'size': [4.2, 3.4, T]},
        box([0, WY, Z0], [4.2, 3.4, 0.3], 'glow-amber'),
        box([0, WY, FACE - 0.3], [0.3, 3.5, 0.3], '3'),
        box([0, WY, FACE - 0.3], [4.3, 0.3, 0.3], '3'),
        box([0, WY + 3.7, FACE + 0.3], [4.8, 0.4, 0.7], '3'),
    ]


def flowers_n():
    m = FACE + 1.1
    return [
        box([0, WY + 4.6, m], [4.0, 0.7, 0.9], 'wood'),
        *[sph([x, WY + 3.6, m + 0.2], 0.9, c) for x, c in [(-3, 'signal-red'), (-1, 'knit-mustard'), (1, 'signal-red'), (3, 'knit-rose')]],
        ell([0, WY + 3.8, m + 0.1], [3.8, 0.6, 0.8], 'knit-sage'),
    ]


def lining_n():
    """朝屋里那面的内衬：浅灰泥墙面、下半截木护墙板和一道压条。4 灰泥 5 护墙板"""
    return [
        box([0, MID, FACE + 0.08], [C, H / 2, 0.12], '4'),
        box([0, G - H * 0.2, FACE + 0.2], [C, H * 0.2, 0.2], '5'),
        box([0, G - H * 0.4, FACE + 0.3], [C, 0.4, 0.3], '5'),
    ]


def post_n(st):
    """柱子：立在格子 -x、-y 那个角上，比墙粗一圈、高 2。每个转折点（拐角、T 字、十字、墙头、门两侧）都立。"""
    h, c = 2.2, -C + T / 2
    return [
        box([c, MID - 1.0, c], [h, H / 2 + 1.0, h], '1'),
        box([c, G - 1.2, c], [h + 0.25, 1.2, h + 0.25], '2'),
        box([c, TOP - 2.3, c], [h + 0.35, 0.5, h + 0.35], '3'),
    ]


def door_n(st, jail=False):
    k = 8.0
    out = []
    for sg in (1, -1):
        c, h = sg * (k + C) / 2, (C - k) / 2
        out += skin(st, c, h)
        out.append(box([sg * (k + 0.5), MID - 0.6, Z0], [0.7, H / 2 + 0.6, T / 2 + 0.35], '3'))
    out += posts(st, (-C, C))
    out.append(box([0, TOP + 0.3, Z0], [k + 1.2, 0.6, T / 2 + 0.35], '3'))
    out.append(box([0, G - 0.5, Z0], [k, 0.5, T / 2 + 1.4], 'cobble-warm', round=0.25))  # 门槛石：比地面高一截，两边各探出一点
    if jail:
        out += [cyl([u, MID + 0.3, Z0], 0.42, H / 2 - 0.3, 'steel') for u in (-6.0, -3.0, 0, 3.0, 6.0)]
        out += [box([0, y, Z0], [k, 0.4, 0.55], 'steel') for y in (G - 2.5, TOP + 3.0)]
        out.append(box([1.5, WY, Z0 + 0.8], [1.1, 1.2, 0.5], 'brass', round=0.3))
    else:
        out.append(box([-k + 0.4, G - 6.5, Z0 + 4.2], [0.5, 6.5, 4.0], 'wood'))
        out.append(sph([-k + 1.1, G - 7.0, Z0 + 7.4], 0.5, 'brass'))
    return out


def door_low_n(st, jail=False):
    k = 8.0
    out = []
    for sg in (1, -1):
        c, h = sg * (k + C) / 2, (C - k) / 2
        out += low(skin(st, c, h))
    out = [s for s in out if s.get('op') != 'isect']
    out = low(out) + lowcap(-C, -k) + lowcap(k, C)
    out.append(box([0, G - 0.5, Z0], [k, 0.5, T / 2 + 1.4], 'cobble-warm', round=0.25))  # 门槛石：比地面高一截，两边各探出一点
    return out


STYLES = {
    'timber': '灰泥木框墙（酒馆、民居）',
    'brick': '砖墙（铁匠铺）',
    'stone': '石墙（神殿、守卫所）',
    'plank': '木板墙（杂货铺）',
}
EDGE = {'n': ('北墙', '格子 -y 边，沿 x 走，看得见朝 +y 的一面'), 'w': ('西墙', '格子 -x 边，沿 y 走，看得见朝 +x 的一面')}


def edge(side, shapes):
    return shapes if side == 'n' else swap(shapes)


for st, note in STYLES.items():
    for side, (nm, where) in EDGE.items():
        put(f'body-wall-{st}-{side}', f'{note}的{nm}（{where}）。1 墙面 2 墙脚 3 木件/压顶', edge(side, wall_n(st)))
        put(f'body-wall-{st}-{side}-win', f'{note}的{nm}，开一扇亮窗（{where}）。1 墙面 2 墙脚 3 木件/压顶', edge(side, [*wall_n(st), *window_n()]))
        if st != 'timber':
            put(f'body-wall-{st}-{side}-in', f'{note}的{nm}，朝屋里那面刷灰泥、下半截木护墙板（墙看得见的那面在屋里时用）。1 墙面 2 墙脚 3 木件 4 灰泥 5 护墙板', edge(side, [*wall_n(st), *lining_n()]))
            put(f'body-wall-{st}-{side}-win-in', f'{note}的{nm}，开窗，朝屋里那面刷灰泥加护墙板。1 墙面 2 墙脚 3 木件 4 灰泥 5 护墙板', edge(side, [*wall_n(st), *lining_n(), *window_n()]))
        put(f'body-wall-{st}-{side}-low', f'{note}的{nm}矮墙：只剩墙根，小队进屋后房间前边换成它。1 墙面 2 墙脚 3 木件/压顶', edge(side, low(wall_n(st)) + lowcap(-C, C)))
        put(f'body-door-{st}-{side}', f'{note}的{nm}上开门：两头墙垛、门框、门楣、一扇往 +y/+x 开着的门板。1 墙面 2 墙脚 3 木件', edge(side, door_n(st)))
        put(f'body-door-{st}-{side}-low', f'{note}的{nm}门的矮墙档：两头墙根、门槛。1 墙面 2 墙脚 3 木件', edge(side, door_low_n(st)))
    put(f'body-wall-{st}-post', f'{note}的柱子：格子 -x、-y 那个角，墙的每个转折点都立一根。1 墙面 2 墙脚 3 压顶', post_n(st))
    put(f'body-wall-{st}-post-low', f'{note}的拐角柱矮墙档。1 墙面 2 墙脚 3 压顶', low(post_n(st)) + [box([-C + T / 2, G - LOW - 0.15, -C + T / 2], [2.55, 0.3, 2.55], '3')])
for side, (nm, where) in EDGE.items():
    put(f'gear-flowerbox-{side}', f'{nm}窗下的花箱（只给房子外墙用）', edge(side, flowers_n()))
    put(f'body-jaildoor-{side}', f'牢门（{nm}，{where}）：石墙垛之间一排铁栅、横档、挂锁。1 墙面 2 墙脚 3 木件', edge(side, door_n('stone', True)))
    put(f'body-jaildoor-{side}-low', f'牢门的矮墙档（{nm}）。1 墙面 2 墙脚 3 木件', edge(side, door_low_n('stone', True)))

# 挂墙的东西：挂在本格北墙 / 西墙朝里那一面，墙是矮墙时不画。
put('body-torch-n', '壁灯：北墙上的铁托架和一盏亮灯。1 铁', [
    box([0, WY + 1.5, FACE + 0.4], [0.8, 1.6, 0.4], '1'),
    cap([0, WY + 1.0, FACE + 0.5], [0, WY, FACE + 2.4], 0.3, '1'),
    cyl([0, WY - 1.3, FACE + 2.6], 1.0, 1.2, 'glow-amber'),
    cyl([0, WY - 2.8, FACE + 2.6], 1.2, 0.3, '1'),
])
put('body-notice-n', '告示：北墙上钉的一块木板、几张纸（不写字）。1 木 2 纸', [
    box([0, WY + 1.0, FACE + 0.35], [5.0, 3.6, 0.35], '1'),
    *[box([x, y, FACE + 0.75], [1.6, 1.3, 0.1], '2', rot=[0, 0, r]) for x, y, r in ((-2.4, WY + 0.1, -6), (1.8, WY - 0.3, 5), (0.2, WY + 2.5, -3))],
])
put('body-shelfhang-n', '挂架：北墙上一块搁板，几只罐子。1 木 2 罐', [
    box([0, WY, FACE + 1.3], [5.0, 0.35, 1.3], '1'),
    *[cap([x, WY, FACE + 2.0], [x + 0.5, WY - 0.5, FACE + 1.2], 0.3, '1') for x in (-4.0, 4.0)],
    *[cyl([x, WY - 1.6, FACE + 1.3], r, h, '2') for x, r, h in ((-3.0, 0.9, 1.2), (-0.5, 0.8, 1.6), (2.2, 1.0, 1.1))],
])
for nm in ('torch', 'notice', 'shelfhang'):
    p = parts[f'body-{nm}-n']
    put(f'body-{nm}-w', p['note'].replace('北墙', '西墙'), swap(p['shapes']))

# ------------------------------------------------------------------ 地面毛边（#528）
# 高一级的地面往低一级的格子里伸一条毛边，画在低一级那格里。后缀是高一级的邻格在哪边：
# n（-y）、s（+y）、w（-x）、e（+x）各两款，ne/nw/se/sw 四个外角（只有斜对角是高一级时用）。
# 内角不单画：两条边叠起来就是。室外从低到高：水 < 泥地 < 土路 < 石路、石板 < 草。1 主料 2 点缀
import random as _r


def _lobes(rnd, z0, depth, lo, hi):
    """沿 x 排一串草团：伸进来的深浅跟着一道慢波走（一处鼓出去快到半格、一处缩回去），再加一点抖动；
    两头回到中间深度，和隔壁格的毛边接得上。"""
    import math
    mid = (lo + hi) / 2
    m = rnd.choice((1, 1, 2))
    amp = rnd.uniform(0.7, 1.0) * (hi - lo) / 2 * rnd.choice((-1, 1))
    out, x = [], -C - 1.0
    while x < C + 1.0:
        r = rnd.uniform(2.4, 4.8)
        cx = x + r * 0.6
        d = mid + amp * math.sin(math.pi * m * (cx + C) / (2 * C)) + rnd.uniform(-1.5, 1.5)
        out.append((cx, max(2.5, d), r))
        x += r * 1.2
    return out


def _edge_shapes(kind, seed):
    # 毛边宽约四分之一格（#552）：草团起伏 3–5，朝低格那圈深一级（草的厚度），零星掉几个单点
    rnd = _r.Random(seed)
    out = []
    y = G - 0.34
    if kind == 'grass':
        band = 3.0
        lobes = _lobes(rnd, -C, band, 3.0, 17.0)
        out.append(box([0, y, -C + band / 2 - 0.3], [C + 0.6, 0.2, band / 2 + 0.3], '1'))
        out += [ell([x, y, -C + d * 0.45], [r, 0.2, d * 0.55], '1') for x, d, r in lobes]
        out += [paint(ell([x, y, -C + d * 0.45], [r + 0.6, 0.6, d * 0.55 + 0.9]), ['1'], -1) for x, d, r in lobes]
        out += [paint(ell([x, y, -C + d * 0.45 - 0.6], [r - 1.2, 0.6, d * 0.55 - 1.4]), ['1'], 0) for x, d, r in lobes]
        out.append(paint(box([0, y, -C + band / 2 - 0.3], [C + 0.6, 0.6, band / 2 + 0.3]), ['1'], 0))
        for x, d, r in lobes[::2]:
            xx = x + rnd.uniform(-r * 0.5, r * 0.5)
            out.append(cap([xx, G - 0.1, -C + d - 1.0], [xx + 0.3, G - 1.4, -C + d - 0.8], 0.32, '1'))
        for _ in range(3):
            out.append(box([rnd.uniform(-C + 2, C - 2), y, -C + rnd.uniform(11.0, 13.0)], [0.5, 0.2, 0.4], '1'))
        out += [sph([rnd.uniform(-C + 3, C - 3), G - 0.5, rnd.uniform(-C + 2, -C + 5)], 0.45, '2') for _ in range(1)]
    else:  # cobble：探出去 3–5 块散石，大小不一，石头自己有亮顶暗侧
        out.append(box([0, G - 0.25, -C + 0.9], [C + 0.6, 0.3, 0.9 + 0.6], '1'))
        n = rnd.randint(4, 6)
        for k in range(n):
            xx = -C + (k + 0.5) * (2 * C / n) + rnd.uniform(-1.5, 1.5)
            zz = -C + rnd.uniform(2.0, 6.5)
            out.append(ell([xx, G - 0.4, zz], [rnd.uniform(1.6, 2.6), 0.7, rnd.uniform(1.3, 2.0)], '1'))
        for _ in range(2):
            out.append(ell([rnd.uniform(-C + 3, C - 3), G - 0.25, -C + rnd.uniform(7.5, 9.5)], [0.8, 0.4, 0.7], '1'))
    return out


def _corner_shapes(kind, seed):
    """外角：只有斜对角高一级时，在这格那个角上长一团圆的。"""
    rnd = _r.Random(seed)
    y = G - 0.34
    if kind == 'grass':
        return [ell([-C, y, -C], [8.0, 0.2, 8.0], '1'),
                paint(ell([-C, y, -C], [8.8, 0.6, 8.8]), ['1'], -1),
                paint(ell([-C, y, -C], [6.4, 0.6, 6.4]), ['1'], 0),
                cap([-C + 4.0, G - 0.1, -C + 2.0], [-C + 4.2, G - 1.3, -C + 2.0], 0.32, '1')]
    return [ell([-C + 1.6, G - 0.4, -C + 1.6], [2.4, 0.7, 2.2], '1'), ell([-C + 5.0, G - 0.35, -C + 1.4], [1.6, 0.6, 1.3], '1'),
            ell([-C + 1.4, G - 0.35, -C + 5.0], [1.3, 0.6, 1.6], '1')]


def _inner_shapes(kind):
    """内角：两条相邻边都高一级时，把两条毛边相接的那个尖角填圆。"""
    y = G - 0.34
    if kind == 'grass':
        r = 9.0
        return [ell([-C + 4.0, y, -C + 4.0], [r, 0.2, r], '1'),
                paint(ell([-C + 4.0, y, -C + 4.0], [r + 0.8, 0.6, r + 0.8]), ['1'], -1),
                paint(ell([-C + 4.0, y, -C + 4.0], [r - 1.6, 0.6, r - 1.6]), ['1'], 0),
                paint(box([-C + 1.5, y, -C + 1.5], [4.0, 0.6, 4.0]), ['1'], 0)]
    return [ell([-C + 5.5, G - 0.4, -C + 5.5], [2.2, 0.7, 2.0], '1')]


def _turn(shapes, d):
    """n 方向的一组形体转到 d（n/s/w/e）：s 是前后翻，w 是 x↔z 对换，e 是对换后再翻。"""
    if d == 'n':
        return shapes
    if d == 's':
        return flip(shapes, 2)
    if d == 'w':
        return swap(shapes)
    return flip(swap(shapes), 0)


def _turn_corner(shapes, d):
    """nw 角的形体转到 d（nw/ne/sw/se）。"""
    if d == 'nw':
        return shapes
    if d == 'ne':
        return flip(shapes, 0)
    if d == 'sw':
        return flip(shapes, 2)
    return flip(flip(shapes, 0), 2)


for kind, note in (('grass', '草地往外长的草边'), ('cobble', '石路探出去的散石')):
    for d in 'nswe':
        for v, seed in (('', 1), ('-2', 2), ('-3', 3), ('-4', 4)):
            put(f'base-fringe-{kind}-{d}{v}', f'{note}（高一级的邻格在 {d} 边，第 {seed} 款）。1 主料 2 点缀', _turn(_edge_shapes(kind, seed * 10 + 'nswe'.index(d)), d))
    for d in ('nw', 'ne', 'sw', 'se'):
        put(f'base-fringe-{kind}-{d}', f'{note}的外角（只有 {d} 斜对角是高一级时用）。1 主料', _turn_corner(_corner_shapes(kind, 3), d))
        put(f'base-fringe-{kind}-inner-{d}', f'{note}的内角（{d[0]} 边和 {d[1]} 边都高一级时，叠在两条边上把尖角填圆）。1 主料', _turn_corner(_inner_shapes(kind), d))


# ------------------------------------------------------------------ 墙根暗影（#552）
# 墙两侧地面上各一条窄暗带，单色（墨线色），网页按目录里的 alpha 半透明叠在地面之后、边之前，跟着边画；矮墙档也用它。1 暗


def _ao(side):
    band = [box([0, G - 0.05, -C - 1.4], [C + 0.6, 0.05, 1.4], '1'), box([0, G - 0.05, -C + 3.0 + 1.3], [C + 0.6, 0.05, 1.3], '1')]
    return band if side == 'n' else swap(band)


for side in 'nw':
    put(f'fx-ao-wall-{side}', f'墙根暗影（{EDGE[side][0]}）：墙外一条、墙里一条窄暗带。1 暗', _ao(side))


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


# ------------------------------------------------------------------ 大件（#529）
# 3×1 的沿 x 摆，原点在中间那格的格心；2×2 的原点在四格交点。配方转 90 度出 -y。
L3 = 3 * C - 2.0   # 三格长的半长（两头各留一点）

put('body-counter-long', '长吧台（三格，沿 x）：长木台、深色台面、前面铜脚踏杆，台上杯子、酒瓶、一个木桶龙头。1 木 2 台面 3 铜', [
    box([0, -8.0, 0], [L3, 5.0, 6.0], '1'),
    paint(box([0, -8.0, 6.0], [L3, 4.6, 0.3], pattern={'type': 'cols', 'p': 3.4, 'w': 0.35}), ['1']),
    box([0, -13.4, 0], [L3 + 0.6, 0.5, 7.0], '2', round=0.2),
    cap([-L3, -5.0, 7.4], [L3, -5.0, 7.4], 0.45, '3'),
    *[cyl([x, -14.9, z], 1.1, 1.1, '3') for x, z in ((-36, 2), (-31, 3), (-12, 2.5), (14, 1.5), (30, 3))],
    *[cyl([x, -16.2, -2.0], 1.2, 2.4, 'glass') for x in (-22, 4, 38)],
    *[cyl([x, -19.2, -2.0], 0.5, 0.9, 'glass') for x in (-22, 4, 38)],
    cyl([-4.0, -17.6, -2.5], 3.6, 3.8, '1', rot=[0, 0, 90], round=0.8),
    *[tor([x, -17.6, -2.5], 3.6, 0.35, '3', rot=[0, 0, 90]) for x in (-6.6, -1.4)],
])
put('body-table-long', '长餐桌（三格，沿 x）：长木桌、六条腿，桌上一条桌旗、盘子、杯子、两支蜡烛、一只烤鸡。1 木 2 桌旗 3 铜', [
    box([0, -12.0, 0], [L3, 0.7, 10.0], '1', round=0.3),
    *[box([x, -7.5, z], [0.9, 4.2, 0.9], '1') for x in (-L3 + 3, 0, L3 - 3) for z in (-8.2, 8.2)],
    box([0, -12.8, 0], [L3 - 2, 0.12, 3.0], '2'),
    *[cyl([x, -12.9, z], 2.2, 0.15, 'cloth-white') for x in (-38, -22, -6, 10, 26, 40) for z in (-6.0, 6.0)],
    *[cyl([x + 3, -13.8, z], 0.9, 1.0, '3') for x in (-38, -6, 26) for z in (-6.0, 6.0)],
    *[cyl([x, -14.6, 0], 0.6, 1.6, 'cloth-white') for x in (-16, 18)],
    *[ell([x, -16.9, 0], [0.45, 0.8, 0.45], 'glow-amber') for x in (-16, 18)],
    ell([2.0, -14.4, 0], [4.0, 2.2, 3.0], 'brick'),
    cyl([2.0, -13.0, 0], 4.6, 0.2, '3'),
])
put('body-fountain', '喷泉（两格见方）：八角石池、一圈池沿、水面、中间石柱托两层水盘，水往下淌。1 石 2 水 3 铜', [
    cyl([0, -5.5, 0], 2 * C - 4.0, 2.5, '1', round=0.8),
    {'op': 'sub', 'cylinder': [0, -7.0, 0], 'r': 2 * C - 7.0, 'h': 2.5},
    cyl([0, -5.2, 0], 2 * C - 6.8, 0.3, '2'),
    paint(cyl([0, -5.6, 0], 2 * C - 3.6, 2.6, pattern={'type': 'cols', 'p': 5.0, 'w': 0.4}), ['1']),
    cyl([0, -12.0, 0], 2.6, 8.0, '1'),
    cyl([0, -18.5, 0], 11.0, 1.2, '1', round=0.5),
    cyl([0, -19.5, 0], 9.6, 0.3, '2'),
    cyl([0, -23.0, 0], 1.6, 3.5, '1'),
    cyl([0, -27.0, 0], 5.6, 0.9, '1', round=0.4),
    cyl([0, -27.8, 0], 4.6, 0.25, '2'),
    ell([0, -30.5, 0], [1.0, 2.4, 1.0], '2'),
    tor([0, -18.6, 0], 11.0, 0.5, '2'),
    *[ell([x, -5.8, z], [1.6, 0.4, 1.6], 'cloth-white') for x, z in ((10.5, 0), (0, 10.5), (7.4, 7.4))],
    # 池水定成中间一级（不吃上层水盘的影子，免得池里一团黑），几道亮波纹
    paint(cyl([0, -5.2, 0], 2 * C - 6.6, 0.6), ['2'], 0, tone=2),
    paint(cyl([0, -19.5, 0], 9.8, 0.6), ['2'], 0, tone=2),
    paint(cyl([0, -27.8, 0], 4.8, 0.5), ['2'], 0, tone=3),
    *[paint(box([x, -5.2, z], [rx, 0.6, 0.45]), ['2'], 0, tone=3) for x, z, rx in ((-16, 6, 3.0), (14, -10, 3.5), (-8, -18, 2.5), (6, 18, 2.8), (19, 9, 2.0))],
])
put('body-oak', '大树（两格见方）：粗树干、露在地上的树根、一大团圆树冠，冠里几团深浅。1 树干 2 叶', [
    cap([0, G, 0], [1.0, -24.0, 0.6], [4.6, 2.8], '1'),
    *[cap([0, -4.0, 0], [x, G + 0.4, z], 1.3, '1') for x, z in ((9, 3), (-7, 6), (2, -9), (-8, -4))],
    sph([0, -40.0, 0], 18.0, '2'),
    sph([-15.0, -33.0, 6.0], 12.0, '2', blend=3.0),
    sph([14.0, -34.0, 5.0], 12.5, '2', blend=3.0),
    sph([2.0, -32.0, 14.0], 11.0, '2', blend=3.0),
    sph([-4.0, -52.0, -2.0], 10.0, '2', blend=3.0),
    paint(sph([-6.0, -47.0, 10.0], 7.0), ['2'], 1),
    paint(sph([10.0, -40.0, 12.0], 6.0), ['2'], 1),
    paint(sph([-15.0, -28.0, 12.0], 5.0), ['2'], -1),
    paint(sph([4.0, -27.0, 16.0], 5.0), ['2'], -1),
])

# ------------------------------------------------------------------ 光圈（#530，傍晚和夜里贴在地上）
# 平贴在地面上的两级亮斑（外圈暗一级），不做渐变；网页在地面之上、物件之下加亮叠一层。1 光


def _glow(shape, tone):
    return paint(shape, ['1'], 0, tone=tone)


for name, cells in (('s', 1.2), ('m', 1.8), ('l', 2.4)):
    r = cells * 2 * C
    put(f'fx-light-pool-{name}', f'地上的光圈：半径 {cells} 格的圆，外圈暗一级。1 光', [
        cyl([0, G - 0.06, 0], r, 0.05, '1'),
        _glow(cyl([0, G - 0.06, 0], r + 0.2, 0.08), 2),
        _glow(cyl([0, G - 0.06, 0], r * 0.62, 0.1), 3),
    ])
for name, (w, d) in (('window', (6.0, 7.0)), ('door', (7.5, 11.0))):
    spot = [
        box([0, G - 0.06, -C + d], [w, 0.05, d], '1'),
        _glow(box([0, G - 0.06, -C + d], [w + 0.2, 0.08, d + 0.2]), 2),
        _glow(box([0, G - 0.06, -C + d * 0.7], [w * 0.6, 0.1, d * 0.7]), 3),
    ]
    what = '亮窗' if name == 'window' else '开着的门'
    put(f'fx-light-{name}-n', f'{what}照到地上的一块亮斑：从这格北边往里铺，外圈暗一级。1 光', spot)
    put(f'fx-light-{name}-w', f'{what}照到地上的一块亮斑：从这格西边往里铺，外圈暗一级。1 光', swap(spot))

# ------------------------------------------------------------------ 散布小物（#531，平贴或矮于 4 单位，不占格不挡路）
# 每种两款（-2 换一套位置）。一件放在格心，网页按 seed 撒、再挪格内偏移。1 主料 2 副料


def _spots(seed, n, r=11.0):
    """一格里挑 n 个不太挤的点（固定种子，出图稳定）。"""
    import random
    rnd = random.Random(seed)
    out = []
    while len(out) < n:
        x, z = rnd.uniform(-r, r), rnd.uniform(-r, r)
        if all((x - a) ** 2 + (z - b) ** 2 > 16 for a, b, _ in out):
            out.append((x, z, rnd.random()))
    return out


def _deco(kind, seed):
    S = []
    if kind == 'grass':
        for x, z, k in _spots(seed, 4):
            for dx, dz, h in ((0, 0, 2.4), (0.9, 0.4, 1.8), (-0.8, 0.5, 1.6)):
                S.append(cap([x + dx, G, z + dz], [x + dx * 1.8, G - h - k, z + dz * 1.4], 0.35, '1'))
    elif kind.startswith('flower'):
        for x, z, k in _spots(seed, 4):
            S.append(ell([x, G - 0.4, z], [1.6, 0.5, 1.2], 'meadow'))
            for dx, dz in ((0, 0), (1.2, 0.6), (-1.0, 0.8)):
                S.append(cap([x + dx, G, z + dz], [x + dx, G - 2.0 - k, z + dz], 0.18, 'meadow'))
                S.append(sph([x + dx, G - 2.4 - k, z + dz], 0.75, '1'))
    elif kind == 'pebbles':
        for x, z, k in _spots(seed, 3 + seed % 3):
            S.append(ell([x, G - 0.3, z], [0.9 + k * 1.2, 0.5, 0.7 + k * 0.7], '1', rot=[0, k * 90, 0]))
    elif kind == 'leaves':
        for x, z, k in _spots(seed, 7, 12.0):
            S.append(ell([x, G - 0.15, z], [1.3, 0.12, 0.6], '1' if k < 0.6 else '2', rot=[0, k * 180, 0]))
    elif kind == 'mushroom':
        for x, z, k in _spots(seed, 3, 9.0):
            S.append(cyl([x, G - 1.0, z], 0.4, 1.0, 'felt-cream'))
            S.append(ell([x, G - 2.1, z], [1.3 + k * 0.4, 0.6, 1.3 + k * 0.4], '1'))
            S.append(paint(sph([x + 0.4, G - 2.6, z + 0.5], 0.3), ['1'], 0, mat='cloth-white'))
    elif kind == 'straw':
        for x, z, k in _spots(seed, 8, 12.0):
            S.append(cap([x - 1.6, G - 0.15, z - k], [x + 1.6, G - 0.15, z + k], 0.16, '1'))
    elif kind == 'moss':
        for x, z, k in _spots(seed, 3, 9.0):
            S.append(ell([x, G - 0.1, z], [1.6 + k, 0.12, 0.9 + k * 0.5], '1', rot=[0, k * 120, 0]))
            S.append(paint(ell([x, G - 0.2, z], [3.0 + k, 0.3, 2.0 + k]), ['1'], -1))
            S.append(paint(ell([x - 0.5, G - 0.2, z], [0.7, 0.3, 0.4]), ['1'], 0))
    elif kind == 'puddle':
        x, z, k = _spots(seed, 1, 5.0)[0]
        S.append(ell([x, G - 0.1, z], [5.0 + k * 2, 0.15, 3.2], '1', rot=[0, k * 60, 0]))
        S.append(paint(ell([x - 1.6, G - 0.3, z - 1.0], [1.6, 0.3, 0.5]), ['1'], 2))
    elif kind == 'ruts':
        off = 0.0 if seed % 2 else 3.0
        for zz in (-4.5 + off, 4.5 + off):
            S.append(box([0, G - 0.08, zz], [C - 1.0, 0.1, 0.9], '1'))
    elif kind == 'tracks':
        for i, (x, z, k) in enumerate(_spots(seed, 5, 10.0)):
            for a in (-35, 0, 35):
                S.append(cap([x, G - 0.1, z], [x + 1.2, G - 0.1, z], 0.16, '1', rot=[0, a + k * 40, 0]))
    return S


DECO = {
    'grass': ('草簇', 'meadow', None), 'flower-yellow': ('黄花', 'knit-mustard', None), 'flower-pink': ('粉花', 'knit-rose', None),
    'flower-white': ('白花', 'cloth-white', None), 'pebbles': ('石子', 'stone', None), 'leaves': ('落叶', 'knit-mustard', 'brick'),
    'mushroom': ('蘑菇', 'signal-red', None), 'straw': ('碎稻草', 'knit-mustard', None), 'moss': ('石缝苔', 'meadow', None),
    'puddle': ('水洼', 'water', None), 'ruts': ('车辙', 'earth', None), 'tracks': ('鸡爪印', 'earth', None),
}
for kind, (nm, _, _) in DECO.items():
    for v, seed in (('', 1), ('-2', 2)) + ((('-3', 3), ('-4', 4)) if kind == 'pebbles' else ()):
        put(f'base-deco-{kind}{v}', f'散布小物：{nm}（第 {seed} 款，平贴，不挡路）。1 主料 2 副料', _deco(kind, seed * 31 + len(kind)))

# ------------------------------------------------------------------ 生活小物（#531）
put('body-flowerpot', '花盆：陶盆里一丛花。1 陶 2 叶 3 花', [
    cyl([0, -5.5, 0], 3.2, 2.5, '1', round=0.4),
    cyl([0, -8.2, 0], 3.6, 0.4, '1', round=0.2),
    ell([0, -9.6, 0], [3.4, 2.0, 3.4], '2'),
    *[sph([x, -11.2, z], 0.9, '3') for x, z in ((-1.5, 1.0), (1.4, 0.6), (0.2, -1.4), (1.8, 2.0))],
])
put('body-bucket', '水桶：木桶身、两道铁箍、提梁，里面有水。1 木 2 水 3 铁', [
    cyl([0, -6.0, 0], 3.4, 3.0, '1', round=0.3),
    {'op': 'sub', 'cylinder': [0, -8.5, 0], 'r': 2.8, 'h': 1.2},
    cyl([0, -7.6, 0], 2.9, 0.2, '2'),
    *[tor([0, y, 0], 3.4, 0.3, '3') for y in (-4.4, -7.8)],
    tor([0, -9.2, 0], 3.2, 0.25, '3', rot=[90, 0, 0]),
])
put('body-broom', '扫帚：靠在墙边，竹柄、一把扎好的草。1 柄 2 草', [
    cap([-1.0, G - 3.0, -6.0], [1.5, -20.0, -11.0], 0.45, '1'),
    ell([-1.4, -5.0, -5.4], [2.2, 3.0, 1.2], '2', rot=[-15, 0, 10]),
    tor([-1.2, -7.6, -6.0], 1.1, 0.3, '1', rot=[75, 0, 0]),
])
put('body-sacks', '麻袋堆：三只鼓鼓的麻袋。1 麻袋 2 扎绳', [
    ell([-3.0, -6.2, 1.0], [4.2, 3.4, 3.4], '1'),
    ell([3.6, -5.8, -1.0], [3.8, 3.0, 3.2], '1'),
    ell([0.4, -11.0, 0], [3.6, 2.8, 3.0], '1'),
    *[cyl([x, y, z], 1.0, 0.5, '2') for x, y, z in ((-3.0, -9.6, 1.0), (3.6, -8.8, -1.0), (0.4, -13.8, 0))],
])
put('body-basket', '果篮：编篮装满苹果。1 篮 2 果', [
    cyl([0, -5.2, 0], 4.0, 2.2, '1', round=0.8),
    paint(cyl([0, -5.2, 0], 4.2, 2.4, pattern={'type': 'cols', 'p': 1.2, 'w': 0.4}), ['1']),
    *[sph([x, -7.8, z], 1.2, '2') for x, z in ((-1.6, 0), (1.4, 0.8), (0, -1.6), (0.4, 1.8), (-1.8, 1.8))],
    tor([0, -8.0, 0], 3.6, 0.3, '1', rot=[90, 0, 0]),
])
put('body-candlestand', '落地烛台：铁杆三脚，顶上一支蜡烛。1 铁 2 蜡', [
    *[cap([0, -5.0, 0], [x, G, z], 0.35, '1') for x, z in ((2.2, 0), (-1.1, 1.9), (-1.1, -1.9))],
    cap([0, -5.0, 0], [0, -17.0, 0], 0.4, '1'),
    cyl([0, -17.2, 0], 1.6, 0.3, '1'),
    cyl([0, -18.6, 0], 0.7, 1.2, '2'),
    ell([0, -20.6, 0], [0.45, 0.9, 0.45], 'glow-amber'),
])
put('body-fireplace', '壁炉（靠 -z）：石砌炉膛、炉台、炉火、上面的烟道。1 石 2 火 3 木', [
    box([0, -10.0, -10.0], [11.0, 7.0, 4.0], '1', round=0.4),
    paint(box([0, -10.0, -10.0], [11.2, 7.2, 4.2], pattern={'type': 'bricks', 'p': 1.8, 'w': 0.3, 'L': 4.0}), ['1']),
    {'op': 'sub', 'box': [0, -7.0, -7.0], 'size': [6.0, 4.5, 3.0]},
    box([0, -17.4, -9.0], [12.0, 0.6, 5.0], '3'),
    box([0, -26.0, -11.5], [6.0, 8.0, 2.5], '1'),
    *[cyl([x, -4.0, -8.0], 0.7, 4.0, '3', rot=[0, 0, 90]) for x in (-1.5,)],
    ell([0, -6.0, -8.0], [3.8, 2.6, 1.8], 'glow-red'),
    ell([0, -6.5, -7.6], [2.2, 2.0, 1.2], '2'),
])
put('body-plant', '盆栽：大陶盆里一棵阔叶植物。1 陶 2 叶', [
    cyl([0, -6.0, 0], 3.8, 3.0, '1', round=0.4),
    cap([0, -8.0, 0], [0.3, -15.0, 0.2], 0.4, 'wood'),
    *[ell([x, y, z], [3.0, 1.0, 1.6], '2', rot=[0, a, b]) for x, y, z, a, b in (
        (-2.8, -14.0, 0, 0, 25), (2.8, -15.0, 0.5, 0, -25), (0, -17.5, -1.5, 90, 20), (0.4, -16.0, 2.6, 90, -25), (0, -19.0, 0, 30, 0))],
])
put('body-cat', '猫：蹲坐着，尾巴卷在脚边。1 毛 2 眼', [
    ell([0, -6.0, 0], [2.4, 3.0, 2.0], '1'),
    sph([0.3, -10.2, 0.9], 2.0, '1'),
    *[{'octa': [x, -12.2, 0.8], 'r': 0.8, 'tall': 1.4, 'mat': '1'} for x in (-0.9, 1.5)],
    *[sph([x, -10.4, 2.6], 0.32, '2') for x in (-0.4, 1.0)],
    cap([1.8, G - 0.6, -1.0], [3.4, G - 0.6, 2.0], 0.6, '1'),
])
put('body-chicken', '鸡：圆身子、红冠、黄嘴。1 羽 2 冠 3 嘴', [
    ell([0, -6.0, 0], [2.6, 2.0, 1.8], '1'),
    sph([2.2, -8.6, 0], 1.3, '1'),
    ell([-2.4, -7.6, 0], [0.9, 1.6, 1.0], '1', rot=[0, 0, 30]),
    ell([2.4, -10.0, 0], [0.7, 0.6, 0.3], '2'),
    ell([3.4, -8.6, 0], [0.6, 0.3, 0.35], '3'),
    *[cap([x, -4.4, z], [x, G, z], 0.2, '3') for x, z in ((0.4, -0.7), (0.4, 0.7))],
])
put('body-clothesline', '晾衣绳（两格，沿 x）：两根木杆、一条绳，绳上搭着衣服和布。1 木 2 衣 3 布', [
    *[cap([x, G, 0], [x, -22.0, 0], 0.5, '1') for x in (-27.0, 27.0)],
    cap([-27.0, -21.0, 0], [27.0, -21.0, 0], 0.18, 'cloth-white'),
    *[box([x, -17.0 + abs(x) * 0.04, 0], [w, h, 0.25], c, rot=[0, 0, 0]) for x, w, h, c in (
        (-16.0, 3.4, 4.0, '2'), (-6.0, 3.0, 5.0, '3'), (4.0, 3.6, 3.6, 'cloth-white'), (15.0, 3.0, 4.4, '2'))],
])
put('body-bunting', '街上的彩旗（两格，沿 x，挂在高处）：两根细杆、一串三角小旗。1 杆 2 旗 3 旗', [
    *[cap([x, G, 0], [x, -38.0, 0], 0.35, '1') for x in (-27.0, 27.0)],
    cap([-27.0, -37.0, 0], [27.0, -37.0, 0], 0.15, '1'),
    *[{'octa': [x, -34.5 + (x / 27.0) ** 2 * 1.5, 0], 'r': 1.3, 'tall': 1.8, 'mat': '2' if k % 2 else '3'}
      for k, x in enumerate(range(-24, 25, 4))],
])
put('body-sign-n', '店招：北墙上一根铁杆挑出一块木牌（不写字，画一个图形）。1 铁 2 木 3 图形', [
    cap([0, WY - 3.0, FACE], [0, WY - 3.0, FACE + 6.0], 0.3, '1'),
    *[cap([0, WY - 3.0, FACE + d], [0, WY - 0.6, FACE + d], 0.12, '1') for d in (2.2, 5.6)],
    box([0, WY + 2.2, FACE + 3.9], [0.35, 2.6, 2.8], '2', round=0.3),
    paint(sph([0.4, WY + 2.2, FACE + 3.9], 1.3), ['2'], 0, mat='3'),
])
put('body-awning-n', '遮阳篷：北墙门窗上方伸出一片条纹布篷，两根斜撑。1 布 2 白条 3 铁', [
    box([0, WY - 6.0, FACE + 4.0], [12.0, 0.35, 4.4], '1', rot=[24, 0, 0]),
    *[paint(box([x, WY - 6.0, FACE + 4.0], [1.5, 0.5, 4.6], rot=[24, 0, 0]), ['1'], 0, mat='2') for x in range(-9, 12, 6)],
    *[cap([x, WY - 1.0, FACE], [x, WY - 4.4, FACE + 7.4], 0.25, '3') for x in (-10.0, 10.0)],
])
for nm in ('sign', 'awning'):
    p = parts[f'body-{nm}-n']
    put(f'body-{nm}-w', p['note'].replace('北墙', '西墙'), swap(p['shapes']))

# ------------------------------------------------------------------ 更多树（#531）
put('body-tree-2', '树（第 2 款）：歪一点的树干、两团扁圆树冠。1 树干 2 叶', [
    cap([0, G, 0], [-1.2, -15.0, 0.4], [2.0, 1.2], '1'),
    cap([-1.0, -13.0, 0.3], [3.0, -17.0, 0], 0.8, '1'),
    ell([-2.0, -21.0, 0], [7.5, 5.5, 7.0], '2'),
    ell([4.0, -19.0, 1.0], [5.5, 4.5, 5.0], '2', blend=2.0),
    paint(sph([-3.0, -24.0, 3.0], 3.5), ['2'], 1),
])
put('body-tree-3', '树（第 3 款）：高瘦的树干、一团长圆树冠。1 树干 2 叶', [
    cap([0, G, 0], [0.2, -18.0, 0], [1.6, 1.0], '1'),
    ell([0, -25.0, 0], [5.5, 8.5, 5.5], '2'),
    ell([-2.0, -19.0, 2.0], [4.0, 3.5, 4.0], '2', blend=2.0),
    paint(sph([-2.0, -28.0, 2.5], 3.0), ['2'], 1),
])
put('body-pine-2', '松树（第 2 款）：四层、更瘦更高。1 树干 2 叶', [
    cyl([0, -5.5, 0], 1.2, 2.5, '1'),
    *[ell([0, y, 0], [r, h, r], '2') for y, r, h in ((-10.5, 6.0, 3.2), (-15.5, 5.0, 3.2), (-20.5, 4.0, 3.0), (-25.0, 2.8, 2.8))],
    *[paint(ell([-1.6, y - 1.2, 1.6], [r * 0.6, 1.2, r * 0.6]), ['2'], 1) for y, r in ((-10.5, 6.0), (-15.5, 5.0), (-20.5, 4.0))],
])
put('body-tree-bloom', '开花的树：树干、三团树冠，冠上点点粉花。1 树干 2 叶 3 花', [
    *parts['body-tree']['shapes'],
    *[paint(sph([x, y, z], 1.2), ['2'], 0, mat='3') for x, y, z in (
        (-4, -26, 5), (2, -27, 6), (5, -22, 6), (-7, -20, 5), (0, -23, 7.5), (-2, -29, 3), (6, -25, 3), (-6, -24, 2))],
])

# ------------------------------------------------------------------ 铺面（#531，九宫格）
# 地毯按九宫格拼：-nw/-n/-ne/-w/-c/-e/-sw/-s/-se，一格一张，外边上有一道镶边。门垫是单张。1 毯面 2 镶边


def _rug(pos):
    S = [box([0, G - 0.12, 0], [C, 0.1, C], '1')]
    e = 2.0
    if 'n' in pos:
        S.append(box([0, G - 0.15, -C + e], [C, 0.12, 1.2], '2'))
    if 's' in pos:
        S.append(box([0, G - 0.15, C - e], [C, 0.12, 1.2], '2'))
    if 'w' in pos:
        S.append(box([-C + e, G - 0.15, 0], [1.2, 0.12, C], '2'))
    if 'e' in pos:
        S.append(box([C - e, G - 0.15, 0], [1.2, 0.12, C], '2'))
    S.append(paint(box([0, G - 0.15, 0], [C, 0.2, C], pattern={'type': 'rows', 'p': 6.0, 'w': 0.6}), ['1'], 1))
    return S


for pos in ('nw', 'n', 'ne', 'w', 'c', 'e', 'sw', 's', 'se'):
    put(f'base-rug-{pos}', f'地毯九宫格的 {pos} 块（外边镶一道边）。1 毯面 2 镶边', _rug(pos))
put('base-mat-door', '门垫：门口一块粗麻垫。1 麻', [
    box([0, G - 0.15, 0], [9.0, 0.2, 6.0], '1', round=0.2),
    paint(box([0, G - 0.2, 0], [9.2, 0.3, 6.2], pattern={'type': 'cols', 'p': 1.0, 'w': 0.4}), ['1'], 1),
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


def _reach(shapes):
    """不带旋转的形体在 x、z 上伸到多远（估个大概，用来夹住放大倍数、算靠墙挪多少）。"""
    xs, zs = [0.0], [0.0]
    for t in shapes:
        if t.get('op') in ('sub', 'paint') or 'rot' in t:
            continue
        for key, half in (('box', lambda t: (t['size'][0], t['size'][2])), ('cylinder', lambda t: (t['r'], t['r'])),
                          ('sphere', lambda t: (t['r'], t['r'])), ('ellipsoid', lambda t: (t['r'][0], t['r'][2])),
                          ('torus', lambda t: (t['R'] + t['r'], t['R'] + t['r'])), ('octa', lambda t: (t['r'], t['r']))):
            if key in t:
                hx, hz = half(t)
                xs += [abs(t[key][0]) + hx]
                zs += [t[key][2] - hz, t[key][2] + hz]
        if 'capsule' in t:
            r = t['r'][0] if isinstance(t['r'], list) else t['r']
            for q in t['capsule']:
                xs.append(abs(q[0]) + r)
                zs += [q[2] - r, q[2] + r]
    return max(xs), min(zs), max(zs)


def grow(shapes, k, kh, lim=C - 2.0):
    """家具放大（#529）：占地放大 k 倍、高度 kh 倍（从地面量），按格子夹住不出格。转过的形体大小按 k 等比放。"""
    rx, z0, z1 = _reach(shapes)
    k = min(k, lim / max(rx, -z0, z1))
    out = []
    for t in json.loads(json.dumps(shapes)):
        turned = 'rot' in t
        for key in ('box', 'sphere', 'ellipsoid', 'cylinder', 'torus', 'octa'):
            if key in t:
                c = t[key]
                t[key] = [c[0] * k, G + (c[1] - G) * kh, c[2] * k]
        if 'capsule' in t:
            t['capsule'] = [[q[0] * k, G + (q[1] - G) * kh, q[2] * k] for q in t['capsule']]
            t['r'] = [t['r'][0] * k, t['r'][1]] if isinstance(t['r'], list) else t['r'] * k
        if 'box' in t:
            t['size'] = [x * k for x in t['size']] if turned else [t['size'][0] * k, t['size'][1] * kh, t['size'][2] * k]
        if 'cylinder' in t:
            t['r'] *= k
            t['h'] *= k if turned else kh
        if 'sphere' in t:
            r = t.pop('r')
            c = t.pop('sphere')
            t['ellipsoid'], t['r'] = c, [r * k, r * kh, r * k]
        elif 'ellipsoid' in t:
            t['r'] = [x * k for x in t['r']] if turned else [t['r'][0] * k, t['r'][1] * kh, t['r'][2] * k]
        if 'torus' in t:
            t['R'] *= k
        if 'octa' in t:
            t['r'] *= k
        out.append(t)
    return out, k


# 家具放大（#529，方案第 5 节）：单格家具占格 55–75%，小件 30–40%，高度最多放大一成多。按格子夹住，不出格。
GROW = {
    'body-table': (1.375, 1.05), 'body-stool': (1.5, 1.2), 'body-barrel': (1.4, 1.2), 'body-crate': (1.35, 1.15),
    'body-chest': (1.38, 1.05), 'body-keg': (1.3, 1.3), 'body-anvil': (1.3, 1.05), 'body-forge': (1.2, 1.05),
    'body-altar': (1.25, 1.0), 'body-shelf': (1.15, 1.0), 'body-well': (1.45, 1.05), 'body-flowerbed': (1.2, 1.0),
    'body-rocks': (1.3, 1.1), 'body-logs': (1.4, 1.1), 'body-cart': (1.25, 1.05),
    'body-flowerpot': (1.3, 1.2), 'body-bucket': (1.3, 1.2), 'body-sacks': (1.3, 1.15), 'body-basket': (1.3, 1.2),
    'body-plant': (1.4, 1.25), 'body-cat': (1.35, 1.35), 'body-chicken': (1.35, 1.35),
}
grown = {}
for name, (k, kh) in GROW.items():
    m = -_reach(parts[name]['shapes'])[1]
    parts[name]['shapes'], grown[name] = grow(parts[name]['shapes'], k, kh)
    grown[name] = (grown[name] - 1) * m
# 靠墙放的：整件挪到 -z 格边，背贴墙面（配方再转出 -n/-w/-s/-e 四个朝向）；放大后背往后伸了多少就少挪多少
for name, dz in {'body-keg': 10.0 - T, 'body-chest': 11.0 - T, 'body-forge': 3.8 - T, 'body-altar': 5.0 - T, 'body-shelf': 1.0 - T}.items():
    parts[name]['shapes'] = back(parts[name]['shapes'], dz - grown.get(name, 0.0))
    parts[name]['note'] = parts[name]['note'].replace('（靠 -z）', '') + '。背贴本格北墙（墙厚以内）'


# ------------------------------------------------------------------ 水和水岸（#532）
# 水是最低一级的地面：水面略低于地面，几道波纹（第 2 帧波纹挪开）。别的地面碰到水，在水那格叠土坎 fringe-bank。1 水


def _water(frame):
    sh = [box([0, G - 0.02, 0], [C + 0.6, 0.02, C + 0.6], '1'), paint(box([0, G - 0.02, 0], [C + 0.7, 0.1, C + 0.7]), ['1'], 0, tone=2)]
    d = 2.2 if frame else 0.0
    for x, z, rx in ((-8, -9, 4.0), (6, -2, 5.0), (-4, 6, 3.5), (9, 11, 3.0), (-12, 12, 2.5)):
        sh.append(paint(box([x + d, G - 0.02, z + d * 0.5], [rx, 0.2, 0.4]), ['1'], 0, tone=3))
    for x, z in ((-2, -12), (11, 4), (-10, 1)):
        sh.append(paint(box([x - d, G - 0.02, z], [1.4, 0.2, 0.35]), ['1'], 0, tone=4))
    return sh


for fr, suf in ((0, ''), (1, '-f2')):
    base = _water(fr)
    put(f'base-floor-water{suf}', '水：比地面低一点的水面，几道亮的波纹（-f2 是第 2 帧，波纹挪开）。1 水', base)
    put(f'base-floor-water-2{suf}', '水第 2 款（左右翻）', flip(base, 0))
    put(f'base-floor-water-3{suf}', '水第 3 款（前后翻）', flip(base, 2))


def _bank(seed):
    # 岸在 -z 边：一道比水面高的土坎，坎顶一排草，坎脚几块石头
    rnd = _r.Random(seed)
    out = [box([0, G - 0.4, -C + 2.4], [C + 0.6, 1.2, 3.0], '1', round=0.5)]
    x = -C - 0.5
    while x < C + 0.5:
        r = rnd.uniform(2.0, 3.4)
        out.append(ell([x + r * 0.6, G - 0.4, -C + 4.6], [r, 1.2, rnd.uniform(1.6, 2.8)], '1'))
        x += r * 1.3
    out.append(box([0, G - 1.7, -C + 1.2], [C + 0.6, 0.3, 1.8], '2'))
    for _ in range(7):
        xx, zz = rnd.uniform(-C + 1, C - 1), rnd.uniform(-C + 0.6, -C + 3.4)
        out.append(cap([xx, G - 1.6, zz], [xx + rnd.uniform(-0.6, 0.6), G - 3.6, zz + 0.4], 0.35, '2'))
    out += [ell([rnd.uniform(-C + 2, C - 2), G + 0.2, rnd.uniform(-C + 6.6, -C + 7.6)], [1.3, 0.6, 1.0], 'stone') for _ in range(3)]
    return out


for d in 'nswe':
    for v, seed in (('', 1), ('-2', 2)):
        put(f'base-fringe-bank-{d}{v}', f'水岸的土坎（岸在 {d} 边，第 {seed} 款），叠在水那格。1 土 2 草', _turn(_bank(seed * 10 + 'nswe'.index(d)), d))
for d in ('nw', 'ne', 'sw', 'se'):
    put(f'base-fringe-bank-{d}', f'水岸土坎的外角（只有 {d} 斜对角是岸时用）。1 土 2 草', _turn_corner([
        ell([-C + 0.5, G - 0.4, -C + 0.5], [6.0, 1.2, 6.0], '1'),
        ell([-C + 0.5, G - 1.5, -C + 0.5], [4.0, 0.4, 4.0], '2'),
        cap([-C + 2.0, G - 1.6, -C + 2.0], [-C + 2.3, G - 3.4, -C + 2.0], 0.35, '2')], d))

# ------------------------------------------------------------------ 动效的第 2 帧（#532）
# 同一件东西多出一张 -f2，网页两张来回换（几百毫秒一换，每件按格子散列错开相位）。


def _nudge(shapes, test, dx=0.0, dy=0.0, dz=0.0, scale=None):
    out = []
    for t in json.loads(json.dumps(shapes)):
        if test(t):
            for key in ('box', 'sphere', 'ellipsoid', 'cylinder', 'octa', 'torus'):
                if key in t:
                    t[key] = [t[key][0] + dx, t[key][1] + dy, t[key][2] + dz]
            if 'capsule' in t:
                t['capsule'] = [[q[0] + dx, q[1] + dy, q[2] + dz] for q in t['capsule']]
            if scale:
                if 'r' in t:
                    t['r'] = [x * s for x, s in zip(t['r'], scale)] if isinstance(t['r'], list) else t['r'] * scale[0]
                if 'size' in t:
                    t['size'] = [x * s for x, s in zip(t['size'], scale)]
        out.append(t)
    return out


def _mat(*names):
    return lambda t: t.get('mat') in names


# 树冠：叶子那一团往 +x 挪一点
for name in ('body-tree', 'body-tree-2', 'body-tree-3', 'body-tree-bloom', 'body-pine', 'body-pine-2', 'body-bush', 'body-oak'):
    leaf = '1' if name == 'body-bush' else '2'
    put(f'{name}-f2', parts[name]['note'].split('：')[0] + '（动效第 2 帧：树冠被风吹偏一点）',
        _nudge(parts[name]['shapes'], lambda t, m=leaf: t.get('mat') == m or (t.get('op') == 'paint' and m in t.get('on', [])), dx=0.7, dz=-0.3))
# 灯火、炉火：火苗缩一点、往上窜一点
put('body-lamp-f2', '路灯（动效第 2 帧：灯笼上半暗一档，像火苗晃了一下）',
    parts['body-lamp']['shapes'] + [paint(box([0, -28.6, 0], [2.5, 1.6, 2.5]), ['2'], -2)])
for name, fire in (('body-forge', ('glow-red', 'glow-amber')), ('body-fireplace', ('glow-red', '2')), ('body-torch-n', ('glow-amber',)),
                   ('body-torch-w', ('glow-amber',)), ('body-candlestand', ('glow-amber',))):
    moved = _nudge(parts[name]['shapes'], _mat(*fire), dy=-0.6, scale=[0.8, 1.4, 0.8])
    flare = [paint({k: v for k, v in t.items() if k != 'mat'}, [t['mat']], 1) for t in moved if t.get('mat') in fire[:1]]
    put(f'{name}-f2', parts[name]['note'].split('：')[0] + '（动效第 2 帧：火苗往上窜、亮一档）', moved + flare)
# 晾的衣服、彩旗：往 +x 飘一点
put('body-clothesline-f2', '晾衣绳（动效第 2 帧：衣服被风吹偏）',
    _nudge(parts['body-clothesline']['shapes'], lambda t: 'box' in t, dx=0.8, dz=0.6))
put('body-bunting-f2', '跨街彩旗（动效第 2 帧：小旗被风吹偏）',
    _nudge(parts['body-bunting']['shapes'], lambda t: 'octa' in t, dx=0.5, dz=0.8))

# 烟：四帧，一串烟团往上飘、变大变淡。原点是烟囱口，网页按素材目录里物件的 smoke 偏移贴。1 烟
for k in range(4):
    puffs = []
    for i in range(3):
        t = (k + i * 4) / 12.0
        cx, cy, cz, r = 5.0 * t + 0.8 * i, -2.0 - t * 30.0, -2.0 * t, 2.0 + t * 4.0
        puffs += [sph([cx, cy, cz], r, '1'), sph([cx + r * 0.6, cy + r * 0.3, cz], r * 0.7, '1'), sph([cx - r * 0.5, cy + r * 0.4, cz + 0.3], r * 0.6, '1')]
        puffs.append(paint(box([cx, cy + r * 0.9, cz], [r * 2, r * 0.9, r * 2]), ['1'], -1))
    put(f'fx-smoke-{k + 1}', f'烟（第 {k + 1} 帧）：三团烟往上飘、越往上越大。1 烟', puffs)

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

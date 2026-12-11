# -*- coding: utf-8 -*-
"""小人模板最小样例：一个 18 格底身（待机、攻击两帧）+ 两套换装。
姿势只在 POSES 里画一次（头和身子的位置、四肢、握武器的点）；每个角色只给色板和几块小字符格
（发型、上衣、背后的东西、武器）。加一个姿势，所有角色都多一帧。
用法：python3 template.py → base_*.png、swordsman_*.png、mage_*.png、demo.png（8 倍）。"""
import colorsys
from PIL import Image, ImageDraw

K = (31, 25, 25)
W_, H_ = 30, 18          # 画布（不含描边）；脚在最后一行


def hsv(h, s, v):
    return tuple(round(c * 255) for c in colorsys.hsv_to_rgb(h / 360, s / 100, v / 100))


COMMON = {
    'K': K,
    'S': hsv(20, 16, 96), 's': hsv(16, 26, 88), 't': hsv(8, 36, 70),   # 皮肤：亮、暗、下巴下的影
    'Z': (255, 255, 255),
    'W': hsv(200, 4, 94), 'w': hsv(212, 10, 76),                      # 刃
    'Y': hsv(45, 60, 90), 'y': hsv(30, 62, 68),                       # 金
    'O': hsv(26, 50, 66), 'o': hsv(10, 52, 44),                       # 木、皮
    '*': (255, 255, 255), '+': (255, 240, 170),                       # 特效（不描边）
}
FX = '*+'

# ───────── 底身：头（8 行 + 脖子影 1 行，11 宽）─────────
HEAD = [
    "...SSSSS...",
    ".SSSSSSSSS.",
    "SSSSSSSSSSS",
    "SSSSSSSSSSS",
    "SSSSSSSSSSS",
    "SESSEESSSSS",      # 眼睛上排：远眼 1 格，近眼 2 格，隔 2 格
    "SeSSeZSSSs.",      # 眼睛下排 + 白高光
    ".sSSSSSss..",      # 下巴
    "...ttts....",      # 脖子影：深一级的皮肤色，把下巴和衣领分开
]
# ───────── 底身：躯干（5 行，槽位色：A 亮 a 中 b 暗，L l 腰带）─────────
TORSO = [
    ".baAAabb.",
    ".baAAabb.",
    ".lLLLLLl.",
    ".baAbAab.",
    "baAAbAaab",
]
# ───────── 姿势：头、躯干的位置，四肢（槽位色：1 2 袖，P p 裤，F f 鞋），握点 ─────────
# under 画在躯干后面（后臂、腿），over 画在躯干前面（前臂、手）。坐标是整张画布。
POSES = {
    'idle': dict(
        head=(9, 0), torso=(10, 9), torso_rows=5, grip=(9, 11), weapon='up',
        under={
            9:  "...................1",
            10: "...................2",
            11: "...................S",
            14: "............PpKPp",
            15: "............PpKPp",
            16: "...........FFfKFFf",
        },
        over={
            9:  "..........1",
            10: "..........2",
            11: ".........S",
        },
        skirt_at=(8, 14),
    ),
    'atk': dict(   # 头前移 2、下沉 1；躯干少露一行下摆；弓步；前臂平伸
        head=(7, 1), torso=(9, 10), torso_rows=5, grip=(6, 12), weapon='fwd',
        under={
            11: "...................1",
            12: "....................2",
            13: ".....................S",
            15: ".........PPpKKKKKpP",
            16: "........FFf.......fFF",
        },
        over={
            11: ".........1",
            12: "......S112",
        },
        skirt_at=(7, 15),
    ),
}


def blit(cv, grid, x0, y0, erase='_'):
    """把字符格贴到画布上：'.' 不动，'_' 擦成透明，'@' 是握点记号不画。"""
    for j, row in enumerate(grid):
        for i, ch in enumerate(row):
            x, y = x0 + i, y0 + j
            if ch in '.@' or not (0 <= x < W_ and 0 <= y < H_):
                continue
            cv[y][x] = None if ch == erase else ch


def anchor(grid):
    for j, row in enumerate(grid):
        if '@' in row:
            return row.index('@'), j
    return 0, 0


def compose(ch, pose):
    """按层叠：背后的东西 → 后臂和腿 → 躯干 → 上衣细节 → 下摆（袍子）→ 头 → 发型 → 武器 → 前臂。"""
    p = POSES[pose]
    cv = [[None] * W_ for _ in range(H_)]
    hx, hy = p['head']
    tx, ty = p['torso']
    blit(cv, ch.get('back', []), hx - 2, hy)
    for y, row in p['under'].items():
        blit(cv, [row], 0, y)
    blit(cv, TORSO[:p['torso_rows']], tx, ty)
    blit(cv, ch.get('top', [])[:p['torso_rows']], tx, ty)
    if ch.get('skirt'):
        sx, sy = p['skirt_at']
        rows = ch['skirt'] if pose == 'idle' else ch['skirt'][:1]
        blit(cv, rows, sx, sy)
    blit(cv, HEAD, hx, hy)
    blit(cv, ch.get('hair', []), hx - 2, hy)
    wp = ch.get('weapon', {}).get(p['weapon'])
    if wp:
        ax, ay = anchor(wp)
        blit(cv, wp, p['grip'][0] - ax, p['grip'][1] - ay)
    for y, row in p['over'].items():
        blit(cv, [row], 0, y)
    return cv


def render(ch, pose):
    pal = dict(COMMON, **ch['pal'])
    cv = compose(ch, pose)
    im = Image.new('RGBA', (W_ + 2, H_ + 1), (0, 0, 0, 0))
    solid = [[c is not None and c not in FX for c in r] for r in cv]
    for y in range(H_):
        for x in range(W_):
            if cv[y][x] is not None:
                im.putpixel((x + 1, y + 1), pal[cv[y][x]] + (255,))
    # 外描边：四邻一圈，脚底不描；特效不描
    bottom = max(y for y in range(H_) if any(solid[y]))
    for y in range(-1, bottom + 1):
        for x in range(-1, W_ + 1):
            if 0 <= x < W_ and 0 <= y < H_ and cv[y][x] is not None:
                continue
            if any(0 <= x + dx < W_ and 0 <= y + dy < H_ and solid[y + dy][x + dx]
                   for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                im.putpixel((x + 1, y + 1), K + (255,))
    return im.crop(im.getbbox())


# ───────── 底身自己（灰色槽位，给人看模板长什么样）─────────
GREY = {'A': hsv(220, 6, 74), 'a': hsv(225, 8, 60), 'b': hsv(235, 12, 46), 'L': hsv(230, 10, 50), 'l': hsv(240, 14, 38),
        '1': hsv(220, 6, 74), '2': hsv(225, 8, 60), 'P': hsv(225, 8, 60), 'p': hsv(235, 12, 46),
        'F': hsv(240, 14, 38), 'f': hsv(245, 16, 30), 'E': hsv(220, 30, 36), 'e': hsv(215, 20, 66)}
BASE = dict(pal=GREY)

# ───────── 换装一：剑士（红棕刺猬头 / 绿短袍、斜挎皮带 / 棕腰带金扣 / 灰裤棕靴 / 红围巾尾 / 剑）─────────
SWORDSMAN = dict(
    pal={
        'H': hsv(18, 56, 80), 'G': hsv(10, 60, 62), 'g': hsv(356, 56, 44), 'h': hsv(336, 44, 32),
        'E': hsv(150, 60, 34), 'e': hsv(140, 40, 70),
        'A': hsv(120, 34, 66), 'a': hsv(140, 40, 50), 'b': hsv(170, 44, 34),
        '1': hsv(120, 34, 66), '2': hsv(140, 40, 50),
        'L': hsv(26, 50, 66), 'l': hsv(10, 52, 44),
        'P': hsv(225, 16, 52), 'p': hsv(245, 22, 34),
        'F': hsv(26, 50, 66), 'f': hsv(10, 52, 44),
        'R': hsv(358, 58, 78), 'r': hsv(345, 66, 52),
    },
    hair=[
        "....._H_HH_g...",
        "...HHHHHHHGGg..",
        "..HHHHGHHGGGgg.",
        "..HHGHHGGGGggh.",
        "..HGHHGHGGGgh..",
        "..G.G...GGGgh..",
        "..g......Ggh...",
        ".........gh....",
        "...............",
    ],
    top=[
        ".baAoAab.",
        ".KaAAoaK.",
        ".lLYLLLl.",
        ".baAbAab.",
        "baAAbAaab",
    ],
    back=[              # 贴在头的坐标上，画在身体后面：围巾尾
        "", "", "", "", "", "", "", "",
        "........RRRRr.",
        ".............Rr",
        "..............r",
    ],
    weapon=dict(
        up=["W.......", "wW......", ".wWW....", "..wWW...", "...wWW..", "....wW..", ".....yY.", ".......@"],
        fwd=["*.......", "*WWWWWWy.", "*wwwwwwY@", ".*......"],
    ),
)

# ───────── 换装二：法师（淡紫长发 / 蓝长袍斜襟露白 / 金腰带 / 袍摆盖住腿 / 木杖）─────────
MAGE = dict(
    pal={
        'H': hsv(275, 14, 92), 'G': hsv(268, 24, 76), 'g': hsv(258, 32, 58), 'h': hsv(250, 36, 42),
        'E': hsv(262, 58, 42), 'e': hsv(258, 32, 72),
        'A': hsv(212, 52, 72), 'a': hsv(220, 56, 54), 'b': hsv(242, 48, 36),
        '1': hsv(212, 52, 72), '2': hsv(220, 56, 54),
        'L': hsv(45, 60, 90), 'l': hsv(30, 62, 68),
        'P': hsv(220, 56, 54), 'p': hsv(242, 48, 36),
        'F': hsv(245, 22, 34), 'f': hsv(250, 26, 26),
        'V': hsv(200, 4, 94),
    },
    hair=[
        ".....HHHHH.....",
        "...HHHHHHHGG...",
        "..HHHHHHHGGGg..",
        "..HHGHHHGGGGg..",
        "..HGHHGHHGGgg..",
        "..G.G...GGGgg..",
        "..g.....KGggh..",
        ".........Kggh..",
        "...............",
    ],
    back=[
        "", "", "", "", "", "", "", "",
        "..........Ggh..",
        "...........Ggh.",
        "...........Ggh.",
        "............gh.",
        "............h..",
    ],
    top=[
        ".baVAaab.",
        ".KaAVaaK.",
        ".lLYLLLl.",
        ".bAAbAab.",
        "bAAbAAbab",
    ],
    skirt=[
        "..bAbAAbAab",
        ".bAAbAbAAbab",
    ],
    weapon=dict(
        up=[".OO", "O.O", "..O", "..o", "..O", "..@", "..o", "..O", "..o", "..O", "..o"],
        fwd=[".+.......", "+*+......", ".+OO.....", "...oOO...", ".....oO@."],
    ),
)

CHARS = [('base', BASE), ('swordsman', SWORDSMAN), ('mage', MAGE)]

def cells(ch):
    """这个角色自己写了多少格（不算色板）。"""
    n = 0
    for k in ('hair', 'top', 'back', 'skirt'):
        n += sum(1 for r in ch.get(k, []) for c in r if c != '.')
    for g in ch.get('weapon', {}).values():
        n += sum(1 for r in g for c in r if c not in '.@')
    return n


if __name__ == '__main__':
    ims = []
    for name, ch in CHARS[1:]:
        tot = 0
        for pose in POSES:
            im = render(ch, pose)
            tot += sum(1 for p in im.get_flattened_data() if p[3])
        print(name, '自己写 %d 格，两帧成品共 %d 格' % (cells(ch), tot))
    for name, ch in CHARS:
        for pose in POSES:
            im = render(ch, pose)
            im.save('%s_%s.png' % (name, pose))
            n = len(set(p for p in im.get_flattened_data() if p[3]))
            print(name, pose, im.size, '色数', n)
            ims.append(im)
    s = 8
    cw = max(i.width for i in ims) + 3
    ch_ = max(i.height for i in ims) + 3
    for fn, grid in (('demo.png', False), ('demo_grid.png', True)):
        out = Image.new('RGB', (cw * len(ims) * s, ch_ * s), (35, 14, 29))
        d = ImageDraw.Draw(out)
        d.rectangle([0, (ch_ - 2) * s, out.width, out.height], fill=(48, 51, 44))
        for k, im in enumerate(ims):
            big = im.resize((im.width * s, im.height * s), Image.NEAREST)
            out.paste(big, (k * cw * s + (cw - im.width) // 2 * s, (ch_ - 2 - im.height) * s), big)
        if grid:
            for i in range(0, out.width, s):
                d.line([(i, 0), (i, out.height)], fill=(70, 60, 70))
            for j in range(0, out.height, s):
                d.line([(0, j), (out.width, j)], fill=(70, 60, 70))
        out.save(fn)

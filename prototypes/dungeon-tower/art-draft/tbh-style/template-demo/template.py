# -*- coding: utf-8 -*-
"""小人模板第七版：底身 + 姿势库 + 换装。
姿势只写数字（头、胸、胯各挪几格，两只手在哪，两只脚在哪，武器朝哪，动作在哪个阶段），
帽子、羽毛、披风、长发按阶段自动形变；站姿前倾超过 1 格脚本会报。
四肢由脚本按槽位色连线画出来；每个角色只给色板和几块小字符格，再选站姿和技能。
用法：python3 template.py → poses.png、demo.png、compare 用的单帧 png、几张 gif。"""
import colorsys
from PIL import Image, ImageDraw

K = (31, 25, 25)
W_, H_ = 52, 27
CX, GY = 26, 26          # 脚底中线的列、脚所在的行


def hsv(h, s, v):
    return tuple(round(c * 255) for c in colorsys.hsv_to_rgb(h / 360, s / 100, v / 100))


COMMON = {
    'K': K,
    'S': hsv(20, 16, 96), 's': hsv(16, 26, 88), 't': hsv(8, 36, 70),
    'Z': (255, 255, 255),
    'W': hsv(200, 4, 94), 'w': hsv(212, 10, 76),
    'Y': hsv(45, 60, 90), 'y': hsv(30, 62, 68),
    'O': hsv(26, 50, 66), 'o': hsv(10, 52, 44),
    '*': (255, 255, 255), '+': (255, 240, 170),
}
FX = '*+'

# ───────── 底身的三块 ─────────
HEAD = [                # 11 宽：头 8 行 + 脖子影 1 行
    "...SSSSS...",
    ".SSSSSSSSS.",
    "SSSSSSSSSSS",
    "SSSSSSSSSSS",
    "SSSSSSSSSSS",
    "SESSEESSSSS",
    "SeSSeZSSSs.",
    ".sSSss.....",      # 下巴 5 格，比眼睛那行前面收 1 格、后面收到近眼下面为止
    "..KttsK....",      # 没领子的人：脖子 3 格暗肤色，两侧各 1 格黑；有领子的人这一行整行换成领口（collar）
]
CHEST = [               # 9 宽（两侧各留 1 格），2 行。布 4 级：A 亮 a 中 b 暗 c 最暗
    ".cbaaabc.",        # 头正下方这一行整体暗一级
    ".bAAAabc.",        # 亮面在中间偏前，两侧暗
]
HIP = [                 # 腰带 1 行 + 下摆 2 行
    ".lLLLLLl.",
    ".caabaac.",        # 腰带正下方暗一级
    "baAAbAabc",
]

# ───────── 武器库：每种只画“斜向上前”和“平伸向前”两块，别的朝向靠翻转、旋转得到 ─────────
def flip_h(g):
    w = max(map(len, g)); return [r.ljust(w, '.')[::-1] for r in g]


def flip_v(g):
    return list(reversed(g))


def rot_up(g):          # 平伸向前（朝左）→ 竖直向上
    w = max(map(len, g)); g = [r.ljust(w, '.') for r in g]
    return [''.join(g[len(g) - 1 - j][i] for j in range(len(g))) for i in range(w)]


def orient(wp, o):
    """UF 斜向上前、F 平伸向前、U 竖直向上、DF 斜向下前、UB 斜向上后、B 平伸向后、D 竖直向下。"""
    if 'fixed' in wp:
        return wp['fixed']
    if o in ('U', 'D') and 'up' in wp:
        return wp['up'] if o == 'U' else flip_v(wp['up'])
    d, f = wp['diag'], wp['fwd']
    return {'UF': d, 'F': f, 'U': rot_up(f), 'DF': flip_v(d), 'UB': flip_h(d), 'B': flip_h(f),
            'D': flip_v(rot_up(f))}[o]


SWORD = dict(diag=["W.......", "wW......", ".wWW....", "..wWW...", "...wWW..", "....wW..", ".....yY.", ".......@"],
             fwd=["WWWWWWWy.", "wwwwwwwY@"])
# 带宝珠的弯头杖：竖着拿时握点偏下（上面 9 格、下面 5 格），杖头到帽檐的高度，杖底着地
ORB_STAFF = dict(up=[".JJ..", "JjjW.", "wKjW.", ".wwO.", "...o.", "...O.", "...o.", "...O.", "...o.", "...@.", "...o.", "...O.", "...o.", "...O.", "...o."],
                 diag=["JJ.........", "JjO........", "..oO.......", "....@......", ".....oO....", ".......oO..", ".........oO"],
                 fwd=["Jj...........", "JJOoOo@oOoOoO"])
STAFF = dict(diag=["OO.........", "O.O........", "..oO.......", "....@......", ".....oO....", ".......oO..", ".........oO"],
             fwd=["OO...........", "O.OoOo@oOoOoO"])
SPEAR = dict(diag=["WW...........", "WwO..........", "..oO.........", "....oO.......", "......@......", ".......oO....", ".........oO.."],
             fwd=["Ww.............", "WWWoOoOo@oOoOoO"])
MACE = dict(diag=["wW......", "WWw.....", ".wo.....", "...O....", "....o...", ".....@.."],
            fwd=["wW.....", "WWoOo@."])
BOW = dict(fixed=[".Ow", "O.w", "O.w", "@.w", "O.w", "O.w", ".Ow"])
STICK = dict(diag=["W.....", ".w....", "..W...", "...w..", "....@."], fwd=["WwWw@"])

# ───────── 特效（贴在前手的坐标上）─────────
FXS = {
    'arc_down': (["..*....", ".*.....", "*+.....", "*......", "*+.....", ".*.....", "..**..."], -9, -3),
    'arc_fwd':  (["..*", ".*.", "*+.", ".*.", "..*"], -11, -2),
    'spark':    ([".+.", "+*+", ".+."], -2, -9),
    'glow':     (["..+..", ".+*+.", "+*Y*+", ".+*+.", "..+.."], -3, -11),
    'orb':      (["..+...", "+....+", "..ZZ..", "+....."], -4, -11),
    'orb2':     ([".+..+.", "......", "+....."], -5, -12),
    'heal':     (["+...+", ".....", "..+..", ".....", ".+..."], -3, -12),
    'nock':     (["wooo"], 1, 0),
    'drawn':    (["WoooooO"], -1, 0),
    'arrow':    (["+.Woooo"], -12, 0),
}

# ───────── 姿势库 ─────────
# head/chest/hip：相对标准直立各挪 (列, 行)；列为负是往前（脸朝左）。tilt：-1 低头（头上半往前挪 1 格）、+1 仰头。
# fh/bh：前手、后手相对各自肩膀的位置。ff/bf：前脚、后脚相对脚底中线的列，可带抬起的行数。
# w：武器朝向。phase：动作阶段（rest 站着、breath 呼吸、wind 蓄力、strike 出手、recover 收招），帽子和背后物按它形变。fx：特效名。
def P(head=(0, 0), tilt=0, chest=(0, 0), hip=(0, 0), fh=(-2, 2), bh=(1, 3), ff=-3, bf=3, w='UF',
      phase='rest', fx=None, lift=(0, 0)):
    return dict(head=head, tilt=tilt, chest=chest, hip=hip, fh=fh, bh=bh, ff=ff, bf=bf, w=w,
                phase=phase, fx=fx or [], lift=lift)


def breath(p):
    """呼吸帧自动出：头、胸、胯下沉 1 行（腿短一行）；软的东西按 breath 阶段晃 1 格。"""
    q = dict(p)
    q['head'] = (p['head'][0], p['head'][1] + 1)
    q['chest'] = (p['chest'][0], p['chest'][1] + 1)
    q['hip'] = (p['hip'][0], p['hip'][1] + 1)
    q['phase'] = 'breath'
    return q


# ───────── 随动和形变：按动作阶段，不按人 ─────────
# sq：帽身压扁（+1 少一行）或拉长（-1 多一行）；bend：帽尖相对帽檐往后挪几格（负数往前）；
# fb：帽檐后端上掀几行（负数是再垂下去）；ft：帽檐前尖上翘几行。
# pl：羽毛尖往后挪几格；hang：垂着的东西（披风、长发、围巾尾）每两行往后甩几格；cut：甩起来时下摆短几行。
PHASES = {
    'rest':    dict(sq=0, bend=0, pl=0, hang=0, cut=0, fb=0, ft=0),
    'breath':  dict(sq=0, bend=0, pl=1, hang=1, cut=0, fb=0, ft=0),
    'wind':    dict(sq=1, bend=-1, pl=-1, hang=-1, cut=0, fb=-1, ft=0),
    'strike':  dict(sq=-1, bend=2, pl=3, hang=3, cut=1, fb=1, ft=0),
    'recover': dict(sq=0, bend=-1, pl=1, hang=1, cut=0, fb=-1, ft=0),
}


def shift_row(row, d, w):
    row = row.ljust(w, '.')
    return ('.' * d + row)[:w + max(d, 0)] if d >= 0 else row[-d:] + '.' * (-d)


def hat_deform(g, brim, sq, bend, fb=0, ft=0, back=13, front=2):
    """帽身压扁、拉长、弯；帽檐后端（第 back 列往后）上掀或下垂 fb 行，前尖（前 front 列）上翘 ft 行。返回（新字符格，整体上移几行）。"""
    w = max(map(len, g)) + 4
    crown, rest = [r.ljust(w, '.') for r in g[:brim]], [r.ljust(w, '.') for r in g[brim:]]
    dy = 0
    if sq > 0 and len(crown) >= 4:          # 只有 4 行以上的高帽才压扁；矮帽抽掉一行会露出一条平顶
        del crown[len(crown) // 2]; crown.insert(0, '.' * w)
    elif sq < 0 and crown:
        crown.insert(len(crown) // 2, crown[len(crown) // 2]); dy = -1
    n = len(crown)
    crown = [shift_row(r, round(bend * (n - j) / n), w) for j, r in enumerate(crown)]
    out = [list(r) for r in crown + rest]
    n0 = len(crown)

    def vshift(cols, up):
        for x in cols:
            col = [out[j][x] for j in range(n0, len(out))]
            if all(c == '.' for c in col) or not up:
                continue
            new = (col[up:] + ['.'] * up) if up > 0 else (['.'] * (-up) + col[:up])
            if up > 0 and col[0] != '.' and out[n0 - 1][x] == '.':
                out[n0 - 1][x] = col[0]          # 掀起来的那一格进到帽身那一行的空位
            for j, c in enumerate(new):
                out[n0 + j][x] = c
    vshift(range(back, w), fb)
    vshift(range(0, front), ft)
    return [''.join(r) for r in out], dy


def plume_deform(g, pl):
    w = max(map(len, g)) + 4; n = len(g)
    return [shift_row(r, round(pl * (n - 1 - j) / max(1, n - 1)), w) for j, r in enumerate(g)]


def hang_deform(g, r0, hang, cut):
    """r0 行以上（挂点）不动，往下越甩越多，最下面一行甩 hang 格；甩起来时下摆短 cut 行（不超过四分之一）。"""
    w = max(map(len, g)) + 6; n = len(g)
    span = max(1, n - 1 - r0)
    out = [shift_row(r, round(hang * max(0, j - r0) / span), w) for j, r in enumerate(g)]
    cut = min(cut, (n - r0) // 4)
    return out[:n - cut] if cut else out


STANCES = {
    # 持剑侧身：胯比胸靠前 1 格（不是胸往前探），前手抬到肩高把武器斜举，后手垂在胯边
    'guard':  P(head=(0, 0), chest=(0, 0), hip=(-1, 0), fh=(-2, 0), bh=(1, 3), ff=-3, bf=3, w='UF'),
    # 重装沉稳：头缩 1 行，两脚 6 格踩实，武器斜指地面
    'heavy':  P(head=(0, 1), chest=(0, 0), hip=(0, 0), fh=(-2, 1), bh=(1, 3), ff=-3, bf=3, w='DF'),
    # 法师闲散：站直，两脚收到 4 格，杖竖着拄在身前 2 格，前手在腰带高度握杖，后手垂在身后侧
    'caster': P(head=(0, 0), chest=(0, 0), hip=(0, 0), fh=(-3, 2), bh=(1, 2), ff=-2, bf=2, w='U'),
    # 弓手半侧：胸靠后、胯靠前共差 2 格，前手平举持弓
    'ranger': P(head=(0, 0), chest=(1, 0), hip=(-1, 0), fh=(-4, 0), bh=(2, 1), ff=-3, bf=3, w='U'),
    # 轻快踮脚：后脚跟抬 1 行，胯靠前 1 格，两手张开
    'light':  P(head=(0, 0), chest=(0, 0), hip=(-1, 0), fh=(-2, -1), bh=(3, 0), ff=-2, bf=3, w='UF', lift=(0, -1)),
    # 缩肩：头缩 1 行、往后收 1 格、低头，两脚并到 3 格，两手都缩在胸前抱着武器
    'timid':  P(head=(1, 1), tilt=-1, chest=(1, 0), fh=(-2, 1), bh=(-5, 1), ff=-1, bf=2, w='U'),
    # 挺胸：仰头，胸往前顶 1 格，前手叉腰，武器斜指地面
    'proud':  P(head=(-1, 0), tilt=1, chest=(-1, 0), hip=(0, 0), fh=(-1, 2), bh=(1, 3), ff=-3, bf=2, w='DF'),
}
TRAITS = [
    ('guard', '持剑侧身', '近战默认；沉着、老练'),
    ('heavy', '重装沉稳', '重甲、持盾；坚毅、迟缓'),
    ('caster', '持杖闲散', '法系默认；沉静、学者气'),
    ('ranger', '弓手半侧', '远程默认；警觉、谨慎'),
    ('light', '轻快踮脚', '敏捷型；开朗、急躁'),
    ('timid', '缩肩', '胆小、新手、带伤'),
    ('proud', '挺胸', '傲慢、贵族、自信'),
]

# 技能：每种三帧 蓄力、出手、收
SKILLS = {
    'slash': [
        P(phase='wind', head=(0, 0), tilt=1, chest=(1, 0), fh=(1, -3), bh=(-1, 2), ff=-3, bf=3, w='UB'),
        P(phase='strike', head=(-3, 1), tilt=-1, chest=(-2, 0), hip=(-1, 0), fh=(-3, 2), bh=(2, -1), ff=-5, bf=4, w='DF', fx=['arc_down']),
        P(phase='recover', head=(-2, 1), chest=(-1, 0), fh=(-2, 3), bh=(2, 1), ff=-4, bf=3, w='DF'),
    ],
    'thrust': [
        P(phase='wind', head=(1, 0), chest=(1, 0), fh=(1, 1), bh=(1, 2), ff=-2, bf=4, w='F'),
        P(phase='strike', head=(-4, 1), chest=(-3, 0), hip=(-1, 0), fh=(-4, 1), bh=(3, -1), ff=-6, bf=4, w='F', fx=['arc_fwd']),
        P(phase='recover', head=(-2, 0), chest=(-1, 0), fh=(-3, 1), bh=(2, 1), ff=-4, bf=3, w='F'),
    ],
    'cast': [   # 照 TBH 法师施法帧：人站直不探身，杖竖在身前，手低、杖头高；蓄力缩 1 行，出手把杖提 1 行、后手张开
        P(phase='wind', head=(0, 1), tilt=-1, chest=(0, 1), hip=(0, 1), fh=(-3, 2), bh=(1, 1), ff=-2, bf=2, w='U'),
        P(phase='strike', head=(0, 0), chest=(0, 0), fh=(-3, 1), bh=(2, 2), ff=-2, bf=2, w='U', fx=['orb']),
        P(phase='recover', head=(0, 0), chest=(0, 0), fh=(-3, 2), bh=(2, 1), ff=-2, bf=2, w='U', fx=['orb2']),
    ],
    'shoot': [
        P(phase='wind', head=(0, 0), chest=(0, 0), fh=(-3, 0), bh=(-5, 1), ff=-3, bf=3, w='U', fx=['nock']),
        # 后仰拉弓：头比脚靠后，胯比胸靠前 2 格（量自 ss4 弓手）
        P(phase='strike', head=(2, 0), tilt=1, chest=(1, 0), hip=(-1, 0), fh=(-4, 0), bh=(-2, 0), ff=-4, bf=3, w='U', fx=['drawn']),
        P(phase='recover', head=(1, 0), chest=(1, 0), hip=(-1, 0), fh=(-4, 0), bh=(2, -1), ff=-4, bf=3, w='U', fx=['arrow']),
    ],
    'pray': [
        P(phase='wind', head=(0, 1), tilt=-1, chest=(0, 0), fh=(-2, 1), bh=(1, 1), ff=-2, bf=2, w='UF'),
        P(phase='strike', head=(0, 0), tilt=1, chest=(0, 0), fh=(-3, -3), bh=(3, -2), ff=-2, bf=2, w='U', fx=['heal']),
        P(phase='recover', head=(0, 0), chest=(0, 0), fh=(-3, -1), bh=(1, 2), ff=-2, bf=2, w='U'),
    ],
}
SKILL_NAMES = {'slash': '挥砍', 'thrust': '突刺', 'cast': '施法', 'shoot': '射箭', 'pray': '治疗'}


# ───────── 拼图 ─────────
def blit(cv, grid, x0, y0, shear=0, shear_rows=0):
    """'.' 不动，'_' 擦成透明，'@' 是握点不画。shear：前 shear_rows 行整体横挪（歪头用）。"""
    for j, row in enumerate(grid):
        dx = shear if j < shear_rows else 0
        for i, ch in enumerate(row):
            x, y = x0 + i + dx, y0 + j
            if ch in '.@' or not (0 <= x < W_ and 0 <= y < H_):
                continue
            cv[y][x] = None if ch == '_' else ch


def anchor(grid):
    for j, row in enumerate(grid):
        if '@' in row:
            return row.index('@'), j
    return 0, 0


def line(x0, y0, x1, y1):
    n = max(abs(x1 - x0), abs(y1 - y0))
    return [(x0, y0)] if n == 0 else [(round(x0 + (x1 - x0) * i / n), round(y0 + (y1 - y0) * i / n)) for i in range(n + 1)]


def arm(cv, sx, sy, hand, front=True):
    """手臂 2 格粗：竖着的时候外侧亮、贴身一侧暗；横着的时候上亮下暗。后臂在背光面，整体暗一级。手 2 格。"""
    pts = line(sx, sy, sx + hand[0], sy + hand[1])
    steep = abs(hand[1]) >= abs(hand[0])
    n = len(pts)
    for k, (x, y) in enumerate(pts):
        last = k == n - 1 and n > 1
        hi, lo = ('S', 's') if last else (('1', '2') if front else ('2', '3'))
        if k % 3 == 2 and not last:          # 每 3 格一道袖褶，别让袖子成一条同色长条
            hi = lo
        if steep:
            cells = [(x - 1, y, hi), (x, y, lo)] if front else [(x, y, hi), (x + 1, y, lo)]
        else:
            cells = [(x, y, hi), (x, y + 1, lo)]
        for cx, cy, c in cells:
            if 0 <= cx < W_ and 0 <= cy < H_:
                cv[cy][cx] = c
    return pts[-1]


def leg(cv, x0, y0, fx, lift):
    """从胯底连到脚：每行两格（亮、暗），最后一行是脚，脚尖朝前。"""
    fy = GY + lift
    ys = list(range(y0, fy))
    xs = []
    for k, y in enumerate(ys):
        x = round(x0 + (fx - x0) * (k + 1) / (len(ys) + 1)) if ys else fx
        cv[y][x] = 'P'; cv[y][x + 1] = 'p'; xs.append(x)
    for i, ch in enumerate('FFf'):
        cv[fy][fx - 1 + i] = ch
    return ys, xs


CLOTH = set('AabcLlYyVvQqUuoORrMmnx')


def geometry(p):
    hx, hy = CX - 5 + p['head'][0], GY - 16 + p['head'][1]
    cx_, cy = CX - 4 + p['chest'][0], GY - 7 + p['chest'][1]
    px, py = CX - 4 + p['hip'][0], GY - 5 + p['hip'][1]
    return hx, hy, cx_, cy, px, py


def compose(ch, p, weapon=True, fx=True):
    cv = [[None] * W_ for _ in range(H_)]
    hx, hy, cx_, cy, px, py = geometry(p)
    sh, shr = p['tilt'], 4
    ph = PHASES[p['phase']]
    # 1 背后的东西：tail 跟头（长发、头巾、马尾），back 跟胸（披风、围巾尾、箭袋）；按阶段甩
    for name, ax, ay in (('tail', hx - 2, hy), ('back', cx_ - 3, cy - 9)):
        g = ch.get(name)
        if g:
            soft = g.get('soft', True)
            blit(cv, hang_deform(g['g'], g.get('r0', 8), ph['hang'] if soft else 0, ph['cut'] if soft else 0), ax, ay)
    snap = [r[:] for r in cv]
    # 2 后臂
    across = p['bh'][0] < 0              # 后手伸到身前：整条后臂改到躯干画完以后再画，不然只剩一截手
    if not across:
        arm(cv, cx_ + 8, cy, p['bh'], front=False)
    barm = {(x, y) for y in range(H_) for x in range(W_) if cv[y][x] != snap[y][x]}
    snap2 = [r[:] for r in cv]
    # 3 腿和脚
    y0 = py + 3
    fy_, fxs = leg(cv, px + 2, y0, CX + p['ff'], p['lift'][0])
    by_, bxs = leg(cv, px + 5, y0, CX + p['bf'], p['lift'][1])
    if fy_ and by_:
        a, b = fxs[0] + 2, bxs[0] - 1
        if 0 < b - a + 1 <= 5:
            for x in range(a, b + 1):
                cv[y0][x] = 'K'
            if p['bf'] - p['ff'] >= 8 and y0 + 1 < GY:       # 跨大步：中间多垂 1 格衣摆尖角，别让裆下成一条平线
                cv[y0 + 1][(a + b) // 2] = 'c'
        elif b - a + 1 > 5:                  # 跨大步：裆下两头各留 1 格黑，中间垂 1 格衣摆，别让下摆成一条平线
            cv[y0][a] = cv[y0][b] = 'K'
            cv[y0][(a + b) // 2] = 'b'; cv[y0][(a + b) // 2 + 1] = 'c'
    # 4 胯、胸和上衣细节（上衣 5 行：前 2 行跟胸，后 3 行跟胯）
    top = ch.get('top', [])
    blit(cv, HIP, px, py); blit(cv, top[2:5], px, py)
    if ch.get('skirt'):
        blit(cv, ch['skirt'][:max(1, GY - y0)], px - 2, y0)
        for fx_ in (CX + p['ff'], CX + p['bf']):
            for i, c in enumerate('FFf'):
                cv[GY][fx_ - 1 + i] = c
    blit(cv, CHEST, cx_, cy); blit(cv, top[0:2], cx_, cy)
    if ch.get('skirt'):                  # 袍摆下面两脚之间填黑
        fa, fb = sorted((CX + p['ff'], CX + p['bf']))
        if fb - fa <= 7:
            for x in range(fa + 2, fb - 1):
                cv[GY][x] = 'K'
    # 前后叠着的交界画黑线：背后的东西（披风、长发、围巾）贴着身子的那一格，后臂贴着身子的那一格
    new = lambda x, y: cv[y][x] != snap2[y][x] and cv[y][x] in CLOTH | set('Pp')      # 身子这一层刚画上去的格子
    for y in range(cy, GY):
        for x in range(1, W_):
            if snap[y][x] is not None and cv[y][x] == snap[y][x] and new(x - 1, y) and (y - cy) % 4 != 3:
                cv[y][x] = 'K'
    for (x, y) in sorted(barm):
        if cv[y][x] == snap2[y][x] and new(x - 1, y) and y != cy:      # 肩那一行不切：袖子直接接着躯干
            cv[y][x - 1] = 'K'
    # 5 头、头发、帽子（按阶段压扁、拉长、弯）、羽毛
    sunk = hy + 8 >= cy                   # 缩头：头沉下来压住胸第 1 行，这时不画脖子和领口，下巴直接落在衣服上
    blit(cv, HEAD[:8] if sunk else HEAD, hx, hy, sh, shr)
    if ch.get('collar') and not sunk:                 # 领口：盖在脖子影那一行上
        blit(cv, [ch['collar']], hx, hy + 8)
    blit(cv, ch.get('hair', []), hx - 2, hy, sh, shr)
    if ch.get('hat'):
        up = ch.get('hat_up', 0)
        g, dy = hat_deform(ch['hat'] + [''], ch.get('brim', len(ch['hat']) - 1), ph['sq'], ph['bend'], ph['fb'], ph['ft'])
        ox, oy = hx - 2 + sh, hy - up + dy
        blit(cv, g, ox, oy)
        for y in range(hy, hy + ch.get('brim', 0) - up):      # 压低戴的帽子：帽身挪开后露出的头顶补成帽子色
            row = [c for c in cv[y] if c is not None and c not in 'SsK']
            for x in range(W_):
                if cv[y][x] in ('S', 's') and row:
                    cv[y][x] = row[0]
        if ch.get('plume'):
            blit(cv, plume_deform(ch['plume'], ph['pl']), ox, hy - up)
    for y in range(cy):                  # 披风、围巾贴着后脑勺的那一格画黑线
        for x in range(1, W_):
            if snap[y][x] is not None and cv[y][x] == snap[y][x] and cv[y][x] in 'Rrx' and cv[y][x - 1] in set('HGghMmn') \
                    and snap[y][x - 1] != cv[y][x - 1]:
                cv[y][x] = 'K'
    if across:
        snapb = [r[:] for r in cv]
        arm(cv, cx_ + 8, cy, p['bh'], front=False)
        barm = {(x, y) for y in range(H_) for x in range(W_) if cv[y][x] != snapb[y][x]}
        for (x, y) in sorted(barm):          # 压在身前：下面隔一格一段黑线
            if (x, y + 1) not in barm and y + 1 < H_ and cv[y + 1][x] in CLOTH and x % 2 == 0:
                cv[y + 1][x] = 'K'
    # 6 武器（在前手里）、前臂、特效
    fhand = line(cx_, cy, cx_ + p['fh'][0], cy + p['fh'][1])[-1]
    wp = ch.get('weapon') if weapon else None
    snapw = [r[:] for r in cv]
    if wp:
        g = orient(wp, p['w'])
        ax, ay = anchor(g)
        blit(cv, g, fhand[0] - ax, fhand[1] - ay)
    wcells = {(x, y) for y in range(H_) for x in range(W_) if cv[y][x] != snapw[y][x]}
    # 手臂压在身前：紧挨手臂、靠身体那一侧的布改成黑线
    snap3 = [r[:] for r in cv]
    arm(cv, cx_, cy, p['fh'])
    farm = {(x, y) for y in range(H_) for x in range(W_ - 1) if cv[y][x] != snap3[y][x]}
    shoulder = {(cx_, cy), (cx_ - 1, cy)} & farm
    for (x, y) in farm:
        if (x, y) in shoulder:               # 肩头不切：袖子的圆肩直接接着躯干，黑线只从肩下面开始
            continue
        if (x + 1, y) not in farm and cv[y][x + 1] in CLOTH:
            cv[y][x + 1] = 'K'
        elif (x - 1, y) not in farm and cv[y][x - 1] in CLOTH:
            cv[y][x - 1] = 'K'
        elif (x, y + 1) not in farm and y + 1 < H_ and cv[y + 1][x] in CLOTH and x % 2 == 0:      # 横着压在身前：下面隔一格一段黑线
            cv[y + 1][x] = 'K'
    # 握武器的手两侧各 1 格黑线
    hand = [(x, y) for (x, y) in farm if cv[y][x] in ('S', 's')]
    n = 0
    for (x, y) in sorted(hand):
        for dx, dy in ((0, -1), (0, 1), (-1, 0), (1, 0)):
            q = (x + dx, y + dy)
            if q in wcells and q not in farm and cv[q[1]][q[0]] != 'K' and n < 2:
                cv[q[1]][q[0]] = 'K'; n += 1
    # 身体围住的小空隙填黑（手臂和身体之间、武器和身体之间），不留透明
    out = [[False] * W_ for _ in range(H_)]
    st = [(x, y) for x in range(W_) for y in (0, H_ - 1)] + [(x, y) for y in range(H_) for x in (0, W_ - 1)]
    st = [q for q in st if cv[q[1]][q[0]] is None]
    for x, y in st:
        out[y][x] = True
    while st:
        x, y = st.pop()
        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            a, b = x + dx, y + dy
            if 0 <= a < W_ and 0 <= b < H_ and not out[b][a] and cv[b][a] is None:
                out[b][a] = True; st.append((a, b))
    seen = set()
    for y in range(H_):
        for x in range(W_):
            if cv[y][x] is None and not out[y][x] and (x, y) not in seen:
                comp, st = [(x, y)], [(x, y)]; seen.add((x, y))
                while st:
                    a, b = st.pop()
                    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                        q = (a + dx, b + dy)
                        if 0 <= q[0] < W_ and 0 <= q[1] < H_ and cv[q[1]][q[0]] is None and q not in seen:
                            seen.add(q); comp.append(q); st.append(q)
                if len(comp) <= 4:               # 大的空当留着透气，只填小缝
                    for a, b in comp:
                        cv[b][a] = 'K'
    if fx:
        for name in p['fx']:
            g, dx, dy = FXS[name]
            for j, row in enumerate(g):
                for i, c in enumerate(row):
                    x, y = fhand[0] + dx + i, fhand[1] + dy + j
                    if c != '.' and 0 <= x < W_ and 0 <= y < H_ and (c in FX and cv[y][x] is None or c not in FX):
                        cv[y][x] = c
    compose.info = dict(farm=farm, barm=barm, cy=cy, cx=cx_, fsh=(cx_, cy), bsh=(cx_ + 8, cy))
    return cv


def lean(ch, p):
    """两个数，正数都是往前（脸朝的方向）：头中线比两脚中线靠前几格；
    上身（头、胸、胯，不算武器、手臂、帽子、背后物）的重心比两脚中线靠前几格。从拼好的格子上量，不是读姿势参数。"""
    bare = {k: v for k, v in ch.items() if k not in ('tail', 'back', 'hat', 'plume', 'weapon', 'skirt')}
    q = dict(p, fh=(0, 2), bh=(0, 2), fx=[])
    cv = compose(bare, q, weapon=False, fx=False)
    hy, py = geometry(p)[1], geometry(p)[5]
    feet = [x for r in cv for x, c in enumerate(r) if c in ('F', 'f')]
    fmid = (min(feet) + max(feet)) / 2
    head = [x for y in range(hy, hy + 8) for x, c in enumerate(cv[y]) if c is not None]
    body = head + [x for y in range(hy + 8, py + 3) for x, c in enumerate(cv[y]) if c is not None and c not in '123Ss']
    return fmid - (min(head) + max(head)) / 2, fmid - sum(body) / len(body)


def arm_broken(ch, p):
    """手到肩要连得上：手臂露在外面的格子（袖、手）四邻连通，一头是手，一头挨着躯干的布（不是隔着黑线）。返回断了的那条臂的名字。"""
    cv = compose(ch, p, weapon=False, fx=False)      # 武器不算：弓弦、杖身挡在中间不叫断
    info = compose.info
    bad = []
    for name, cells, sh in (('前臂', info['farm'], info['fsh']), ('后臂', info['barm'], info['bsh'])):
        vis = {(x, y) for (x, y) in cells if cv[y][x] in ('1', '2', '3', 'S', 's')}
        hands = [q for q in vis if cv[q[1]][q[0]] in ('S', 's')]
        if not hands:
            bad.append(name + '看不见手'); continue
        seen, st = set(hands[:1]), hands[:1]
        while st:
            x, y = st.pop()
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                q = (x + dx, y + dy)
                if q in vis and q not in seen:
                    seen.add(q); st.append(q)
        torso = lambda x, y: 0 <= y < H_ and 0 <= x < W_ and cv[y][x] in CLOTH and (x, y) not in info['farm'] and (x, y) not in info['barm'] \
            and info['cy'] <= y <= info['cy'] + 4 and info['cx'] - 1 <= x <= info['cx'] + 9
        if not any(torso(x + dx, y + dy) for (x, y) in seen if cv[y][x] in '123' for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
            bad.append(name + '和躯干断开')
        elif any(h not in seen for h in hands):
            bad.append(name + '中间断了')
    return bad


def check_arms(chars):
    out = []
    for n, ch in chars:
        st = STANCES[ch.get('stance', 'guard')]
        frames = [(k, STANCES[k]) for k in STANCES] + [(k + '呼吸', breath(STANCES[k])) for k in STANCES]
        frames += [('%s%d' % (sk, i + 1), q) for sk in ch.get('skills', []) for i, q in enumerate(SKILLS[sk])]
        for fn, q in frames:
            for b in arm_broken(ch, q):
                out.append('%s %s：%s' % (n, fn, b))
    return out


LEAN_MAX = 1.0


def check_lean(chars):
    """每个人自己的站姿、每个站姿的两帧都量；超了返回一条条报错。"""
    bad = []
    for n, ch in chars:
        for key in STANCES:
            for fn, p in (('待机', STANCES[key]), ('呼吸', breath(STANCES[key]))):
                h, b = lean(ch, p)
                if abs(h) > LEAN_MAX or abs(b) > LEAN_MAX:
                    bad.append('%s %s %s：头 %+.1f、上身 %+.1f，超过 %.0f 格' % (n, key, fn, h, b, LEAN_MAX))
    return bad


def render(ch, p, full=True, weapon=True, fx=True):
    pal = dict(COMMON, **ch['pal'])
    cv = compose(ch, p, weapon, fx)
    im = Image.new('RGBA', (W_ + 2, H_ + 1), (0, 0, 0, 0))
    solid = [[c is not None and c not in FX for c in r] for r in cv]
    for y in range(H_):
        for x in range(W_):
            if cv[y][x] is not None:
                im.putpixel((x + 1, y + 1), pal[cv[y][x]] + (255,))
    for y in range(-1, GY + 1):          # 外描边：四邻一圈，脚底不描，特效不描
        for x in range(-1, W_ + 1):
            if 0 <= x < W_ and 0 <= y < H_ and cv[y][x] is not None:
                continue
            if any(0 <= x + dx < W_ and 0 <= y + dy < H_ and solid[y + dy][x + dx]
                   for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                im.putpixel((x + 1, y + 1), K + (255,))
    return im if full else im.crop(im.getbbox())


# ───────── 角色 ─────────
# 布 4 级 A a b c（暗一级色相挪 8–15°）；袖 1 2 3；腰带 L l；裤 P p；鞋 F f；眼 E e；头发 H G g h。
GREY = {'A': hsv(220, 6, 78), 'a': hsv(225, 8, 64), 'b': hsv(235, 12, 50), 'c': hsv(245, 16, 38),
        'L': hsv(230, 10, 50), 'l': hsv(240, 14, 38),
        '1': hsv(220, 6, 78), '2': hsv(225, 8, 64), '3': hsv(235, 12, 50), 'P': hsv(225, 8, 64), 'p': hsv(235, 12, 50),
        'F': hsv(240, 14, 38), 'f': hsv(245, 16, 30), 'E': hsv(220, 30, 36), 'e': hsv(215, 20, 66)}
BASE = dict(pal=GREY, weapon=STICK)

# 剑士：红棕刺猬头 / 绿短袍、斜挎皮带 / 棕腰带金扣、挂小袋 / 灰裤棕靴 / 红围巾尾 / 剑
SWORDSMAN = dict(
    pal={'H': hsv(20, 43, 82), 'G': hsv(12, 46, 64), 'g': hsv(358, 48, 46), 'h': hsv(338, 40, 34),
         'E': hsv(150, 60, 34), 'e': hsv(140, 40, 70),
         'A': hsv(104, 26, 70), 'a': hsv(120, 30, 56), 'b': hsv(142, 34, 42), 'c': hsv(168, 36, 32),
         '1': hsv(104, 26, 70), '2': hsv(120, 30, 56), '3': hsv(142, 34, 42),
         'L': hsv(26, 50, 66), 'l': hsv(10, 52, 44), 'P': hsv(225, 16, 56), 'p': hsv(245, 22, 38),
         'F': hsv(26, 50, 66), 'f': hsv(10, 52, 44), 'R': hsv(358, 46, 74), 'r': hsv(358, 44, 46)},
    hair=["....._H_HH_g...", "...HHHHHHHGGg..", "..HHHHGHHGGGgg.", "..HHGHHGGGGggh.", ".HHGHHGHGGGgh..",
          "..G.G...GGGgh..", "..g.....KGgh...", "........Kh....."],
    collar=".rRRrRrK...",
    top=[".....KO..", "....OoK..", "...Y.....", "......OK.", "....K...."],
    back=dict(g=["", "", "", "", "", "", "", "", "........RRRRr..", ".............Rr.", "..............r."], r0=8),
    weapon=SWORD, stance='guard', skills=['slash', 'thrust'],
)

# 法师：蓝软帽压到眉上、帽尖折向后、帽檐后面垂下来 / 淡紫刘海、鬓发、身后长发 / 深蓝领口、蓝披肩别金扣、白衬衣 / 皮腰带金扣 / 蓝裙 / 宝珠弯头杖
MAGE = dict(
    pal={'H': hsv(275, 14, 92), 'G': hsv(268, 24, 76), 'g': hsv(258, 32, 58), 'h': hsv(250, 36, 42),
         'E': hsv(262, 58, 42), 'e': hsv(258, 32, 72),
         'A': hsv(206, 46, 78), 'a': hsv(216, 49, 62), 'b': hsv(228, 51, 48), 'c': hsv(244, 48, 34),
         '1': hsv(206, 46, 78), '2': hsv(216, 49, 62), '3': hsv(228, 51, 48),
         'L': hsv(26, 50, 66), 'l': hsv(10, 52, 44), 'P': hsv(216, 49, 62), 'p': hsv(228, 51, 48),
         'F': hsv(10, 52, 44), 'f': hsv(10, 52, 44), 'V': hsv(200, 4, 94), 'v': hsv(212, 10, 76),
         'J': hsv(330, 28, 94), 'j': hsv(322, 48, 72)},
    hair=["", "", "", "", "..HHGHHGGg.....", "....G...Gg.....", "........Gg.....", "........ggh...."],
    hat_up=1, brim=3,   # 帽顶只比头顶高 1 行；帽身 3 行会压扁、拉长、弯
    # 帽檐是一道弧：前尖垂 1 行，额头上薄 1 格（下面 4 格黑线），往后加厚到 2–3 格、一级一级降 4 行，末端收成 1 格
    hat=["........AAb.....", "......AAAaabc...", "...AYyAAaaabbcc.", ".aAAaAAaAaabbbc.",
         "aAaKKKKaaabbbcc.", "..........Kabbcc", "............Kbbc", "..............Kc"],
    tail=dict(g=["", "", "", "", "", "", "............gh..", "...........Ggh..", "...........GGgh.", "...........Ggh..", "............Ggh.", "............gh..", ".............h.."], r0=6),
    collar="..cbbbc....",
    top=[".aAYAAab.", ".cbVVvbc.", ".vVVvVVw.", ".lLYLLLl.", "........."],
    skirt=["..caAbAabc.", ".caAKbAAabc"],
    weapon=ORB_STAFF, stance='caster', skills=['cast'],
)

# 枪兵：青灰宽檐帽插白羽 / 棕发 / 米色上衣、蓝斜带 / 红披风垂到膝 / 长枪
LANCER = dict(
    pal={'N': hsv(172, 28, 60), 'M': hsv(172, 28, 60), 'm': hsv(188, 34, 47), 'n': hsv(218, 36, 30),
         'V': hsv(200, 4, 94), 'v': hsv(212, 10, 76),
         'H': hsv(30, 42, 74), 'G': hsv(22, 50, 58), 'g': hsv(8, 54, 42), 'h': hsv(8, 54, 42),
         'E': hsv(24, 60, 32), 'e': hsv(30, 44, 66),
         'A': hsv(46, 18, 94), 'a': hsv(34, 24, 80), 'b': hsv(22, 50, 58), 'c': hsv(8, 54, 42),
         '1': hsv(46, 18, 94), '2': hsv(34, 24, 80), '3': hsv(22, 50, 58),
         'L': hsv(214, 42, 66), 'l': hsv(218, 36, 30), 'P': hsv(22, 50, 58), 'p': hsv(8, 54, 42),
         'F': hsv(218, 36, 30), 'f': hsv(218, 36, 30), 'R': hsv(358, 44, 76), 'r': hsv(346, 46, 54), 'x': hsv(8, 54, 42)},
    hair=["", "", "", "...........Gg..", "..HGHHGHGGGgh..",
          "..G.G...GGGgh..", "..g.....KGgh...", "........Kh....."],
    collar="..babbc....",
    hat_up=1, brim=2,   # 帽身 2 行；软宽檐，前尖垂 1 行，额头上薄 1 格（下面 4 格黑线），中后段加厚垂 1 行，后檐一级一级翻上去 2 行（单边翻起），羽毛插在帽带后面
    hat=["......MMm.......", "....MMMmmmn...Mn", "...YYYyYyyyMmmn.", ".MMMmMMmmnmnn...", "MMmKKKKmmnn....."],
    plume=["...........vV...", "..........Vv...."],
    top=["..L......", "...L.....", "...Y.....", "....L....", "....l...."],
    back=dict(g=["", "", "", "", "", "", "", "", ".........RRRr...", "...........RRr..", "...........RrRx.", "...........RRrxx",
                 "..........RRrRr.", "..........RrRr..", "..........RRrxx.", "...........rx..."], r0=8),
    weapon=SPEAR, stance='proud', skills=['thrust'],
)

# 弓手：金发高马尾 / 绿短衣、棕护胸 / 棕腰带挂袋 / 浅裤深靴 / 背后箭袋 / 弓
ARCHER = dict(
    pal={'H': hsv(46, 39, 88), 'G': hsv(38, 45, 74), 'g': hsv(28, 52, 58), 'h': hsv(14, 52, 44),
         'E': hsv(205, 70, 42), 'e': hsv(200, 44, 76),
         'A': hsv(92, 27, 64), 'a': hsv(108, 33, 52), 'b': hsv(130, 40, 40), 'c': hsv(160, 40, 30),
         '1': hsv(40, 22, 84), '2': hsv(28, 28, 68), '3': hsv(350, 16, 52),
         'L': hsv(26, 44, 66), 'l': hsv(10, 52, 44), 'P': hsv(28, 28, 68), 'p': hsv(350, 16, 52),
         'F': hsv(10, 52, 44), 'f': hsv(10, 52, 44), 'Q': hsv(26, 44, 66), 'q': hsv(10, 52, 44), 'V': hsv(200, 4, 94)},
    hair=["....._HHH_G....", "...HHHGHHHGGg..", "..HHGHGHHGGGg..", "..HHGHHHGGGgg..", ".HHGHHGHHGGgh..",
          "..G.G...GGgh...", "..g.....Kgh....", "........Kgh...."],
    tail=dict(g=["...........GG..", "............Gg.", ".............Gg", ".............gh", "..............h"], r0=0),
    top=["..qQq....", "..QQq....", "...Y.....", "......q..", "........."],
    back=dict(g=["", "", "", "", "", "", "", "", "", "...........VV..", "...........Qq..", "...........Qq..", "...........qq.."], soft=False),
    weapon=BOW, stance='ranger', skills=['shoot'],
)

# 牧师：白头巾垂到肩后 / 浅金刘海 / 青绿长袍、白披肩、金前襟 / 袍摆盖住腿 / 钉头锤
PRIEST = dict(
    pal={'M': hsv(48, 8, 94), 'm': hsv(32, 18, 78), 'n': hsv(262, 20, 58),
         'H': hsv(44, 36, 90), 'G': hsv(34, 46, 72), 'g': hsv(34, 46, 72), 'h': hsv(34, 46, 72),
         'E': hsv(150, 52, 38), 'e': hsv(140, 34, 72),
         'A': hsv(172, 47, 66), 'a': hsv(184, 53, 54), 'b': hsv(198, 56, 42), 'c': hsv(218, 50, 30),
         '1': hsv(172, 47, 66), '2': hsv(184, 53, 54), '3': hsv(198, 56, 42),
         'L': hsv(198, 56, 42), 'l': hsv(218, 50, 30), 'P': hsv(184, 53, 54), 'p': hsv(198, 56, 42),
         'F': hsv(218, 50, 30), 'f': hsv(218, 50, 30), 'U': hsv(48, 8, 94), 'u': hsv(32, 18, 78)},
    hair=["....._MMm_.....", "...MMmMMmmnn...", "..MMMmMMmmmnn..", "..mYYyYYymnmnn.", ".HHGHHGHmmnnn..",
          "..G.G..KMmnn...", "..g.....Kmmn...", "........Kmn...."],
    collar=".nuuYuun...",
    tail=dict(g=["", "", "", "", "", "", "", "", "..........mmn..", "...........mn..", "...........mn..", "............n.."], r0=8),
    top=[".nuUYunn.", "..uKyKu..", "...Y.....", "...Ky....", "....Y...."],
    skirt=["..caAyAabc.", ".caAKYAAabc"],
    weapon=MACE, stance='caster', skills=['pray'],
)

CHARS = [('swordsman', SWORDSMAN), ('mage', MAGE), ('lancer', LANCER), ('archer', ARCHER), ('priest', PRIEST)]

# ───────── 出图 ─────────
BG, GROUND = (35, 14, 29), (48, 51, 44)
CELL = 34               # 每帧在图上占的宽度（格）


def frame_img(ch, p, s):
    im = render(ch, p).crop((CX - 20, 0, CX - 20 + CELL, H_ + 1))
    return im.resize((im.width * s, im.height * s), Image.NEAREST)


def sheet(rows, s=6, label_w=150, font=None):
    """rows: [(标题, [(角色, 姿势), ...])]"""
    ncol = max(len(r[1]) for r in rows)
    rh = (H_ + 3) * s
    out = Image.new('RGB', (label_w + ncol * CELL * s, rh * len(rows)), BG)
    d = ImageDraw.Draw(out)
    for j, (title, fr) in enumerate(rows):
        d.rectangle([0, j * rh + (H_ + 1) * s, out.width, (j + 1) * rh], fill=GROUND)
        d.multiline_text((6, j * rh + 8), title, fill=(240, 230, 160), font=font, spacing=4)
        for i, (ch, p) in enumerate(fr):
            big = frame_img(ch, p, s)
            out.paste(big, (label_w + i * CELL * s, j * rh), big)
    return out


def gif(name, cells, durations, s=6):
    """cells: 每帧一个 [(角色, 姿势), ...] 列表，横排。"""
    frames = []
    for fr in cells:
        im = Image.new('RGB', (len(fr) * CELL * s, (H_ + 3) * s), BG)
        ImageDraw.Draw(im).rectangle([0, (H_ + 1) * s, im.width, im.height], fill=GROUND)
        for i, (ch, p) in enumerate(fr):
            big = frame_img(ch, p, s)
            im.paste(big, (i * CELL * s, 0), big)
        frames.append(im)
    frames[0].save(name, save_all=True, append_images=frames[1:], duration=durations, loop=0)


def stats(p):
    """姿势的数字：头中线比脚中线靠前几格、两脚中心距、两手高度差、胸胯错开。"""
    feet = (p['ff'] + p['bf']) / 2
    return dict(head_fwd=feet - p['head'][0], feet=p['bf'] - p['ff'], hands=abs(p['fh'][1] - p['bh'][1]),
                twist=p['hip'][0] - p['chest'][0])


if __name__ == '__main__':
    try:
        from PIL import ImageFont
        font = ImageFont.truetype('/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc', 15)
    except Exception:
        font = None
    D = dict(CHARS)
    # 1 姿势库一览（底身）
    rows = []
    for key, name, _ in TRAITS:
        p = STANCES[key]
        b = dict(BASE, weapon=BOW if key == 'ranger' else STICK)
        rows.append(('%s\n%s' % (name, key), [(b, p), (b, breath(p))]))
    for key, fr in SKILLS.items():
        b = dict(BASE, weapon=BOW if key == 'shoot' else STICK)
        rows.append(('%s\n%s' % (SKILL_NAMES[key], key), [(b, p) for p in fr]))
    sheet(rows, font=font).save('poses.png')
    # 2 各人：自己的站姿两帧 + 自己的技能
    rows = []
    for n, ch in CHARS:
        st = STANCES[ch['stance']]
        fr = [(ch, st), (ch, breath(st))]
        for sk in ch['skills']:
            fr += [(ch, p) for p in SKILLS[sk]]
        rows.append(('%s\n站姿 %s\n技能 %s' % (n, ch['stance'], '、'.join(ch['skills'])), fr))
    sheet(rows, font=font).save('demo.png')
    # 3 同一个人换站姿
    rows = [('%s\n换站姿' % n, [(D[n], STANCES[k]) for k in ks])
            for n, ks in (('swordsman', ['guard', 'heavy', 'light', 'timid', 'proud']),
                          ('mage', ['caster', 'timid', 'proud', 'light', 'heavy']),
                          ('lancer', ['proud', 'guard', 'heavy', 'light', 'timid']))]
    sheet(rows, font=font).save('demo_stances.png')
    # 4 单帧 png 和格数
    for n, ch in CHARS:
        st = STANCES[ch['stance']]
        frames = [('idle', st), ('idle2', breath(st))] + [('%s%d' % (sk, i + 1), p) for sk in ch['skills'] for i, p in enumerate(SKILLS[sk])]
        tot = 0
        for fn, p in frames:
            im = render(ch, p, full=False)
            im.save('%s_%s.png' % (n, fn))
            tot += sum(1 for q in im.get_flattened_data() if q[3])
            cols = len(set(q for q in im.get_flattened_data() if q[3]))
        own = sum(1 for k in ('hair', 'hat', 'top', 'skirt', 'plume') for r in ch.get(k, []) for c in r if c != '.')
        own += sum(1 for k in ('tail', 'back') for r in ch.get(k, {}).get('g', []) for c in r if c != '.')
        print(n, '自己写 %d 格，%d 帧成品共 %d 格，最后一帧色数 %d，站姿高 %d' % (own, len(frames), tot, cols, render(ch, st, full=False).height))
    for key, name, _ in TRAITS:
        print(key, stats(STANCES[key]))
    bad = check_lean(CHARS + [('base', BASE)])
    print('前倾自检：%s' % ('全部不超过 %.0f 格' % LEAN_MAX if not bad else '有 %d 处超了' % len(bad)))
    for b in bad:
        print('  ' + b)
    bad2 = check_arms(CHARS + [('base', BASE)])
    print('手臂自检：%s' % ('手到肩都连得上' if not bad2 else '有 %d 处断了' % len(bad2)))
    for b in bad2:
        print('  ' + b)
    bad = bad + bad2
    # 5 动图
    gif('idle.gif', [[(ch, STANCES[ch['stance']]) for _, ch in CHARS], [(ch, breath(STANCES[ch['stance']])) for _, ch in CHARS]], [600, 500])
    gif('stances.gif', [[(SWORDSMAN, STANCES[k]) for k, _, _ in TRAITS], [(SWORDSMAN, breath(STANCES[k])) for k, _, _ in TRAITS]], [600, 500])
    for sk, who in (('slash', SWORDSMAN), ('thrust', LANCER), ('cast', MAGE), ('shoot', ARCHER), ('pray', PRIEST)):
        st = STANCES[who['stance']]
        gif('skill_%s.gif' % sk, [[(who, p)] for p in [st, breath(st)] + SKILLS[sk] + [st]], [500, 400, 260, 140, 260, 400])
    if bad:
        raise SystemExit(1)

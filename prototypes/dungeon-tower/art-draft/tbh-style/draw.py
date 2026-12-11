# -*- coding: utf-8 -*-
"""按 TBH 的规矩重画的小号 Q 版：三个人（待机、攻击，朝左）加两只怪（待机，朝右）。
每个字符是一个像素；'.' 透明；'K' 是手放的内部线。外轮廓由 outline() 自动补一圈（四邻，脚底不补）。
用法：python3 draw.py  → 出各角色原尺寸 png、final.png（6 倍）、check.png（带网格自查）。"""
from PIL import Image, ImageDraw

K = (31, 25, 25)


def hsv(h, s, v):
    """色相（度）、饱和度、明度（百分数）→ RGB。色板按 TBH 量到的区间写：整体平均 S 35–40、V 62–70。"""
    import colorsys
    return tuple(round(c * 255) for c in colorsys.hsv_to_rgb(h / 360, s / 100, v / 100))


P = {
    'K': K,
    # 皮肤 S 14–27；深肤色两级
    'S': hsv(18, 15, 95), 's': hsv(15, 25, 89),
    'T': hsv(25, 40, 76), 't': hsv(16, 46, 58),
    # 少年：棕发四级（越暗越往红紫偏）、头带两级、眼睛
    'A': hsv(31, 50, 82), 'B': hsv(26, 56, 67), 'C': hsv(17, 58, 50), 'a': hsv(345, 45, 34),
    'H': hsv(170, 22, 86), 'h': hsv(188, 38, 62),
    'E': hsv(202, 70, 40), 'e': hsv(192, 45, 76),
    # 蓝衣三级（暗部偏紫）、白两级、黄两级、裤靴两级
    'U': hsv(212, 52, 72), 'u': hsv(220, 56, 54), 'v': hsv(242, 48, 36),
    'W': hsv(200, 4, 94), 'w': hsv(212, 10, 76),
    'Y': hsv(45, 60, 90), 'y': hsv(30, 62, 68),
    'G': hsv(225, 18, 46), 'g': hsv(250, 22, 30),
    # 法师：灰帽四级、粉围巾两级、金发两级、紫眼
    '8': hsv(130, 7, 80), 'N': hsv(150, 12, 66), 'n': hsv(178, 16, 50), 'm': hsv(232, 22, 36),
    'P': hsv(328, 50, 86), 'p': hsv(316, 58, 56),
    'L': hsv(44, 42, 90), 'l': hsv(33, 52, 72),
    'V': hsv(262, 58, 42), 'i': hsv(258, 32, 72),
    # 白发四级（偏青，最暗偏蓝紫）、黑衣两级、红、红眼、木杖两级
    'Q': hsv(165, 3, 96), 'q': hsv(172, 16, 82), 'x': hsv(194, 32, 64), '9': hsv(228, 36, 46),
    'I': hsv(230, 26, 68), 'D': hsv(238, 34, 52), 'd': hsv(252, 38, 36), 'c': hsv(36, 32, 84),
    'R': hsv(358, 58, 78), 'r': hsv(345, 70, 50),
    'F': hsv(350, 72, 42), 'f': hsv(4, 66, 100),
    'O': hsv(26, 50, 66), 'o': hsv(10, 52, 44),
    # 特效：挥砍弧、法术火花
    '*': (255, 255, 255), '+': (255, 240, 170),
    # 老鼠：灰三级、粉、黄眼
    'M': hsv(205, 8, 64), 'J': hsv(218, 14, 48), 'j': hsv(250, 20, 34),
    'k': hsv(340, 36, 88), 'z': hsv(52, 70, 95),
    # 蘑菇：紫盖三级、绿斑两级、柄两级
    '1': hsv(268, 36, 84), '2': hsv(266, 46, 66), '3': hsv(260, 50, 44),
    '4': hsv(90, 30, 84), '5': hsv(112, 36, 62),
    '6': hsv(42, 22, 94), '7': hsv(26, 38, 70),
}

SPR = {}

# ───────── 少年（棕色刺猬头、青绿头带、蓝衣、剑）─────────
SPR['boy_idle'] = [
    "W...........A..A.........",
    "wW.........AAA.AB........",
    ".wWW.....AAAAAABBB.......",
    "..wWW....AABAABBBCCa.....",
    "...wWW..HHHBHHHhhCahH....",
    "....wWW.BEBSEEBBCCa..h...",
    ".....wW.CeSSe*BCCa....h..",
    "......yY.sSSSSCa.........",
    ".......sK.KKKKK..........",
    "........WuUoUuvWh........",
    ".........vUUouvwHh.......",
    ".........yYWYyosh........",
    "........uUUvUuv..........",
    "........vGK...Gg.........",
    "........oO....oO.........",
]
SPR['boy_atk'] = [
    ".........................",
    "..........A..A...........",
    "..*......AAA.AB..........",
    ".*.....AAAAAABBB.........",
    "*+.....AABAABBBCCa.hH....",
    "*.....HHHBHHHhhCahh......",
    "*.....BEBSEEBBCCa........",
    "*+....CeSSe*BCCa.........",
    "*+.....sSSSSCa...........",
    "*WWWWWWys.KKKKK..Hh......",
    "*wwwwwwYWWuUoUuvWh.......",
    ".*.....y...vUUouvws......",
    "..*.........yYWYyoK......",
    "..........GGK...uGG......",
    ".........oO.......oO.....",
]

# ───────── 法师（灰尖帽、黄帽带、金刘海、粉围巾、蓝袍）─────────
SPR['wiz_idle'] = [
    "..............Nn....",
    "............8NNn....",
    "..........8NNnn.....",
    ".........8NNNnm.....",
    "........8NNNnnm.....",
    ".......YYPYYyyym....",
    "....N8NNNNNnnnnmm...",
    "...NN.LlLLlLllm.mm..",
    "......LVLSVVLll.....",
    "......liSSi*Lll.....",
    ".......sSSSSll.l....",
    ".......PPpPPPpKpP...",
    "......uUWuuvvOo.p...",
    ".....UuvUWUuuvOO....",
    "....s8.ooYoovsoO....",
    "......uUOvUuvKOo....",
    "....uUUvUUvuuvKo....",
    ".....u.gg..gg..o....",
]
SPR['wiz_atk'] = [
    "................Nn..",
    ".............8NNn...",
    "...........8NNnn....",
    "..+.......8NNNnm....",
    ".+*+.....8NNNnnm....",
    "+*P*+...YYPYYyyym...",
    ".+*+.N8NNNNNnnnnmm..",
    "..+.NN.LlLLlLllm.mmP",
    ".......LVLSVVLll.pP.",
    ".......liSSi*Lllpp..",
    "...s8...sSSSSllp....",
    "....UUu.PPpPPPp.....",
    "......uuUWuuvvOo....",
    "........vUWUuuvOo...",
    "........ooYoovsOo...",
    ".......uUOvUuvK.Oo..",
    ".....uUUvUUvuuvK..o.",
    "......u.gg....gg....",
]

# ───────── 白发（高耸白发、深肤、黑衣红边、红鞋、卷头木杖）─────────
SPR['wht_idle'] = [
    "..........QQ........",
    "........QQQQQq.q....",
    "......QQQQQQQqqx....",
    ".OO..QQQqQQQqqxxx...",
    "O.O..QqQxqqqqxx9....",
    "..O..qFqTFFqqxx9....",
    "..o..qfTTf*qxx9.....",
    "..O...tTTTTx9.......",
    "..O....ccccOO.......",
    "...o..dIRWDDdc......",
    "...OtcIIDRDdd.O.....",
    "...O..rRYRRrdt......",
    "...o.dIDKDddrR......",
    "...O..Ww...Ww.r.....",
    "...o.RR....RR.......",
]
SPR['wht_atk'] = [
    "....................",
    "..*........QQ.......",
    ".*.......QQQQQq.q...",
    "*+.....QQQQQQQqqx...",
    "*.....QQQqQQQqqxxx..",
    "*OO...QqQxqqqqxx9...",
    "O.O...qFqTFFqqxx9...",
    "*.oO..qfTTf*qxx9....",
    ".*..Oo.tTTTTx9..O...",
    "..*...Oo.ccccOOc....",
    "...*...tcIRWDDd.....",
    "........rRYRRrdd.t..",
    ".......dIDKDDddrR...",
    ".......WwK...KWw.R..",
    "......RR.......RR...",
]

# ───────── 老鼠（朝右）─────────
SPR['rat_idle'] = [
    "....MMMM........",
    "..MMMMMMM..kk...",
    ".MMMMMMMMMJkkJ..",
    "kMMMJMMMMJJMMMM.",
    "kJMMJJMMJJMzKMMM",
    ".kJJJJJJJjJMMMMk",
    ".kjJJJjjJjjJWW..",
    "..jjj...jjj.....",
]

# ───────── 蘑菇（朝右）─────────
SPR['shroom_idle'] = [
    ".....1111....",
    "...111441122.",
    "..11144441222",
    ".111114411223",
    "1111111122423",
    "1211112224453",
    "2222222245533",
    ".32233333333.",
    "...6666677...",
    "...66K6K67...",
    "...66K6K67...",
    "..666666677..",
    "..7667.K677..",
]


FX = '*+'  # 特效像素：不描边，也不引出描边


def grid(rows, fx=None):
    w = max(map(len, rows))
    im = Image.new('RGBA', (w, len(rows)), (0, 0, 0, 0))
    for y, r in enumerate(rows):
        for x, ch in enumerate(r):
            if ch != '.' and (fx is None or (ch in FX) == fx):
                im.putpixel((x, y), P[ch] + (255,))
    return im


def outline(im, foot_open=True):
    """四邻补一圈近黑暖色；脚底那一行下面不补（TBH 的脚直接踩在地影上）。"""
    w, h = im.size
    out = Image.new('RGBA', (w + 2, h + 2), (0, 0, 0, 0))
    out.paste(im, (1, 1))
    src = out.copy()
    for y in range(h + 2):
        for x in range(w + 2):
            if src.getpixel((x, y))[3]:
                continue
            if foot_open and y == h + 1:
                continue
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nx, ny = x + dx, y + dy
                if 0 <= nx < w + 2 and 0 <= ny < h + 2 and src.getpixel((nx, ny))[3]:
                    out.putpixel((x, y), K + (255,))
                    break
    return out.crop((0, 0, w + 2, h + 1)) if foot_open else out


def sprite(name):
    body = outline(grid(SPR[name], fx=False))
    fx = grid(SPR[name], fx=True)
    out = body.copy()
    lay = Image.new('RGBA', body.size, (0, 0, 0, 0))
    lay.paste(fx, (1, 1))
    for y in range(body.height):
        for x in range(body.width):
            p = lay.getpixel((x, y))
            if p[3] and (not body.getpixel((x, y))[3] or body.getpixel((x, y))[:3] == K):
                out.putpixel((x, y), p)
    return out


ORDER = ['boy_idle', 'boy_atk', 'wiz_idle', 'wiz_atk', 'wht_idle', 'wht_atk', 'rat_idle', 'shroom_idle']
BG = (58, 64, 60)


def sheet(scale, gridlines=False):
    ims = [sprite(n) for n in ORDER]
    cw = max(i.width for i in ims) + 2
    ch = max(i.height for i in ims) + 2
    out = Image.new('RGB', (cw * len(ims) * scale, ch * scale), BG)
    d = ImageDraw.Draw(out)
    for k, im in enumerate(ims):
        big = im.resize((im.width * scale, im.height * scale), Image.NEAREST)
        x = k * cw * scale + (cw - im.width) // 2 * scale
        y = (ch - 1 - im.height) * scale
        out.paste(big, (x, y), big)
    if gridlines:
        for i in range(0, out.width, scale):
            d.line([(i, 0), (i, out.height)], fill=(80, 86, 82))
        for j in range(0, out.height, scale):
            d.line([(0, j), (out.width, j)], fill=(80, 86, 82))
    return out


if __name__ == '__main__':
    for n in ORDER:
        im = sprite(n)
        im.save(n + '.png')
        cols = len(set(p for p in im.get_flattened_data() if p[3]))
        print(n, im.size, '色数', cols)
    sheet(6).save('final.png')
    sheet(14, True).save('check.png')

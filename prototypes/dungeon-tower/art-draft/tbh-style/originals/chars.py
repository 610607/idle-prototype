# -*- coding: utf-8 -*-
"""照 STANDARD.md 画的原创小人。每人一张色板（字符→颜色），'.' 透明，'K' 内部黑线。
外描边用 base.outline 自动补。用法：python3 chars.py → 各角色 png、orig.png（8 倍）、check.png。"""
import colorsys
from PIL import Image, ImageDraw
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import draw as base

K = (31, 25, 25)


def hsv(h, s, v):
    return tuple(round(c * 255) for c in colorsys.hsv_to_rgb(h / 360, s / 100, v / 100))


SKIN = {'S': hsv(18, 15, 95), 's': hsv(15, 25, 88), 'Z': (255, 255, 255),
        '*': (255, 255, 255), '+': (255, 240, 170)}
FX = '*+'

PAL = {}
SPR = {}

# ───── 骑士：红缨钢盔、钢肩甲、蓝罩袍金边、金腰带、钢靴；前持圆盾，剑扛肩后 ─────
PAL['knight'] = dict(SKIN, **{
    '1': hsv(195, 6, 92), '2': hsv(208, 12, 76), '3': hsv(222, 18, 58), '4': hsv(240, 24, 40),
    'R': hsv(356, 56, 80), 'r': hsv(342, 62, 54), 'x': hsv(330, 60, 36),
    'E': hsv(212, 62, 40), 'e': hsv(204, 40, 76),
    'B': hsv(220, 46, 66), 'b': hsv(230, 50, 48), 'v': hsv(244, 46, 34),
    'Y': hsv(45, 58, 88), 'y': hsv(32, 60, 66),
    'O': hsv(26, 48, 62), 'o': hsv(12, 50, 42),
    'W': hsv(205, 5, 95), 'w': hsv(214, 12, 72),
})
SPR['knight'] = [
    "............R...........W",
    "..........1RRRr........Ww",
    ".........1122rrRr.....Ww.",
    "........11122K23xr...Ww..",
    ".......111222233344.Ww...",
    ".......yYYYYy233344Ww....",
    ".......2ESSEE22334.Ww....",
    ".......3eSSeZ2334.Ww.....",
    "....YYyKsSSSK334yYy......",
    "...YBRBYKK1221KOK........",
    "...YRRrbYK1BB2K4.........",
    "...YBrbbYKwYYyO1.........",
    "...yBbbYbKBbBbK..........",
    "....yyy3KbbKBb3..........",
    "......334KKKK334.........",
]

# ───── 牧师：白兜帽金边、浅棕刘海、奶白长袍、蓝圣带偏前、金杖头圆环 ─────
PAL['priest'] = dict(SKIN, **{
    'W': hsv(42, 10, 93), 'w': hsv(30, 20, 78), 'q': hsv(18, 24, 62), 'Q': hsv(252, 22, 48),
    'Y': hsv(46, 56, 90), 'y': hsv(32, 60, 68),
    'A': hsv(30, 40, 80), 'a': hsv(18, 46, 58),
    'E': hsv(150, 50, 38), 'e': hsv(140, 34, 70),
    'B': hsv(214, 52, 68), 'b': hsv(228, 56, 48),
    'O': hsv(30, 46, 70), 'o': hsv(16, 50, 48),
})
SPR['priest'] = [
    "...Y...................",
    "..YoY......WW..........",
    "..Y.Y....WWWWww........",
    "...Y....WWWWWwwq.......",
    "...o...WWWWWwwqqQ......",
    "...O..YyYYYyAwqqQ......",
    "...o..AEASEEAAwqQQ.....",
    "...O..aeSSeZAwqQQq.....",
    "...o...sSSSKwqQ..q.....",
    "..sSKwWBWWwwKqQ........",
    "...O.wWBbWwYKqqQ.......",
    "...o.YyYBYyYKqQ........",
    "...O.BbBWbBbKqQ........",
    "...o.bBbWBbbKbqQq......",
    "...o.WwBbKKwWqQQ.......",
    "........oo..oo.........",
]

# ───── 盗贼：墨绿兜帽、红围巾尾飘后、褐皮背心、灰裤、反握短刀 ─────
PAL['thief'] = dict(SKIN, **{
    'G': hsv(150, 32, 66), 'g': hsv(166, 36, 52), 'h': hsv(192, 38, 40), 'j': hsv(140, 26, 80),
    'R': hsv(356, 56, 80), 'r': hsv(345, 64, 56), 'x': hsv(332, 60, 38),
    'A': hsv(24, 40, 56), 'a': hsv(12, 44, 40),
    'E': hsv(152, 58, 40), 'e': hsv(142, 38, 76),
    'O': hsv(28, 50, 64), 'o': hsv(14, 52, 44),
    'D': hsv(220, 14, 66), 'd': hsv(236, 20, 48),
    'W': hsv(200, 6, 92), 'w': hsv(210, 14, 70),
    'Y': hsv(44, 56, 86), 'y': hsv(32, 60, 64),
})
SPR['thief'] = [
    "..........jG.............",
    "........jjGGGg...........",
    ".......jGGGGggh..........",
    "......jGGGgGggghh........",
    "......GGAAAAggghh........",
    "......GAEASEEaghh........",
    "......GaeSSeZaghh........",
    ".......RRrRRrrx..rR......",
    "..W...rRRrrKxx.rRr.......",
    "..wW..sKOOYoOK.x.........",
    "....wWWsKOOoKwsK.........",
    ".......oYYyoOKwd.........",
    ".......DDdOoDd...........",
    ".......dDKKKdD...........",
    "......ooa...oo...........",
]

# ───── 武僧：黑发高马尾飘后、橙短褂、白腰带、黑裤绑腿、拳缠白布 ─────
PAL['monk'] = dict(SKIN, **{
    'A': hsv(226, 32, 56), 'B': hsv(238, 36, 44), 'C': hsv(254, 40, 33), 'a': hsv(214, 24, 70),
    'E': hsv(24, 60, 40), 'e': hsv(30, 46, 72),
    'O': hsv(28, 60, 88), 'o': hsv(18, 62, 70), 'x': hsv(6, 60, 50),
    'W': hsv(40, 4, 96), 'w': hsv(30, 10, 78),
    'D': hsv(230, 18, 40), 'd': hsv(248, 24, 30),
    'R': hsv(356, 56, 78), 'r': hsv(345, 62, 54),
})
SPR['monk'] = [
    "...............AB........",
    "..........aa..ABBC.......",
    "........aAAAAABBCC.B.....",
    ".......aAAaAABBBCC..BC...",
    "......aAAAAaBBBCCRr...C..",
    "......AEASEEBBBCCr.......",
    "......BeSSeZBBCC.........",
    ".......sSSSSKC...........",
    ".....WwsKKKKK............",
    ".....wWKOOoOoxK..........",
    "......sOoWOoxKsW.........",
    "......WwwRwwWw.ww........",
    "......xOOxKoOx...........",
    "......dDDdKDDd...........",
    "......ss.....ss..........",
]

SPR['knight_atk'] = [
    "...........R.............",
    ".........1RRRr...........",
    "........1122rrRr.........",
    ".......11122K23xr........",
    "......111222233344.......",
    "......yYYYYy233344.......",
    "+.....2ESSEE2334.YY......",
    "*.....3eSSeZ234KYBBY.....",
    "*......sSSSK334KYRBY.....",
    "WWWWWWWyOK1221KYRRrY.....",
    "*wwwwwwYOK1BB2KYBrY......",
    "*.......KwYYyO1KyYy......",
    "+.......bKBbBbK..........",
    ".......3KbbKBb3..........",
    ".....334KKKK.334.........",
]
SPR['priest_atk'] = [
    ".+.....................",
    "+*+.........WW.........",
    ".+Y+......WWWWww.......",
    "..YoY....WWWWWwwq......",
    "...YO...WWWWWwwqqQ.....",
    "....O..YyYYYyAwqqQ.....",
    ".....o.AEASEEAAwqQQ....",
    "......saeSSeZAwqQQq....",
    "......sSsSSSKwqQ..q....",
    ".......KwWBWWwKqQ......",
    "......wWBbWwYKqqQ......",
    "......YyYBYyYKqQ.......",
    "......BbBWbBbKqQ.......",
    "......bBbWBbbKbqQq.....",
    ".....WwBbKKwWqQQ.......",
    ".........oo..oo........",
]
SPR['thief_atk'] = [
    "...........jG............",
    ".........jjGGGg..........",
    "........jGGGGggh.....rR..",
    ".......jGGGgGggghh..rRr..",
    ".......GGAAAAggghhrRx....",
    ".......GAEASEEaghhx......",
    ".......GaeSSeZaghh.......",
    "+.......RRrRRrrx.........",
    "*WWWwsKrRRrrKxx..........",
    "+......KOOYoOK...........",
    "......sKOOoKwsK..........",
    "........oYYyoOKwd........",
    "........DDdOoDd..........",
    ".......dDKKKKdD..........",
    "......ooa.....oo.........",
]
SPR['monk_atk'] = [
    "...............AB........",
    "..........aa..ABBC.......",
    "........aAAAAABBCC.B.....",
    ".......aAAaAABBBCC..BC...",
    "......aAAAAaBBBCCRr...C..",
    "......AEASEEBBBCCr.......",
    "+.....BeSSeZBBCC.........",
    "*+.....sSSSSKC...........",
    "*WWwsssKKKKK.............",
    "*wWwOOoKOOoOoxK..........",
    "+.......OoWOoxKsW........",
    ".......WwwRwwWw.ww.......",
    "......xOOxKoOx...........",
    ".....dDDdKKDDd...........",
    "....ss.......ss..........",
]

ORDER = ['knight', 'knight_atk', 'priest', 'priest_atk', 'thief', 'thief_atk', 'monk', 'monk_atk']


def grid(name, fx=False):
    rows = SPR[name]
    w = max(map(len, rows))
    im = Image.new('RGBA', (w, len(rows)), (0, 0, 0, 0))
    p = dict(PAL[name.split('_')[0]], K=K)
    for y, r in enumerate(rows):
        for x, ch in enumerate(r):
            if ch != '.' and (ch in FX) == fx:
                im.putpixel((x, y), p[ch] + (255,))
    return im


def sprite(name):
    im = base.outline(grid(name))
    f = grid(name, True)
    for y in range(f.height):
        for x in range(f.width):
            q = f.getpixel((x, y))
            if q[3] and (not im.getpixel((x + 1, y + 1))[3] or im.getpixel((x + 1, y + 1))[:3] == K):
                im.putpixel((x + 1, y + 1), q)
    bb = im.getbbox()
    return im.crop(bb)


def sheet(ims, scale, bg=(58, 64, 60), gridlines=False):
    cw = max(i.width for i in ims) + 3
    ch = max(i.height for i in ims) + 2
    out = Image.new('RGB', (cw * len(ims) * scale, ch * scale), bg)
    for k, im in enumerate(ims):
        big = im.resize((im.width * scale, im.height * scale), Image.NEAREST)
        out.paste(big, (k * cw * scale + (cw - im.width) // 2 * scale, (ch - 1 - im.height) * scale), big)
    if gridlines:
        d = ImageDraw.Draw(out)
        for i in range(0, out.width, scale):
            d.line([(i, 0), (i, out.height)], fill=(80, 86, 82))
        for j in range(0, out.height, scale):
            d.line([(0, j), (out.width, j)], fill=(80, 86, 82))
    return out


if __name__ == '__main__':
    import sys
    names = sys.argv[1:] or ORDER
    ims = []
    for n in names:
        im = sprite(n)
        im.save(n + '.png')
        cols = len(set(p for p in im.get_flattened_data() if p[3]))
        print(n, im.size, '色数', cols)
        ims.append(im)
    ref = [Image.open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'examples', 'boy_idle.png'))]
    sheet(ref + ims, 8).save('orig.png')
    sheet(ims, 14, gridlines=True).save('check.png')

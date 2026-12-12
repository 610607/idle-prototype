# -*- coding: utf-8 -*-
"""tower 的道具摆件：自己逐格画的侧视像素图（进仓库，不用资产库）。
规矩照 art-draft/tbh-style/STANDARD.md 能用到物件上的几条：外描边一圈 1f1919（脚底也描），光从左上来，
每种材质 3–4 级、暗部换色相，软的东西不出 4 格以上直线，没有散点。
字符：每种材质一组，从亮到暗；'.' 透明；'K' 描边色（洞、缝）。每件给一帧或几帧。
python3 props.py → props.png 一览。"""
import colorsys

K = (31, 25, 25)


def hsv(h, s, v):
    return tuple(round(c * 255) for c in colorsys.hsv_to_rgb(h / 360, s / 100, v / 100))


PAL = {
    'K': K, 'Z': hsv(50, 6, 98),
    # 木：暖棕 4 级
    '1': hsv(32, 42, 74), '2': hsv(24, 48, 60), '3': hsv(14, 52, 46), '4': hsv(358, 46, 34),
    # 铁：冷灰 4 级
    '5': hsv(205, 8, 84), '6': hsv(214, 12, 66), '7': hsv(226, 16, 50), '8': hsv(240, 20, 36),
    # 金
    'Y': hsv(48, 56, 96), 'y': hsv(38, 66, 82), 'o': hsv(24, 70, 62),
    # 骨
    'B': hsv(46, 10, 94), 'b': hsv(38, 18, 78), 'd': hsv(26, 26, 60),
    # 火：黄 橙 红
    'F': hsv(52, 50, 100), 'f': hsv(34, 78, 98), 'r': hsv(12, 80, 82),
    # 诅咒火：紫
    'P': hsv(290, 30, 98), 'p': hsv(282, 56, 82), 'q': hsv(268, 62, 58),
    # 石：灰蓝 4 级
    'S': hsv(200, 10, 80), 's': hsv(210, 14, 64), 't': hsv(222, 18, 50), 'u': hsv(236, 22, 38),
    # 黏液、毒：绿
    'G': hsv(96, 46, 88), 'g': hsv(110, 56, 68), 'h': hsv(140, 58, 48),
    # 红布
    'R': hsv(356, 54, 80), 'r2': None, 'k': hsv(346, 58, 54), 'm': hsv(334, 56, 38),
    # 蓝光
    'C': hsv(186, 30, 100), 'c': hsv(198, 56, 92), 'e': hsv(214, 62, 70),
    # 紫菇
    'V': hsv(300, 30, 86), 'v': hsv(290, 46, 66), 'w': hsv(276, 50, 46),
    # 布白（蛛丝、蜡烛）
    'W': hsv(220, 6, 92), 'x': hsv(228, 12, 72),
    # 油：深褐黑
    'O': hsv(30, 40, 34), 'i': hsv(20, 40, 22),
}
del PAL['r2']

# ───────── 道具 ─────────
# 每件：frames=[[行...], ...]（每帧同大小），从上到下画；trig=True 的按触发播（第 0 帧是收着）
P = {}

# 钉板：木板底 + 一排铁钉
_plank = ["1111211111211112", "2K22222K22222K23", "3333333333333334"]
_tips = ["................", "..5...5...5...5.", ".56..56..56..56."]
_up = ["..5...5...5...5.", ".56..56..56..56.", ".57..57..57..57."]
P['spikes'] = [_tips + _plank, _up + _plank, _tips + _plank]   # 平时露钉尖，触发时整根刺出来

# 诅咒火把：铁杯木杆，紫火四帧
def _torch(fl):
    return fl + ["...5667...", "....67....", "....12....", "....23....", "....12....", "....23....", "....23....", "...2334..."]
P['torch'] = [_torch(f) for f in (
    ["....P.....", "...PpP....", "...pPpq...", "..qpPPq...", "..qppPpq.."],
    [".....P....", "....pP....", "...qPpq...", "..qpPPpq..", "..qpPPpq.."],
    ["...P......", "...pP.....", "..qpPp....", "..qpPPq...", "..qpPpPq.."],
    ["....P.....", "....Pp....", "...pPPq...", "..qpPPpq..", "..qppPpq.."],
)]

# 钱箱：小木箱、铁箍、开着口露金币
P['chest'] = [[
    "...YyYYyY.....",
    "..1YYyYoYy1...",
    ".1122222222321",
    ".5666666666678",
    ".2112111211234",
    ".2112YY11112K4",
    ".21121y1111234",
    ".5666666666678",
    ".3333333333344",
]]

# 白骨堆：骨头叠起来，最上面一个头骨
P['skeleton_t'] = [[
    ".....BBBb.......",
    "....BBBBbb......",
    "....BKBKbb......",
    ".....BbBb..BB...",
    "..Bb..bb..Bbbd..",
    ".BBbbBBbbBBbdd..",
    "dBbBBbbbBBBbbbd.",
    "BBbbdbBBbbdbBbbd",
]]

# 蝙蝠巢：石洞口，里面几对红眼
P['bat_t'] = [[
    "....SSSss.....",
    "..SSSsssstt...",
    ".SSsqwwwqttu..",
    ".SsqwwwwwqtU..".replace("U", "u"),
    "SSqwRwwwRwqtu.",
    "SsqwwwwwwwqtuK".replace("K", "u"),
    "SsqwwwRwRwqtu.",
    "Ssqwwwwwwwqtu.",
    "SSsqqqqqqqttuu",
]]

# 祭坛：石台、红布、一根蜡烛
P['altar'] = [[
    ".......F.......",
    "......fF.......",
    "......WW.......",
    "......Wx.......",
    ".SSSSSSSSSSSSs.",
    ".RRRRkRRRRkRRk.",
    "..RkRkRRkRkRk..",
    "..sSs.....tst..",
    "..sst.....ttu..",
    ".tsssttttttstu.",
]]

# 油桶：木桶两道铁箍，盖上漏一滴油
P['barrel'] = [[
    "...1112223..",
    "..112222233.",
    "..566666678.",
    ".11222222334",
    ".12222222334",
    ".12222222334",
    "..566666678.",
    "..122222334.",
    "...1222334..",
    "...OiO......",
]]

# 火盆：铁盆三条腿，火四帧
def _braz(fl):
    return fl + [".5566666778.", "..5666677..", "...67.67...", "...7...8...", "..78...88.."]
P['brazier'] = [_braz(f) for f in (
    ["....F......", "...fFf.....", "..rfFFfr...", ".rffFFffr.."],
    [".....F.....", "...rfF.....", "..rffFfr...", ".rfFFFffr.."],
    ["...F.......", "...fFf.r...", "..rfFFff...", ".rffFFffr.."],
    [".....F.....", "....Ff.....", "..rfFFfr...", ".rfFFfffr.."],
)]

# 提灯：木杆挂铁框灯笼，蓝光三帧
def _lan(c1, c2):
    return ["....78....", "...7..7...", "..566667..", "..6" + c1 + "7..", "..6" + c2 + "7..", "..566667..", "....78....",
            "....12....", "....23....", "....12....", "....23....", "...1233..."]
P['wisp_t'] = [_lan("CcCc", "cCce"), _lan("cCCc", "ecCc"), _lan("CCcc", "cCec")]

# 余烬：一小堆炭，红光闪
def _emb(a, b):
    return ["....." + a + "....", "...4" + b + "34..", "..434r34r4.", ".43r4334r34", "434433r4334"]
P['ember'] = [_emb("f...", "fr"), _emb(".f..", "rf"), _emb("..f.", "ff")]

# 毒菇：三朵紫菇
P['shroom'] = [[
    "....VVVv.......",
    "...VVWVvv......",
    "..VVVVvvvw.....",
    "..wvvvvvww.Vv..",
    "....WWx...VWvw.",
    ".Vv.WWx..wvvvw.",
    "VWvwWWx....Wx..",
    "wvvwWxx....Wx..",
    ".WxhhgghhhgWxh.",
]]

# 蛛网：一张圆网，中间趴着蜘蛛
P['web'] = [[
    ".x...W...x.",
    "..W.xWx.W..",
    ".xWW.W.WWx.",
    "W..Wx.xW..W",
    "xWW.wKw.WWx",
    "W..Wx.xW..W",
    ".xWW.W.WWx.",
    "..W.xWx.W..",
    ".x...W...x.",
]]

# 黏液池：一摊绿，冒泡三帧
def _pool(top):
    return [top, "..gGGGGgg..", ".gGGgGGgghh.", "hgggggghhhh."]
P['slime_t'] = [_pool("...G.......") , _pool(".....GG....") , _pool("........G..")]

# 棺材：竖着的六角棺，铁十字
P['coffin'] = [[
    "...11122...",
    "..1122223..",
    ".112255233.",
    ".122566623.",
    ".122256233.",
    ".122256233.",
    "..1222233..",
    "..1222234..",
    "...12234...",
    "...12334...",
    "....334....",
]]

# 墓碑：圆顶石碑，刻字两道，旁边一团鬼火
P['wraith'] = [[
    "........C.",
    "...SSs..cC",
    "..SSSst.c.",
    ".SSSSstt..",
    ".SuuuStt..",
    ".SSSSstt..",
    ".SuuSsttu.",
    ".SSSSsttu.",
    ".SSSsstuu.",
    "hgSSssttuh",
]]

# 绞刑架：木架挂绳圈，触发三帧（绳圈晃）
def _gal(dx):
    loop = [".b.", "b.b", "b.b", ".b."]
    rows = ["111111112..", ".b......3..", ".b......3.."]
    for r in loop:
        rows.append((("." * (dx + 0)) + r).ljust(8, ".")[:8] + "3..")
    rows += ["........3..", ".......134.", "......12334"]
    return rows
P['gallows'] = [_gal(0), _gal(1), _gal(0)]

# 女神像：石头雕的祈祷女人，石座
P['weeping'] = [[
    "....SSs....",
    "...SSsst...",
    "...SKsKt...",
    "...sSsst...",
    "..sSSsstt..",
    ".sSSssSstt.",
    ".SSsSsstt..",
    "..SSssstt..",
    "..SSssttu..",
    "..SSsstuu..",
    ".tSSSsttuu.",
    "tsssssttttu",
]]

# 黄金天平：横梁不动，两边秤盘一高一低（三帧：平、左低、右低）
def _sc(l, r):
    rows = [list("......Y......"), list("YyyyyyYyyyyyo")]
    for _ in range(6):
        rows.append(list("......y......"))
    rows += [list(".....yYo....."), list("...yyYYyoo...")]
    def pan(x0, n):
        for j in range(n):
            rows[2 + j][x0 + 1] = 'y'
        rows[2 + n][x0:x0 + 3] = list("yoy")
        rows[3 + n][x0:x0 + 3] = list("ooo")
    pan(0, l); pan(10, r)
    return ["".join(r) for r in rows]
P['scales'] = [_sc(2, 2), _sc(3, 1), _sc(1, 3)]

# 铁处女：竖着的铁柜，上头一张脸
P['maiden'] = [[
    "...5566...",
    "..556667..",
    "..5BbbB7..",
    "..5bKKb7..",
    "..5BbbB7..",
    ".55666678.",
    ".56KKK678.",
    ".56666678.",
    ".56K6K678.",
    ".56666678.",
    ".56666788.",
    "..667788..",
]]

# 圣遗物：石座上的玻璃罩，里面一块发光的骨片
P['reliquary'] = [[
    ".....Yy.....",
    "....WWWx....",
    "...W.CCx....",
    "...WCBbcx...",
    "...WCbdcx...",
    "...WxCcxx...",
    "..yYYyyyoo..",
    "...SSsstt...",
    "...Ssstuu...",
    "..SSsssttu..",
]]

# 丧钟：木架吊铜钟
P['bell'] = [[
    "1111111222223",
    "2....6....3..",
    "2...YYy...3..",
    "2..YYyyo..3..",
    "2..Yyyyo..3..",
    "2.YYyyyoo.3..",
    "2.yyyyyoo.3..",
    "2.ooo6ooo.3..",
    "2....7....3..",
    "23.......33..",
]]

# 战旗：木杆、红旗，三帧飘
def _ban(r1, r2, r3, r4):
    return ["1Y.........", "2" + r1, "2" + r2, "2" + r3, "2" + r4, "2.........", "2.........", "2.........", "3.........", "34........"]
P['banner'] = [
    _ban("RRRRkRRk..", "RRYRRkkk..", "RRRkRkk...", "Rk.Rk....."),
    _ban("RRRkRRkk..", "RRYRRkk...", "RRRkRkkm..", "Rk..Rk...."),
    _ban("RRRRRkk...", "RRYRkRkk..", "RRRkRkkk..", "Rk.Rk.m..."),
]


def _img(rows, Image):
    w = max(len(r) for r in rows) + 2
    h = len(rows) + 2
    im = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    cells = {}
    for y, r in enumerate(rows):
        for x, c in enumerate(r):
            if c != '.':
                cells[(x + 1, y + 1)] = c
    for (x, y), c in cells.items():
        im.putpixel((x, y), PAL[c] + (255,))
    for y in range(h):
        for x in range(w):
            if (x, y) in cells:
                continue
            if any((x + dx, y + dy) in cells for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                im.putpixel((x, y), K + (255,))
    return im


def frames(pid):
    from PIL import Image
    fr = [_img(rows, Image) for rows in P[pid]]
    w = max(f.width for f in fr); h = max(f.height for f in fr)
    out = []
    for f in fr:                       # 统一画布，底对齐、左右居中
        cv = Image.new('RGBA', (w, h), (0, 0, 0, 0)); cv.paste(f, ((w - f.width) // 2, h - f.height)); out.append(cv)
    return out


if __name__ == '__main__':
    from PIL import Image, ImageDraw
    s, cw = 6, 22
    ids = list(P)
    cols = 6
    rows = (len(ids) + cols - 1) // cols
    sheet = Image.new('RGB', (cols * cw * s, rows * (cw + 4) * s), (35, 14, 29))
    d = ImageDraw.Draw(sheet)
    for i, pid in enumerate(ids):
        f = frames(pid)[-1]
        f = f.resize((f.width * s, f.height * s), Image.NEAREST)
        x, y = (i % cols) * cw * s, (i // cols) * (cw + 4) * s
        d.rectangle([x, y + cw * s - 2 * s, x + cw * s, y + cw * s], fill=(48, 51, 44))
        sheet.paste(f, (x + (cw * s - f.width) // 2, y + cw * s - f.height), f)
        d.text((x + 4, y + cw * s + 4), pid, fill=(240, 230, 160))
    sheet.save('props.png')
    print('ok', len(ids))

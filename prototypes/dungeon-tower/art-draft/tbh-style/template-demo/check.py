# -*- coding: utf-8 -*-
"""立体感自查：每人每帧按 STANDARD 第三、四、七节量，出 check.png；最后一列列出 4 格以上的直线（位置图另跑 lines.py 出 lines.png），要人看。python3 check.py"""
import colorsys
from PIL import Image, ImageDraw, ImageFont
import template as T, dens, inner, sat, lines

ITEMS = [('布几级', '≥4'), ('暗部换色相', '每级≥8°'), ('圆柱受光', '中亮边暗'), ('头下暗一级', ''), ('内部黑线', '12–20%'),
         ('同色矩形', '≤4'), ('色块数', '≥36'), ('平均 S', '33–40'), ('平均 V', '61–70'), ('色数', '≤24'), ('直线≥4格', '人工确认')]


def V(c): return max(c) / 255
def Hh(c): return colorsys.rgb_to_hsv(*[x / 255 for x in c])[0] * 360


def frames(ch):
    st = T.STANCES[ch['stance']]
    return [('待机', st), ('呼吸', T.breath(st))] + [('%s%d' % (T.SKILL_NAMES[sk], i + 1), p) for sk in ch['skills'] for i, p in enumerate(T.SKILLS[sk])]


def measure(ch, p):
    pal = dict(T.COMMON, **ch['pal'])
    cv = T.compose(ch, p, weapon=False, fx=False)
    hx, hy, cx_, cy, px, py = T.geometry(p)
    used = set(c for r in cv for c in r if c)
    lv = [k for k in 'Aabc' if k in used]
    hs = [Hh(pal[k]) for k in 'Aabc']
    dh = [min(abs(a - b), 360 - abs(a - b)) for a, b in zip(hs, hs[1:])]
    # 圆柱：胸第 2 行，布格子的明度，最亮的在中间，两端比它暗
    row = [V(pal[c]) for c in cv[cy + 1][cx_ + 1:cx_ + 8] if c and c not in 'Ss']
    cyl = len(row) < 3 or (max(row) > row[0] and max(row) > row[-1])
    FAM = ['Aabc', 'UuMmn', 'QqOo', '123']
    fam = lambda c: next((i for i, f in enumerate(FAM) if c in f), None)
    pairs = [(V(pal[a]), V(pal[b])) for a, b in zip(cv[cy][cx_ + 1:cx_ + 8], cv[cy + 1][cx_ + 1:cx_ + 8])
             if a and b and fam(a) is not None and fam(a) == fam(b)]
    under = len(pairs) < 2 or sum(a for a, _ in pairs) < sum(b for _, b in pairs)
    if ch.get('collar'):                 # 有领口的：下巴正下方就是领口，这一行暗的级要占一半以上
        cs = [x for x in ch['collar'] if x not in '.K']
        under = sum(1 for x in cs if x.islower()) * 2 >= len(cs)
    cls = inner.classify(T.render(ch, p, full=True, fx=False))
    im = T.render(ch, p, full=True, weapon=False, fx=False)
    inn = sum(r.count('#') for r in cls); col = sum(r.count('+') for r in cls)
    cw = T.compose(ch, p, fx=False)      # 武器不算身体：有色格里去掉武器占的
    col -= sum(1 for y in range(T.H_) for x in range(T.W_) if cw[y][x] != cv[y][x] and cw[y][x] not in (None, 'K') and cv[y][x] is None)
    rect, hr, vr, cl = dens.metrics(im, range(cy + 1, T.GY + 2))
    px_ = [q[:3] for q in im.get_flattened_data() if q[3] and q[:3] != T.K]
    s_, v_, _ = sat.stats(px_)
    ncol = len(set(q for q in T.render(ch, p, fx=False).get_flattened_data() if q[3]))
    pct = inn * 100 / (inn + col)
    ln = lines.find(ch, p)
    lt = ' '.join('%s%s%d' % (pt, o, n) for kind, o, x, y, n, pt in ln[:3]) + ('…' if len(ln) > 3 else '')
    return [(len(lv), len(lv) >= 4), ('%d°' % min(dh), min(dh) >= 8), ('', cyl), ('', under), ('%d%%' % round(pct), 12 <= round(pct) <= 20),
            (rect, rect <= 4), (cl, cl >= 36), (s_, 33 <= s_ <= 40), (v_, 61 <= v_ <= 70), (ncol, ncol <= 24), ('%d 条 %s' % (len(ln), lt), None)]


def table():
    return [(n, [(fn, measure(ch, p)) for fn, p in frames(ch)]) for n, ch in T.CHARS]


if __name__ == '__main__':
    tb = table()
    font = ImageFont.truetype('/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc', 15)
    rows = sum(len(f) for _, f in tb)
    cw, rh, lw = 96, 26, 250
    out = Image.new('RGB', (lw + cw * len(ITEMS) + 200, rh * (rows + 2) + 10), (35, 14, 29))
    d = ImageDraw.Draw(out)
    for i, (a, b) in enumerate(ITEMS):
        d.text((lw + i * cw, 4), a, fill=(240, 230, 160), font=font); d.text((lw + i * cw, rh + 2), b, fill=(170, 170, 170), font=font)
    y = rh * 2 + 6; bad = 0
    for n, fr in tb:
        for fn, ms in fr:
            d.text((8, y), '%s %s' % (n, fn), fill=(230, 230, 230), font=font)
            for i, (v, ok) in enumerate(ms):
                if ok is None:          # 直线只列出来，不判对错
                    d.text((lw + i * cw, y), str(v), fill=(240, 220, 120), font=font); continue
                bad += not ok
                d.text((lw + i * cw, y), ('✓ ' if ok else '✗ ') + str(v), fill=(140, 210, 140) if ok else (240, 110, 100), font=font)
            y += rh
    out.save('check.png')
    for n, fr in tb:
        for fn, ms in fr:
            print(n, fn, ' '.join(('' if ok is None else 'ok' if ok else 'XX') + str(v) for v, ok in ms))
    print('不合格 %d 项' % bad)

# -*- coding: utf-8 -*-
"""第六版对第七版：各人站姿两帧并排，下面标前倾量值；再出一张 7 站姿 × 5 人的前倾表。python3 compare.py → compare.png"""
import importlib
from PIL import Image, ImageDraw, ImageFont
import template as T4
T3 = importlib.import_module('v6_template')
font = ImageFont.truetype('/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc', 15)
BG, GROUND = (35, 14, 29), (48, 51, 44)


def lean(T, ch, p):
    """和 template.lean 同一个量法，两版都能用：头（8 行，含头发）左右边的中点、上身重心，各自比两脚中点靠前几格。"""
    bare = {k: v for k, v in ch.items() if k not in ('tail', 'back', 'hat', 'plume', 'weapon', 'skirt')}
    q = dict(p, fh=(0, 2), bh=(0, 2), fx=[])
    cv = T.compose(bare, q)
    hy = T.GY - 16 + p['head'][1]; py = T.GY - 5 + p['hip'][1]
    feet = [x for r in cv for x, c in enumerate(r) if c in ('F', 'f')]
    fmid = (min(feet) + max(feet)) / 2
    head = [x for y in range(hy, hy + 8) for x, c in enumerate(cv[y]) if c is not None]
    body = head + [x for y in range(hy + 8, py + 3) for x, c in enumerate(cv[y]) if c is not None and c not in '123SsK']
    return fmid - (min(head) + max(head)) / 2, fmid - sum(body) / len(body)


def cell(T, ch, p, s=6, w=30):
    im = T.render(ch, p).crop((T.CX - 16, 0, T.CX - 16 + w, T.H_ + 1))
    return im.resize((im.width * s, im.height * s), Image.NEAREST)


s, w = 9, 30
names = [n for n, _ in T4.CHARS]
rh = (T4.H_ + 1) * s + 46
out = Image.new('RGB', (110 + 6 * w * s + 80, 34 + rh * len(names)), BG)
d = ImageDraw.Draw(out)
for i, t in enumerate(['第六版 待机', '第六版 呼吸', '第七版 待机', '第七版 呼吸', '第六版 出手', '第七版 出手']):
    d.text((110 + i * w * s + (20 if i >= 2 else 0) + (20 if i >= 4 else 0) + 30, 8), t, fill=(240, 230, 160), font=font)
for j, n in enumerate(names):
    y0 = 34 + j * rh
    d.text((8, y0 + 40), n, fill=(230, 230, 230), font=font)
    for k, T in enumerate((T3, T4)):
        ch = dict(T.CHARS)[n]; st = T.STANCES[ch['stance']]
        d.text((8, y0 + 62 + k * 20), '%s版 %s' % ('六七'[k], ch['stance']), fill=(170, 170, 170), font=font)
        for i, p in enumerate((st, T.breath(st))):
            big = cell(T, ch, p, s, w)
            x0 = 110 + (k * 2 + i) * w * s + (20 if k else 0)
            gy = y0 + (T4.H_ + 1) * s
            d.rectangle([x0, gy, x0 + w * s - 4, gy + 6], fill=GROUND)
            out.paste(big, (x0, gy - big.height), big)
            h, b = lean(T, ch, p)
            bad = abs(h) > 1 or abs(b) > 1
            d.text((x0 + 20, gy + 12), '头 %+.1f  上身 %+.1f' % (h, b), fill=(240, 110, 100) if bad else (140, 210, 140), font=font)
for j, n in enumerate(names):          # 右边两列：各人第一个技能的出手帧
    y0 = 34 + j * rh
    for k, T in enumerate((T3, T4)):
        ch = dict(T.CHARS)[n]
        im = T.render(ch, T.SKILLS[ch['skills'][0]][1]).crop((T.CX - 20, 0, T.CX - 20 + w + 4, T.H_ + 1))
        big = im.resize((im.width * s, im.height * s), Image.NEAREST)
        x0 = 110 + (4 + k) * w * s + 40 + k * 20
        gy = y0 + (T4.H_ + 1) * s
        d.rectangle([x0, gy, x0 + w * s - 4, gy + 6], fill=GROUND)
        out.paste(big, (x0, gy - big.height), big)
out.save('compare.png')

# 前倾表：7 站姿 × 5 人，待机/呼吸两帧里绝对值大的那个
keys = [k for k, _, _ in T4.TRAITS]
tw = Image.new('RGB', (150 + 150 * len(keys), 60 + 52 * len(names)), BG)
d = ImageDraw.Draw(tw)
d.text((8, 6), '头中线比两脚中线靠前几格（正 = 前倾）。每格：第六版 → 第七版；两帧取大的', fill=(240, 230, 160), font=font)
for i, k in enumerate(keys):
    d.text((150 + i * 150, 32), k, fill=(240, 230, 160), font=font)
for j, n in enumerate(names):
    d.text((8, 60 + j * 52), n, fill=(230, 230, 230), font=font)
    for i, k in enumerate(keys):
        v = []
        for T in (T3, T4):
            ch = dict(T.CHARS)[n]; st = T.STANCES[k]
            v.append(max((lean(T, ch, p) for p in (st, T.breath(st))), key=lambda t: max(abs(t[0]), abs(t[1]))))
        own3 = dict(T3.CHARS)[n]['stance'] == k
        d.text((150 + i * 150, 60 + j * 52), '头 %+.1f → %+.1f' % (v[0][0], v[1][0]), fill=(240, 110, 100) if abs(v[0][0]) > 1 else (200, 200, 200), font=font)
        d.text((150 + i * 150, 80 + j * 52), '身 %+.1f → %+.1f%s' % (v[0][1], v[1][1], ' ★' if own3 else ''), fill=(240, 110, 100) if abs(v[0][1]) > 1 else (150, 150, 150), font=font)
        print(n, k, 'v3 头%+.1f 身%+.1f' % v[0], 'v4 头%+.1f 身%+.1f' % v[1], '★' if own3 else '')
tw.save('lean.png')

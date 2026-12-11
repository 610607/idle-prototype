# -*- coding: utf-8 -*-
"""找直线：每帧外轮廓上、色块边上连续 4 格以上的直横线、直竖线，列出位置，出 lines.png 给人看。武器和特效不算。
直线不一定错（地面、腰带、杖身本来就直），但每一条都要说得出理由；软的东西（帽檐、头发、布边、披风下摆、袖口）不该有。
python3 lines.py"""
from PIL import Image, ImageDraw, ImageFont
import template as T

MIN = 4


def runs(flags):
    """flags: 一串 key（None 表示不算），返回 (起点, 长度, key) 的连续段。"""
    out, i = [], 0
    while i < len(flags):
        if flags[i] is None:
            i += 1; continue
        j = i
        while j < len(flags) and flags[j] == flags[i]:
            j += 1
        if j - i >= MIN:
            out.append((i, j - i, flags[i]))
        i = j
    return out


def part(ch, p, y):
    hy, cy = T.geometry(p)[1], T.geometry(p)[3]
    return '帽' if y < hy else '头' if y < hy + 8 else '身' if y < T.GY - 2 else '腿脚'


def find(ch, p):
    """返回 [(类别, 方向, x, y, 长度, 部位)]。类别：轮廓 / 色块 / 黑线。坐标是画布格。"""
    cv = T.compose(ch, p, weapon=False, fx=False)
    W, H = T.W_, T.H_
    f = lambda x, y: cv[y][x] if 0 <= x < W and 0 <= y < H else None
    res = []
    for y in range(H + 1):               # 横：第 y 行上沿
        up = [('上' if f(x, y) and not f(x, y - 1) else '下' if f(x, y - 1) and not f(x, y) else None) for x in range(W)]
        for x, n, k in runs(up):
            if not (k == '下' and y == T.GY + 1):       # 脚底踩地不算
                res.append(('轮廓', '横', x, y, n, part(ch, p, y if k == '上' else y - 1)))
    for x in range(W + 1):
        lf = [('左' if f(x, y) and not f(x - 1, y) else '右' if f(x - 1, y) and not f(x, y) else None) for y in range(H)]
        for y, n, k in runs(lf):
            res.append(('轮廓', '竖', x, y, n, part(ch, p, y)))
    for y in range(H):                   # 同色横条：上沿或下沿整条都换了色才算一条边
        for x, n, k in runs([cv[y][x] for x in range(W)]):
            if all(f(x + i, y - 1) != k for i in range(n)) or all(f(x + i, y + 1) != k for i in range(n)):
                res.append(('黑线' if k == 'K' else '色块', '横', x, y, n, part(ch, p, y)))
    for x in range(W):
        for y, n, k in runs([cv[y][x] for y in range(H)]):
            if all(f(x - 1, y + i) != k for i in range(n)) or all(f(x + 1, y + i) != k for i in range(n)):
                res.append(('黑线' if k == 'K' else '色块', '竖', x, y, n, part(ch, p, y)))
    return res


def frames(ch):
    st = T.STANCES[ch['stance']]
    return [('待机', st), ('呼吸', T.breath(st))] + [('%s%d' % (T.SKILL_NAMES[sk], i + 1), p) for sk in ch['skills'] for i, p in enumerate(T.SKILLS[sk])]


COL = {'轮廓': (255, 90, 80), '色块': (255, 210, 60), '黑线': (90, 220, 255)}

if __name__ == '__main__':
    font = ImageFont.truetype('/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc', 14)
    s, w = 8, 34
    rh = (T.H_ + 1) * s + 8
    nf = max(len(frames(ch)) for _, ch in T.CHARS)
    out = Image.new('RGB', (90 + nf * w * s, 30 + rh * len(T.CHARS)), (35, 14, 29))
    d = ImageDraw.Draw(out)
    d.text((8, 6), '连续 4 格以上的直线（不含武器、特效、脚底）：红 = 外轮廓，黄 = 同色色块的边，蓝 = 内部黑线。每条都要说得出理由。', fill=(240, 230, 160), font=font)
    total = 0
    for j, (n, ch) in enumerate(T.CHARS):
        d.text((8, 30 + j * rh + 60), n, fill=(230, 230, 230), font=font)
        for i, (fn, p) in enumerate(frames(ch)):
            x0, y0 = 90 + i * w * s, 30 + j * rh
            im = T.render(ch, p, weapon=False, fx=False).crop((T.CX - 16, 0, T.CX - 16 + w, T.H_ + 1))
            out.paste(im.resize((im.width * s, im.height * s), Image.NEAREST), (x0, y0), im.resize((im.width * s, im.height * s), Image.NEAREST))
            fs = find(ch, p); total += len(fs)
            for kind, o, x, y, ln, pt in fs:
                px, py = x0 + (x + 1 - (T.CX - 16)) * s, y0 + (y + 1) * s
                if kind == '轮廓':
                    d.line([px, py, px + (ln * s if o == '横' else 0), py + (ln * s if o == '竖' else 0)], fill=COL[kind], width=2)
                else:
                    d.rectangle([px + 2, py + 2, px + (ln if o == '横' else 1) * s - 3, py + (ln if o == '竖' else 1) * s - 3], outline=COL[kind])
            if fs:
                print('%s %s：' % (n, fn) + '；'.join('%s%s%s %d 格' % (pt, kind, o, ln) for kind, o, x, y, ln, pt in fs))
    print('共 %d 条' % total)
    out.save('lines.png')

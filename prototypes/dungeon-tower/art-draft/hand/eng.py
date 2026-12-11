# 手绘第二批：手画分区（每块一个字符）+ 按左上光给每块定明暗 + 手画细节覆盖层。
from PIL import Image
hexc = lambda h: tuple(int(h[i:i+2], 16) for i in (1, 3, 5)) + (255,)
INK = "#120a12"
# 色阶：暗端偏冷偏紫、亮端偏暖，暗端共用一类近黑
MAT = {
 "fur":   ["#241c2c", "#3e3448", "#5e5264", "#857682", "#b2a2a2"],
 "pink":  ["#3c1626", "#7a3044", "#b45662", "#e08a84", "#ffc4ae"],
 "bone":  ["#2e2230", "#5e4c4c", "#968266", "#cfc096", "#fbf4d8"],
 "slime": ["#0c2230", "#1a4c4a", "#2a8458", "#5cba64", "#b6ec88"],
 "wood":  ["#241420", "#4a2622", "#784226", "#a86a34", "#d89c58"],
 "iron":  ["#1a1a28", "#43485e", "#5c6478", "#949eb0", "#dce4ea"],
 "rust":  ["#24141c", "#4e2a26", "#80462c", "#a8683c", "#cc9458"],
 "gold":  ["#3a1a1c", "#7a4018", "#bc8022", "#ecc444", "#fff0a0"],
 "blue":  ["#14143a", "#222c66", "#36509c", "#5a7ecc", "#98bcf0"],
 "red":   ["#260a1c", "#521426", "#86202c", "#bc3a36", "#e8745a"],
 "stone": ["#1e1820", "#2e2632", "#463c4a", "#615466", "#82748a"],
 "stone2":["#1a1620", "#2a222e", "#3c3242", "#524658", "#6c5e72"],
 "fire":  ["#7a1820", "#d03a24", "#f0801c", "#ffcc3c", "#fff6c8"],
 "wing":  ["#1c1426", "#33243c", "#4e3654", "#6e4e6c", "#94728a"],
 "leather":["#22141c", "#4a2a26", "#764432", "#a06a48", "#c89a6c"],
}
# 覆盖层直接色
OV = {"k": INK, "w": "#ffffff", "r": "#e8302c", "R": "#ff9070", "y": "#ffd040", "Y": "#fff6c0",
      "o": "#f08a1c", "x": "#6e1420", "g": "#7cff9a", "d": "#fbf4d8", "c": "#cfc096"}

def grid(s):
    rows = [r.rstrip() for r in s.strip("\n").split("\n")]
    return rows

def shade_auto(mask, regs, w, h, flags):
    """mask: 字符行；regs: 字符->材质名。返回 {(x,y): (材质, 阶)}"""
    at = lambda x, y: mask[y][x] if 0 <= y < h and 0 <= x < len(mask[y]) else "."
    out = {}
    for y in range(h):
        for x in range(w):
            c = at(x, y)
            if c not in regs: continue
            mat = regs[c]; same = lambda dx, dy: at(x+dx, y+dy) == c
            # 这一列里这块的上下端
            top = y
            while same(0, top - y - 1): top -= 1
            bot = y
            while same(0, bot - y + 1): bot += 1
            run = bot - top + 1; t = (y - top) / max(run - 1, 1)
            v = 3 if t < 0.22 else (2 if t < 0.62 else 1)
            if run <= 2: v = 2 if y == top else 1
            if not same(-1, 0) and t < 0.7: v += 1          # 左边受光面
            if not same(1, 0): v -= 1                        # 右边背光
            if not same(0, -1) and not same(-1, 0): v += 1   # 左上角
            f = flags.get(c, "")
            if "b" in f and run >= 5:                        # 底部反光、反光上面一行最暗
                if y == bot: v = 2
                elif y == bot - 1: v = min(v, 0 if "B" in f else 1)
            if "d" in f: v -= 1                              # 后排肢体压暗一阶
            hi = 4 if "4" in f else 3
            out[(x, y)] = (mat, max(0, min(hi, v)))
    return out


# ---- 体积版：每块声明一个“形”，按法线·光算明暗；块之间有前后（z），前面的往右下投影 ----
import math
_L = (-0.55, -0.70, 0.60); _n = math.sqrt(sum(c * c for c in _L)); LIGHT = tuple(c / _n for c in _L)

def _step(d, bounce=True):
    """法线·光 -> 色阶。亮部窄、暗部宽；背光最边上一圈回一阶（地面反光）"""
    if d > 0.93: return 4
    if d > 0.68: return 3
    if d > 0.36: return 2
    if d > -0.05: return 1
    if bounce and d < -0.52: return 1
    return 0

def _dot(nx, ny):
    r = nx * nx + ny * ny
    if r > 1: k = math.sqrt(r); nx /= k; ny /= k; r = 1
    return nx * LIGHT[0] + ny * LIGHT[1] + math.sqrt(1 - r) * LIGHT[2]

def shade(mask, regs, w, h, flags, forms=None, z=None):
    """forms: 字符 -> 形
      'pN'        平面，固定阶 N（顶面 3、正面 2、侧面 1、凹进去的 0）
      'cylh[:a:b]' 轴横着的圆柱（明暗从上到下变）；a..b 是露出来的那段法线范围，默认 -1..1
      'cylv[:a:b]' 轴竖着的圆柱（明暗从左到右变）
      'ball[:cy]'  椭球，按这块的外接框；cy 是球心在框里的高度比例（默认 0.5，趴着的东西用 0.6~0.7）
      'puff'       任意形状鼓起来（按离边的距离算高度）
    z: 字符 -> 前后层，大的在前；前面的块往右、下各投 1 格影子（差 2 层以上投 2 格）"""
    out = shade_auto(mask, regs, w, h, flags)
    forms = forms or {}; z = z or {}
    at = lambda x, y: mask[y][x] if 0 <= y < h and 0 <= x < w else "."
    for c, form in forms.items():
        pts = [(x, y) for y in range(h) for x in range(w) if mask[y][x] == c]
        if not pts: continue
        mat = regs[c]; f = flags.get(c, ""); hi = 4 if "4" in f else 3
        kind, *arg = form.split(":"); arg = [float(a) for a in arg]
        xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
        x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
        if kind == "puff":
            S = set(pts)
            edge = [(x, y) for y in range(-1, h + 1) for x in range(-1, w + 1) if (x, y) not in S
                    and any((x + dx, y + dy) in S for dx in (-1, 0, 1) for dy in (-1, 0, 1))]
            dist = {p: min(math.hypot(p[0] - e[0], p[1] - e[1]) for e in edge) - 0.5 for p in pts}
            R = max(dist.values()) + 0.01
            H = {p: math.sqrt(max(0, R * R - (R - d) ** 2)) for p, d in dist.items()}
            for _ in range(2):
                H = {p: sum(H.get((p[0] + dx, p[1] + dy), 0) for dx in (-1, 0, 1) for dy in (-1, 0, 1)) / 9 for p in pts}
        for (x, y) in pts:
            if kind[0] == "p" and kind[1:].isdigit():
                v = int(kind[1:])
            elif kind in ("cylh", "cylv"):
                a, b = arg if arg else (-1.0, 1.0)
                dx, dy = (0, 1) if kind == "cylh" else (1, 0)
                lo = 0
                while at(x - dx * (lo + 1), y - dy * (lo + 1)) == c: lo += 1
                hi_ = 0
                while at(x + dx * (hi_ + 1), y + dy * (hi_ + 1)) == c: hi_ += 1
                t = (lo + 0.5) / (lo + hi_ + 1); n = a + (b - a) * t
                v = _step(_dot(0, n) if kind == "cylh" else _dot(n, 0), bounce=(lo + hi_ + 1) >= 5)
            elif kind == "ball":
                cyf = arg[0] if arg else 0.5
                cx = (x0 + x1) / 2; rx = (x1 - x0 + 1) / 2
                cy = y0 + (y1 - y0 + 1) * cyf - 0.5; 
                ry = (cy - y0 + 0.5) if y <= cy else (y1 - cy + 0.5)
                v = _step(_dot((x - cx) / rx, (y - cy) / ry), bounce=(y1 - y0) >= 5)
            elif kind == "puff":
                g = lambda p: H.get(p, 0)
                gx = (g((x + 1, y)) - g((x - 1, y))) / 2; gy = (g((x, y + 1)) - g((x, y - 1))) / 2
                k = math.sqrt(gx * gx + gy * gy + 1)
                d = (-gx * LIGHT[0] - gy * LIGHT[1] + LIGHT[2]) / k
                v = _step(d, bounce=False)
            else: continue
            if "d" in f: v -= 1
            out[(x, y)] = (mat, max(0, min(hi, v)))
    if z is not None and forms:
        zz = lambda ch: z.get(ch, 0)
        for (x, y), (mat, v) in list(out.items()):
            c = at(x, y)
            if "n" in flags.get(c, ""): continue          # 自发光的不吃影子
            me = zz(c); dark = 0
            for dx, dy in ((-1, -1), (0, -1), (-1, 0)):
                o = at(x + dx, y + dy)
                if o in regs and o != c and zz(o) > me: dark = 1
            for dx, dy in ((-2, -2), (-1, -2), (-2, -1), (0, -2)):
                o = at(x + dx, y + dy)
                if o in regs and o != c and zz(o) >= me + 2: dark = max(dark, 1)
            if dark: out[(x, y)] = (mat, max(0, v - dark))
    return out

def render(sp):
    mask = grid(sp["mask"]); w, h = sp["size"]
    mask = [r.ljust(w, ".") for r in mask] + ["." * w] * (h - len(mask))
    px = shade(mask, sp["regs"], w, h, sp.get("flags", {}), sp.get("forms"), sp.get("z"))
    ov = [r.ljust(w, ".") for r in grid(sp["ov"])] if sp.get("ov") else []
    for y, r in enumerate(ov):
        for x, ch in enumerate(r):
            if ch == ".": continue
            if ch in "01234":
                if (x, y) in px: px[(x, y)] = (px[(x, y)][0], int(ch))
            elif ch in "^v":                               # 相对：亮一阶、暗一阶
                if (x, y) in px: m_, v_ = px[(x, y)]; px[(x, y)] = (m_, max(0, min(4, v_ + (1 if ch == "^" else -1))))
            elif ch == "-": px.pop((x, y), None)
            else: px[(x, y)] = ("ov", ch)
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0)); p = im.load()
    for (x, y), (m, v) in px.items():
        p[x, y] = hexc(OV[v] if m == "ov" else MAT[m][v])
    filled = {k for k in px}
    # 落地影：脚下一条压扁的椭圆，往右偏（光从左上来），画在最底层
    if sp.get("ground"):
        gy, gx0, gx1 = sp["ground"]
        for yy, a, b in ((gy, gx0 + 2, gx1 - 1), (gy + 1, gx0, gx1), (gy + 2, gx0 + 3, gx1 - 3)):
            for x in range(max(a, 0), min(b, w - 1) + 1):
                if 0 <= yy < h and (x, yy) not in filled: p[x, yy] = (14, 8, 16, 150)
    # 外轮廓：整体一圈墨线
    for y in range(h):
        for x in range(w):
            if (x, y) in filled: continue
            if any((x+dx, y+dy) in filled for dx, dy in ((1,0),(-1,0),(0,1),(0,-1))):
                p[x, y] = hexc(INK)
    return im

# 前后对比：上排改前（hand2 的原图），下排体积版；8 倍最近邻
import sys; sys.path.insert(0, '.')
import eng, sp
from PIL import Image
H2 = "../hand2/h-%s.png"
pairs = [("chest", "chest3"), ("slime", "slime3"), ("knight", "knight3"), ("knight2", "knight3b"), ("skeleton", "skeleton3")]
before = [Image.open(H2 % a).convert("RGBA") for a, _ in pairs]
after = [eng.render(sp.S[b]) for _, b in pairs]
for (_, b), im in zip(pairs, after): im.save(f"h-{b}.png")
W = sum(i.width + 4 for i in before) + 4; H = 2 * 36 + 2
sh = Image.new("RGBA", (W, H), (58, 48, 40, 255)); x = 4
for a, b in zip(before, after):
    sh.alpha_composite(a, (x, 2)); sh.alpha_composite(b, (x, 38)); x += a.width + 4
k = int(sys.argv[1]) if len(sys.argv) > 1 else 8
sh.resize((W * k, H * k), Image.NEAREST).save("compare.png")
print(sh.size)

"""把 Fusion Pixel 12px 简体裁成界面用到的字，改名 Tower Pixel，输出 fp12.woff2。

用法：python3 web/fonts/subset.py <fusion-pixel-12px-proportional-zh_hans.ttf>
字体来自 https://github.com/TakWolf/fusion-pixel-font （OFL 1.1，许可见同目录 OFL.txt）。
改了 locales/zh.json 或 template.html 里的字以后重跑；build.py 发现缺字会提示。
"""
import json, os, sys
from fontTools import subset

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

def used_chars():
    s = set(chr(c) for c in range(0x20, 0x7F))
    s |= set("×→←↑↓·…—–“”‘’「」【】（）：；，。、！？％＋－＝／★☆◆◇■□▲△●○✓✗✕")
    for p in ("locales/zh.json", "web/template.html", "content/tower.json"):
        with open(os.path.join(ROOT, p), encoding="utf-8") as f:
            s |= set(f.read())
    return "".join(sorted(c for c in s if c >= " "))

if __name__ == "__main__":
    src = sys.argv[1]
    opts = subset.Options(); opts.flavor = "woff2"; opts.layout_features = []; opts.name_IDs = ["*"]
    font = subset.load_font(src, opts)
    sub = subset.Subsetter(opts); sub.populate(text=used_chars()); sub.subset(font)
    # OFL 保留了字体名：裁过的字体是改动版，按许可换个名字
    for rec in font["name"].names:
        if rec.nameID in (1, 3, 4, 6, 16, 17, 21, 22):
            v = rec.toUnicode().replace("Fusion Pixel", "Tower Pixel").replace("fusion-pixel", "tower-pixel").replace("FusionPixel", "TowerPixel").replace("Fusion-Pixel", "Tower-Pixel")
            rec.string = v
    out = os.path.join(HERE, "fp12.woff2")
    subset.save_font(font, out, opts)
    print(out, os.path.getsize(out))

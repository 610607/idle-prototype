import base64, io, os

HERE = os.path.dirname(os.path.abspath(__file__))


def _outline(im, col):
    """在不透明像素外描一圈 1 像素的边（画布先各边扩 1 格）。"""
    from PIL import Image
    w, h = im.size
    big = Image.new("RGBA", (w + 2, h + 2), (0, 0, 0, 0))
    big.paste(im, (1, 1))
    a = big.getchannel("A").point(lambda x: 255 if x > 0 else 0)
    ring = Image.new("L", big.size, 0)
    for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
        ring.paste(255, (0, 0), a.transform(big.size, Image.AFFINE, (1, 0, dx, 0, 1, dy)))
    c = col.lstrip("#")
    lay = Image.new("RGBA", big.size, tuple(int(c[i:i + 2], 16) for i in (0, 2, 4)) + (255,))
    out = Image.new("RGBA", big.size, (0, 0, 0, 0))
    out.paste(lay, (0, 0), ring)
    out.alpha_composite(big)
    return out


def pack(frames):
    from PIL import Image
    # 简单装箱：按高度排，一行行放，宽 1024
    items = sorted(((k, i, f) for k, fr in frames.items() for i, f in enumerate(fr)), key=lambda t: -t[2].size[1])
    W, x, y, rowh, pos = 1024, 0, 0, 0, {}
    shared = {}
    for k, i, f in items:
        w, h = f.size
        key = (w, h, f.tobytes())
        if key in shared:
            pos[(k, i)] = shared[key]
            continue
        if x + w > W:
            x, y, rowh = 0, y + rowh + 1, 0
        pos[(k, i)] = shared[key] = (x, y, w, h)
        x += w + 1
        rowh = max(rowh, h)
    atlas = Image.new("RGBA", (W, y + rowh), (0, 0, 0, 0))
    for k, i, f in items:
        atlas.paste(f, pos[(k, i)][:2])
    meta = {k: [list(pos[(k, i)]) for i in range(len(fr))] for k, fr in frames.items()}
    buf = io.BytesIO()
    atlas.save(buf, "PNG", optimize=True)
    return "data:image/png;base64," + base64.b64encode(buf.getvalue()).decode(), meta

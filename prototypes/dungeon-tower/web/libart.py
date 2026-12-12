# 资产库美术的坐标表和拼图集（只放坐标，不放图）。
# 资产库（/mnt/project-files/asset-library，可用环境变量 ASSET_LIB 改）在时，构建时从原图裁切拼成一张图集，
# 只进 dist（不进仓库）；不在时按 libart-sizes.json 记下的尺寸画同尺寸色块占位，网页照样能跑。
import base64, io, json, os

LIB = os.environ.get("ASSET_LIB", "/mnt/project-files/asset-library")
HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = os.path.join(HERE, "libart-sizes.json")

TS = "tiles/tf-tiles/TILESETS/"
DUN = TS + "dungeon.png"
PUZ = TS + "animated/puzzle.png"
TORCH = TS + "animated/torch.png"
CASTLE = "tiles/te-castle/recolor_timefantasy/master.png"
MON = "monsters/tf-monsters/TimeFantasy_Monsters/1x/"
SV = "battle/tf-svbattle/singleframes/"
FX = "fx/tf-fx/individual_frames/"
ICON = "icons/tf-icons/tfcolor/individual_32x32/icon%03d.png"
CHESTS = "characters/tf-characters/sheets/chests.png"

S = {}  # key -> dict(src, rects | files, group, trim, col)


def grid(x, y, w, h, n, dx=None, dy=0):
    dx = w if dx is None and not dy else (dx or 0)
    return [(x + i * dx, y + i * dy, w, h) for i in range(n)]


def add(key, src, rects, col, group=None, trim=True, pingpong=False):
    if pingpong and len(rects) == 3:
        rects = rects + [rects[1]]
    S[key] = dict(src=src, rects=rects, col=col, group=group or key, trim=trim)


# 冒险者、部下、层主：自己画的 18 格模板小人（cast.py，进仓库，不用资产库）；脸朝左，冒险者画的时候翻过来
def tpl(key, name, anim, col, group=None, trim=False, **kw):
    S[key] = dict(tpl=(name, anim), col=col, group=group or key, trim=trim, **kw)

ADV = ["novice", "hunter", "merchant", "torchbearer", "knight", "priest", "mage", "bounty", "noble"]
for kind in ADV:
    for a in ("walk", "idle", "atk", "hit", "magic", "cheer", "down"):
        tpl(f"adv.{kind}.{a}", "adv." + kind, a, "#6a8fd8", group="adv." + kind)

# 小怪、首领：地图行走图朝左的一行（3 帧来回放）
def mon(key, f, bx, by, col, cw=60, ch=64):
    add(key, MON + f, grid(bx * cw * 3, by * ch * 4 + ch, cw, ch, 3), col, pingpong=True)

# 部下、层主都是人形：借侧视战斗小人的站立 3 帧（原图朝左）
def human(key, p, col, **kw):
    st, n = p.split("/")
    S[key] = dict(files=[(st, n, "idle1", i) for i in (1, 2, 3)], col=col, group=key, trim=True, sv=True, pp=True, **kw)

def hue(key, base, deg):
    S[key] = dict(S[base], hue=deg)

# 转职：初始去一半饱和，一转原色，二转加金色描边
MOBS = {"skeleton": ("set5/6", "#d8d4c8", "shard", "swordsman"), "bat": ("set4/4", "#5a5f78", "nightcry", "vampire"),
        "zombie": ("set6/7", "#c8b080", "tide", "doctor"), "rat": ("set6/8", "#7a7a86", "swarm", "ratman"),
        "slime": ("set3/4", "#3fbf5a", "bog", "slimegirl"), "wisp": ("set7/5", "#68a8f0", "swarm", "lantern"),
        "mimic": ("set4/2", "#9a6a3a", "maw", "chestmaid"), "ghoul": ("set2/3", "#6a8a4a", "digger", "mortician")}
for m, (p, col, f1, f2) in MOBS.items():
    for key, kw in ((f"mob.{m}", {"sat": 0.5}), (f"mob.{m}.{f1}", {}), (f"mob.{m}.{f2}", {"outline": "#ffd56a"})):
        tpl(key, "mob." + m, "idle", col, group=f"mob.{m}.*", trim=True, **kw)

# 觉醒：本相灰一些，5 级原样，10 级紫色描边，20 级金色描边
BOSSES = {"ratking": ("set6/2", "#b07a3a"), "shade": ("set4/5", "#6a7078"), "lich": ("set1/5", "#4a4a5a"),
          "salamander": ("set3/5", "#d04a3a"), "manticore": ("set4/3", "#d04040"), "doppel": ("set5/1", "#8a3030"),
          "succubus": ("set3/6", "#9a6ad8")}
for bid, (p, col) in BOSSES.items():
    for key, kw in ((f"boss.{bid}", {"sat": 0.5}), (f"boss.{bid}.aw5", {}), (f"boss.{bid}.aw10", {"outline": "#b48cff"}), (f"boss.{bid}.aw20", {"outline": "#ffd56a"})):
        tpl(key, "boss." + bid, "idle", col, group=f"boss.{bid}.*", trim=True, **kw)

# 道具到传说档化身成人
LEG = {"spikes": "set6/1", "torch": "set2/2", "chest": "set3/8", "skeleton_t": "set5/3", "bat_t": "set7/4", "altar": "set1/7",
       "barrel": "set5/5", "brazier": "set1/4", "wisp_t": "set7/3", "ember": "set6/4", "shroom": "set3/1", "web": "set3/7",
       "slime_t": "set2/5", "coffin": "set7/7", "wraith": "set3/3", "gallows": "set4/8", "weeping": "set2/4", "scales": "set2/8",
       "maiden": "set5/2", "reliquary": "set6/5", "bell": "set4/1", "banner": "set4/7"}
for it, p in LEG.items():
    human(f"item.{it}.leg", p, "#f0c040")

# 道具：地城、墓穴的摆件（有动画的取动画）
# 钉板：带木板底的那一组（只有钉子的那组缩小后是一团灰，看不出是机关）
add("item.spikes", PUZ, grid(0, 48, 16, 16, 3), "#8a6038", pingpong=True)
add("item.torch", CASTLE, grid(928, 560, 16, 32, 4, dx=0, dy=32), "#f0a040")
add("item.chest", CHESTS, grid(378, 0, 42, 36, 1), "#e0b040")
add("item.skeleton_t", CASTLE, [(372, 564, 40, 23)], "#d8d0b8")
add("item.bat_t", CASTLE, [(305, 594, 15, 27)], "#708080")
add("item.altar", CASTLE, [(422, 528, 21, 13)], "#c0a070")
add("item.barrel", DUN, [(432, 64, 16, 24)], "#8a6038")
add("item.brazier", TORCH, grid(16, 0, 16, 20, 4, dx=0, dy=20), "#e07030")
add("item.wisp_t", PUZ, grid(0, 160, 16, 32, 3), "#60c0f0", pingpong=True)
add("item.ember", CASTLE, grid(896, 560, 16, 32, 4, dx=0, dy=32), "#f0c060")
add("item.shroom", ICON % 338, [(0, 0, 32, 32)], "#a060d0")
add("item.web", ICON % 881, [(0, 0, 32, 32)], "#a0a0a8")
add("item.slime_t", CASTLE, [(432, 634, 16, 19)], "#70a050")
add("item.coffin", CASTLE, [(294, 720, 19, 31)], "#708888")
add("item.wraith", CASTLE, [(369, 531, 14, 29)], "#506060")
add("item.gallows", PUZ, grid(96, 0, 16, 32, 3), "#a04030", pingpong=True)
add("item.weeping", CASTLE, [(336, 533, 16, 22)], "#608080")
add("item.scales", PUZ, grid(48, 160, 16, 32, 3), "#f0d050", pingpong=True)
add("item.maiden", CASTLE, [(392, 661, 14, 19)], "#806050")
add("item.reliquary", CASTLE, [(306, 538, 12, 21)], "#7090a0")
add("item.bell", ICON % 419, [(0, 0, 32, 32)], "#a08860")
add("item.banner", ICON % 833, [(0, 0, 32, 32)], "#a04040")

# 宝箱四档：木、铜、银、金，4 帧开箱
for t, bx in enumerate([0, 1, 2, 3]):
    add(f"chest.{t}", CHESTS, grid(bx * 126, 0, 42, 36, 4, dx=0, dy=36), ["#9a6a3a", "#c08040", "#a0b0c0", "#f0c040"][t], group="chest")

# 特效（64×64 单帧，同一组共用裁切框）
def fx(key, name, n, col):
    d, b = name.split("/")
    S[key] = dict(files=[(FX + f"{d}/{b}_{i}.png") for i in range(1, n + 1)], col=col, group=key, trim=True)

fx("fx.blade", "sword/sword4", 6, "#bfe8ff")
fx("fx.fire", "fire/fire1", 4, "#ff8a30")
fx("fx.poison", "status/status1", 8, "#9a70e0")
fx("fx.dark", "darkness/darkness2", 10, "#6a6a90")
fx("fx.bite", "claw_bite/bite1", 8, "#80c0ff")
fx("fx.claw", "claw_bite/claw", 6, "#80c0ff")
fx("fx.impact", "impact/impact1", 6, "#ffffff")
fx("fx.spark", "impact/impact3", 6, "#ffe060")
fx("fx.ring", "impact/impact5", 6, "#a0e0ff")
fx("fx.boom", "explosion/explosion2", 8, "#ffb030")
fx("fx.bolt", "lightning/lightning1", 6, "#ffe860")
fx("fx.holy", "holy/holy1", 9, "#fff0a0")
fx("fx.heal", "heal/heal1", 9, "#fff0a0")
fx("fx.stars", "heal/heal2", 10, "#fff0a0")
fx("fx.smoke", "smoke/smoke3", 6, "#c0c0c0")
fx("fx.gem", "diamond/diamond2", 4, "#ff60c0")
fx("fx.skull", "status/status9", 8, "#d0d0d0")

# 场景：墙（左门、平墙、柱、旗、右门）、地砖、火把火苗
WALLS = {
    "blue": dict(y=208, floor=(592, 272), floor2=(576, 272)),
    "white": dict(y=16, floor=(592, 80), floor2=(576, 80)),
}
for w, d in WALLS.items():
    y = d["y"]
    add(f"wall.{w}.brick", DUN, [(656, y, 16, 48)], "#3a4058", trim=False)
    add(f"wall.{w}.pillar", DUN, [(640, y, 16, 52)], "#505870", trim=False)
    add(f"wall.{w}.banner", DUN, [(592, y, 32, 48)], "#a03040", trim=False)
    add(f"wall.{w}.door", DUN, [(704, y, 48, 64)], "#202028", trim=False)
    add(f"wall.{w}.floor", DUN, [d["floor"] + (16, 16)], "#40444c", trim=False)
    add(f"wall.{w}.floor2", DUN, [d["floor2"] + (16, 16)], "#40444c", trim=False)
add("wall.sand.brick", DUN, [(352, 304, 16, 48)], "#a06a40", trim=False)
add("wall.sand.banner", DUN, [(336, 304, 16, 48)], "#a06a40", trim=False)
add("wall.sand.door", DUN, [(432, 304, 32, 48)], "#202028", trim=False)
add("wall.sand.floor", DUN, [(288, 400, 16, 16)], "#6a5040", trim=False)
add("wall.sand.floor2", DUN, [(368, 400, 16, 16)], "#6a5040", trim=False)
add("flame", TORCH, grid(0, 0, 16, 20, 4, dx=0, dy=20), "#ffb040")

# 图标（tf-icons 32px，柔和色）
ICONS = {"here": 6, "bag": 41, "rune": 420, "region": 21, "set": 22, "gold": 10, "dust": 914, "glyph": 849,
         "skill.blood_rain": 227, "skill.nightmare": 134, "skill.gold_rain": 11, "skill.feast": 323, "skill.echo": 13,
         "lock": 37, "up": 98, "boss": 409, "team": 18, "gear": 40}
# 反应：飘字改成头顶闪一下小图标
ICONS.update({"react.fumble": 219, "react.scare": 195, "react.dread_gold": 133, "react.terror_break": 134,
              "react.ignite": 146, "react.plague_blast": 210, "react.spread_fire": 147, "react.despair": 213})
# 天赋树、首领天赋树节点
ICONS.update({"t.slot_cap": 50, "t.dig_b2": 168, "t.dig_b3": 169, "t.skill_slot": 130,
              "t.drop_rate": 256, "t.pack_luck": 302, "t.pack_stash": 261, "t.auto_open": 357, "t.auto_scrap": 223,
              "t.greed_magic": 11, "t.greed_bounty": 10, "t.greed_alch": 284, "t.greed_offline": 69,
              "t.legion_atk": 432, "t.legion_hp": 1, "t.legion_trap": 241, "t.legion_xp": 104, "t.root": 420,
              "bt.pow": 136, "bt.cd": 233, "bt.skill2": 134, "bt.hp": 202, "bt.regen": 165, "bt.revive": 227,
              "bt.mob_atk": 434, "bt.mob_regen": 300, "bt.mob_revive": 231, "bt.rise_x": 195})
for k, n in ICONS.items():
    add("icon." + k, ICON % n, [(0, 0, 32, 32)], "#c0a060", trim=False)

# 界面：上下栏砖、蓝色饰带、木箱按钮
add("ui.brick", DUN, [(656, 224, 16, 24)], "#3a4058", trim=False)
add("ui.band", DUN, [(608, 208, 32, 8)], "#3a60c0", trim=False)
add("ui.crate", DUN, [(512, 40, 16, 10)], "#b08040", trim=False)
add("ui.crate2", DUN, [(448, 48, 16, 10)], "#b08040", trim=False)


def _hue(im, deg):
    """色相转 deg 度，明暗和透明不动；灰白像素染成 deg 那个色。"""
    from PIL import Image
    a = im.getchannel("A")
    h, sat, v = im.convert("RGB").convert("HSV").split()
    d = int(deg * 255 / 360)
    grey = sat.point(lambda x: 255 if x < 48 else 0)  # 灰白的图转色相看不出，给这些像素染上颜色
    h = Image.composite(Image.new("L", h.size, d), h.point(lambda x: (x + d) % 256), grey)
    sat = Image.composite(sat.point(lambda x: max(x, 90)), sat, grey)
    out = Image.merge("HSV", (h, sat, v)).convert("RGBA")
    out.putalpha(a)
    return out


def _sat(im, k):
    """饱和度乘 k，明暗和透明不动。"""
    from PIL import Image
    a = im.getchannel("A")
    h, sat, v = im.convert("RGB").convert("HSV").split()
    out = Image.merge("HSV", (h, sat.point(lambda x: int(x * k)), v)).convert("RGBA")
    out.putalpha(a)
    return out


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


def _frames_real(Image):
    cache = {}
    def img(p):
        if p not in cache:
            cache[p] = Image.open(os.path.join(LIB, p)).convert("RGBA")
        return cache[p]
    out = {}
    for key, d in S.items():
        fr = []
        if d.get("tpl"):
            fr = _tpl(*d["tpl"])
        elif d.get("sv"):
            for (st, n, f, i) in d["files"]:
                pre = (st[3:] if st.startswith("set") else st) + "_" + n
                if f == "down":
                    name = next(x for x in (f"{pre}_dead.png", f"{pre}_down.png") if os.path.exists(os.path.join(LIB, f"{SV}{st}/{n}/{x}")))
                else:
                    name = f"{pre}_{f} ({i}).png"
                fr.append(img(f"{SV}{st}/{n}/{name}"))
            if d.get("pp"):
                fr.append(fr[1])
        elif "files" in d:
            fr = [img(p) for p in d["files"]]
        else:
            src = img(d["src"])
            fr = [src.crop((x, y, x + w, y + h)) for (x, y, w, h) in d["rects"]]
        if d.get("hue"):
            fr = [_hue(f, d["hue"]) for f in fr]
        if d.get("sat"):
            fr = [_sat(f, d["sat"]) for f in fr]
        if d.get("outline"):
            fr = [_outline(f, d["outline"]) for f in fr]
        out[key] = fr
    return _trim(out)


def _trim(out):
    # 同组共用裁切框（动作之间脚底对齐）
    boxes = {}
    for key, d in S.items():
        if key not in out:
            continue
        if not d["trim"]:
            continue
        g = d["group"]
        for f in out[key]:
            b = f.getbbox()
            if not b:
                continue
            w0, h0 = f.size
            cur = boxes.get(g)
            boxes[g] = b if not cur else (min(cur[0], b[0]), min(cur[1], b[1]), max(cur[2], b[2]), max(cur[3], b[3]))
    for key, d in S.items():
        if key not in out:
            continue
        if d["trim"] and d["group"] in boxes:
            out[key] = [f.crop(boxes[d["group"]]) for f in out[key]]
    return out


_TPL = {}
def _tpl(name, anim):
    if (name, anim) not in _TPL:
        import cast
        _TPL[(name, anim)] = cast.frames(name, anim)
    return _TPL[(name, anim)]


def _frames_placeholder(Image, ImageDraw, sizes):
    out = {}
    for key, d in S.items():
        if d.get("tpl"):            # 自己画的小人没有资产库也出真图
            fr = _tpl(*d["tpl"])
            if d.get("sat"):
                fr = [_sat(f, d["sat"]) for f in fr]
            if d.get("outline"):
                fr = [_outline(f, d["outline"]) for f in fr]
            out[key] = fr
            continue
        n = sizes.get(key, {}).get("n") or len(d.get("rects") or d.get("files") or [1]) + (1 if d.get("pp") else 0)
        w, h = sizes.get(key, {}).get("wh") or ((d["rects"][0][2], d["rects"][0][3]) if d.get("rects") else (32, 32))
        c = d["col"].lstrip("#")
        rgb = tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))
        fr = []
        for i in range(n):
            im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
            dr = ImageDraw.Draw(im)
            k = 1 + 0.12 * (i % 2)
            a = 70 if key.startswith("fx.") else 255  # 特效占位半透明，免得挡住人
            dr.rectangle([0, 0, w - 1, h - 1], fill=tuple(min(255, int(v * k)) for v in rgb) + (a,), outline=(20, 16, 24, a))
            fr.append(im)
        out[key] = fr
    return _trim(out)


def build():
    """返回 (图集 data URI, 坐标表 {key: [[x,y,w,h],...]}, 是否真图)。"""
    from PIL import Image, ImageDraw
    real = os.path.isdir(LIB)
    if real:
        frames = _frames_real(Image)
        sizes = {k: {"n": len(v), "wh": list(v[0].size)} for k, v in frames.items()}
        with open(SIZES, "w", encoding="utf-8") as f:
            json.dump(sizes, f, ensure_ascii=False, indent=0, sort_keys=True)
            f.write("\n")
    else:
        sizes = json.load(open(SIZES, encoding="utf-8")) if os.path.exists(SIZES) else {}
        frames = _frames_placeholder(Image, ImageDraw, sizes)
    # 简单装箱：按高度排，一行行放，宽 1024
    items = sorted(((k, i, f) for k, fr in frames.items() for i, f in enumerate(fr)), key=lambda t: -t[2].size[1])
    W, x, y, rowh, pos = 1024, 0, 0, 0, {}
    for k, i, f in items:
        w, h = f.size
        if x + w > W:
            x, y, rowh = 0, y + rowh + 1, 0
        pos[(k, i)] = (x, y, w, h)
        x += w + 1
        rowh = max(rowh, h)
    atlas = Image.new("RGBA", (W, y + rowh + 1), (0, 0, 0, 0))
    for k, i, f in items:
        atlas.paste(f, pos[(k, i)][:2])
    meta = {k: [list(pos[(k, i)]) for i in range(len(fr))] for k, fr in frames.items()}
    buf = io.BytesIO()
    atlas.save(buf, "PNG", optimize=True)
    return "data:image/png;base64," + base64.b64encode(buf.getvalue()).decode(), meta, real


if __name__ == "__main__":
    uri, meta, real = build()
    print("real" if real else "placeholder", len(meta), "sprites", len(uri) // 1024, "KB")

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


# 冒险者：侧视战斗帧（48×48，原图朝左，画的时候翻过来）
ADV = {"novice": "set1/1", "hunter": "set7/2", "merchant": "set2/7", "torchbearer": "set6/3", "knight": "set5/4",
       "priest": "set1/8", "mage": "set1/6", "bounty": "set5/7", "noble": "set4/6"}
ANIM = {"walk": "walk", "idle": "idle1", "atk": "atk1", "hit": "hit", "magic": "magic", "cheer": "cheer"}
for kind, p in ADV.items():
    st, n = p.split("/")
    for a, f in ANIM.items():
        S[f"adv.{kind}.{a}"] = dict(files=[(st, n, f, i) for i in (1, 2, 3)], col="#6a8fd8", group="adv." + kind, trim=False, sv=True, pp=a in ("walk", "idle"))
    S[f"adv.{kind}.down"] = dict(files=[(st, n, "down", 0)], col="#6a8fd8", group="adv." + kind, trim=False, sv=True)

# 小怪、首领：地图行走图朝左的一行（3 帧来回放）
def mon(key, f, bx, by, col, cw=60, ch=64):
    add(key, MON + f, grid(bx * cw * 3, by * ch * 4 + ch, cw, ch, 3), col, pingpong=True)

mon("mob.skeleton", "monster4.png", 3, 0, "#d8d4c8")
mon("mob.bat", "monster1.png", 3, 1, "#5a5f78")
mon("mob.zombie", "monster4.png", 2, 0, "#c8b080")
mon("mob.rat", "monster1.png", 1, 0, "#7a7a86")
mon("mob.slime", "monster1.png", 0, 0, "#3fbf5a")
mon("mob.wisp", "monster3.png", 0, 1, "#68a8f0")
mon("mob.mimic", "monster3.png", 2, 1, "#9a6a3a")
mon("mob.ghoul", "monster3.png", 3, 0, "#6a8a4a")
mon("boss.shade", "monster4.png", 1, 0, "#6a7078")
mon("boss.ratking", "monster4.png", 0, 1, "#b07a3a")
mon("boss.succubus", "monster4.png", 2, 1, "#9a6ad8")
mon("boss.manticore", "monster4.png", 3, 1, "#d04040")
mon("boss.salamander", "monster_lizardman2.png", 0, 0, "#d04a3a", 47, 50)
mon("boss.lich", "monster_lich.png", 0, 0, "#4a4a5a", 47, 50)
mon("boss.doppel", "monster_dknight1.png", 0, 0, "#8a3030", 47, 50)

# 形态和觉醒：中间形态换色，最后一形是人形（侧视战斗帧的站立 3 帧，原图朝左，和小怪同向）
def hue(key, base, deg):
    S[key] = dict(S[base], hue=deg)

def human(key, p, col):
    st, n = p.split("/")
    S[key] = dict(files=[(st, n, "idle1", i) for i in (1, 2, 3)], col=col, group=key, trim=True, sv=True, pp=True)

FORMS = {"skeleton": ("shard", 200, "swordsman", "set5/6"), "zombie": ("tide", 150, "doctor", "set2/5"),
         "bat": ("nightcry", 300, "vampire", "set4/4"), "rat": ("swarm", 40, "ratman", "set6/8"),
         "slime": ("bog", 60, "slimegirl", "set5/8"), "wisp": ("swarm", 160, "lantern", "set7/3"),
         "mimic": ("maw", 300, "chestmaid", "set3/8"),
         "ghoul": ("digger", 200, "mortician", "set2/2")}
for m, (f1, h, f2, p) in FORMS.items():
    hue(f"mob.{m}.{f1}", "mob." + m, h)
    human(f"mob.{m}.{f2}", p, S["mob." + m]["col"])
AWAKE = {"shade": "set4/5", "ratking": "set6/2", "succubus": "set3/6", "manticore": "set4/8",
         "salamander": "set3/5", "lich": "set1/5", "doppel": "set5/1"}
for b, p in AWAKE.items():
    hue(f"boss.{b}.aw5", "boss." + b, 120)
    hue(f"boss.{b}.aw10", "boss." + b, 240)
    human(f"boss.{b}.aw20", p, S["boss." + b]["col"])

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
         "lock": 37, "up": 98, "boss": 409}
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


def _frames_real(Image):
    cache = {}
    def img(p):
        if p not in cache:
            cache[p] = Image.open(os.path.join(LIB, p)).convert("RGBA")
        return cache[p]
    out = {}
    for key, d in S.items():
        fr = []
        if d.get("sv"):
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
        out[key] = fr
    # 同组共用裁切框（动作之间脚底对齐）
    boxes = {}
    for key, d in S.items():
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
        if d["trim"] and d["group"] in boxes:
            out[key] = [f.crop(boxes[d["group"]]) for f in out[key]]
    return out


def _frames_placeholder(Image, ImageDraw, sizes):
    out = {}
    for key, d in S.items():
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
    return out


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

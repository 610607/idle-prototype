"""Pack the checked-in 48px resources. No asset library or Node required at runtime."""
import os
import libart

ITEMS = "spikes torch chest skeleton_t bat_t altar barrel brazier wisp_t ember shroom web slime_t coffin wraith gallows weeping scales maiden reliquary bell banner".split()
MOBS = "skeleton bat zombie rat slime wisp mimic ghoul fox moth".split()
BOSSES = dict(ratking=34, shade=35, salamander=46, lich=47, manticore=48, doppel=49, succubus=50)
ICONS = "here team bag rune region gear sack gold dust lock up boss skill.blood_rain skill.nightmare skill.gold_rain skill.feast skill.echo bolt".split()
TALENTS = {
    "slot_cap": 62, "dig_b2": 56, "dig_b3": 35, "skill_slot": 55, "drop_rate": 58, "pack_luck": 73,
    "pack_stash": 70, "auto_open": 57, "auto_scrap": 54, "greed_magic": 59, "greed_bounty": 66,
    "greed_alch": 60, "greed_offline": 8, "legion_atk": 74, "legion_hp": 75, "legion_trap": 0,
    "legion_xp": 53, "root": 52, "chain": 68, "sock_item": 23, "sock_mob": 63, "jail": 61,
}
BOSS_TALENTS = dict(pow=74, cd=69, skill2=55, hp=75, regen=67, revive=14, mob_atk=24, mob_regen=64, mob_revive=3, rise_x=62)


def build(data):
    from PIL import Image
    sheet = Image.open(os.path.join(libart.HERE, 'treasury.png'))
    frames = {}

    def tile(key, index, border=None):
        x, y = index % 12 * 48, index // 12 * 48
        im = sheet.crop((x, y, x + 48, y + 48))
        if not im.getbbox():
            raise ValueError(key)
        frames[key] = [libart._outline(im, border) if border else im]

    for item in data["items"]:
        key = "item." + item["id"]
        tile(key, ITEMS.index(item["id"]))
        # A legendary relic still has its humanoid manifestation.
        tile(key + ".leg", 76 + ITEMS.index(item["id"]))
    for mob in data["mobs"]:
        i = MOBS.index(mob["id"])
        key = "mob." + mob["id"]
        tile(key, 24 + i)
        first, last = mob["forms"]
        tile(key + "." + first["id"], 24 + i, "#95d5fa")
        tile(key + "." + last["id"], 36 + i)
        if mob["id"] == "skeleton":
            tile(key + ".portrait", 100)
            tile(key + "." + first["id"] + ".portrait", 100, "#95d5fa")
    for name, i in BOSSES.items():
        key = "boss." + name
        tile(key, i)
        for lv, col in ((5, "#7cadff"), (10, "#be83ff"), (20, "#ffcd60")):
            tile(key + ".aw" + str(lv), i, col)
    for i, k in enumerate(ICONS):
        tile("icon." + k, 52 + i)
    for i in range(4):
        tile("chest." + str(i), 70 + i)
    for k, i in dict(glyph=55, attack=74, shield=75, pack=22, crystal=23, fire=7, poison=10).items():
        tile("icon." + k, i)
    for prefix, nodes in (("t", TALENTS), ("bt", BOSS_TALENTS)):
        for k, i in nodes.items():
            tile("icon." + prefix + "." + k, i)
    # Startup fallback only. Actor and portrait layers take over when decoded.
    for k, d in libart.S.items():
        if d.get("tpl") and d["tpl"][0].startswith("adv."):
            frames[k] = libart._tpl(*d["tpl"])
    return libart.pack(frames)

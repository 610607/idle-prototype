# -*- coding: utf-8 -*-
"""tower 的战斗小人：按 art-draft/tbh-style 的 18 格模板（STANDARD.md、workflow.md）做换装。
自己画的，不用资产库，进仓库。每人只给色板和几块字符格（发型或帽子、上衣细节、下摆、背后物、武器），
再选站姿和技能；动作帧由模板出。build 时 libart 调 frames(名字, 动作) 拿 PIL 图。
python3 cast.py → 出一张一览图 cast.png（在当前目录），看全体。"""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../art-draft/tbh-style/template-demo"))
import template as T
from template import hsv, P, STANCES, SKILLS, breath, SWORD, ORB_STAFF, STAFF, SPEAR, MACE, BOW, STICK


def ramp(h, s, v, dh=10, cool=True):
    """布 4 级 A a b c：越暗越饱和、色相往冷的方向挪（每级 dh 度）。"""
    d = -dh if cool else dh
    return [hsv((h + i * (-d if h < 60 or h > 300 else d)) % 360, min(80, s + i * 4), v - i * 13) for i in range(4)]


def pal(cloth, hair, eye=(220, 55, 38), belt=(26, 50, 66), pants=None, shoes=(10, 52, 44), sleeve=None, skin=None, **extra):
    A, a, b, c = ramp(*cloth)
    H, G, g, h = ramp(*hair, dh=8)
    out = {'A': A, 'a': a, 'b': b, 'c': c, 'H': H, 'G': G, 'g': g, 'h': h,
           'E': hsv(*eye), 'e': hsv(eye[0] - 5, max(20, eye[1] - 24), min(80, eye[2] + 32)),
           'L': hsv(*belt), 'l': hsv(belt[0] - 14, belt[1] + 4, belt[2] - 22)}
    s1, s2, s3, _ = ramp(*(sleeve or cloth))
    out.update({'1': s1, '2': s2, '3': s3})
    p1, p2, _, _ = ramp(*(pants or (225, 16, 56)))
    out.update({'P': p1, 'p': p2, 'F': hsv(*shoes), 'f': hsv(shoes[0], shoes[1], max(20, shoes[2] - 12))})
    if skin:
        S, s, t = skin
        out.update({'S': hsv(*S), 's': hsv(*s), 't': hsv(*t)})
    out.update({'V': hsv(200, 4, 94), 'v': hsv(212, 10, 76), 'M': out['A'], 'm': out['a'], 'n': out['b'],
                'Q': hsv(26, 44, 66), 'q': hsv(10, 52, 44), 'R': hsv(358, 46, 74), 'r': hsv(358, 44, 46), 'x': hsv(8, 54, 42),
                'J': hsv(330, 28, 94), 'j': hsv(322, 48, 72), 'U': hsv(48, 8, 94), 'u': hsv(32, 18, 78), 'N': out['A']})
    for k, v in extra.items():
        out[k] = hsv(*v)
    return out


# ───────── 常用发型（15 宽，画在头左边 2 格起）─────────
HAIR_SPIKY = ["....._H_HH_g...", "...HHHHHHHGGg..", "..HHHHGHHGGGgg.", "..HHGHHGGGGggh.", ".HHGHHGHGGGgh..",
              "..G.G...GGGgh..", "..g.....KGgh...", "........Kh....."]
HAIR_SHORT = ["......HHH......", "...HHHHHHGGg...", "..HHHGHHGGGgg..", "..HHGHHGGGggh..", ".HHGHGGHGGgh...",
              "..G.G...GGgh...", "........Kgh....", "..............."]
HAIR_BOB = ["....._HHH_G....", "...HHHGHHHGGg..", "..HHGHGHHGGGg..", "..HHGHHHGGGgg..", ".HHGHHGHHGGgh..",
            "..G.G...GGggh..", "..g.....KGggh..", "........Kggh..."]
HAIR_LONG = ["....._HHH_G....", "...HHHGHHHGGg..", "..HHGHGHHGGGg..", "..HHGHHHGGGgg..", ".HHGHHGHHGGgh..",
             "..G.G...GGggh..", "..g.....KGggh..", "........Kggh..."]
LONG_TAIL = dict(g=["", "", "", "", "", "", "...........Ggh.", "...........GGgh", "...........Ggh.", "............Ggh",
                    "............ggh", ".............h."], r0=6)
PONY_TAIL = dict(g=["...........GG..", "............Gg.", ".............Gg", ".............gh", "..............h"], r0=0)

# ───────── 帽子、头盔（16 宽，画在头左边 2 格起）─────────
HELM = ["....MMMMm.......", "...MVMMMmmn.....", "..MVMMMMmmmn....", "..MMMMMMmmmnn...", ".nMMMMMMmmmnn...",
        ".KKKKnMmmmnn....", "......Kmmnn....."]
HOOD = ["....MMMMm.......", "...MMMMMmmn.....", "..MMmMMMmmmn....", "..MmKKKmmmmnn...", ".MmK...Kmmmnn...",
        ".mK.....Kmmnn...", "........Kmnn....", "........Kmn....."]
CAP = ["...............", "....MMMMm......", "..MMMMMMmmn....", ".MMMMMMmmmmn...", "KKKKKMmmmnn....", "..............."]
CROWN = ["...Y.Y.Y.......", "...YyYyYy......", "...YYYYYy......"]
EARHOOD = ["...M....Mm......", "..MMm..MMmn.....", "..MMMMMMmmmn....", "..MmKKKmmmmnn...", ".MmK...Kmmmnn...",
           ".mK.....Kmmnn...", "........Kmnn...."]
HORNS = ["..V.......V.....", "..vV.....Vv.....", "...v.....v......"]
WIDEHAT = ["......MMm.......", "....MMMmmmn.....", "...YYYyYyyy.....", ".MMMmMMmmnmnn...", "MMmKKKKmmnn....."]

TORCH = dict(diag=["+*.....", "*Y+....", ".yO....", "...o...", "....O..", ".....@."], fwd=["+*Oooo@"])
DAGGER = dict(diag=["W....", ".wW..", "..yY.", "....@"], fwd=["WWwy@"])
SHOVEL = dict(diag=["WW..........", "Ww..........", "..oO........", "....oO......", "......@.....", ".......oO...", ".........oO."],
              fwd=["Ww.......", "WwoOoOo@o"])

# ───────── 冒险者 ─────────
ADV = {
    # 新手：棕短发、米色粗布衣、木棍；缩肩
    'novice': dict(pal=pal((38, 22, 80), (24, 46, 62), pants=(30, 20, 52)), hair=HAIR_SHORT,
                   top=["...L.....", "....L....", ".........", "...K.....", "........."], weapon=STICK, stance='timid', skills=['slash']),
    # 猎人：绿兜帽、皮护胸、弓
    'hunter': dict(pal=pal((96, 30, 62), (30, 44, 60), M=(110, 34, 56), m=(126, 38, 44), n=(150, 40, 32), Q=(26, 44, 66), q=(10, 52, 44)),
                   hair=["", "", "", "", "..HG..G........", "..G.G..........", "..g............"], hat=HOOD, brim=3,
                   top=["..qQq....", "..QQq....", "...Y.....", "......q..", "........."],
                   back=dict(g=["", "", "", "", "", "", "", "", "", "...........VV..", "...........Qq..", "...........Qq..", "...........qq.."], soft=False),
                   weapon=BOW, stance='ranger', skills=['shoot']),
    # 商人：圆帽、红褐外套、大背包、拐杖
    'merchant': dict(pal=pal((14, 40, 70), (30, 30, 50), M=(40, 30, 70), m=(30, 36, 56), n=(16, 40, 40), Q=(32, 40, 62), q=(20, 46, 44)),
                     hair=["", "", "", "", ".HGHGG.........", "..G............", "..............."], hat=CAP, brim=4,
                     top=[".aYa.....", "..Y......", "...Y.....", "...L.....", "........."],
                     back=dict(g=["", "", "", "", "", "", "", "", "..........QQq..", "..........QqQq.", "..........Qqqq.", "..........qqqq."], soft=False),
                     weapon=STICK, stance='proud', skills=['slash']),
    # 举火者：头巾、橙布衣、火把
    'torchbearer': dict(pal=pal((28, 50, 78), (12, 40, 40), M=(358, 46, 70), m=(352, 48, 52), n=(340, 44, 36)),
                        hair=["...MMMMm.......", "..MMMMMmmn.....", "..HHGHHmmnn....", ".HHGHGHGGg.....", "..G.G...Gg.....", "..g.....Kg....."],
                        tail=dict(g=["", "", "", "", "..........mn...", "...........mn..", "............n.."], r0=4),
                        top=["...K.....", ".........", "...Y.....", ".........", "........."], weapon=TORCH, stance='light', skills=['slash']),
    # 骑士：钢盔、钢甲、剑
    'knight': dict(pal=pal((210, 10, 82), (30, 30, 50), belt=(220, 30, 40), pants=(215, 14, 60), shoes=(220, 20, 40),
                           M=(205, 8, 86), m=(215, 14, 68), n=(228, 20, 48), V=(200, 4, 96), R=(220, 50, 62), r=(226, 52, 44)),
                   hair=[], hat=HELM, brim=5, collar=".rRRRRrK...",
                   top=[".RRRr....", "..Rr.....", "...Y.....", ".........", "........."],
                   back=dict(g=["", "", "", "", "", "", "", "", "........RRRr...", "..........RRr..", "...........Rr..", "...........rr.."], r0=8),
                   weapon=SWORD, stance='heavy', skills=['slash']),
    'priest': T.PRIEST,
    'mage': T.MAGE,
    # 赏金猎人：黑马尾、深红围巾、皮衣、短刀
    'bounty': dict(pal=pal((22, 34, 50), (250, 20, 30), R=(354, 56, 62), r=(350, 58, 42), shoes=(250, 20, 26)),
                   hair=HAIR_BOB, tail=PONY_TAIL, collar=".rRRrRrK...",
                   top=[".....K...", "....K....", "...Y.....", "......K..", "........."],
                   back=dict(g=["", "", "", "", "", "", "", "", "........RRRRr..", ".............Rr.", "..............r."], r0=8),
                   weapon=DAGGER, stance='light', skills=['thrust']),
    # 贵族：金发、紫外套、白领、羽毛宽檐帽、细剑
    'noble': dict(pal=pal((280, 36, 62), (46, 40, 90), M=(282, 36, 50), m=(290, 40, 40), n=(300, 42, 30), V=(200, 4, 96), v=(212, 10, 78),
                          R=(340, 40, 60), r=(336, 44, 44)),
                  hair=["", "", "", "...........Gg..", "..HGHHGHGGGgh..", "..G.G...GGGgh..", "..g.....KGgh...", "........Kh....."],
                  hat=WIDEHAT, brim=2, hat_up=1, plume=["...........vV...", "..........Vv...."], collar=".vVVvVvK...",
                  top=[".aYa.....", "..Y......", "...Y.....", "...Y.....", "........."],
                  back=dict(g=["", "", "", "", "", "", "", "", ".........RRRr...", "...........RRr..", "...........RrRr.", "..........RRrrr."], r0=8),
                  weapon=SWORD, stance='proud', skills=['thrust']),
}

PALE = ((40, 8, 94), (220, 10, 82), (240, 14, 62))
GHOST = ((200, 10, 92), (210, 16, 80), (230, 20, 62))
GREEN = ((90, 20, 80), (100, 26, 66), (120, 30, 50))
BONE = ((44, 6, 92), (40, 10, 80), (30, 14, 60))

# ───────── 部下（小怪，人形）─────────
MOBS = {
    # 骷髅剑士：骨白皮、黑眼窝、灰破布、剑
    'skeleton': dict(pal=pal((220, 8, 60), (40, 8, 86), eye=(0, 60, 30), skin=BONE, pants=(220, 8, 46)), hair=HAIR_SHORT,
                     top=["..K.K....", ".K.K.....", ".........", "...K.K...", "........."], weapon=SWORD, stance='guard', skills=['slash']),
    # 吸血鬼：苍白、黑发、红眼、黑披风红里、细剑
    'bat': dict(pal=pal((250, 30, 34), (250, 24, 28), eye=(0, 80, 60), skin=PALE, R=(354, 60, 60), r=(350, 62, 40), V=(200, 4, 96), v=(212, 10, 78)),
                hair=HAIR_SPIKY, collar=".vVVvVvK...",
                top=[".RRr.....", "..Rr.....", "...Y.....", ".........", "........."],
                back=dict(g=["", "", "", "", "", "", "", "", "........aaaab..", "..........aabb.", "...........abbc", "...........abbc", "............bc."], r0=8),
                weapon=SWORD, stance='light', skills=['thrust']),
    # 僵尸：青灰皮、破棕衣，空手
    'zombie': dict(pal=pal((30, 30, 50), (90, 20, 30), eye=(60, 50, 50), skin=GREEN, pants=(220, 20, 40)), hair=HAIR_SHORT,
                   top=["...K.....", "....K....", ".........", ".....K...", "....K...."], weapon=None, stance='timid', skills=['slash']),
    # 鼠人：灰带耳兜帽、棕衣、短刀
    'rat': dict(pal=pal((26, 36, 52), (30, 20, 40), M=(240, 8, 64), m=(245, 12, 50), n=(250, 16, 36)), hair=[], hat=EARHOOD, brim=3,
                top=["...L.....", "....L....", ".........", ".........", "........."], weapon=DAGGER, stance='light', skills=['thrust']),
    # 史莱姆少女：绿长发、绿裙，空手祈祷
    'slime': dict(pal=pal((150, 40, 66), (140, 46, 76), eye=(170, 70, 40)), hair=HAIR_LONG, tail=LONG_TAIL,
                  top=[".aAAa....", "..aa.....", ".........", ".........", "........."], skirt=["..caAbAabc.", ".caAKbAAabc"],
                  weapon=None, stance='caster', skills=['pray']),
    # 提灯少女：蓝白发、深蓝袍、宝珠杖（灯）
    'wisp': dict(pal=pal((232, 40, 50), (200, 18, 92), eye=(200, 70, 50), J=(190, 40, 96), j=(200, 60, 76)), hair=HAIR_BOB,
                 top=[".aYa.....", "..Y......", ".........", ".........", "........."], skirt=["..caAbAabc.", ".caAKbAAabc"],
                 weapon=ORB_STAFF, stance='caster', skills=['cast']),
    # 宝箱女仆：棕发、黑白女仆装、钉头锤
    'mimic': dict(pal=pal((240, 20, 30), (24, 46, 62), V=(200, 4, 96), v=(212, 10, 78)), hair=HAIR_BOB,
                  top=[".vVVv....", "..vV.....", ".vVVv....", ".vVVVv...", "........."], skirt=["..caAbAabc.", ".caAKbAAabc"],
                  weapon=MACE, stance='proud', skills=['slash']),
    # 送葬人：灰皮、黑大衣、铲子
    'ghoul': dict(pal=pal((250, 16, 36), (220, 8, 60), skin=GHOST, eye=(0, 0, 20)), hair=HAIR_SPIKY,
                  top=["...K.....", "...Y.....", ".........", "...Y.....", "........."], weapon=SHOVEL, stance='heavy', skills=['thrust']),
}

# ───────── 层主 ─────────
BOSSES = {
    'ratking': dict(pal=pal((280, 40, 50), (240, 8, 70), Y=(46, 60, 92), y=(34, 62, 70), R=(354, 50, 62), r=(350, 52, 42)),
                    hair=HAIR_SPIKY, hat=CROWN, brim=1, hat_up=2,
                    top=[".aYa.....", "..Y......", "...Y.....", ".........", "........."],
                    back=dict(g=["", "", "", "", "", "", "", "", ".........RRRr...", "...........RRr..", "...........RrRr.", "..........RRrrr."], r0=8),
                    weapon=STAFF, stance='proud', skills=['cast']),
    'shade': dict(pal=pal((260, 24, 34), (260, 20, 30), eye=(270, 60, 70), M=(262, 24, 38), m=(268, 28, 28), n=(276, 30, 20)),
                  hair=[], hat=HOOD, brim=3, top=["...K.....", ".........", ".........", ".........", "........."],
                  skirt=["..caAbAabc.", ".caAKbAAabc"], weapon=SWORD, stance='light', skills=['slash']),
    'lich': dict(pal=pal((270, 30, 30), (40, 8, 86), eye=(180, 80, 70), skin=BONE, M=(280, 34, 46), m=(286, 38, 34), n=(294, 40, 24)),
                 hair=[], hat=HOOD, brim=3, top=[".aYa.....", "..Y......", "...Y.....", "...Y.....", "........."],
                 skirt=["..caAbAabc.", ".caAKbAAabc"], weapon=ORB_STAFF, stance='caster', skills=['cast']),
    'salamander': dict(pal=pal((12, 44, 70), (10, 48, 80), belt=(40, 50, 60), R=(30, 70, 90), r=(20, 72, 70)), hair=HAIR_SPIKY,
                       top=[".RRr.....", "..Rr.....", "...Y.....", ".........", "........."], weapon=SPEAR, stance='guard', skills=['thrust']),
    'manticore': dict(pal=pal((30, 34, 56), (32, 46, 82), eye=(40, 80, 50)), hair=HAIR_LONG, tail=LONG_TAIL,
                      top=["..L......", "...L.....", "....L....", ".........", "........."], weapon=MACE, stance='heavy', skills=['slash']),
    'doppel': dict(pal=pal((350, 30, 50), (350, 20, 30), eye=(0, 80, 60), belt=(350, 30, 30), pants=(350, 20, 40), shoes=(350, 30, 26),
                           M=(350, 24, 56), m=(354, 28, 42), n=(0, 32, 30), V=(350, 10, 80), R=(0, 0, 20), r=(0, 0, 12)),
                   hair=[], hat=HELM, brim=5, collar=".rRRRRrK...", top=[".RRRr....", "..Rr.....", "...Y.....", ".........", "........."],
                   weapon=SWORD, stance='guard', skills=['slash']),
    'succubus': dict(pal=pal((290, 36, 40), (320, 40, 80), eye=(330, 70, 50), V=(270, 20, 40), v=(270, 24, 28)), hair=HAIR_LONG, tail=LONG_TAIL,
                     hat=HORNS, brim=0, hat_up=2, top=[".aAa.....", "..a......", ".........", ".........", "........."],
                     skirt=["..caAbAabc.", ".caAKbAAabc"], weapon=STICK, stance='proud', skills=['cast']),
}

# ───────── 传说道具化身的人（item_leg）─────────
def like(base, **kw):
    d = dict(base); d.update(kw); return d

NUN = ["....MMMMm......", "...MMMMMmmn....", "..MMWWWWmmmn...", "..MW.....mmnn..", ".MmW.....Kmnn..", ".mK......Kmnn..", "........Kmnn...", "........Kmn...."]
MUSH = ["...VVVVVv......", ".VVWVVVVvvw....", "VVVVVWVvvvvw...", "wvvvvvvvvwww...", "..HGHHGGg......", "..G.G...g......"]
WITCH = ["..........hh....", "........hhg.....", "......ggggh.....", "....gggggghh....", "...YyGggggghh...", ".gGGgGGggghhhh..", "gGgKKKKggghhhh..", "..........Kghh.."]
LEG = {
    'spikes': like(ADV['bounty'], pal=pal((30, 40, 50), (24, 40, 40), R=(30, 50, 60), r=(24, 52, 44))),
    'torch': like(ADV['hunter'], pal=pal((272, 30, 46), (240, 10, 70), M=(276, 30, 44), m=(282, 34, 34), n=(290, 36, 24)), weapon=TORCH, stance='guard', skills=['slash'], back=None),
    'chest': like(MOBS['mimic'], pal=pal((36, 50, 58), (40, 50, 86), V=(48, 50, 94), v=(40, 56, 76))),
    'skeleton_t': like(MOBS['ghoul'], pal=pal((30, 24, 40), (30, 20, 50))),
    'bat_t': like(ADV['hunter'], pal=pal((330, 24, 40), (280, 20, 34), M=(320, 24, 40), m=(326, 28, 30), n=(334, 32, 22), Q=(26, 44, 66), q=(10, 52, 44)), weapon=STICK, stance='light', skills=['slash'], back=None),
    'altar': like(ADV['priest'], pal=dict(T.PRIEST['pal'], **pal((356, 50, 66), (44, 36, 90), M=(48, 8, 94), m=(32, 18, 78), n=(262, 20, 58), U=(48, 8, 94), u=(32, 18, 78)))),
    'barrel': like(ADV['merchant'], pal=pal((120, 30, 50), (30, 30, 50), M=(100, 30, 60), m=(110, 34, 46), n=(130, 36, 34), Q=(32, 40, 62), q=(20, 46, 44)), weapon=ORB_STAFF, stance='caster', skills=['cast']),
    'brazier': like(ADV['hunter'], pal=pal((24, 56, 70), (30, 30, 80), M=(20, 56, 70), m=(14, 58, 56), n=(6, 58, 42)), weapon=STAFF, stance='caster', skills=['cast'], back=None),
    'wisp_t': like(MOBS['wisp'], pal=pal((200, 30, 60), (50, 30, 92), eye=(40, 70, 50), J=(48, 50, 98), j=(36, 60, 84))),
    'ember': like(ADV['novice'], pal=pal((220, 8, 56), (220, 6, 70), pants=(220, 8, 46)), hair=HAIR_LONG, tail=LONG_TAIL, skirt=["..caAbAabc.", ".caAKbAAabc"]),
    'shroom': like(MOBS['slime'], pal=pal((110, 30, 56), (30, 40, 60), V=(300, 30, 86), v=(290, 46, 66), w=(276, 50, 46), W=(220, 6, 92)), hair=[], tail=None, hat=MUSH, brim=4, hat_up=1),
    'web': like(MOBS['bat'], pal=pal((280, 30, 30), (270, 30, 26), eye=(300, 70, 70), skin=PALE), hair=HAIR_LONG, tail=LONG_TAIL, weapon=DAGGER, back=None, collar=None),
    'slime_t': like(ADV['mage'], pal=dict(T.MAGE['pal'], **pal((130, 40, 50), (280, 30, 60), eye=(120, 70, 40))), hat=WITCH, brim=6, hat_up=2),
    'coffin': like(MOBS['ghoul'], pal=pal((250, 16, 30), (240, 10, 74), skin=PALE), weapon=STICK, stance='proud', skills=['slash']),
    'wraith': like(MOBS['slime'], pal=pal((200, 20, 84), (200, 8, 94), eye=(200, 60, 50), skin=GHOST)),
    'gallows': like(ADV['hunter'], pal=pal((0, 10, 28), (0, 0, 20), M=(0, 0, 26), m=(0, 0, 18), n=(0, 0, 12), Q=(10, 30, 40), q=(0, 30, 30)), weapon=MACE, stance='heavy', skills=['slash'], back=None),
    'weeping': like(ADV['priest'], pal=dict(T.PRIEST['pal'], **pal((240, 14, 26), (40, 20, 80), M=(240, 12, 24), m=(250, 14, 18), n=(260, 16, 14), W=(220, 6, 94))), hair=NUN, tail=None),
    'scales': like(ADV['noble'], pal=pal((44, 50, 70), (40, 30, 60), M=(40, 50, 60), m=(32, 56, 48), n=(24, 56, 36), V=(48, 50, 98), v=(40, 56, 84), R=(44, 40, 60), r=(36, 46, 46)), weapon=STICK),
    'maiden': like(ADV['knight'], pal=pal((240, 14, 40), (0, 0, 20), M=(240, 10, 46), m=(246, 14, 36), n=(252, 18, 26), R=(0, 50, 40), r=(0, 50, 28), V=(220, 8, 70)), weapon=SPEAR, skills=['thrust']),
    'reliquary': like(MOBS['slime'], pal=pal((48, 10, 92), (46, 40, 92), eye=(210, 60, 50), J=(48, 50, 98), j=(36, 60, 84)), weapon=ORB_STAFF),
    'bell': like(ADV['hunter'], pal=pal((26, 40, 46), (30, 30, 50), M=(26, 40, 46), m=(18, 44, 36), n=(10, 46, 26)), weapon=MACE, stance='heavy', skills=['slash'], back=None),
    'banner': like(ADV['knight'], pal=pal((356, 40, 66), (30, 40, 50), M=(205, 8, 86), m=(215, 14, 68), n=(228, 20, 48), V=(200, 4, 96), R=(46, 56, 90), r=(36, 60, 70)), weapon=SPEAR, stance='guard', skills=['thrust']),
}
LEG = {k: {a: b for a, b in v.items() if b is not None} for k, v in LEG.items()}

ALL = {**{'adv.' + k: v for k, v in ADV.items()}, **{'mob.' + k: v for k, v in MOBS.items()}, **{'boss.' + k: v for k, v in BOSSES.items()}, **{'leg.' + k: v for k, v in LEG.items()}}

HIT = P(head=(2, 0), tilt=1, chest=(1, 0), hip=(0, 0), fh=(0, 2), bh=(2, 1), ff=-2, bf=3, w='UB')
CHEER = P(head=(0, 0), tilt=1, fh=(-2, -4), bh=(2, -4), ff=-3, bf=3, w='U')


def poses(ch, anim):
    st = STANCES[ch['stance']]
    sk = SKILLS[ch['skills'][0]]
    if anim == 'idle':
        return [st, breath(st), st, breath(st)]
    if anim == 'walk':
        lt = STANCES['light']
        return [st, breath(lt), lt, breath(st)]
    if anim == 'atk':
        return sk
    if anim == 'magic':
        return SKILLS['cast'] if 'cast' in ch['skills'] or ch['weapon'] in (ORB_STAFF, STAFF) else sk
    if anim == 'hit':
        return [HIT, HIT, st]
    if anim == 'cheer':
        return [CHEER, breath(CHEER), CHEER]
    if anim == 'down':
        return [HIT]
    raise KeyError(anim)


def frames(name, anim):
    """PIL RGBA 帧列表，统一画布（54×28），脚在最下一行，脸朝左。倒下帧：受击姿势转 90° 躺平，贴底。"""
    from PIL import Image
    ch = ALL[name]
    out = [T.render(ch, p) for p in poses(ch, anim)]
    if anim == 'down':
        im = out[0].crop(out[0].getbbox()).rotate(90, expand=True)
        cv = Image.new('RGBA', out[0].size, (0, 0, 0, 0))
        cv.paste(im, ((cv.width - im.width) // 2, cv.height - im.height), im)
        out = [cv]
    if name.startswith('adv.'):            # 冒险者帧底下留 3 行空（和原来资产库帧一样，战斗条里脚的位置不变）
        pad = []
        for im in out:
            cv = Image.new('RGBA', (im.width, im.height + 3), (0, 0, 0, 0)); cv.paste(im, (0, 0)); pad.append(cv)
        out = pad
    return out


if __name__ == '__main__':
    from PIL import Image, ImageDraw
    s = 4
    names = list(ALL)
    cols = 6
    cw, chh = 34 * s, 30 * s
    rows = (len(names) + cols - 1) // cols
    sheet = Image.new('RGB', (cols * cw, rows * (chh + 18)), (35, 14, 29))
    d = ImageDraw.Draw(sheet)
    for i, n in enumerate(names):
        im = frames(n, 'idle')[0]
        im = im.crop((T.CX - 16, 0, T.CX + 18, im.height))
        im = im.resize((im.width * s, im.height * s), Image.NEAREST)
        x, y = (i % cols) * cw, (i // cols) * (chh + 18)
        d.rectangle([x, y + im.height - 4, x + cw, y + im.height + 2], fill=(48, 51, 44))
        sheet.paste(im, (x, y), im)
        d.text((x + 4, y + chh + 2), n, fill=(240, 230, 160))
    sheet.save('cast.png')
    print('ok', len(names))

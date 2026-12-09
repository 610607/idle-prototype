# 冒险者外观图集：每个职业 16 种外观 × 4 种挂件（无/眼罩=好斗/条纹围巾=嘴碎/护目镜=好奇）× 4 个朝向（30×40）。
# 一行一个（职业, 挂件），一行 16 种外观各 4 帧。
# 用法：python3 gen_atlas.py recipes  → recipes.json；node render_atlas.mjs；python3 gen_atlas.py sheet → atlas.png + atlas.json
import json, random, sys, os
HERE = os.path.dirname(os.path.abspath(__file__))
N = 16
YAWS = [22, -22, 158, 202]  # 帧：前左、前右、背左、背右（和地城 fr = 背?2:0 + 右?1:0 对应）
JOBS = {
 "novice":      {"parts": [["outfit-knit2"], ["outfit-jacket"]], "c1": ["knit-mustard","knit-sage","knit-rose","cloth-olive","leather"], "c3": "wood"},
 "hunter":      {"parts": [["head-anime-hood","outfit-scarf2","gear-knife"]], "c1": ["cloth-olive","leather","cloth-black"], "c3": "steel"},
 "priest":      {"parts": [["outfit-highcollar","outfit-longcoat","gear-book"]], "c1": ["felt-cream","cloth-white","cloth-black"], "c3": "brass"},
 "knight":      {"parts": [["head-anime-helmet","outfit-jacket","outfit-pauldron","gear-spear"]], "c1": ["cloth-indigo","cloth-wine","steel"], "c3": "steel", "helm": True},
 "mage":        {"parts": [["outfit-longcoat","outfit-highcollar","gear-crystal-shoulder"]], "c1": ["cloth-teal","cloth-indigo","cloth-wine"], "c3": "brass"},
 "torchbearer": {"parts": [["outfit-overalls","gear-goggles-up"]], "c1": ["leather","cloth-olive","signal-red"], "c3": "brass"},
 "merchant":    {"parts": [["outfit-postcoat","outfit-bag2","gear-pendant"]], "c1": ["cloth-wine","felt-cream"], "c3": "brass"},
 "noble":       {"parts": [["outfit-highcollar","outfit-longcoat","gear-pendant"]], "c1": ["cloth-wine","cloth-indigo","cloth-white"], "c3": "brass"},
 "bounty":      {"parts": [["head-anime-hood","outfit-longcoat","gear-spear"]], "c1": ["cloth-black","leather"], "c3": "steel"},
}
ACC = [None, ("brawler", "gear-eyepatch"), ("chatty", "gear-scarf-stripe"), ("curious", "gear-goggles-up")]
def looks():
    R = random.Random(20261209)
    out = {}
    for job, J in JOBS.items():
        L = []
        for n in range(N):
            hair = "hair-anime-helm" if J.get("helm") else ["hair-anime","hair-anime-bun","hair-anime-long","hair-anime"][n % 4]
            sex = "f" if hair in ("hair-anime-bun","hair-anime-long") or (J.get("helm") and n % 3 == 0) else "m"
            parts = ["body-chibi2", "face-anime2", hair] + J["parts"][n % len(J["parts"])]
            if sex == "m" and not J.get("helm") and R.random() < .25: parts.append("gear-beard")
            parts.append("outfit-legs2")
            slots = {"1": J["c1"][n % len(J["c1"])], "2": R.choice(["cloth-black","leather","felt-cream","cloth-wine","cloth-white"]), "3": J["c3"],
                     "4": ["skin-light","skin-tan","skin-dark","skin-light"][R.randrange(4)], "5": R.choice(["hair-black","hair-brown","hair-blonde","hair-white","hair-red"]), "6": "hair-brown"}
            L.append({"parts": parts, "slots": slots, "sex": sex})
        out[job] = L
    return out
def parts_of(l, acc):
    p = list(l["parts"])
    if acc and acc[1] not in p:
        p.insert(-1, acc[1])
    return p
if sys.argv[1] == "recipes":
    rs = []
    for job, L in looks().items():
        for v, acc in enumerate(ACC):
            for n, l in enumerate(L):
                for f, y in enumerate(YAWS):
                    rs.append({"id": f"{job}-{v}-{n}-{f}", "parts": parts_of(l, acc), "slots": l["slots"], "yaw": y})
    json.dump(rs, open(os.path.join(HERE, "recipes.json"), "w"))
    print(len(rs))
else:
    from PIL import Image
    W, H = 30, 40
    L = looks()
    jobs = list(L)
    sheet = Image.new("RGBA", (N * 4 * W, len(jobs) * len(ACC) * H), (0, 0, 0, 0))
    meta = {"w": W, "h": H, "frames": 4, "per_row": N, "jobs": jobs, "acc": [a[0] if a else None for a in ACC],
            "row": "第 (职业序号 × 4 + 挂件序号) 行，第 n 种外观在 x = n × 4 × w，帧 f 再加 f × w",
            "sex": {j: [l["sex"] for l in L[j]] for j in jobs}}
    for r, job in enumerate(jobs):
        for v in range(len(ACC)):
            for n in range(N):
                for f in range(4):
                    sheet.alpha_composite(Image.open(os.path.join(HERE, "out", f"{job}-{v}-{n}-{f}.png")), ((n * 4 + f) * W, (r * len(ACC) + v) * H))
    sheet.save(os.path.join(HERE, "atlas.png"), optimize=True)
    json.dump(meta, open(os.path.join(HERE, "atlas.json"), "w"), indent=1, ensure_ascii=False)
    print(sheet.size, os.path.getsize(os.path.join(HERE, "atlas.png")))

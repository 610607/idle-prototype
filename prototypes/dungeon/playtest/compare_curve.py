"""生成 #615 的配对曲线。仓库根目录下的复跑命令（需要 Rust、Python 和 matplotlib）：

git worktree add --detach /tmp/dungeon-815 815ee21f
cp prototypes/dungeon/examples/sim.rs /tmp/dungeon-815/prototypes/dungeon/examples/sim.rs
cargo build --release --example sim --manifest-path /tmp/dungeon-815/prototypes/dungeon/Cargo.toml --target-dir /tmp/dungeon-old
cargo build --release --example sim --manifest-path prototypes/dungeon/Cargo.toml --target-dir /tmp/dungeon-new
python prototypes/dungeon/playtest/compare_curve.py /tmp/dungeon-old/release/examples/sim /tmp/dungeon-new/release/examples/sim

两边运行同一份机器人；CURVE 仅观察实战收盘，购买力在副本上计算。
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
from statistics import median, quantiles
import subprocess

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.ticker import FuncFormatter


def simulate(job):
    binary, seed = job
    env = os.environ.copy()
    for key in ("META", "META_ONLY", "GUARD", "PACK", "DUMP", "TUNE"):
        env.pop(key, None)
    env["CURVE"] = "1"
    log = subprocess.check_output([str(binary), "30", str(seed), "q"], env=env, text=True)
    days = [json.loads(line[6:]) for line in log.splitlines() if line.startswith("CURVE ")]
    if not days or [r["day"] for r in days] != list(range(1, len(days) + 1)):
        raise ValueError(f"{binary} seed {seed}: missing or non-consecutive CURVE output")
    return days


def max_drop(run):
    return max([1] + [a["earned"] / b["earned"] if b["earned"] else float("inf")
                      for a, b in zip(run, run[1:]) if a["earned"]])


def held_rate(runs, hostile_only=False):
    held = sum(r[-1]["held"] - (r[0]["held"] if hostile_only else 0) for r in runs)
    waves = sum(r[-1]["waves"] - (r[0]["waves"] if hostile_only else 0) for r in runs)
    return held / waves


def summary(label, runs):
    d4 = [r[3]["packs"] - r[2]["packs"] for r in runs]
    cash = [r[3]["affordable"] for r in runs]
    print(f"{label}   到达D10 {sum(len(r) >= 10 for r in runs)}/{len(runs)}，"
          f"D4 实购中位/最大 {median(d4):g}/{max(d4)}，"
          f"D4 累计中位 {median(r[3]['packs'] for r in runs):g}，"
          f"D4 收盘余款再买中位/最大 {median(cash):g}/{max(cash)}。")
    for period, segment in [("D1–10", [r[:10] for r in runs]), ("整局", runs)]:
        print(f"  {period} 最大跌幅中位 {median(map(max_drop, segment)):.3f}×，"
              f"守城率 {held_rate(segment):.1%}，剔除首日友方 {held_rate(segment, True):.1%}。")
    return [[r[i]["earned"] for r in runs if len(r) > i] for i in range(10)]


def plot(points, output, seeds):
    plt.rcParams.update({"font.family": ["Noto Sans CJK JP", "DejaVu Sans"], "font.size": 11})
    fig, ax = plt.subplots(figsize=(9.8, 5.3), layout="constrained")
    for label, sample, color in points:
        days = [i + 1 for i, vals in enumerate(sample) if vals]
        sample = [vals for vals in sample if vals]
        mids = [median(vals) for vals in sample]
        quartiles = [quantiles(vals, n=4, method="inclusive") if len(vals) > 1 else vals * 3
                     for vals in sample]
        ax.fill_between(days, [q[0] for q in quartiles], [q[2] for q in quartiles],
                        color=color, alpha=.12, linewidth=0)
        ax.plot(days, mids, "o-", color=color, label=label, linewidth=2.5, markersize=5)
    ax.set(yscale="log", xticks=range(1, 11), xlabel="游戏日", ylabel="当日实收魔力（对数刻度）")
    ax.yaxis.set_major_formatter(FuncFormatter(lambda val, _: f"{val:,.0f}"))
    ax.grid(axis="y", which="major", alpha=.22)
    ax.spines[["right", "top"]].set_visible(False)
    ax.set_title(f"地城前十天的收成 · 种子 {seeds[0]}–{seeds[-1]}", loc="left",
                 fontsize=17, weight="bold", pad=14)
    ax.legend(loc="upper left", frameon=False)
    fig.text(.01, -.055, "实线是每日中位数，色带是中间 50%。包含退休当天，退休后不填数。两组均为新档，机器人策略相同。")
    fig.savefig(output, dpi=175, bbox_inches="tight")


def main():
    args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    args.add_argument("before", type=Path)
    args.add_argument("after", type=Path)
    args.add_argument("--first-seed", type=int, default=1)
    args.add_argument("--count", type=int, default=12)
    args.add_argument("--output", type=Path, default=Path(__file__).with_name("economy-before-after.png"))
    opts = args.parse_args()
    if opts.count < 1 or opts.first_seed < 0:
        args.error("种子数至少为1，种子不能为负数")
    seeds = range(opts.first_seed, opts.first_seed + opts.count)
    points = []
    for name, program, color in [("原版", opts.before, "#994820"), ("本轮调整", opts.after, "#11746b")]:
        with ThreadPoolExecutor(max_workers=4) as pool:
            runs = list(pool.map(simulate, [(program.resolve(), s) for s in seeds]))
        points.append((name, summary(name, runs), color))
        print("  每日中位", [median(day) if day else None for day in points[-1][1]])
    plot(points, opts.output, seeds)


if __name__ == "__main__":
    main()

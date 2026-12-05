"""v0.1 基线报告的图。用法：python3 charts.py <基线目录> <输出目录>"""
import json, statistics as st, sys, os, re
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from matplotlib import font_manager
font_manager.fontManager.addfont('/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc')
plt.rcParams['font.family'] = 'WenQuanYi Zen Hei'
BG, PANEL, INK, MUTE, EDGE = '#13110f', '#1d1915', '#ede3cc', '#b5a88f', '#3a322a'
GOLD, SEAL, BLUE, GREEN = '#e8c46a', '#cf6a68', '#6fb3e0', '#7fb069'
plt.rcParams['axes.axisbelow'] = True
plt.rcParams.update({'figure.facecolor': PANEL, 'axes.facecolor': PANEL, 'axes.edgecolor': EDGE,
    'axes.labelcolor': MUTE, 'xtick.color': MUTE, 'ytick.color': MUTE, 'text.color': INK,
    'font.size': 13, 'axes.titlesize': 15, 'axes.titleweight': 'bold', 'legend.frameon': False,
    'axes.spines.top': False, 'axes.spines.right': False, 'grid.color': EDGE, 'grid.linewidth': .6})
D, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
P = ['greedy', 'explorer', 'builder', 'turtle', 'scholar', 'tactician']
NAME = {'greedy': '贪心（参考）', 'explorer': '探路', 'builder': '经营', 'turtle': '固守', 'scholar': '研究',
        'tactician': '战术', 'tutorial+greedy': '教学关→贪心'}
runs = {p: json.load(open(f'{D}/{p}.json')) for p in P + ['tutorial+greedy']}
HS = [6, 12, 24, 48, 72, 120, 168]

def q(v, f):
    v = sorted(x for x in v if x is not None)
    if not v: return float('nan')
    k = (len(v) - 1) * f; i = int(k); j = min(i + 1, len(v) - 1)
    return v[i] + (v[j] - v[i]) * (k - i)

def save(fig, name):
    fig.savefig(f'{OUT}/{name}.png', dpi=144, facecolor=PANEL, bbox_inches='tight'); plt.close(fig)

# 1 占地格数
fig, ax = plt.subplots(figsize=(9, 5.2))
ax.grid(axis='y')
for p in P[1:]:
    m = runs[p]['metrics']; ys = [q(m[f'owned.h{h}'], .5) for h in HS]
    ax.plot(HS, ys, color=MUTE, lw=1.2, alpha=.7)
    dy = {'scholar': 6, 'builder': -6}.get(p, 0)
    ax.annotate(NAME[p], (168, ys[-1]), xytext=(6, dy), textcoords='offset points', color=MUTE, fontsize=11, va='center')
m = runs['greedy']['metrics']
lo = [q(m[f'owned.h{h}'], .1) for h in HS]; hi = [q(m[f'owned.h{h}'], .9) for h in HS]; md = [q(m[f'owned.h{h}'], .5) for h in HS]
ax.fill_between(HS, lo, hi, color=GOLD, alpha=.18, lw=0)
ax.plot(HS, md, color=GOLD, lw=2.4, marker='o', ms=6)
ax.annotate('贪心（参考）', (168, md[-1]), xytext=(6, -12), textcoords='offset points', color=GOLD, fontsize=12, va='center', weight='bold')
for h, a, b in [(48, 70, 110), (72, 100, 140)]:
    ax.add_patch(plt.Rectangle((h - 3, a), 6, b - a, fill=False, ec=GREEN, lw=1.6, ls='--'))
    ax.annotate(f'目标 {a}～{b}', (h, b), xytext=(0, 6), textcoords='offset points', ha='center', color=GREEN, fontsize=11)
ax.axhline(160, color=GREEN, lw=1, ls=':'); ax.annotate('第 168 小时上限 160', (100, 160), xytext=(0, 5), textcoords='offset points', color=GREEN, fontsize=11)
ax.set_xticks(HS); ax.set_xlabel('小时'); ax.set_ylabel('占地格数（8 个种子中位数）')
ax.set_title('占地：72 小时前后停住，贪心带状是 8 个种子的 p10～p90', loc='left')
ax.set_xlim(0, 190)
save(fig, 'owned')

# 2 第 72 小时分数，每个种子一个点
fig, ax = plt.subplots(figsize=(9, 4.6))
ax.grid(axis='x')
order = P + ['tutorial+greedy']
for i, p in enumerate(order):
    v = runs[p]['metrics']['score.h72']
    c = GOLD if p == 'greedy' else INK
    ax.scatter(v, [i] * len(v), s=42, color=c, alpha=.85, edgecolors=PANEL, linewidths=1.5, zorder=3)
    ax.plot([q(v, .5)] * 2, [i - .3, i + .3], color=SEAL, lw=2.4, zorder=4)
ax.set_yticks(range(len(order))); ax.set_yticklabels([NAME[p] for p in order]); ax.invert_yaxis()
ax.set_xlabel('第 72 小时正式局分数（点 = 一个种子，红线 = 中位数）')
ax.set_title('第 72 小时分数分成两堆：同一打法，种子之间差一倍多', loc='left')
save(fig, 'score_personas')

# 3 进第 7 环的时刻 vs 第 72 小时分数
fig, ax = plt.subplots(figsize=(9, 5.2))
ax.grid()
xs, ys = [], []
for p in order[1:] + ['greedy']:
    m = runs[p]['metrics']
    for r7, s72 in zip(m['reach_h.r7'], m['score.h72']):
        x = r7 if r7 is not None and r7 <= 72 else 80
        xs.append(x); ys.append(s72)
        ax.scatter([x], [s72], s=46, color=GOLD if p == 'greedy' else INK, alpha=.85, edgecolors=PANEL, linewidths=1.5, zorder=3)
ax.axvline(76, color=EDGE, lw=1)
ax.annotate('72 小时内\n没进第 7 环', (80, 500), ha='center', color=MUTE, fontsize=11)
ax.set_xlim(20, 86); ax.set_ylim(0, None)
ax.set_xlabel('第一次占到第 7 环的小时'); ax.set_ylabel('第 72 小时分数')
ax.set_title('分数主要看多早进第 7 环（金色 = 贪心，白 = 其余打法，56 局）', loc='left')
save(fig, 'r7_vs_score')
print('ok')

# 4、5 搜索与均匀抽样（目录 u、s 在基线目录下的 search/ 里，或命令行第 3、4 个参数）
import math
U = sys.argv[3] if len(sys.argv) > 3 else f'{D}/u'
S = sys.argv[4] if len(sys.argv) > 4 else f'{D}/s'
def arch(d): return [json.loads(l) for l in open(f'{d}/archive.jsonl')]
ua, sa = arch(U), arch(S)
def p25(r): return q([g['score']['72'][0] for g in r['games']], .25)
greedy72 = runs['greedy']['metrics']['score.h72']
fig, ax = plt.subplots(figsize=(9, 5))
ax.grid(axis='y')
bins = [10 ** (1.5 + i * 0.075) for i in range(37)]
ax.hist([p25(r) for r in ua], bins=bins, color=MUTE, alpha=.75, label='均匀抽样 280 组（参数随便取）', edgecolor=PANEL, linewidth=1)
ax.hist([p25(r) for r in sa], bins=bins, color=BLUE, alpha=.75, label='分数搜索 280 组（往高分走）', edgecolor=PANEL, linewidth=1)
ax.set_xscale('log')
for x, lab, c, y in [(q(greedy72, .25), '贪心 p25', GOLD, .92), (10242, '搜索均值 p25\n（留出种子）', SEAL, .75)]:
    ax.axvline(x, color=c, lw=2); ax.annotate(lab, (x, ax.get_ylim()[1] * y), xytext=(-6, 0), textcoords='offset points', ha='right', color=c, fontsize=11)
ax.set_xlabel('一组参数 8 局的分数下四分位（对数轴）'); ax.set_ylabel('参数组数')
ax.legend(loc='upper left')
ax.set_title('会算的和随便玩的差十几倍：随便取参数大多停在几百分', loc='left')
save(fig, 'dist')

# 4 搜索每代
gens = {}
for r in sa: gens.setdefault(r['gen'], []).append(-r['l_sane'])
G = sorted(gens)
fig, ax = plt.subplots(figsize=(9, 4.4))
ax.grid(axis='y')
ax.plot(G, [max(gens[g]) for g in G], color=BLUE, lw=2, marker='o', ms=5, label='这一代最好')
ax.plot(G, [st.median(gens[g]) for g in G], color=MUTE, lw=1.6, marker='o', ms=4, label='这一代中位')
ax.axhline(q(greedy72, .25), color=GOLD, lw=1.4, ls='--'); ax.annotate('贪心 p25', (19, q(greedy72, .25)), xytext=(0, 5), textcoords='offset points', ha='right', color=GOLD, fontsize=11)
ax.set_xticks(G[::2]); ax.set_xlabel('代（每代 14 组 × 8 局，每代换一批种子）'); ax.set_ylabel('分数下四分位')
ax.legend(loc='upper left')
ax.set_title('分数搜索 20 代：每代换种子，读数跟着地图跳', loc='left')
save(fig, 'search')

# 6 风格：防守 × 出击，每格取三档研究里最好的
txt = open(f'{D}/dist.txt').read()
cells = re.findall(r'^(低|中|高)\s+(低|中|高)\s+(低|中|高)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+([\d.]+)', txt, re.M)
L = ['低', '中', '高']
grid = [[0] * 3 for _ in range(3)]
for de, so, re_, n, best, *_ in cells:
    grid[L.index(de)][L.index(so)] = max(grid[L.index(de)][L.index(so)], int(best))
fig, ax = plt.subplots(figsize=(7.2, 5))
from matplotlib.colors import LinearSegmentedColormap
cm = LinearSegmentedColormap.from_list('g', [PANEL, '#4a3d24', GOLD])
ax.imshow(grid, cmap=cm, origin='lower', vmin=0, vmax=11000)
for i in range(3):
    for j in range(3):
        v = grid[i][j]; ax.text(j, i, f'{v}', ha='center', va='center', fontsize=15, color='#1b1712' if v > 6500 else INK, weight='bold')
ax.set_xticks(range(3)); ax.set_xticklabels(['出击少', '出击中', '出击多']); ax.set_yticks(range(3)); ax.set_yticklabels(['不守', '守一些', '守得多'])
ax.spines[:].set_visible(False); ax.tick_params(length=0)
ax.set_title('风格图：每格最好的分数下四分位\n出击多少都能上 7000，不守就上不去', loc='left')
save(fig, 'style')
print('ok2')

// 像素界面小库：一张画布、一个像素格。框、字、槽、宝石、词缀槽都按 1 像素画，不缩放、不旋转。
const PAL = {
  ink: "#0b0910",
  stone: ["#1a1820", "#3a3642", "#625c66", "#938a8e", "#c8beb8"],
  coal: ["#0c0b12", "#18161f", "#26232f", "#3a3646", "#57526a"],
  brass: ["#2e1d14", "#6b4220", "#a8742e", "#dcae52", "#fbe8a0"],
  bone: ["#3a3028", "#6e604e", "#a8987c", "#d6c8a8", "#f6ecd4"],
  red: ["#2a0810", "#6a1420", "#b02428", "#e04434", "#ff9a78"],
  glass: ["#10203a", "#1e4068", "#3a78a0", "#7ec4dc", "#f0ffff"],
  violet: ["#2a1050", "#5a2a9a", "#9a5ae0", "#c8a0ff", "#f4e8ff"],
  steel: ["#191a24", "#383a4c", "#63677a", "#9ca0b0", "#e2e4ec"],
  meadow: ["#263018", "#44562a", "#6a823c", "#8fa852", "#c6d88c"],
  amber: ["#6b3a10", "#b0601a", "#e89a30", "#ffd060", "#fff4c0"],
  wood: ["#1c100c", "#3e2418", "#6a4026", "#976038", "#c48c54"],
  brick: ["#1e0e12", "#451c1e", "#74322a", "#a4553a", "#d08458"],
  teal: ["#0a1a1e", "#143438", "#225a5a", "#3a8a82", "#6cc0aa"],
  wine: ["#1c0a14", "#3e1424", "#6e2436", "#a03e4a", "#cf6a68"],
};
// 稀有度：普通钢、精良琉璃、稀有紫晶、传说黄铜
const RAR = [PAL.steel, PAL.glass, PAL.violet, PAL.brass];
const RAR_N = ["普通", "精良", "稀有", "传说"];
const SOCK = { when: PAL.glass, if: PAL.brass, who: PAL.violet, do: PAL.red, sp: PAL.bone };
const hash = (x, y, s = 0) => { let h = (x * 374761393 + y * 668265263 + s * 1442695041) | 0; h = (h ^ (h >>> 13)) * 1274126177; return ((h ^ (h >>> 16)) >>> 0) / 4294967296; };
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map(v => (v + 0.5) / 16);

function R(c, x, y, w, h, col) { c.fillStyle = col; c.fillRect(x, y, w, h); }
function P(c, x, y, col) { c.fillStyle = col; c.fillRect(x, y, 1, 1); }

// 凸起的框：外 1 像素墨线、切角、上左亮、下右暗。inset=true 画成凹下去的
function bevel(c, x, y, w, h, o) {
  const { fill, hi, lo, ol = PAL.ink, hi2, inset, tex } = o;
  R(c, x + 2, y, w - 4, 1, ol); R(c, x + 2, y + h - 1, w - 4, 1, ol);
  R(c, x, y + 2, 1, h - 4, ol); R(c, x + w - 1, y + 2, 1, h - 4, ol);
  P(c, x + 1, y + 1, ol); P(c, x + w - 2, y + 1, ol); P(c, x + 1, y + h - 2, ol); P(c, x + w - 2, y + h - 2, ol);
  R(c, x + 2, y + 1, w - 4, h - 2, fill); R(c, x + 1, y + 2, w - 2, h - 4, fill);
  if (tex) for (let yy = y + 3; yy < y + h - 3; yy++) for (let xx = x + 3; xx < x + w - 3; xx++) {
    const r = hash(xx, yy, 7); if (r < tex[0]) P(c, xx, yy, tex[1]); else if (r > 1 - tex[2]) P(c, xx, yy, tex[3]);
  }
  const a = inset ? lo : hi, b = inset ? hi : lo;
  R(c, x + 2, y + 1, w - 4, 1, a); R(c, x + 1, y + 2, 1, h - 4, a);
  R(c, x + 2, y + h - 2, w - 4, 1, b); R(c, x + w - 2, y + 2, 1, h - 4, b);
  if (hi2 && !inset) R(c, x + 2, y + 2, w - 4, 1, hi2);
  if (hi2 && inset) R(c, x + 2, y + 2, w - 4, 1, hi2);
}
const SKIN = {
  stone: { fill: PAL.coal[2], hi: PAL.coal[4], hi2: PAL.coal[3], lo: PAL.coal[1], tex: [0.05, PAL.coal[1], 0.03, PAL.coal[3]] },
  deep: { fill: PAL.coal[1], hi: PAL.coal[3], lo: PAL.coal[0], tex: [0.04, PAL.coal[0], 0.02, PAL.coal[2]] },
  parch: { fill: PAL.bone[3], hi: PAL.bone[4], lo: PAL.bone[2], ol: PAL.bone[0], tex: [0.05, "#cbbd9c", 0.03, "#e2d6b8"] },
  bone: { fill: PAL.bone[3], hi: PAL.bone[4], lo: PAL.bone[1], hi2: "#e8dcc0" },
  seal: { fill: PAL.red[2], hi: PAL.red[4], hi2: PAL.red[3], lo: PAL.red[1] },
  brass: { fill: PAL.brass[1], hi: PAL.brass[3], hi2: PAL.brass[2], lo: PAL.brass[0] },
  plate: { fill: "#141119", hi: PAL.coal[3], lo: PAL.ink },
};
function panel(c, x, y, w, h, kind = "stone") {
  // 投影：实色 2 像素
  R(c, x + 2, y + h, w - 2, 2, "#05040788"); R(c, x + w, y + 2, 2, h - 2, "#05040788");
  bevel(c, x, y, w, h, SKIN[kind]);
  if (kind === "stone") for (const [rx, ry] of [[x + 4, y + 4], [x + w - 7, y + 4], [x + 4, y + h - 7], [x + w - 7, y + h - 7]]) rivet(c, rx, ry);
}
function rivet(c, x, y) {
  P(c, x + 1, y, PAL.brass[1]); P(c, x, y + 1, PAL.brass[1]); P(c, x + 1, y + 1, PAL.brass[3]); P(c, x + 2, y + 1, PAL.brass[1]); P(c, x + 1, y + 2, PAL.brass[0]);
  P(c, x + 1, y + 1, PAL.brass[4]);
}

// ---------- 字：12 像素点阵字，阈值去掉抗锯齿，阴影或描边都是整像素 ----------
const TXT = new Map();
function glyphs(s, col) {
  const k = s + "|" + col;
  if (TXT.has(k)) return TXT.get(k);
  const m = document.createElement("canvas").getContext("2d");
  m.font = "12px FP"; const w = Math.ceil(m.measureText(s).width) + 2;
  const cv = document.createElement("canvas"); cv.width = w; cv.height = 14;
  const g = cv.getContext("2d"); g.font = "12px FP"; g.textBaseline = "top"; g.fillStyle = "#fff"; g.fillText(s, 0, 1);
  const d = g.getImageData(0, 0, w, 14), p = d.data;
  const [r, gg, b] = [1, 3, 5].map(i => parseInt(col.slice(i, i + 2), 16));
  for (let i = 0; i < p.length; i += 4) { const on = p[i + 3] > 110; p[i] = r; p[i + 1] = gg; p[i + 2] = b; p[i + 3] = on ? 255 : 0; }
  g.putImageData(d, 0, 0);
  const out = { cv, w: w - 2 };
  TXT.set(k, out); return out;
}
// o: { sh: 阴影色, ol: 描边色, s: 倍数 1/2, al: "l"|"c"|"r" }
function T(c, s, x, y, col, o = {}) {
  s = String(s); const sc = o.s || 1;
  const gl = glyphs(s, col), w = gl.w * sc;
  let X = x; if (o.al === "c") X = Math.round(x - w / 2); else if (o.al === "r") X = x - w;
  c.imageSmoothingEnabled = false;
  const put = (g, dx, dy) => c.drawImage(g.cv, 0, 0, g.cv.width, 14, X + dx, y - sc + dy, g.cv.width * sc, 14 * sc);
  if (o.ol) { const g2 = glyphs(s, o.ol); for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1], [-1, -1], [1, -1], [-1, 1], [1, 1]]) put(g2, dx * (o.olw || 1), dy * (o.olw || 1)); if (o.sh) put(glyphs(s, o.sh), sc + 1, sc + 1); }
  else if (o.sh) put(glyphs(s, o.sh), sc, sc);
  put(gl, 0, 0);
  return w;
}
const TW = (s, sc = 1) => glyphs(String(s), "#ffffff").w * sc;

// ---------- 小图形：遮罩字符串画成像素 ----------
const MASK = {
  when: ["#######", "#.....#", "#.###.#", "#.###.#", "#.###.#", "#.....#", "#######"],
  if: ["...#...", "..###..", ".#####.", "#######", ".#####.", "..###..", "...#..."],
  who: ["..###..", "..###..", "#######", "#######", "#######", "..###..", "..###.."],
  do: ["...#...", "...#...", "..###..", "..###..", ".#####.", ".#####.", "#######"],
  sp: ["...#...", "...#...", "..###..", "#######", "..###..", "...#...", "...#..."],
  gem: ["..#..", ".###.", "#####", ".###.", "..#.."],
  star: ["..#..", ".###.", "#####", ".###.", "#...#"],
  shield: [".#####.", "#######", "#######", "#######", ".#####.", "..###..", "...#..."],
  skull: [".#####.", "#######", "#.###.#", "#######", ".#.#.#.", ".#####."],
  blade: ["......##", ".....###", "....###.", "#..###..", "####....", ".##.....", "#.#.....", "...#...."],
  fire: ["...#....", "...##...", "..###...", "..####..", ".#####..", ".##.###.", ".#...##.", "..###..."],
  poison: ["...#...", "...#...", "..###..", ".#####.", "#######", "#######", ".#####.", "..###.."],
  oil: ["...#...", "..###..", "..###..", ".#####.", "#######", "#######", ".#####.", "..###.."],
  dark: ["..####.", ".##....", "##.....", "##.....", "##.....", ".##....", "..####."],
  gold: [".#####.", "##...##", "#.###.#", "#.#.#.#", "#.###.#", "##...##", ".#####."],
  coin: [".###.", "#####", "#####", "#####", ".###."],
  arrow: ["#....", "##...", "###..", "####.", "###..", "##...", "#...."],
  lock: [".###.", "#...#", "#####", "##.##", "#####"],
};
function mask(c, m, x, y, col, ol, hi) {
  const M = MASK[m], h = M.length, w = M[0].length, on = (i, j) => j >= 0 && j < h && i >= 0 && i < w && M[j][i] === "#";
  if (ol) for (let j = -1; j <= h; j++) for (let i = -1; i <= w; i++) if (!on(i, j) && (on(i - 1, j) || on(i + 1, j) || on(i, j - 1) || on(i, j + 1))) P(c, x + i, y + j, ol);
  for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) if (on(i, j)) P(c, x + i, y + j, col);
  if (hi) for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) if (on(i, j) && !on(i, j - 1) && !on(i - 1, j)) P(c, x + i, y + j, hi);
}
// 词缀槽：填了=有色带高光，空=刻进去的凹痕
function socket(c, kind, x, y, filled) {
  const p = SOCK[kind];
  if (filled) {
    mask(c, kind, x, y, p[2], PAL.ink, p[4]);
    // 下半暗一点，看着是一颗嵌进去的石头
    const M = MASK[kind]; for (let i = 0; i < 7; i++) if (M[6][i] === "#") P(c, x + i, y + 6, p[1]);
  } else {
    mask(c, kind, x, y, "#141119", PAL.ink);
    const M = MASK[kind]; for (let j = 0; j < 7; j++) for (let i = 0; i < 7; i++) if (M[j][i] === "#" && (j === 6 || M[j + 1]?.[i] !== "#")) P(c, x + i, y + j, PAL.coal[3]);
  }
}
function gem(c, r, x, y) { const p = RAR[r]; mask(c, "gem", x, y, p[3], PAL.ink, p[4]); P(c, x + 2, y + 3, p[2]); P(c, x + 1, y + 2, p[3]); }

// ---------- 素材 ----------
const IMG = {};
function load(srcs) { return Promise.all(Object.entries(srcs).map(([k, s]) => new Promise(r => { const i = new Image(); i.onload = () => { IMG[k] = i; r(); }; i.src = s; }))); }
let IDX = {};
function art(c, key, x, y, sc = 1, flip) {
  const i = IDX[key]; if (i === undefined) return;
  c.imageSmoothingEnabled = false;
  if (flip) { c.save(); c.translate(x + 48 * sc, y); c.scale(-1, 1); c.drawImage(IMG.items, (i % 8) * 48, Math.floor(i / 8) * 48, 48, 48, 0, 0, 48 * sc, 48 * sc); c.restore(); }
  else c.drawImage(IMG.items, (i % 8) * 48, Math.floor(i / 8) * 48, 48, 48, x, y, 48 * sc, 48 * sc);
}
const JOBS = ["novice", "hunter", "priest", "knight", "mage", "torchbearer", "merchant", "noble", "bounty"];
function guy(c, job, x, y, frame = 0) { const j = JOBS.indexOf(job), idx = j * 4 + frame; c.drawImage(IMG.atlas, (idx % 16) * 30, Math.floor(idx / 16) * 40, 30, 40, x, y, 30, 40); }
// 接地影子：棋盘格抖动的椭圆
function shadow(c, cx, cy, rx, ry) {
  for (let y = -ry; y <= ry; y++) for (let x = -rx; x <= rx; x++) {
    const d = (x * x) / (rx * rx) + (y * y) / (ry * ry);
    if (d <= 0.55 || (d <= 1 && ((x + y) & 1) === 0)) P(c, cx + x, cy + y, "#0b091099");
  }
}
function bar(c, x, y, w, k, p) {
  R(c, x - 1, y - 1, w + 2, 5, PAL.ink); R(c, x, y, w, 3, p[0]);
  const f = Math.max(1, Math.round(w * k)); R(c, x, y, f, 3, p[2]); R(c, x, y, f, 1, p[3]);
}

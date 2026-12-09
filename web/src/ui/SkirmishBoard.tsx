// 任务小地图的地图画面（#288；设计者 12-07：小地图和大地图是同一个地图画面，拖动、缩放、点格子都
// 一样，小队像下棋一样一格一格走）。和大地图同一套 2:1 菱形、石板贴图和棋子（iso.ts、IsoPieces.tsx），
// 同一套缩放和拖动（mapview.ts）：地面是城里的石板，墙是垒高的碎石块，入口描边，敌人警戒范围淡黄；
// 全队画成领头的人一枚棋子（最后画，走动时一格一格滑过去），敌人一组一枚，旁边写组号；点中的格子描红。
// 点哪一格：按格子顶面的菱形算（墙不收点击）。从后往前画，前面的墙压住后面的敌人。
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { t } from '../i18n';
import { BoardIcon } from '../icons';
import { resIcon } from '../resources';
import type { SkirmishView } from '../types';
import { classBust, enemyBust } from './Portrait';
import { onDiamond, slab, SX, SY, useArt } from './iso';
import { Diamond, EnemyPiece, Px } from './IsoPieces';
import { clearRect, dev, fitZoom, stepZoom, useMapGestures, useMapPad, useMapZoom, zoomLevels } from './mapview';
import { reducedMotion } from './Fx';
import { emote } from './emotes';
import { TownCanvas } from './townCanvas';
import { Floor, fringesAt, frontOf, ringDim, ringGone, ringOf, ringRoads, terrainProp, VoidDefs, AnimStyle, bobClass, useTownClock, TownGround, townItems, townLights, TownShadows, TownTop, TownFigure, townFigure, type Paint } from './townLayers';

/** 白天和傍晚的图叠化多久（毫秒，美术 #530）。 */
const DUSK_MS = 2000;
/** 入口标记离格心多高（像素）。 */
const GATE_UP = 22;
/** 墙比地面高多少（地图像素）。 */
const WALL_RISE = 12;
/** 头顶的小气泡：有表情泡的图就画图（#499，自带泡和左下角的小尖），没有就画一个字（… ? ! $），底下一个小尖。 */
function Bubble({ x, y, glyph, img }: { x: number; y: number; glyph: string; img?: string }) {
  if (img) return <image className="sk-emote" href={img} x={x - 6} y={y - 20} width={24} height={24} />;
  return (
    <g className="sk-bubble">
      <rect x={x - 10} y={y - 15} width={20} height={15} rx={3} />
      <path d={`M${x - 3} ${y}l3 4l3 -4z`} />
      <text x={x} y={y - 4}>
        {glyph}
      </text>
    </g>
  );
}

/** 镇上一件事在头顶冒的泡：发起的组 `a`、对象 `b`；`img`/`replyImg` 是表情泡的图，没有时画 `glyph`/`reply` 这个字。 */
export type Talk = { a: number; b?: number; glyph: string; reply?: string; img?: string; replyImg?: string; delay: number };
/** 地图上的一下演出：`burst` 是开打（尘土一圈加打架泡），`throw` 是扔道具（从 `from` 飞到 `cell`，落地一圈）。`key` 每次不同。 */
export type BoardFx = { key: number; kind: 'burst' | 'throw'; cell: number; from?: number; icon?: string };
/** 打掉的组倒下、淡出要多久（毫秒）。 */
const FALL_MS = 900;
/** 扔出去的东西在空中飞多久（毫秒）。 */
const THROW_MS = 360;

/** 按住待机键多久算“按住”（毫秒）。 */
const HOLD_MS = 450;
/** 小队走一格的时间（毫秒），和 Skirmish.tsx 播走路的节拍一致。 */
export const STEP_MS = 160;

export function SkirmishBoard({
  sk,
  at,
  onCell,
  watched,
  target,
  selected,
  canTap,
  route,
  marks,
  rooms,
  floats,
  onSkip,
  waitKey,
  talks,
  fx,
  areas,
  follow,
}: {
  sk: SkirmishView;
  /** 小队画在哪一格（走路的动画里一格一格变）；没进门时没有。 */
  at: number | null;
  onCell: (c: number) => void;
  watched: (c: number) => boolean;
  target: Set<number>;
  selected: number | null;
  canTap: (c: number) => boolean;
  /** 点了一格以后的路线预演：依次走进的格子、在第几格停下开打（下标）、点的是哪一格。 */
  route?: { path: number[]; stop?: number; goal: number } | null;
  /** 扔在地上的道具（诱饵、地雷、毒雾）：在那一格画它的图标。 */
  marks?: SkirmishView['marks'];
  /** 据点里盖好的屋子占的格子（地上铺一层底色）。 */
  rooms?: Set<number>;
  /** 从棋子上往上飘的字（得到、失去标签，掉血）：`id` 每条不同，放完由调用的地方拿掉。 */
  floats?: { id: number; cell: number; text: string; tone?: string }[];
  /** 这一回合镇上的事：发起的组 `a` 和对象 `b` 头上各冒一个气泡（`glyph`），中间一条虚线；按 `delay` 一件一件冒（连锁）。到下一回合就没了。 */
  talks?: Talk[];
  /** 开打、扔道具的演出（放完由调用的地方拿掉）。 */
  fx?: BoardFx[];
  /** 道具管的一片：以 `cell` 为中心 `n` 格以内（`aim` 是正在选的落点，画得实一些；扔在地上的淡一些）。 */
  areas?: { cell: number; n: number; aim: boolean }[];
  /** 镜头跟着的一格（观察模式里点中的人）：走出看得见的地方就挪过去。 */
  follow?: number | null;
  /** 小队走路时点地图：跳过动画，直接到位。 */
  onSkip?: () => void;
  /** 缩放键下面的待机键：点一下等一回合，按住连续等（`hold` 开始、`release` 松手）。 */
  waitKey?: { label: string; tap: () => void; hold: () => void; release: () => void };
}) {
  useArt();
  const svgRef = useRef<SVGSVGElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  // 刚被打掉的组：在原来那格留一枚倒下、淡出的棋子（局面里它已经没了）。
  const seen = useRef<SkirmishView['groups'] | null>(null);
  const [fallen, setFallen] = useState<{ id: string; cell: number; icon: string; def: string; who?: string }[]>([]);
  // 刚醒过来的组（打倒的镇民过一阵会醒，#521）：棋子从地上立起来。
  const [risen, setRisen] = useState<Set<number>>(new Set());
  // 时段换了：记下换之前是不是傍晚，2 秒里新旧两遍叠着画
  const [fade, setFade] = useState<boolean | null>(null);
  const wasDusk = useRef<boolean | null>(null);
  const duskNow = !!sk.floor && (sk.part_id === 'evening' || sk.part_id === 'night');
  useEffect(() => {
    const was = wasDusk.current;
    wasDusk.current = duskNow;
    if (was === null || was === duskNow || reducedMotion()) return;
    setFade(was);
    const id = window.setTimeout(() => setFade(null), DUSK_MS);
    return () => window.clearTimeout(id);
  }, [duskNow]);
  useEffect(() => {
    const was = seen.current;
    seen.current = sk.groups;
    if (!was || was.length !== sk.groups.length || reducedMotion()) return;
    const up = sk.groups.flatMap((g, k) => (g.alive && was[k] && !was[k]!.alive ? [k] : []));
    if (up.length) {
      setRisen((r) => new Set([...r, ...up]));
      window.setTimeout(() => setRisen((r) => new Set([...r].filter((k) => !up.includes(k)))), FALL_MS);
    }
    const add = sk.groups.flatMap((g, k) => {
      const p = was[k];
      const foe = p?.foes[0];
      return p && p.alive && !g.alive && foe ? [{ id: `${k}-${sk.steps}`, cell: p.cell, icon: foe.icon ?? '', def: foe.id, who: p.who }] : [];
    });
    if (!add.length) return;
    setFallen((f) => [...f, ...add]);
    const ids = new Set(add.map((a) => a.id));
    window.setTimeout(() => setFallen((f) => f.filter((x) => !ids.has(x.id))), FALL_MS);
  }, [sk.groups]); // eslint-disable-line react-hooks/exhaustive-deps
  const iso = (c: number): [number, number] => {
    const [x, y] = [c % sk.w, Math.floor(c / sk.w)];
    return [(x - y) * SX, (x + y) * SY];
  };
  // 画布：最左是左下角那一格，最右是右上角那一格；上面给墙和棋子留高
  // 分层地图（#534）：外圈也算进画布
  const B = sk.floor ? (sk.border ?? 0) : 0;
  const left = -(sk.h - 1 + 2 * B) * SX - SX - 6;
  const right = (sk.w - 1 + 2 * B) * SX + SX + 6;
  const top = -2 * B * SY - SY - WALL_RISE - 40;
  const bottom = (sk.w + sk.h - 2 + 2 * B) * SY + SY + 18;
  const vb = { x: left, y: top, w: right - left, h: bottom - top };

  const { zoom, setZoom, zoomRef, zoomTo } = useMapZoom(scrollRef, svgRef, undefined, false);
  const pad = useMapPad(scrollRef);
  useMapGestures(scrollRef, zoomRef, zoomTo, svgRef);
  // 进来时：整张小地图放得下的最大整档，放在看得见的那块（顶上的条和底下的栏之间）中间。
  const want = useRef(0);
  useLayoutEffect(() => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    if (!el || !svg || !pad) return;
    if (!want.current) {
      want.current = fitZoom(vb, el);
      if (want.current !== zoomRef.current) {
        zoomRef.current = want.current;
        setZoom(want.current);
        return;
      }
    }
    if (want.current < 0 || zoom !== want.current) return;
    want.current = -1;
    const sr = svg.getBoundingClientRect();
    const c = clearRect(el);
    // 整张图放不下（手机上的大图）：镜头对准小队，还没进门就对准第一个入口，不让入口落在屏幕外。
    const focus = at ?? sk.entrances[0]?.cell;
    const m = svg.getScreenCTM();
    if (focus !== undefined && m && (sr.width > c.right - c.left || sr.height > c.bottom - c.top)) {
      const p = new DOMPoint(...iso(focus)).matrixTransform(m);
      el.scrollLeft += Math.round(p.x - (c.left + c.right) / 2);
      el.scrollTop += Math.round(p.y - (c.top + c.bottom) / 2);
      return;
    }
    el.scrollLeft += Math.round(sr.left + sr.width / 2 - (c.left + c.right) / 2);
    el.scrollTop += Math.round(sr.top + sr.height / 2 - (c.top + c.bottom) / 2);
  });

  // 小队走到看不见的地方（地图比屏幕大时）就把镜头挪过去。
  useEffect(() => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    if (!el || !svg || at === null || want.current >= 0) return;
    const m = svg.getScreenCTM();
    if (!m) return;
    const [ax, ay] = iso(at);
    const p = new DOMPoint(ax, ay).matrixTransform(m);
    const c = clearRect(el);
    const edge = 40;
    if (p.x >= c.left + edge && p.x <= c.right - edge && p.y >= c.top + edge && p.y <= c.bottom - edge) return;
    el.scrollBy({ left: Math.round(p.x - (c.left + c.right) / 2), top: Math.round(p.y - (c.top + c.bottom) / 2), behavior: reducedMotion() ? 'auto' : 'smooth' });
  }, [at]); // eslint-disable-line react-hooks/exhaustive-deps
  // 观察模式跟着一个人：他走到边上就把镜头挪过去。
  useEffect(() => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    if (!el || !svg || follow == null || want.current >= 0) return;
    const m = svg.getScreenCTM();
    if (!m) return;
    const p = new DOMPoint(...iso(follow)).matrixTransform(m);
    const c = clearRect(el);
    const edge = 60;
    if (p.x >= c.left + edge && p.x <= c.right - edge && p.y >= c.top + edge && p.y <= c.bottom - edge) return;
    el.scrollBy({ left: Math.round(p.x - (c.left + c.right) / 2), top: Math.round(p.y - (c.top + c.bottom) / 2), behavior: reducedMotion() ? 'auto' : 'smooth' });
  }, [follow]); // eslint-disable-line react-hooks/exhaustive-deps

  const z = zoom || 1;
  const [W, H] = [dev(vb.w * z), dev(vb.h * z)];
  const order = sk.ground.map((_, c) => c).sort((a, b) => a % sk.w + Math.floor(a / sk.w) - (b % sk.w + Math.floor(b / sk.w)) || a - b);
  const leader = sk.party.find((p) => !p.down) ?? sk.party[0];
  const held = useRef<{ timer: number; fired: boolean } | null>(null);
  // 先认人：点在棋子身上（不只是脚下那格）也算点中他，靠前的先认
  const personAt = (p: DOMPoint) =>
    sk.groups
      .filter((g) => g.alive)
      .map((g) => g.cell)
      .sort((a, b) => (b % sk.w) + Math.floor(b / sk.w) - ((a % sk.w) + Math.floor(a / sk.w)))
      .find((c) => {
        const [cx, cy] = iso(c);
        return Math.abs(p.x - cx) <= 14 && p.y >= cy - 44 && p.y <= cy + 4 && canTap(c);
      });
  // 鼠标停在谁身上（镇上的人平时不写名字，停上去才写）
  const [hover, setHover] = useState<number | null>(null);
  const hoverAt = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.pointerType !== 'mouse') return;
    const m = svgRef.current?.getScreenCTM();
    if (!m) return;
    const c = personAt(new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse())) ?? null;
    if (c !== hover) setHover(c);
  };
  const tap = (e: React.MouseEvent<SVGSVGElement>) => {
    if (onSkip) return onSkip();
    const m = svgRef.current?.getScreenCTM();
    if (!m) return;
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    // 没进门：点在入口上方的标记上也算点中那个入口
    if (layered && at === null) {
      const gate = sk.entrances.find((e) => {
        const [cx, cy] = iso(e.cell);
        const k = Math.min(3, Math.max(1, 1 / z));
        return Math.abs(p.x - cx) <= 22 * k && p.y >= cy - GATE_UP - 14 * k && p.y <= cy;
      });
      if (gate && canTap(gate.cell)) return onCell(gate.cell);
    }
    const hit = personAt(p);
    if (hit !== undefined) return onCell(hit);
    // 前面的格子先认（和画的先后反过来）
    for (const c of [...order].reverse()) {
      if (sk.ground[c] === 'wall') continue;
      const [cx, cy] = iso(c);
      if (onDiamond(p.x, p.y, cx, cy) && canTap(c)) return onCell(c);
    }
    // 没点在地上：点在墙上也给个回应（卡片说走不过去）
    for (const c of [...order].reverse()) {
      if (sk.ground[c] !== 'wall') continue;
      const [cx, cy] = iso(c);
      if (onDiamond(p.x, p.y, cx, cy) && canTap(c)) return onCell(c);
    }
  };
  // 镜头外发生的事（镇上的人说话、开打、扔东西）：地图边上一个小箭头指过去，点一下镜头挪过去。
  // 还没进门时入口也算：开局镜头里看不见入口，边上给个箭头
  const spots = [
    ...(talks ?? []).map((c) => sk.groups[c.a]).filter((g) => g?.alive).map((g) => g!.cell),
    ...(fx ?? []).map((f) => f.cell),
    ...(at === null ? sk.entrances.map((e) => e.cell) : []),
  ];
  const spotKey = spots.join(',');
  const [arrows, setArrows] = useState<{ cell: number; x: number; y: number; deg: number }[]>([]);
  const aim = () => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    const frame = el?.parentElement;
    const m = svg?.getScreenCTM();
    if (!el || !frame || !m) return;
    const c = clearRect(el);
    const fr = frame.getBoundingClientRect();
    const edge = 22;
    const out: { cell: number; x: number; y: number; deg: number }[] = [];
    for (const cell of new Set(spots)) {
      const p = new DOMPoint(...iso(cell)).matrixTransform(m);
      if (p.x >= c.left && p.x <= c.right && p.y >= c.top && p.y <= c.bottom) continue;
      const x = Math.min(Math.max(p.x, c.left + edge), c.right - edge);
      const y = Math.min(Math.max(p.y, c.top + edge), c.bottom - edge);
      // 挤在一处的只留一个
      if (out.some((o) => Math.abs(o.x - (x - fr.left)) < 30 && Math.abs(o.y - (y - fr.top)) < 30)) continue;
      out.push({ cell, x: x - fr.left, y: y - fr.top, deg: (Math.atan2(p.y - y, p.x - x) * 180) / Math.PI });
    }
    setArrows((a) => (JSON.stringify(a) === JSON.stringify(out) ? a : out));
  };
  useLayoutEffect(aim, [spotKey, zoom]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !spots.length) return;
    let raf = 0;
    const on = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(aim);
    };
    el.addEventListener('scroll', on, { passive: true });
    return () => {
      el.removeEventListener('scroll', on);
      cancelAnimationFrame(raf);
    };
  }, [spotKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const look = (cell: number) => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    const m = svg?.getScreenCTM();
    if (!el || !m) return;
    const p = new DOMPoint(...iso(cell)).matrixTransform(m);
    const c = clearRect(el);
    el.scrollBy({ left: Math.round(p.x - (c.left + c.right) / 2), top: Math.round(p.y - (c.top + c.bottom) / 2), behavior: reducedMotion() ? 'auto' : 'smooth' });
  };
  const man = (a: number, b: number) => Math.abs((a % sk.w) - (b % sk.w)) + Math.abs(Math.floor(a / sk.w) - Math.floor(b / sk.w));
  /** 这一格在不在道具管的一片里：2 是正在选的落点那片，1 是扔在地上的，0 不在。 */
  const areaAt = (c: number) => (sk.ground[c] === 'wall' ? 0 : (areas ?? []).reduce((m, a) => (man(a.cell, c) <= a.n ? Math.max(m, a.aim ? 2 : 1) : m), 0));
  const [sx, sy] = at !== null ? iso(at) : [0, 0];
  // 分层地图：小队站的那间房（没进门时是点中的人在的那间）前墙画矮的
  const layered = !!sk.floor;
  useTownClock(svgRef, layered);
  const lowRoom = sk.room ? ((at !== null ? sk.room[at] : selected != null ? sk.room[selected] : 0) ?? 0) : 0;
  // 傍晚、夜里换傍晚的图、点灯（美术 #530）；换的时候新旧两遍叠 2 秒
  const dusk = layered && (sk.part_id === 'evening' || sk.part_id === 'night');
  // 有人的屋子窗才亮（屋里有镇上的人或小队）
  const home = new Set([...sk.groups.filter((g) => g.alive).map((g) => sk.room?.[g.cell] ?? 0), at !== null ? (sk.room?.[at] ?? 0) : 0].filter(Boolean));
  // 地面和物件的单子只在地图、时段、哪间屋有人变了时重算（缩放、悬停这类重画不碰它们，#589）
  const homeKey = [...home].sort().join(',');
  const lights = useMemo(() => (dusk ? townLights(sk, home) : null), [sk, dusk, homeKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const paint: Paint = useMemo(() => ({ dusk, lit: lights?.lit ?? new Set() }), [dusk, lights]);
  const items = useMemo(() => (layered ? townItems(sk, lowRoom, paint) : []), [layered, sk, lowRoom, paint]);
  const old = useMemo(() => (fade !== null ? { dusk: fade, lit: fade ? townLights(sk, home).lit : new Set<string>() } : null), [sk, fade, homeKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const oldItems = useMemo(() => (old ? townItems(sk, lowRoom, old) : []), [sk, lowRoom, old]);
  const xy = (c: number): [number, number] => [c % sk.w, Math.floor(c / sk.w)];
  /**
   * 站在格 c 的人身上再叠一遍排在他前面、又和他相交的墙和家具（渲染顺序见 frontOf）。人这一组按格心平移、
   * 走动时滑过去，这一层反着平移同样的量、同样的过渡，所以这些东西在画面上不动。
   */
  const PERSON_BOX: [number, number, number, number] = [-16, -46, 16, 6];
  const front = (c: number, cx: number, cy: number, moving = glide) => {
    if (!layered) return null;
    const [x, y] = xy(c);
    const list = frontOf(items, x, y, [cx + PERSON_BOX[0], cy + PERSON_BOX[1], cx + PERSON_BOX[2], cy + PERSON_BOX[3]]);
    if (!list.length) return null;
    return (
      <g className="sk-occlude" pointerEvents="none" style={{ transform: `translate(${-cx}px, ${-cy}px)`, transition: moving }}>
        {list.map((it) => (
          <g key={it.key}>{it.node}</g>
        ))}
      </g>
    );
  };
  const ring: [number, number, number][] = [];
  for (let y = -B; y < sk.h + B; y++) for (let x = -B; x < sk.w + B; x++) if (ringOf(sk, x, y)) ring.push([x, y, ringOf(sk, x, y)]);
  ring.sort((a, b) => a[0] + a[1] - (b[0] + b[1]) || a[0] - b[0]);
  const roads = layered ? ringRoads(sk).road : new Map<string, string>();
  // 屋外的地面（外圈是草）：给毛边看邻格用
  const groundAt = (x: number, y: number): string | undefined => {
    if (x < -B || y < -B || x >= sk.w + B || y >= sk.h + B) return undefined;
    if (x < 0 || y < 0 || x >= sk.w || y >= sk.h) return roads.get(`${x},${y}`) ?? 'floor-grass';
    const c = y * sk.w + x;
    return sk.room?.[c] ? undefined : sk.floor?.[c];
  };
  const glide = reducedMotion() ? undefined : `transform ${STEP_MS}ms linear`;
  /** 分层地图的地面一遍：外圈和图里的地板、毛边，按 (x + y, x) 从后往前。不垫石板（地图边不露石块侧面）。 */
  const floors = (p: Paint) => (
    <>
      {ring.map(([x, y, r]) => ringGone(r, x, y, B) ? null : (
        <Floor key={`r${x},${y}`} id={roads.get(`${x},${y}`) ?? 'floor-grass'} x={x} y={y} dim={ringDim(r, x, y, B)} fringe={fringesAt(groundAt, x, y)} paint={p} />
      ))}
      {order.map((c) => {
        const fl = sk.floor?.[c];
        if (!fl || sk.ground[c] === 'wall') return null;
        const [x, y] = [c % sk.w, Math.floor(c / sk.w)];
        return <Floor key={c} id={fl} x={x} y={y} fringe={fringesAt(groundAt, x, y)} paint={p} />;
      })}
    </>
  );
  const floorNow = useMemo(() => (layered ? floors(paint) : null), [sk, paint]); // eslint-disable-line react-hooks/exhaustive-deps
  const floorOld = useMemo(() => (old ? floors(old) : null), [sk, old]); // eslint-disable-line react-hooks/exhaustive-deps
  const standNow = useMemo(
    () =>
      layered ? (
        <>
          <TownGround sk={sk} paint={paint} />
          <TownShadows sk={sk} />
          {lights?.node}
          {items.map((it) => (
            <g key={it.key}>{it.node}</g>
          ))}
        </>
      ) : null,
    [layered, sk, paint, lights, items],
  );
  const standOld = useMemo(
    () =>
      old ? (
        <>
          <TownGround sk={sk} paint={old} />
          <TownShadows sk={sk} />
          {oldItems.map((it) => (
            <g key={it.key}>{it.node}</g>
          ))}
        </>
      ) : null,
    [sk, old, oldItems],
  );
  return (
    <div className={'board-frame' + (layered ? ' sk-town' : '')}>
      <div className="board-scroll" data-layer="board" ref={scrollRef} style={pad ? { padding: 0 } : undefined}>
        <div className="board-world" style={{ width: W, height: H, ...(pad ? { margin: `${pad.top}px ${pad.x}px ${pad.bottom}px` } : null) }}>
          {layered ? (
            <>
              {floorOld ? <TownCanvas node={floorOld} vb={vb} /> : null}
              <TownCanvas node={floorNow} vb={vb} className={old ? 'sk-xfade' : undefined} />
              <svg className="board skirmish-board sk-under" viewBox={`${vb.x} ${vb.y} ${vb.w} ${vb.h}`} aria-hidden>
            {order.map((c) => {
              const g = sk.ground[c];
              const [cx, cy] = iso(c);
              const wall = g === 'wall';
              // 亮处（路灯、点起来的光）染暖色；警戒范围的红优先。
              const s = slab(
                wall
                  ? { base: 'slab-fog', dim: 0.8 }
                  : { base: 'slab-wild', paint: watched(c) ? '--danger' : sk.lit?.[c] ? '--hazard-lit' : undefined, strength: watched(c) ? 0.45 : 0.3 },
              );
              // 地形（积水、毒雾、废墟）叠在格子上，和格子同尺寸、同锚点。
              const ter = sk.terrain?.[c];
              const ov = ter && !(layered && terrainProp(ter)) ? slab({ base: 'ov-' + ter }) : null;
              const fl = sk.floor?.[c];
              return (
                <g key={c}>
                  {fl && !wall ? (
                    <>
                      {watched(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--danger" opacity={0.35} /> : sk.lit?.[c] ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--hazard-lit" opacity={0.2} /> : null}
                    </>
                  ) : s ? (
                    wall ? (
                      <>
                        <Px url={s.url} x={cx + s.dx} y={cy + s.dy} w={s.w} h={s.h} />
                        <Px url={s.url} x={cx + s.dx} y={cy + s.dy - WALL_RISE} w={s.w} h={s.h} />
                      </>
                    ) : (
                      <Px url={s.url} x={cx + s.dx} y={cy + s.dy} w={s.w} h={s.h} />
                    )
                  ) : null}
                  {ov ? <Px url={ov.url} x={cx + ov.dx} y={cy + ov.dy} w={ov.w} h={ov.h} /> : null}
                  {g === 'entrance' && !layered ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: at === null ? 3 : 1.5, dash: at === null ? undefined : 4 }} color={at === null ? '--hazard-lit' : '--hazard'} /> : null}
                  {areaAt(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--hazard-lit" opacity={areaAt(c) === 2 ? 0.6 : 0.22} /> : null}
                  {rooms?.has(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--rust" opacity={0.45} /> : null}
                  {target.has(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--hazard-lit" /> : null}
                  {selected === c ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--seal" /> : null}
                  {route && c === route.goal && !(route.stop !== undefined && route.path[route.stop] === c) ? (
                    <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2, dash: route.stop !== undefined ? 4 : undefined }} color="--tone-brass-lit" />
                  ) : null}
                  {route && route.stop !== undefined && route.path[route.stop] === c ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2.5 }} color="--seal-hi" /> : null}
                  {marks
                    ?.filter((m) => m.cell === c)
                    .map((m) => (
                      <BoardIcon key={m.item} id={resIcon(m.item)} x={cx} y={m.until ? cy - 4 : cy - 12} size={m.until ? 20 : 34} />
                    ))}
                </g>
              );
            })}
              </svg>
              {standOld ? <TownCanvas node={standOld} vb={vb} /> : null}
              <TownCanvas node={standNow} vb={vb} className={old ? 'sk-xfade' : undefined} />
            </>
          ) : null}
          <svg
            ref={svgRef}
            className="board skirmish-board"
            style={{ width: W, height: H }}
            viewBox={`${vb.x} ${vb.y} ${vb.w} ${vb.h}`}
            onClick={tap}
            onPointerMove={layered ? hoverAt : undefined}
            onPointerLeave={layered ? () => setHover(null) : undefined}
            role="img"
            aria-label={t('errands.map.board')}
          >
            {layered ? <VoidDefs /> : null}
            {layered ? <AnimStyle /> : null}
            {layered ? null : (
              <>
            {order.map((c) => {
              const g = sk.ground[c];
              const [cx, cy] = iso(c);
              const wall = g === 'wall';
              // 亮处（路灯、点起来的光）染暖色；警戒范围的红优先。
              const s = slab(
                wall
                  ? { base: 'slab-fog', dim: 0.8 }
                  : { base: 'slab-wild', paint: watched(c) ? '--danger' : sk.lit?.[c] ? '--hazard-lit' : undefined, strength: watched(c) ? 0.45 : 0.3 },
              );
              // 地形（积水、毒雾、废墟）叠在格子上，和格子同尺寸、同锚点。
              const ter = sk.terrain?.[c];
              const ov = ter && !(layered && terrainProp(ter)) ? slab({ base: 'ov-' + ter }) : null;
              const fl = sk.floor?.[c];
              return (
                <g key={c}>
                  {fl && !wall ? (
                    <>
                      {watched(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--danger" opacity={0.35} /> : sk.lit?.[c] ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--hazard-lit" opacity={0.2} /> : null}
                    </>
                  ) : s ? (
                    wall ? (
                      <>
                        <Px url={s.url} x={cx + s.dx} y={cy + s.dy} w={s.w} h={s.h} />
                        <Px url={s.url} x={cx + s.dx} y={cy + s.dy - WALL_RISE} w={s.w} h={s.h} />
                      </>
                    ) : (
                      <Px url={s.url} x={cx + s.dx} y={cy + s.dy} w={s.w} h={s.h} />
                    )
                  ) : null}
                  {ov ? <Px url={ov.url} x={cx + ov.dx} y={cy + ov.dy} w={ov.w} h={ov.h} /> : null}
                  {g === 'entrance' && !layered ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: at === null ? 3 : 1.5, dash: at === null ? undefined : 4 }} color={at === null ? '--hazard-lit' : '--hazard'} /> : null}
                  {areaAt(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--hazard-lit" opacity={areaAt(c) === 2 ? 0.6 : 0.22} /> : null}
                  {rooms?.has(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--rust" opacity={0.45} /> : null}
                  {target.has(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--hazard-lit" /> : null}
                  {selected === c ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--seal" /> : null}
                  {route && c === route.goal && !(route.stop !== undefined && route.path[route.stop] === c) ? (
                    <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2, dash: route.stop !== undefined ? 4 : undefined }} color="--tone-brass-lit" />
                  ) : null}
                  {route && route.stop !== undefined && route.path[route.stop] === c ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2.5 }} color="--seal-hi" /> : null}
                  {marks
                    ?.filter((m) => m.cell === c)
                    .map((m) => (
                      <BoardIcon key={m.item} id={resIcon(m.item)} x={cx} y={m.until ? cy - 4 : cy - 12} size={m.until ? 20 : 34} />
                    ))}
                </g>
              );
            })}
              </>
            )}
            {/* 各组一枚棋子，单独一层（不被墙压住），换格时和小队一样滑过去；按组的下标排，不跟着换先后 */}
            {sk.groups.map((x, k) => {
              const foe = x.foes[0];
              if (!x.alive || !foe) return null;
              const [cx, cy] = iso(x.cell);
              return (
                <g key={'p' + k} className="sk-piece" style={{ transform: `translate(${cx}px, ${cy}px)`, transition: glide }}>
                  <g className={risen.has(k) ? 'sk-rise' : undefined}>
                    {/* 镇上的人站着时上下起伏一像素（美术 #532），各人错开 */}
                    <g className={layered && !x.foe ? bobClass(k) : undefined}>
                      {layered && townFigure(x.who) ? (
                        <TownFigure id={townFigure(x.who)!} fallback={<EnemyPiece icon={foe.icon ?? ''} bust={enemyBust(foe.id)} cx={0} cy={0} />} />
                      ) : (
                        <EnemyPiece icon={foe.icon ?? ''} bust={enemyBust(foe.id)} cx={0} cy={0} />
                      )}
                    </g>
                  </g>
                  {front(x.cell, cx, cy)}
                </g>
              );
            })}
            {/* 刚被打掉的组：倒下、淡出 */}
            {fallen.map((f) => {
              const [cx, cy] = iso(f.cell);
              return (
                <g key={'x' + f.id} style={{ transform: `translate(${cx}px, ${cy}px)` }}>
                  <g className="sk-fall">
                    {layered && townFigure(f.who) ? (
                      <TownFigure id={townFigure(f.who)!} fallback={<EnemyPiece icon={f.icon} bust={enemyBust(f.def)} cx={0} cy={0} />} />
                    ) : (
                      <EnemyPiece icon={f.icon} bust={enemyBust(f.def)} cx={0} cy={0} />
                    )}
                  </g>
                  {front(f.cell, cx, cy, undefined)}
                </g>
              );
            })}
            {/* 全队一枚棋子，走动时一格一格滑过去 */}
            {at !== null && leader ? (
              <g className="sk-squad" style={{ transform: `translate(${sx}px, ${sy}px)`, transition: glide }}>
                <g className={fx?.some((f) => f.kind === 'burst' && f.cell === at) ? 'sk-shake' : undefined}>
                  <EnemyPiece icon="squad" bust={classBust(leader.class, true)} cx={0} cy={0} />
                </g>
                {front(at, sx, sy)}
              </g>
            ) : null}
            {/* 跨街彩旗这类挂在头顶的，最后整层画 */}
            {layered ? <TownTop sk={sk} paint={paint} /> : null}
            {/* 路线的点：从脚下一格一格连过去，停下开打的那格之后不画 */}
            {route && at !== null
              ? [at, ...route.path].slice(0, (route.stop ?? route.path.length - 1) + 2).flatMap((c, k, all) => {
                  const next = all[k + 1];
                  if (next === undefined) return [];
                  const [ax, ay] = iso(c);
                  const [bx, by] = iso(next);
                  return [0.25, 0.5, 0.75].map((f) => (
                    <rect key={`r${k}-${f}`} className="sk-dot" x={ax + (bx - ax) * f - 1.5} y={ay + (by - ay) * f - 1.5} width={3} height={3} />
                  ));
                })
              : null}
            {/* 没进门：入口上方一个上下跳的标记，写着入口的名字（点它就进去） */}
            {layered && at === null
              ? sk.entrances.map((e) => {
                  const [cx, cy] = iso(e.cell);
                  // 缩小看全图时标记不跟着缩，照样看得清
                  const k = Math.min(3, Math.max(1, 1 / z));
                  return (
                    <g key={'gate' + e.cell} className="sk-gate" pointerEvents="none" transform={`translate(${cx} ${cy - GATE_UP}) scale(${k})`}>
                      <g className="sk-gate-bob">
                        <text className="sk-gate-name" x={0} y={-8}>
                          {t('errands.sk.gate')}
                        </text>
                        <path d="M -5 -4 L 5 -4 L 0 2 Z" className="sk-gate-arrow" />
                      </g>
                    </g>
                  );
                })
              : null}
            {/* 组号、名字最后画，不被前面的墙挡住。镇上的人写名字（缩得很小时只写点中的和挨着小队的），敌人写组号 */}
            {sk.groups.map((x, k) => {
              if (!x.alive) return null;
              const [cx, cy] = iso(x.cell);
              const named = !x.foe && !!x.name;
              // 分层的小镇：名字只在点中、鼠标停上、镜头跟着他时写（不压住人和家具）
              if (named && layered && selected !== x.cell && hover !== x.cell && follow !== x.cell) return null;
              if (named && z < 1 && selected !== x.cell && !x.beside) return null;
              return named ? (
                <text key={'n' + k} className={'sk-name' + (selected === x.cell ? ' on' : '')} x={cx} y={cy - 34}>
                  {x.name}
                </text>
              ) : (
                <text key={'n' + k} className="sk-badge" x={cx + 9} y={cy - 30}>
                  {k + 1}
                </text>
              );
            })}
            {talks?.map((c, i) => {
              const ga = sk.groups[c.a];
              if (!ga?.alive) return null;
              const gb = c.b !== undefined ? sk.groups[c.b] : undefined;
              const [ax, ay] = iso(ga.cell);
              const [bx, by] = gb?.alive ? iso(gb.cell) : [ax, ay];
              return (
                <g key={'t' + i} className="sk-talkfx" style={{ animationDelay: `${c.delay}ms` }}>
                  {gb?.alive && gb.cell !== ga.cell ? <line className="sk-talkline" x1={ax} y1={ay - 24} x2={bx} y2={by - 24} /> : null}
                  <Bubble x={ax} y={ay - 46} glyph={c.glyph} img={c.img} />
                  {gb?.alive && (c.replyImg || c.reply) ? <Bubble x={bx} y={by - 46} glyph={c.reply ?? ''} img={c.replyImg} /> : null}
                </g>
              );
            })}
            {fx?.map((f) => {
              const [tx, ty] = iso(f.cell);
              const land = f.kind === 'throw' ? THROW_MS : 0;
              const [fx0, fy0] = f.from !== undefined ? iso(f.from) : [tx, ty];
              return (
                <g key={'fx' + f.key} className="sk-fx">
                  {f.kind === 'throw' ? (
                    <g className="sk-throw" style={{ '--fx': `${fx0}px`, '--fy': `${fy0 - 18}px`, '--tx': `${tx}px`, '--ty': `${ty - 6}px`, animationDuration: `${THROW_MS}ms` } as React.CSSProperties}>
                      <g className="sk-arc" style={{ animationDuration: `${THROW_MS}ms` }}>
                        <BoardIcon id={f.icon ?? ''} x={0} y={0} size={18} />
                      </g>
                    </g>
                  ) : null}
                  <ellipse className="sk-ring" cx={tx} cy={ty} rx={SX * 0.9} ry={SY * 0.9} style={{ animationDelay: `${land}ms` }} />
                  {f.kind === 'burst' ? (
                    <g className="sk-talkfx">
                      <Bubble x={tx + 4} y={ty - 50} glyph="!" img={emote('fight')} />
                    </g>
                  ) : null}
                </g>
              );
            })}
            {floats?.map((f) => {
              const [cx, cy] = iso(f.cell);
              return (
                <text key={f.id} className={'sk-float ' + (f.tone ?? '')} x={cx} y={cy - 44}>
                  {f.text}
                </text>
              );
            })}
          </svg>
        </div>
      </div>
      {arrows.map((a) => (
        <button
          key={'a' + a.cell}
          type="button"
          className="sk-edge"
          style={{ left: a.x, top: a.y }}
          aria-label={t('errands.sk.look_there')}
          title={t('errands.sk.look_there')}
          onClick={() => look(a.cell)}
        >
          <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden style={{ transform: `rotate(${a.deg}deg)` }}>
            <path d="M3 4l9 4-9 4 2-4z" fill="currentColor" />
          </svg>
        </button>
      ))}
      <div className="map-zoom">
        <button type="button" onClick={() => zoomTo(stepZoom(zoomRef.current, 1))} disabled={zoom >= zoomLevels()[zoomLevels().length - 1]!} aria-label={t('board.zoom.in')} title={t('board.zoom.in')}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M2 6h10v2H2zM6 2h2v10H6z" fill="currentColor" /></svg>
        </button>
        <button type="button" onClick={() => zoomTo(stepZoom(zoomRef.current, -1))} disabled={zoom <= zoomLevels()[0]!} aria-label={t('board.zoom.out')} title={t('board.zoom.out')}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M2 6h10v2H2z" fill="currentColor" /></svg>
        </button>
        {waitKey ? (
          <button
            type="button"
            className="sk-wait"
            aria-label={waitKey.label}
            title={waitKey.label}
            onPointerDown={() => {
              const h = { fired: false, timer: 0 };
              h.timer = window.setTimeout(() => {
                h.fired = true;
                waitKey.hold();
              }, HOLD_MS);
              held.current = h;
            }}
            onPointerUp={() => {
              const h = held.current;
              held.current = null;
              if (!h) return;
              window.clearTimeout(h.timer);
              if (h.fired) waitKey.release();
              else waitKey.tap();
            }}
            onPointerLeave={() => {
              const h = held.current;
              held.current = null;
              if (!h) return;
              window.clearTimeout(h.timer);
              if (h.fired) waitKey.release();
            }}
          >
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
              <path d="M3 1h8v2H9v2l-1 2 1 2v2h2v2H3v-2h2V9l1-2-1-2V3H3z" fill="currentColor" />
            </svg>
          </button>
        ) : null}
      </div>
    </div>
  );
}

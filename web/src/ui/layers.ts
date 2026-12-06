// 浮层栈和通知区（docs/design-v2-ui.md 第十三节“界面地基”）。
//
// 浮层栈：凡是盖在地图上、能关掉的东西（地块选中、页面、规划、摆放、地块面板、栏上的弹层、
// 速览、章末弹窗、确认框、词条卡）打开时都登记到这一个栈里，谁后开谁在上：
//   - Escape 只关最上面一个（全页只有这一个 keydown 监听）；
//   - 弹层（kind 'popover'）：在它外面按下就关掉它，这一下不吞掉，照常落到下面点到的东西上
//     （点导航键就直接切过去）；没有透明全屏底。
//   - 对话框（'dialog'）有自己的遮罩，点遮罩关；底下的东西点不到是应该的。
//   - 面板（'panel'：选中的格子、页面、规划）只听 Escape，点外面不关。
//
// 通知区：横幅（解锁、招募……）和提示条（命令的结果）只走 `notify`，由 NoticeArea 一处摆放
// （Notices.tsx）；换局、收束、换图时 `clearNotices` 清掉上一轮的。
import { useEffect, useRef } from 'react';

export type LayerKind = 'panel' | 'popover' | 'dialog';

interface Entry {
  id: number;
  kind: LayerKind;
  close: () => void;
  /** 算“里面”的元素：在它们上面按下不关（弹层自己、打开它的键）。 */
  inside: () => (Element | null | undefined)[];
}

const stack: Entry[] = [];
let seq = 0;

/** 最上面一层（测试和巡检用）。 */
export function topLayer(): LayerKind | null {
  return stack[stack.length - 1]?.kind ?? null;
}

/** 收起栈里所有弹层（点坐标飞回地图时腾出视野）。 */
export function closePopovers() {
  for (let k = stack.length - 1; k >= 0; k--) {
    if (stack[k]?.kind === 'popover') stack[k]!.close();
  }
}

if (typeof window !== 'undefined') {
  window.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    const top = stack[stack.length - 1];
    if (!top) return;
    e.preventDefault();
    top.close();
  });
  // 按下（不是点完）就关：这一下的 click 照常落到下面的东西上。
  document.addEventListener(
    'pointerdown',
    (e) => {
      const top = stack[stack.length - 1];
      if (!top || top.kind !== 'popover') return;
      const target = e.target as Node | null;
      if (target && top.inside().some((el) => el && el.contains(target))) return;
      top.close();
    },
    true,
  );
}

/**
 * 登记一层：`open` 为真时在栈里（打开那一刻压到最上面），为假时出栈。`inside` 给弹层用：
 * 返回算作它里面的元素（它自己和打开它的键）。
 */
export function useLayer(open: boolean, kind: LayerKind, close: () => void, inside?: () => (Element | null | undefined)[]) {
  const closeRef = useRef(close);
  closeRef.current = close;
  const insideRef = useRef(inside);
  insideRef.current = inside;
  useEffect(() => {
    if (!open) return;
    const entry: Entry = { id: ++seq, kind, close: () => closeRef.current(), inside: () => insideRef.current?.() ?? [] };
    stack.push(entry);
    return () => {
      const k = stack.indexOf(entry);
      if (k >= 0) stack.splice(k, 1);
    };
  }, [open, kind]);
}

// ---------------------------------------------------------------------------- 通知

export type NoticeTone = 'unlock' | 'good' | 'info' | 'big' | 'ok' | 'error';

export interface Notice {
  id: number;
  /** 横幅（有图标、可带副标题，几秒后自己走）或提示条（一行字）。 */
  kind: 'banner' | 'toast';
  text: string;
  sub?: string;
  icon: string;
  tone: NoticeTone;
}

/** 各种通知停留多久（毫秒）。后面还有排着的，横幅短一点，一串解锁不至于等太久。 */
const STAY_MS = { banner: 3400, bannerQueued: 2200, toast: 2600, error: 4200 } as const;
/** 最多排几条：再多的旧横幅直接丢掉（一串解锁仍读得出是一串）。 */
const MAX_NOTICES = 5;

// 通知只有一个口（设计者 12-06 选 A）：顶栏下面那一条，一次只亮一条，按先后排队。
// 新目标、新提示（Shell.tsx 的 TaskFlash）也走这个口：它亮着时占住口子，横幅排在它后面；
// 横幅还排着或亮着时，它等横幅走完再亮。提示条（命令结果、出错）不排队：马上顶到最前面，
// 正亮着的目标提示提前收回目标键。
let notices: Notice[] = [];
const noticeSubs = new Set<() => void>();
const emitNotices = () => noticeSubs.forEach((f) => f());
/** 目标提示正占着口子。 */
let held = false;
/** 正在亮的那一条和它的计时。 */
let headId = 0;
let headTimer: number | undefined;
const preemptSubs = new Set<() => void>();

function stayOf(n: Notice): number {
  if (n.kind === 'toast') return n.tone === 'error' ? STAY_MS.error : STAY_MS.toast;
  return notices.length > 1 ? STAY_MS.bannerQueued : STAY_MS.banner;
}

/** 排头那一条开始计时（口子空着、它还没在计时的话）。 */
function advance() {
  const head = notices[0];
  if (!head || held || head.id === headId) return;
  headId = head.id;
  window.clearTimeout(headTimer);
  headTimer = window.setTimeout(() => {
    notices = notices.filter((x) => x.id !== head.id);
    headId = 0;
    emitNotices();
    advance();
  }, stayOf(head));
}

export function notify(n: Omit<Notice, 'id'>) {
  const id = ++seq;
  const it = { ...n, id };
  if (n.kind === 'toast') {
    // 提示条插到最前面，换掉正亮着的提示条；正亮着的横幅退回去排在它后面，重新计时
    const rest = notices.filter((x) => x.kind !== 'toast');
    notices = [it, ...rest].slice(0, MAX_NOTICES);
    headId = 0;
    if (held) preemptSubs.forEach((f) => f());
  } else {
    notices = [...notices, it];
    if (notices.length > MAX_NOTICES) notices = [notices[0]!, ...notices.slice(-(MAX_NOTICES - 1))];
  }
  emitNotices();
  advance();
}

/** 目标提示要不要占口子：占住时横幅排着不亮。`onPreempt`：提示条来了，目标提示该收了。 */
export function holdNoticeSlot(on: boolean) {
  if (held === on) return;
  held = on;
  notices = [...notices]; // 换个引用，订阅的人才看得到口子变了
  if (on) {
    window.clearTimeout(headTimer);
    headId = 0;
  }
  emitNotices();
  advance();
}
export function onNoticePreempt(f: () => void): () => void {
  preemptSubs.add(f);
  return () => preemptSubs.delete(f);
}
/** 口子现在亮着的那一条（目标提示占着时没有）。 */
export function shownNotice(list: Notice[]): Notice | null {
  return held ? null : (list[0] ?? null);
}

/** 换局、收束、换图：上一轮的通知不留到新画面上。 */
export function clearNotices() {
  if (!notices.length) return;
  notices = [];
  window.clearTimeout(headTimer);
  headId = 0;
  emitNotices();
}

export const noticeStore = {
  subscribe(f: () => void) {
    noticeSubs.add(f);
    return () => noticeSubs.delete(f);
  },
  get: () => notices,
};

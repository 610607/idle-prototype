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

/** 各种通知停留多久（毫秒）。 */
const STAY_MS = { banner: 3400, toast: 2600, error: 4200 } as const;
/** 同时最多几条：一串解锁仍读得出是一串。 */
const MAX_NOTICES = 3;

let notices: Notice[] = [];
const noticeSubs = new Set<() => void>();
const emitNotices = () => noticeSubs.forEach((f) => f());

export function notify(n: Omit<Notice, 'id'>) {
  const id = ++seq;
  notices = [...notices.filter((x) => !(x.kind === 'toast' && n.kind === 'toast')).slice(-(MAX_NOTICES - 1)), { ...n, id }];
  emitNotices();
  window.setTimeout(
    () => {
      if (!notices.some((x) => x.id === id)) return;
      notices = notices.filter((x) => x.id !== id);
      emitNotices();
    },
    n.kind === 'banner' ? STAY_MS.banner : n.tone === 'error' ? STAY_MS.error : STAY_MS.toast,
  );
}

/** 换局、收束、换图：上一轮的通知不留到新画面上。 */
export function clearNotices() {
  if (!notices.length) return;
  notices = [];
  emitNotices();
}

export const noticeStore = {
  subscribe(f: () => void) {
    noticeSubs.add(f);
    return () => noticeSubs.delete(f);
  },
  get: () => notices,
};

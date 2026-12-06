// 主操作的位置（docs/design-v2-ui.md 第十二节第 1 条、第十三节）：当前面板的主操作只在一处——底栏
// 右下的红色主按钮（ActionBar 的 .bar-go，标了 data-primary）。面板里的各块用 `usePrimary` 报上自己的
// 主操作（建造、升级、占领、出击、反击……）和它有多要紧；地块面板开着时，主按钮换成报上来的最要紧的
// 那一个：条件不够时变灰，按钮旁写明缺什么。面板内容再长，主操作不用滚动就点得到。
// 报上去的那一块自己不再画这个按钮（`usePrimary` 返回 true 时）；没轮上的照常画在面板里。
import { useEffect, useId, useRef, useSyncExternalStore } from 'react';
import type { Resources } from '../types';

export interface PrimaryAction {
  label: string;
  run: () => void;
  disabled?: boolean;
  /** 变灰时写明缺什么（引擎预演的原因）。 */
  why?: string;
  shortfall?: Resources;
}

/** 多要紧：同时有几块报上来时，数大的上底栏。 */
export const PRIMARY = { pick: 3, claim: 2, counter: 2, upgrade: 1, sortie: 1, sweep: 2 } as const;

interface Entry {
  id: string;
  rank: number;
  seq: number;
  /** 展示内容变了才通知底栏（run 每次渲染都是新函数，放在 ref 里）。 */
  key: string;
  action: { current: PrimaryAction };
}

let entries: Entry[] = [];
let seq = 0;
const subs = new Set<() => void>();
let top: Entry | null = null;
const emit = () => {
  top = entries.reduce<Entry | null>((a, e) => (!a || e.rank > a.rank || (e.rank === a.rank && e.seq < a.seq) ? e : a), null);
  subs.forEach((f) => f());
};
const subscribe = (f: () => void) => {
  subs.add(f);
  return () => subs.delete(f);
};
const keyOf = (a: PrimaryAction) => JSON.stringify([a.label, !!a.disabled, a.why, a.shortfall]);

/** 报上这一块的主操作（null：这会儿没有）。返回它是不是正在底栏上（是的话这一块别再画这个按钮）。 */
export function usePrimary(action: PrimaryAction | null, rank: number): boolean {
  const id = useId();
  const ref = useRef<PrimaryAction>(action ?? { label: '', run: () => undefined });
  if (action) ref.current = action;
  const key = action ? keyOf(action) : null;
  useEffect(() => {
    if (key === null) return;
    const e: Entry = { id, rank, seq: ++seq, key, action: ref };
    entries = [...entries, e];
    emit();
    return () => {
      entries = entries.filter((x) => x !== e);
      emit();
    };
  }, [id, rank, key]);
  const shown = useSyncExternalStore(subscribe, () => top?.id ?? null);
  return key !== null && shown === id;
}

/** 底栏用：现在该上主按钮的那个主操作。 */
export function usePrimaryShown(): PrimaryAction | null {
  const shown = useSyncExternalStore(subscribe, () => top);
  return shown ? { ...shown.action.current, run: () => shown.action.current.run() } : null;
}

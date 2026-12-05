import { useSyncExternalStore } from 'react';

// 地图工具键的位置（docs/design-v2-ui.md 十四）：顶栏第二行留一个空位，棋盘把地图工具画进去。
// 顶栏不在时（没有顶栏的页面），棋盘照旧自己画在右上角。
let slot: HTMLElement | null = null;
const subs = new Set<() => void>();
export function setToolsSlot(el: HTMLElement | null) {
  if (slot === el) return;
  slot = el;
  subs.forEach((f) => f());
}
export function useToolsSlot(): HTMLElement | null {
  return useSyncExternalStore(
    (f) => {
      subs.add(f);
      return () => subs.delete(f);
    },
    () => slot,
    () => null,
  );
}

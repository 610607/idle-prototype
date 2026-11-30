// Board geometry for the web. The size and the HQ come from the engine (`balance.json` `board`,
// `game.balance.board`); `Game.boot` hands them over before anything is drawn.
import type { BoardSize } from './types';

let size: BoardSize = { w: 0, h: 0, hq: [0, 0] };

/** Called once the engine is loaded. */
export function setBoard(b: BoardSize): void {
  size = b;
}

/** Board width and height in tiles, and the HQ's column and row. */
export function board(): BoardSize {
  return size;
}

/** Column and row of board index `i`. */
export function xy(i: number): [number, number] {
  return [i % size.w, Math.floor(i / size.w)];
}

/** Whether two board indices share an edge. */
export function adjacent(a: number, b: number): boolean {
  const [ax, ay] = xy(a);
  const [bx, by] = xy(b);
  return Math.abs(ax - bx) + Math.abs(ay - by) === 1;
}

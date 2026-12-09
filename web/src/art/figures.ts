// 人物图现算：按配方 id 要一张图，算好给一个能放进 <img> 和 SVG <image> 的地址。
// 同一张图只算一次；算的时候组件先显示占位，算好再换上。
import { useEffect, useState } from 'react';
import { recipes, type Recipe } from './data';
import type { Picture } from './artist';

const urls = new Map<string, string>();
const waiting = new Map<string, Promise<string>>();
let pending = 0;
const idlers: (() => void)[] = [];

// ---- 后台线程（最多两个；开不了就在主线程算） ----
type Reply = { n: number; w: number; h: number; rgba: Uint8ClampedArray<ArrayBuffer> } | { n: number; error: string };
let workers: Worker[] | null = null;
let turn = 0, seq = 0;
const calls = new Map<number, (r: Reply) => void>();
function pool() {
  if (workers) return workers;
  workers = [];
  try {
    const n = Math.max(1, Math.min(2, (navigator.hardwareConcurrency || 2) - 1));
    for (let i = 0; i < n; i++) {
      const w = new Worker(new URL('./figure.worker.ts', import.meta.url), { type: 'module' });
      w.onmessage = (e: MessageEvent<Reply>) => {
        calls.get(e.data.n)?.(e.data);
        calls.delete(e.data.n);
      };
      workers.push(w);
    }
  } catch {
    workers = [];
  }
  return workers;
}
async function compute(recipe: Recipe): Promise<Picture> {
  const ws = pool();
  if (!ws.length) return (await import('./artist')).draw(recipe);
  const n = ++seq;
  const reply = await new Promise<Reply>((res) => {
    calls.set(n, res);
    ws[turn++ % ws.length].postMessage({ n, recipe });
  });
  if ('error' in reply) throw new Error(reply.error);
  return reply;
}

async function toUrl(p: Picture) {
  const c = document.createElement('canvas');
  c.width = p.w;
  c.height = p.h;
  c.getContext('2d')!.putImageData(new ImageData(p.rgba, p.w, p.h), 0, 0);
  const blob = await new Promise<Blob | null>((res) => c.toBlob(res));
  return blob ? URL.createObjectURL(blob) : c.toDataURL();
}

/** 配方 id 后面带 `#角度` 的，是同一个人换个朝向（配方的 yaw 换成这个角度）。 */
function recipeOf(id: string): Recipe | undefined {
  const [base, yaw] = id.split('#');
  const r = recipes[base!];
  return r && yaw !== undefined ? ({ ...r, yaw: Number(yaw) } as Recipe) : r;
}

/** 要一张图（配方 id 见 art/recipes/；`id#角度` 是换个朝向）。已经算好就直接给地址。 */
export function figure(id: string): Promise<string> | string | undefined {
  const ready = urls.get(id);
  if (ready) return ready;
  const recipe = recipeOf(id);
  if (!recipe) return undefined;
  let p = waiting.get(id);
  if (!p) {
    pending++;
    p = compute(recipe)
      .then(toUrl)
      .then((u) => {
        urls.set(id, u);
        return u;
      })
      .finally(() => {
        waiting.delete(id);
        if (--pending === 0) idlers.splice(0).forEach((f) => f());
      });
    waiting.set(id, p);
  }
  return p;
}

/** 组件里用：算好前是 undefined。 */
export function useFigure(id: string | undefined) {
  const first = id ? figure(id) : undefined;
  const [url, setUrl] = useState(typeof first === 'string' ? first : undefined);
  useEffect(() => {
    if (!id) return setUrl(undefined);
    const f = figure(id);
    if (typeof f === 'string' || f === undefined) return setUrl(f);
    let live = true;
    setUrl(undefined);
    f.then((u) => live && setUrl(u)).catch((e) => console.error(`figure ${id} failed:`, e));
    return () => {
      live = false;
    };
  }, [id]);
  return url;
}

/** 等手上的图都算完（网页巡检截图前用）。 */
export function figuresIdle() {
  return pending === 0 ? Promise.resolve() : new Promise<void>((res) => idlers.push(res));
}
(window as unknown as { __figures: unknown }).__figures = { idle: figuresIdle };

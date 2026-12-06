// 出图：在后台线程里跑（figure.worker.ts），后台线程开不了时主线程也用它。
// 渲染器是 engine/artkit 编的 WebAssembly，和出图工具同一份代码，所以现算的图和 art/out/ 预出的图逐像素一样。
// 算过的图存进本机（IndexedDB）：键里带渲染器、色板、部件的指纹，任何一样变了旧图自动作废。
import init, { Artist } from './pkg/artkit.js';
import wasmUrl from './pkg/artkit_bg.wasm?url';
import { fnv, palette, partsJson, type Recipe } from './data';

export type Picture = { w: number; h: number; rgba: Uint8ClampedArray<ArrayBuffer> };

let ready: Promise<{ artist: Artist; version: string }> | null = null;
function start() {
  ready ??= (async () => {
    const bytes = new Uint8Array(await (await fetch(wasmUrl)).arrayBuffer());
    await init({ module_or_path: bytes });
    const version = [fnv(bytes), fnv(palette), fnv(partsJson)].map((h) => h.toString(36)).join('.');
    return { artist: new Artist(palette, partsJson), version };
  })();
  return ready;
}

// ---- 本机缓存 ----
const DB = 'idle-art', STORE = 'pictures';
let db: Promise<IDBDatabase | null> | null = null;
function open() {
  db ??= new Promise((res) => {
    try {
      const req = indexedDB.open(DB, 1);
      req.onupgradeneeded = () => req.result.createObjectStore(STORE);
      req.onsuccess = () => res(req.result);
      req.onerror = () => res(null);
    } catch {
      res(null);
    }
  });
  return db;
}
async function load(key: string): Promise<Picture | null> {
  const d = await open();
  if (!d) return null;
  return new Promise((res) => {
    try {
      const req = d.transaction(STORE).objectStore(STORE).get(key);
      req.onsuccess = () => res((req.result as Picture | undefined) ?? null);
      req.onerror = () => res(null);
    } catch {
      res(null);
    }
  });
}
async function save(key: string, pic: Picture) {
  const d = await open();
  if (!d) return;
  try {
    d.transaction(STORE, 'readwrite').objectStore(STORE).put(pic, key);
  } catch {
    // 存不下就算了，下次再算
  }
}

/** 出一张图：本机有就直接拿，没有就算了存起来。 */
export async function draw(recipe: Recipe): Promise<Picture> {
  const { artist, version } = await start();
  const json = JSON.stringify(recipe);
  const key = `${version}:${fnv(json).toString(36)}`;
  const hit = await load(key);
  if (hit) return hit;
  const out = artist.render(json);
  const view = new DataView(out.buffer, out.byteOffset);
  const w = view.getUint32(0, true), h = view.getUint32(4, true);
  const pic = { w, h, rgba: new Uint8ClampedArray(out.slice(8).buffer) };
  await save(key, pic);
  return pic;
}

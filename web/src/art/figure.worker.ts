// 后台线程：收到配方就出图，回传 RGBA。
import { draw } from './artist';
import type { Recipe } from './data';

self.onmessage = async (e: MessageEvent<{ n: number; recipe: Recipe }>) => {
  const { n, recipe } = e.data;
  try {
    const pic = await draw(recipe);
    const rgba = pic.rgba.slice();
    (self as unknown as Worker).postMessage({ n, w: pic.w, h: pic.h, rgba }, [rgba.buffer]);
  } catch (err) {
    (self as unknown as Worker).postMessage({ n, error: String(err) });
  }
};

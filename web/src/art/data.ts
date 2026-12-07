// 现算人物要的数据：色板、部件、配方，都是 art/ 下的原文件，打包时一起带上。
import palette from '../../../art/palette.txt?raw';
import portraits from '../../../art/recipes/portraits.json';
import details from '../../../art/recipes/member-details.json';
import busts from '../../../art/recipes/board-busts.json';
import figures from '../../../art/recipes/figures.json';

/** 并好默认值的配方（和 art/recipes/*.json 一个格式）。部件是名字，或摆放好的部件 `{p, at, s, yaw, slots}`（art/README.md）。 */
export type Recipe = { id: string; rig: string; parts: (string | { p: string } & Record<string, unknown>)[]; slots?: Record<string, string>; size?: number | number[] } & Record<string, unknown>;

// 现算的是胸像和棋子图，带人物、兽、球三套部件。键是“套/部件名”，和 engine/artkit 的 build_parts 一样。
const raw = import.meta.glob(['../../../art/parts/person/*.json', '../../../art/parts/doll/*.json', '../../../art/parts/beast/*.json', '../../../art/parts/orb/*.json'], { eager: true, import: 'default' }) as Record<string, unknown>;
const files = Object.fromEntries(Object.entries(raw).map(([path, v]) => [path.split('/').slice(-2).join('/').slice(0, -5), v]));
export const partsJson = JSON.stringify(files);
export { palette };

type Group = { defaults?: Partial<Recipe>; items: Recipe[] };
const merge = (g: Group) => g.items.map((r) => ({ ...g.defaults, ...r }) as Recipe);
/** 棋盘上的棋子图（小队、敌人）的配方 id。 */
export const bustIds = (busts as Group).items.map((r) => r.id);
/** 小地图上的全身小人（30×40）的配方 id。 */
export const figureIds = (figures as unknown as Group).items.map((r) => r.id);
export const recipes: Record<string, Recipe> = Object.fromEntries([...merge(portraits as Group), ...merge(details as Group), ...merge(busts as Group), ...merge(figures as unknown as Group)].map((r) => [r.id, r]));

/** 32 位 FNV-1a，给缓存键用。 */
export function fnv(s: string | Uint8Array, h = 0x811c9dc5) {
  if (typeof s === 'string') for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
  else for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s[i], 0x01000193) >>> 0;
  return h;
}

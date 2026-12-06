import { Icon } from '../icons';
import { useFigure } from '../art/figures';
import type { OpView } from '../types';

const recipes: Record<string, string> = {
  'vanguard': 'human-vanguard',
  'marksman': 'night-marksman',
  'medic': 'human-medic',
  'striker': 'crystal-striker',
  'occultist': 'echo-occultist',
  'technician': 'human-technician',
  'combat_sapper': 'human-sapper',
  'echo_body': 'echo-occultist',
  'old_postman': 'mist-postman',
  'mist_walker': 'mist-walker',
  'glass_gardener': 'glass-gardener',
  'fog_man': 'fog-man',
  'operator': 'operator'
};
// 胸像在网页里现算（web/src/art/figures.ts，配方在 art/recipes/portraits.json 和 member-details.json）。
// 在家穿便服；`out`（出门做任务，离开家园大地图）换职业服装，配方是同一个 id 加 `-out`（#292）。
export function Portrait({ op, size, out }: { op: OpView; size: 48 | 96; out?: boolean }) {
  return <ClassPortrait cls={op.class_ref?.id ?? op.class} icon={op.ref.icon} size={size} out={out} />;
}

/** 按职阶 id 画胸像（不在花名册上的人，比如出门做任务的，只知道职阶）。 */
export function ClassPortrait({ cls, icon, size, out }: { cls: string; icon?: string; size: 48 | 96; out?: boolean }) {
  const base = recipes[cls];
  const recipe = base && (out ? `${base}-out` : base);
  const url = useFigure(recipe && `${recipe}${size === 96 ? '-large' : ''}`);
  if (!recipe) return <Icon id={icon ?? ''} size={size} />;
  // 算好之前先占住位置，免得版面跳
  if (!url) return <span className="op-portrait op-portrait-wait" style={{ width: size, height: size }} />;
  return <img className="op-portrait" src={url} width={size} height={size} alt="" />;
}

/** 棋子图：在家便服，`out` 时职业服装。 */
export function squadBust(op: OpView | undefined, out = false) {
  return op ? classBust(op.class_ref?.id ?? op.class, out) : undefined;
}

/** 按职阶 id 取棋子图。 */
export function classBust(cls: string, out = false) {
  const recipe = recipes[cls];
  return recipe ? `squad-${recipe}${out ? '-out' : ''}` : undefined;
}

export function enemyBust(id: string) {
  return `foe-${id.replaceAll('_', '-')}`;
}

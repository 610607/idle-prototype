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
export function Portrait({ op, size }: { op: OpView; size: 48 | 96 }) {
  const recipe = recipes[op.class_ref?.id ?? op.class];
  const url = useFigure(recipe && `${recipe}${size === 96 ? '-large' : ''}`);
  if (!recipe) return <Icon id={op.ref.icon ?? ''} size={size} />;
  // 算好之前先占住位置，免得版面跳
  if (!url) return <span className="op-portrait op-portrait-wait" style={{ width: size, height: size }} />;
  return <img className="op-portrait" src={url} width={size} height={size} alt="" />;
}

export function squadBust(op: OpView | undefined) {
  const recipe = op && recipes[op.class_ref?.id ?? op.class];
  return recipe ? `squad-${recipe}` : undefined;
}

export function enemyBust(id: string) {
  return `foe-${id.replaceAll('_', '-')}`;
}

import { Icon } from '../icons';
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
const art = import.meta.glob('../../../art/out/portraits/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

export function Portrait({ op, size }: { op: OpView; size: 48 | 96 }) {
  const recipe = recipes[op.class_ref?.id ?? op.class];
  const url = recipe && art[`../../../art/out/portraits/${recipe}${size === 96 ? '-large' : ''}.png`];
  return url ? <img className="op-portrait" src={url} width={size} height={size} alt="" /> : <Icon id={op.ref.icon ?? ''} size={size} />;
}

export function squadBust(op: OpView | undefined) {
  const recipe = op && recipes[op.class_ref?.id ?? op.class];
  return recipe ? `squad-${recipe}` : undefined;
}

export function enemyBust(id: string) {
  return `foe-${id.replaceAll('_', '-')}`;
}

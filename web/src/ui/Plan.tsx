import type { SquadView } from '../types';

export function loopRoute(s: SquadView): number[] {
  return (s.once ? s.loop_route : s.route) ?? [];
}

export function loopAnchors(s: SquadView): number[] {
  return (s.once ? s.loop_anchors : s.anchors) ?? [];
}

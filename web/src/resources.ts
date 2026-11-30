// The resource table for the web (engine `content/resources.json`, `game.content.resources`):
// which resources there are, in what order, their icons and roles. `Game.boot` hands it over
// before anything is drawn; nothing in the web names a resource by its id.
import { has, t } from './i18n';
import type { ResourceDef, ResRole } from './types';

let defs: ResourceDef[] = [];

/** Called once the engine is loaded. */
export function setResources(d: ResourceDef[]): void {
  defs = d;
}

/** Every resource id, in table order (the order of `View.income` and other per-resource lists). */
export function resKeys(): string[] {
  return defs.map((d) => d.id);
}

/** The table line of `id`. */
export function resDef(id: string): ResourceDef | undefined {
  return defs.find((d) => d.id === id);
}

/** The resource's name (`common.res.<id>`, else the engine's name). */
export function resName(id: string): string {
  const key = `common.res.${id}`;
  return has(key) ? t(key) : (resDef(id)?.name ?? id);
}

/** The resource's icon id. */
export function resIcon(id: string): string {
  return resDef(id)?.icon ?? id;
}

/** The id of the resource that holds `role`. */
export function resWith(role: ResRole): string {
  return defs.find((d) => d.roles?.includes(role))?.id ?? '';
}

/** Where `id` sits in per-resource lists (`View.income`, `net_per_hour`). */
export function resIndex(id: string): number {
  return defs.findIndex((d) => d.id === id);
}

// 建筑镜头 (docs/design-v2-ui.md §七 5、§八; design-v2-city.md 第 2 层): the map read as buildings.
// Buildings sink into flat seals so the ground shows; the studs between neighbours say which help
// or hurt each other. What the lens is about (the city reactions in force) is on the bar under the
// map, as tag and reaction plates that open their cards — the board itself
// carries no words. Switched from the map's key column; planning a route (行军镜头) wins over it.
import { useSyncExternalStore } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { DefendRowView, Glossary, TileView, View } from '../types';
import { shows, useCtx } from './common';
import { DefendGives, ReactionChip, RefChip, Term, useGlossary } from './Term';
import { Button } from './kit';

// ---- the switch (this visit only: the map opens plain) ----

let on = false;
const subs = new Set<() => void>();
export function setDistrictLens(next: boolean) {
  on = next;
  subs.forEach((f) => f());
}
export function useDistrictLensOn(): boolean {
  return useSyncExternalStore(
    (f) => {
      subs.add(f);
      return () => subs.delete(f);
    },
    () => on,
  );
}

/** The lens has something to show: buildings can stand, and we hold ground. */
export function lensAvailable(view: View): boolean {
  return !!view.facilities && shows(view, 'build') && view.tiles.some((x) => x.owned && x.terrain !== 'hq');
}

/** The building lens is on and nothing else has the map (a building being placed). */
export function useDistrictLens(): boolean {
  const { view, placing } = useCtx();
  return useDistrictLensOn() && !placing && lensAvailable(view);
}

/** The border tiles the building on tile `t` enters for at the next surge there (the engine's
 *  `TileView.holds`, each tile once: a building over the cap, stopped, or next to a tile on alert
 *  is left out). The lens outlines them on the board while that building is picked. */
export function heldTiles(t: TileView | undefined): number[] {
  return [...new Set((t?.holds ?? []).map((h) => h.tile))];
}

/** City reactions in force on these tiles: each row once, counted by the places it holds (a pair
 *  of neighbours counts once, not once per side). */
export function cityRows(g: Glossary, tiles: number[]): { id: string; term: string; name: string; n: number }[] {
  const out = new Map<string, { id: string; term: string; name: string; places: Set<string> }>();
  for (const tile of tiles) {
    const info = g.tiles.find((x) => x.tile === tile);
    for (const r of info?.active ?? []) {
      const place = r.tile !== undefined ? `${Math.min(tile, r.tile)}:${Math.max(tile, r.tile)}` : `${tile}`;
      const e = out.get(r.id) ?? { id: r.id, term: r.term, name: r.name, places: new Set<string>() };
      e.places.add(place);
      out.set(r.id, e);
    }
  }
  return [...out.values()].map((e) => ({ id: e.id, term: e.term, name: e.name, n: e.places.size }));
}

/** The city reactions in force on these tiles, as plates. */
function RowsLine({ tiles }: { tiles: number[] }) {
  const g = useGlossary();
  const rows = cityRows(g, tiles);
  return (
    <div className="row wrap lens-chips">
      {rows.length ? rows.map((r) => <ReactionChip key={r.id} term={r.term} name={r.name} n={r.n} />) : <span className="tiny muted">{t('lens.no_rx')}</span>}
    </div>
  );
}

/** The building on the picked tile of ours: its plate, then what it brings when it enters a
 *  surge (守城时, each row once, as plates that open their cards). Which tiles it holds is drawn on
 *  the board, not written. */
function BuildingLine({ x }: { x: TileView }) {
  if (!x.usage_ref) return null;
  const rows: DefendRowView[] = [];
  for (const h of x.holds ?? []) if (!rows.some((r) => r.id === h.row.id)) rows.push(h.row);
  return (
    <div className="row wrap lens-chips lens-building">
      <RefChip r={x.usage_ref} />
      <Term id="at.defend">
        <span className="tiny muted">{t('lens.holds')}</span>
      </Term>
      {rows.length ? rows.map((r) => <DefendGives key={r.id} row={r} />) : <span className="tiny faint">{t('lens.holds_none')}</span>}
    </div>
  );
}

/** The bar under the map while the lens is on: the building on the tile picked (a tap on the map
 *  picks) and the reactions there, or those over all our ground. */
export function LensBar() {
  const { view, selectedTile, selectTile } = useCtx();
  const tile = selectedTile !== null ? view.tiles[selectedTile] : undefined;
  const picked = tile?.owned ? tile : undefined;
  const ours = view.tiles.filter((x) => x.owned).map((x) => x.i);
  return (
    <div className="plan-bar lens-bar" data-layer="bar" role="region" aria-label={t('lens.region')}>
      <div className="plan-head">
        <Icon id="tile-city" />
        <b className="grow ellipsis">{picked ? picked.ref.name : t('lens.title')}</b>
        {picked ? (
          <button className="bar-squad" onClick={() => selectTile(null)}>
            {t('lens.all')}
          </button>
        ) : null}
        <Button variant="ghost" small className="plan-cancel" onClick={() => setDistrictLens(false)}>
          {t('lens.close')}
        </Button>
      </div>
      <div className="plan-body">
        {picked ? <BuildingLine x={picked} /> : null}
        <RowsLine tiles={picked ? [picked.i] : ours} />
      </div>
    </div>
  );
}

// 街区镜头 (docs/design-v2-ui.md §七 5、§八; design-v2-city.md 第 2 层): the map read as districts.
// Buildings sink into flat seals so the ground and the seams show; each district keeps its paint
// and gets a line where it meets another; the studs on the seams say which neighbours help or
// hurt each other. What the lens is about (the district's 专精 and the city reactions in force)
// is on the bar under the map, as tag and reaction plates that open their cards — the board itself
// carries no words. Switched from the map's key column; planning a route (行军镜头) wins over it.
import { useSyncExternalStore } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { DefendRowView, DistrictView, Glossary, TileView, View } from '../types';
import { facilityDef, shows, useCtx } from './common';
import { cardRef, DefendGives, districtRef, ReactionChip, RefChip, TagChip, Term, TileLink, useGlossary } from './Term';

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

/** The lens has something to show: buildings can stand, and a district holds ground of ours. */
export function lensAvailable(view: View): boolean {
  return !!view.facilities && shows(view, 'build') && (view.districts ?? []).some((d) => d.owned > 0);
}

/** The district lens is on and nothing else has the map (a route being planned, a building being
 *  placed). */
export function useDistrictLens(): boolean {
  const { view, plan, placing } = useCtx();
  return useDistrictLensOn() && !plan && !placing && lensAvailable(view);
}

/** The border tiles the building on tile `t` enters for at the next surge there (the engine's
 *  `TileView.holds`, each tile once: a building over the cap, stopped, or next to a tile on alert
 *  is left out). The district lens outlines them on the board while that building is picked. */
export function heldTiles(t: TileView | undefined): number[] {
  return [...new Set((t?.holds ?? []).map((h) => h.tile))];
}

/** City reactions in force in a district: each row once, counted by the places it holds (a pair
 *  of neighbours counts once, not once per side). */
export function districtRows(g: Glossary, d: DistrictView): { id: string; term: string; name: string; n: number }[] {
  const out = new Map<string, { id: string; term: string; name: string; places: Set<string> }>();
  for (const tile of d.tiles) {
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

/** A district's paint as a small square (the same paint as its ground on the map). */
function Swatch({ d }: { d: DistrictView }) {
  const { game } = useCtx();
  const hex = game.content.district_colors[d.color]?.rgb ?? 'var(--hazard)';
  return <i className="lens-swatch" style={{ background: hex }} aria-hidden />;
}

/** One district: its 专精 (the category tags its buildings stack up, as plates with the count) and
 *  the city reactions in force there. */
function DistrictLine({ d }: { d: DistrictView }) {
  const g = useGlossary();
  const rows = districtRows(g, d);
  const spec = (d.specialty ?? []).filter((s) => s.count > 0);
  return (
    <div className="lens-line">
      <div className="row wrap lens-chips">
        {spec.length ? spec.map((s) => <TagChip key={s.id} r={s.ref} tag={s.id} n={s.count} />) : <span className="tiny muted">{t('lens.no_spec')}</span>}
      </div>
      <div className="row wrap lens-chips">
        {rows.length ? rows.map((r) => <ReactionChip key={r.id} term={r.term} name={r.name} n={r.n} />) : <span className="tiny muted">{t('lens.no_rx')}</span>}
      </div>
    </div>
  );
}

/** The building on the picked tile of ours: its plate, then what it brings when it enters a
 *  surge (守城时, each row once, as plates that open their cards). Which tiles it holds is drawn on
 *  the board, not written. */
function BuildingLine({ x }: { x: TileView }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const def = facilityDef(game, x.usage);
  if (!def) return null;
  const rows: DefendRowView[] = [];
  for (const h of x.holds ?? []) if (!rows.some((r) => r.id === h.row.id)) rows.push(h.row);
  const fRef = x.usage_ref ?? cardRef(g, `facility.${def.id}`, view);
  return (
    <div className="row wrap lens-chips lens-building">
      <RefChip r={fRef} />
      <Term id="at.defend">
        <span className="tiny muted">{t('lens.holds')}</span>
      </Term>
      {rows.length ? rows.map((r) => <DefendGives key={r.id} row={r} />) : <span className="tiny faint">{t('lens.holds_none')}</span>}
    </div>
  );
}

/** The bar under the map while the lens is on: the district of the tile picked (a tap on the map
 *  picks), or every district of ours to pick from. */
export function LensBar() {
  const { view, selectedTile, selectTile, open } = useCtx();
  const tile = selectedTile !== null ? view.tiles[selectedTile] : undefined;
  const d = tile?.district !== undefined ? view.districts.find((x) => x.id === tile.district) : undefined;
  const ours = view.districts.filter((x) => x.owned > 0);
  return (
    <div className="plan-bar lens-bar" data-layer="bar" data-self-term={d ? `district.${d.id}` : undefined} role="region" aria-label={t('lens.region')}>
      <div className="plan-head">
        {d ? <Swatch d={d} /> : <Icon id="tile-city" />}
        <b className="grow ellipsis">{d ? d.name : t('lens.title')}</b>
        {d ? <span className="plan-tag">{t(d.formal ? 'lens.formal' : 'lens.edge')}</span> : null}
        {d ? (
          <button className="bar-squad" onClick={() => selectTile(null)}>
            {t('lens.all')}
          </button>
        ) : null}
        <button className="btn small ghost plan-cancel" onClick={() => setDistrictLens(false)}>
          {t('lens.close')}
        </button>
      </div>
      <div className="plan-body">
        {d ? (
          <>
            {tile?.owned ? <BuildingLine x={tile} /> : null}
            <DistrictLine d={d} />
            <div className="row" style={{ justifyContent: 'flex-end' }}>
              <button className="btn small" onClick={() => open({ kind: 'district', district: d.id })}>
                {t('lens.open')}
              </button>
            </div>
          </>
        ) : ours.length ? (
          ours.map((x) => {
            const first = x.tiles.find((i) => view.tiles[i]?.owned) ?? x.tiles[0];
            return (
              <div key={x.id} className="lens-item">
                <div className="row wrap" style={{ gap: 6 }}>
                  <RefChip r={districtRef(view, x.id)} />
                  {first !== undefined ? <TileLink tile={first} /> : null}
                  {x.formal ? null : <span className="tiny muted">{t('lens.edge')}</span>}
                </div>
                <DistrictLine d={x} />
              </div>
            );
          })
        ) : null}
      </div>
    </div>
  );
}

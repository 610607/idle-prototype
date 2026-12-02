import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { Cost, Section, useCtx } from './common';
import { cardRef, CarryIO, DefendLine, RefChip, Said, tileRef, useGlossary } from './Term';

/** The buildings tab: what can be built (pick one, then tap its plot on the map) and what stands where. */
export function BuildPanel() {
  const { view, setPlacing, selectTile, setFocusTile, goMap } = useBuildCtx();
  const g = useGlossary();
  const options = (view.facilities ?? []).filter((f) => f.visible);
  const hidden = (view.facilities ?? []).length - options.length;
  const plots = view.tiles.filter((x) => x.owned && x.terrain === 'city');
  return (
    <>
      <Section title={t('build.kinds.title')} icon="housing" tone="good">
        <div className="list">
          {options.length ? (
            options.map((f) => (
              <div key={f.id} className="row build-row">
                <Icon id={f.icon} size={24} />
                <div className="grow">
                  <div className="row wrap" style={{ gap: 6 }}>
                    <RefChip r={f.ref ?? cardRef(g, `facility.${f.id}`, view)} />
                    {f.built ? <span className="faint small">{t('build.built', { n: f.built })}</span> : null}
                  </div>
                  <div className="small muted">
                    <Said text={f.desc} segs={f.desc_segs} />
                  </div>
                  <CarryIO id={'facility.' + f.id} />
                  <DefendLine rows={f.defend} label={t('tile.build.defend')} />
                  <Cost cost={f.cost} have={view.resources} />
                </div>
                <button className="btn primary small" disabled={!f.affordable || !plots.length} onClick={() => { setPlacing(f.id); goMap(); }}>
                  {t('build.place')}
                </button>
              </div>
            ))
          ) : (
            <div className="row faint">{t('build.kinds.none')}</div>
          )}
          {hidden > 0 ? <div className="row faint small">{t('tile.build.hidden', { n: hidden })}</div> : null}
        </div>
      </Section>
      <Section title={t('build.plots.title')} icon="map" hint={String(plots.length)}>
        <div className="list">
          {plots.length ? (
            plots.map((x) => {
              const fRef = x.usage_ref ?? (x.usage && x.usage !== 'housing' && x.usage !== 'none' ? cardRef(g, `facility.${x.usage}`, view) : undefined);
              return (
                <button key={x.i} className="row clickable" title={t('build.plots.show')} onClick={() => { selectTile(x.i); setFocusTile(x.i); goMap(); }}>
                  <RefChip r={x.ref ?? tileRef(view, x.i)} />
                  <span className="grow">
                    {fRef ? <RefChip r={fRef} /> : x.usage === 'housing' ? t('tile.build.housing') : t('tile.build.empty')}
                  </span>
                  <Icon id="chevron-right" className="faint" />
                </button>
              );
            })
          ) : (
            <div className="row faint">{t('build.plots.none')}</div>
          )}
        </div>
      </Section>
    </>
  );
}

function useBuildCtx() {
  const c = useCtx();
  return { ...c, goMap: c.toMap };
}

/** Shown in the dock while a facility waits for its plot. */
export function PlaceBanner() {
  const { view, placing, setPlacing } = useCtx();
  const g = useGlossary();
  if (placing?.startsWith('@')) {
    const from = view.tiles[Number(placing.slice(1))];
    const moved = (view.facilities ?? []).find((x) => x.id === from?.usage);
    const fRef = from?.usage_ref ?? (moved ? moved.ref ?? cardRef(g, `facility.${moved.id}`, view) : undefined);
    return (
      <div className="route-mode-banner" data-layer="bar">
        {moved ? <Icon id={moved.icon} size={24} /> : null}
        <div className="grow">
          {tn('build.moving', {
            name: fRef ? <RefChip r={fRef} /> : <b>{moved?.name ?? ''}</b>,
            tile: from ? <RefChip r={from.ref ?? tileRef(view, from.i)} /> : '',
          })}
        </div>
        <button className="btn small" onClick={() => setPlacing(null)}>
          {t('build.cancel')}
        </button>
      </div>
    );
  }
  const f = (view.facilities ?? []).find((x) => x.id === placing);
  if (!f) return null;
  const fRef = f.ref ?? cardRef(g, `facility.${f.id}`, view);
  return (
    <div className="route-mode-banner" data-layer="bar">
      <Icon id={f.icon} size={24} />
      <div className="grow">
        <div>{tn('build.placing', { name: fRef ? <RefChip r={fRef} /> : <b>{f.name}</b> })}</div>
        <Cost cost={f.cost} have={view.resources} />
      </div>
      <button className="btn small" onClick={() => setPlacing(null)}>
        {t('build.cancel')}
      </button>
    </div>
  );
}

import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { Cost, Section, useCtx } from './common';
import { CarryIO, DefendLine } from './Term';

/** The buildings tab: what can be built (pick one, then tap its plot on the map) and what stands where. */
export function BuildPanel() {
  const { view, setPlacing, selectTile, setFocusTile, goMap } = useBuildCtx();
  const options = (view.facilities ?? []).filter((f) => f.visible);
  const hidden = (view.facilities ?? []).length - options.length;
  const plots = view.tiles.filter((x) => x.owned && x.terrain === 'city');
  const usageName = (u: string) => (u === 'housing' ? t('tile.build.housing') : u === 'none' ? t('tile.build.empty') : (view.facilities ?? []).find((f) => f.id === u)?.name ?? u);
  return (
    <>
      <Section title={t('build.kinds.title')} icon="housing" tone="good">
        <div className="list">
          {options.length ? (
            options.map((f) => (
              <div key={f.id} className="row build-row">
                <Icon id={f.icon} size={24} />
                <div className="grow">
                  <div>
                    <b>{f.name}</b> {f.built ? <span className="faint small">{t('build.built', { n: f.built })}</span> : null}
                  </div>
                  <div className="small muted">{f.desc}</div>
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
            plots.map((x) => (
              <button key={x.i} className="row clickable" title={t('build.plots.show')} onClick={() => { selectTile(x.i); setFocusTile(x.i); goMap(); }}>
                <b className="num">{x.label}</b>
                <span className="grow">{usageName(x.usage)}</span>
                <Icon id="chevron-right" className="faint" />
              </button>
            ))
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
  if (placing?.startsWith('@')) {
    const from = view.tiles[Number(placing.slice(1))];
    const moved = (view.facilities ?? []).find((x) => x.id === from?.usage);
    return (
      <div className="route-mode-banner" data-layer="bar">
        {moved ? <Icon id={moved.icon} size={24} /> : null}
        <div className="grow">{tn('build.moving', { name: <b>{moved?.name ?? ''}</b>, tile: from?.label ?? '' })}</div>
        <button className="btn small" onClick={() => setPlacing(null)}>
          {t('build.cancel')}
        </button>
      </div>
    );
  }
  const f = (view.facilities ?? []).find((x) => x.id === placing);
  if (!f) return null;
  return (
    <div className="route-mode-banner" data-layer="bar">
      <Icon id={f.icon} size={24} />
      <div className="grow">
        <div>{tn('build.placing', { name: <b>{f.name}</b> })}</div>
        <Cost cost={f.cost} have={view.resources} />
      </div>
      <button className="btn small" onClick={() => setPlacing(null)}>
        {t('build.cancel')}
      </button>
    </div>
  );
}

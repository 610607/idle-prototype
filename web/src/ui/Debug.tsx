// Debug entries (docs/debug.md): the 调试局 badge, and a debug panel that builds scenes, runs debug
// commands, exports the game and fights sandbox battles. The panel shows in dev builds, or once
// the page was opened with `?debug`; a play test never sees it. Debug commands are not player
// commands: the engine marks the game as a debug game, and evaluation never scores it.
import { useMemo, useState, useSyncExternalStore } from 'react';
import { Game, type DebugAck } from '../engine/client';
import { t } from '../i18n';
import { Icon } from '../icons';
import { Section, useCtx } from './common';

// Whether the debug panel is open: shared by the two places its key shows (the map's right column on a
// phone, a key of its own elsewhere).
let panelShown = false;
const panelSubs = new Set<() => void>();
function setPanelShown(on: boolean) {
  panelShown = on;
  for (const f of panelSubs) f();
}
const usePanelShown = () =>
  useSyncExternalStore(
    (f) => (panelSubs.add(f), () => void panelSubs.delete(f)),
    () => panelShown,
  );

/** The key that opens the debug panel: a key of its own (`debug-fab`), or a round key in the top bar
 *  (`round`, icon only). */
export function DebugKey({ round }: { round?: boolean }) {
  const shown = usePanelShown();
  const panel = useMemo(() => Game.debugPanel(), []);
  if (!panel) return null;
  return round ? (
    <button className="pill round debug-pill" data-audit="debug" onClick={() => setPanelShown(!shown)} aria-expanded={shown} aria-label={t('dbg.open')} title={t('dbg.open')}>
      <Icon id="clock" size={16} />
    </button>
  ) : (
    <button className="btn small debug-fab" data-audit="debug" onClick={() => setPanelShown(!shown)} aria-expanded={shown}>
      <Icon id="clock" size={14} /> {t('dbg.open')}
    </button>
  );
}

export function DebugLayer() {
  const { view } = useCtx();
  const shown = usePanelShown();
  return (
    <>
      {view.debug ? (
        <div className="debug-badge" data-audit="debug" role="status" title={t('dbg.badge_title')}>
          <Icon id="warn" size={14} /> {t('dbg.badge')}
        </div>
      ) : null}
      <DebugKey />
      {shown ? <DebugPanel onClose={() => setPanelShown(false)} /> : null}
    </>
  );
}

/** "grey_hound, lamp_ghoul / rust_drone" → waves of enemy ids. */
function waves(text: string): string[][] {
  return text
    .split('/')
    .map((w) =>
      w
        .split(',')
        .map((x) => x.trim())
        .filter(Boolean),
    )
    .filter((w) => w.length);
}

function DebugPanel({ onClose }: { onClose: () => void }) {
  const { game, view, toast, open, selectedTile } = useCtx();
  const scenes = useMemo(() => Game.scenes(), []);
  const [scene, setScene] = useState(scenes[0] ?? '');
  const [sceneText, setSceneText] = useState('');
  const [cmdText, setCmdText] = useState('');
  const [out, setOut] = useState('');
  const [squad, setSquad] = useState<number | ''>(view.squads[0]?.id ?? '');
  const [foes, setFoes] = useState('');
  const [level, setLevel] = useState(1);
  const [fullHp, setFullHp] = useState(true);
  const active = view.phase === 'active';
  const tile = selectedTile !== null ? view.tiles[selectedTile] : undefined;

  const built = (err: string | null, name: string) => toast(err ?? t('dbg.scene.built', { name }), !!err);
  const fightTitle = t('dbg.fight.title');
  const send = (cmd: object): DebugAck => {
    const ack = game.debug(cmd);
    if (!ack.ok) toast(ack.error ?? t('app.cannot'), true);
    else if (ack.report) {
      const report = ack.report;
      open({ kind: 'report', title: fightTitle, load: () => report }, true);
      onClose();
    } else toast(t('dbg.cmd.done'));
    return ack;
  };

  return (
    <div className="debug-panel" data-audit="debug" data-layer="popover" role="dialog" aria-label={t('dbg.title')}>
      <div className="row debug-panel-head">
        <h2 className="grow">{t('dbg.title')}</h2>
        <button className="btn ghost small" onClick={onClose} aria-label={t('shell.sheet.close')}>
          <Icon id="close" size={16} />
        </button>
      </div>
      <div className="small faint">{t('dbg.note')}</div>

      <Section title={t('dbg.scene.title')} icon="map">
        <div className="row wrap">
          <select value={scene} onChange={(e) => setScene(e.target.value)} aria-label={t('dbg.scene.title')}>
            {scenes.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
          <button className="btn small primary" onClick={() => built(game.loadScene(scene), scene)} disabled={!scene}>
            {t('dbg.scene.build')}
          </button>
        </div>
        <textarea className="save" value={sceneText} onChange={(e) => setSceneText(e.target.value)} placeholder={t('dbg.scene.json_placeholder')} />
        <button className="btn small" onClick={() => built(game.loadScene(sceneText), '')} disabled={!sceneText.trim()}>
          {t('dbg.scene.build_json')}
        </button>
      </Section>

      {active ? (
        <Section title={t('dbg.cmd.title')} icon="clock">
          <div className="row wrap">
            <button className="btn small" onClick={() => send({ dbg: 'patch', patch: { resources: game.balance.storage_cap } })}>
              {t('dbg.cmd.fill')}
            </button>
            <button className="btn small" onClick={() => send({ dbg: 'research' })}>
              {t('dbg.cmd.research')}
            </button>
            <button className="btn small" onClick={() => send({ dbg: 'skip', hours: 1 })}>
              {t('dbg.cmd.skip_hour')}
            </button>
            <button className="btn small" onClick={() => send({ dbg: 'patch', patch: { reveal_all: true } })}>
              {t('dbg.cmd.reveal')}
            </button>
          </div>
          {tile ? (
            <div className="row wrap">
              <span className="small">{t('dbg.tile.label', { tile: tile.ref.name })}</span>
              <button className="btn small" onClick={() => send({ dbg: 'clear', tile: tile.i })}>
                {t('dbg.tile.clear')}
              </button>
              <button className="btn small" onClick={() => send({ dbg: 'claim', tile: tile.i })}>
                {t('dbg.tile.claim')}
              </button>
              <button className="btn small" onClick={() => send({ dbg: 'surge', tile: tile.i })}>
                {t('dbg.tile.surge')}
              </button>
              <button className="btn small" onClick={() => send({ dbg: 'fight', tile: tile.i, squad: squad === '' ? undefined : squad, full_hp: fullHp })}>
                {t('dbg.tile.fight')}
              </button>
            </div>
          ) : (
            <div className="small faint">{t('dbg.tile.none')}</div>
          )}
          <textarea className="save" value={cmdText} onChange={(e) => setCmdText(e.target.value)} placeholder={t('dbg.cmd.placeholder')} />
          <button
            className="btn small"
            disabled={!cmdText.trim()}
            onClick={() => {
              let cmd: object;
              try {
                cmd = JSON.parse(cmdText) as object;
              } catch (e) {
                toast(t('dbg.cmd.bad_json', { err: String(e) }), true);
                return;
              }
              send(cmd);
            }}
          >
            {t('dbg.cmd.run')}
          </button>
        </Section>
      ) : null}

      {active ? (
        <Section title={t('dbg.fight.section')} icon="report">
          <div className="row wrap">
            <select value={squad} onChange={(e) => setSquad(e.target.value === '' ? '' : Number(e.target.value))} aria-label={t('dbg.fight.squad')}>
              {view.squads.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.ref.name}
                </option>
              ))}
            </select>
            <label className="small">
              {t('dbg.fight.level')}{' '}
              <input type="number" min={1} value={level} onChange={(e) => setLevel(Math.max(1, Number(e.target.value) || 1))} style={{ width: 56 }} />
            </label>
            <label className="switch small">
              <input type="checkbox" checked={fullHp} onChange={(e) => setFullHp(e.target.checked)} />
              {t('dbg.fight.full_hp')}
            </label>
          </div>
          <input className="debug-input" value={foes} onChange={(e) => setFoes(e.target.value)} placeholder={t('dbg.fight.foes_placeholder')} aria-label={t('dbg.fight.foes')} />
          <button
            className="btn small primary"
            disabled={!waves(foes).length}
            onClick={() => send({ dbg: 'fight', squad: squad === '' ? undefined : squad, enemies: waves(foes), level, full_hp: fullHp })}
          >
            {t('dbg.fight.run')}
          </button>
        </Section>
      ) : null}

      <Section title={t('dbg.export.title')} icon="report">
        <div className="row wrap">
          <button className="btn small" onClick={() => setOut(game.exportScene())} disabled={!active}>
            {t('dbg.export.scene')}
          </button>
          <button className="btn small" onClick={() => setOut(game.exportSave())}>
            {t('dbg.export.save')}
          </button>
          <button
            className="btn small ghost"
            onClick={() => {
              Game.setDebugPanel(false);
              toast(t('dbg.hidden'));
              onClose();
            }}
          >
            {t('dbg.hide')}
          </button>
        </div>
        {out ? <textarea className="save" readOnly value={out} /> : null}
      </Section>
    </div>
  );
}

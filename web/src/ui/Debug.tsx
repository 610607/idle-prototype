// Debug entries (docs/debug.md): the 调试局 badge, and a debug panel that builds scenes, runs debug
// commands and exports the game. The panel shows in dev builds, or once
// the page was opened with `?debug`; a play test never sees it. Debug commands are not player
// commands: the engine marks the game as a debug game, and evaluation never scores it.
import { useMemo, useState } from 'react';
import { Game, type DebugAck } from '../engine/client';
import { t } from '../i18n';
import { Icon } from '../icons';
import { Section, useCtx } from './common';

export function DebugLayer() {
  const { view } = useCtx();
  const [shown, setShown] = useState(false);
  const panel = useMemo(() => Game.debugPanel(), []);
  return (
    <>
      {view.debug ? (
        <div className="debug-badge" role="status" title={t('dbg.badge_title')}>
          <Icon id="warn" size={14} /> {t('dbg.badge')}
        </div>
      ) : null}
      {panel ? (
        <button className="btn small debug-fab" onClick={() => setShown((s) => !s)} aria-expanded={shown}>
          <Icon id="clock" size={14} /> {t('dbg.open')}
        </button>
      ) : null}
      {shown ? <DebugPanel onClose={() => setShown(false)} /> : null}
    </>
  );
}

function DebugPanel({ onClose }: { onClose: () => void }) {
  const { game, view, toast, open, selectedTile } = useCtx();
  const scenes = useMemo(() => Game.scenes(), []);
  const [scene, setScene] = useState(scenes[0] ?? '');
  const [sceneText, setSceneText] = useState('');
  const [cmdText, setCmdText] = useState('');
  const [out, setOut] = useState('');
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
    <div className="debug-panel" role="dialog" aria-label={t('dbg.title')}>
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
              <span className="small">{t('dbg.tile.label', { tile: tile.label })}</span>
              <button className="btn small" onClick={() => send({ dbg: 'clear', tile: tile.i })}>
                {t('dbg.tile.clear')}
              </button>
              <button className="btn small" onClick={() => send({ dbg: 'claim', tile: tile.i })}>
                {t('dbg.tile.claim')}
              </button>
              <button className="btn small" onClick={() => send({ dbg: 'surge', tile: tile.i })}>
                {t('dbg.tile.surge')}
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

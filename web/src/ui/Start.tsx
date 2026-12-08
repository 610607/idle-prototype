import { t } from '../i18n';
import { Icon } from '../icons';
import { Game } from '../engine/client';
import { Button, Card } from './kit';

/** No game yet (first visit, or after 重新开始): start on the world map.
 *  Everything stays in the page; nothing depends on the address (static hosts drop query strings). */
export function StartScreen({ error, onStart }: { error: string | null; onStart: (map: string | null) => void }) {
  return (
    <div className="app">
      <header className="topbar">
        <span className="brand">
          <h1>{t('app.brand.name')}</h1>
        </span>
      </header>
      <div className="work-body">
        <div className="pane start">
          <div>
            <h2 style={{ fontSize: 26 }}>{t('start.title')}</h2>
            <p className="muted">{t('start.intro')}</p>
          </div>
          {error ? <Card striped tone="bad" className="small">{t('start.load_error', { err: error })}</Card> : null}
          <div className="start-choices">
            <Card className="rivet stack start-choice">
              <div className="row" style={{ gap: 8 }}>
                <Icon id="tile-hq" size={32} />
                <h3 className="grow" style={{ fontSize: 20 }}>
                  {t('start.home.name')}
                </h3>
              </div>
              <p className="small">{t('start.home.desc')}</p>
              <p className="small muted">{t('start.home.then')}</p>
              <Button variant="primary" autoFocus onClick={() => onStart(Game.homeMap())}>
                {t('start.home.go')}
              </Button>
            </Card>
          </div>
        </div>
      </div>
    </div>
  );
}

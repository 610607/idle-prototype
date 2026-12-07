// 部件预览页（`?kit`）：把 kit/ 里的每个部件和它的几种状态摆出来，纸面、石面各一份。
// 不连引擎，只看样子。加了新部件或新状态，在这里也摆一份。
import { useState, type ReactNode } from 'react';
import { t } from '../../i18n';
import {
  ActionBar,
  Badge,
  Bar,
  Button,
  Card,
  Chip,
  Dialog,
  Empty,
  HpShieldBar,
  ListButton,
  ListRow,
  MoreSheet,
  NavBar,
  PrimaryKey,
  RoundKey,
  Section,
  Segmented,
  Stepper,
  Tabs,
} from '.';
import { Icon } from '../../icons';

function Demo({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="kit-demo">
      <h3 className="kit-demo-title">{title}</h3>
      <div className="kit-demo-body">{children}</div>
    </div>
  );
}

function Buttons() {
  return (
    <div className="row wrap">
      <Button>{t('kit.demo.normal')}</Button>
      <Button variant="primary">{t('kit.demo.primary')}</Button>
      <Button variant="ghost">{t('kit.demo.ghost')}</Button>
      <Button variant="danger">{t('kit.demo.danger')}</Button>
      <Button variant="selected">{t('kit.demo.selected')}</Button>
      <Button disabled>{t('kit.demo.off')}</Button>
      <Button small icon="plus">
        {t('kit.demo.small')}
      </Button>
      <Button small variant="primary">
        {t('kit.demo.small')}
      </Button>
      <Button variant="break">{t('kit.demo.break')}</Button>
    </div>
  );
}

function Primary() {
  const [more, setMore] = useState(false);
  return (
    <div className="dock-play kit-dock">
      {more ? (
        <MoreSheet>
          <div className="kit-sheet">{t('kit.demo.sheet')}</div>
        </MoreSheet>
      ) : null}
      <ActionBar
        title={t('kit.demo.bar_title')}
        sub={t('kit.demo.bar_sub')}
        tone="good"
        more={{ open: more, label: t('kit.demo.more'), onToggle: () => setMore((m) => !m) }}
        keys={
          <>
            <PrimaryKey alt>{t('kit.demo.plan')}</PrimaryKey>
            <PrimaryKey>{t('kit.demo.go')}</PrimaryKey>
          </>
        }
      />
      <ActionBar title={t('kit.demo.bar_title')} sub={t('kit.demo.bar_warn')} tone="warn" keys={<PrimaryKey disabled>{t('kit.demo.go')}</PrimaryKey>} />
    </div>
  );
}

function Tags() {
  return (
    <div className="row wrap">
      <Chip>{t('kit.demo.plain')}</Chip>
      <Chip tone="good">{t('kit.demo.good')}</Chip>
      <Chip tone="warn">{t('kit.demo.warn')}</Chip>
      <Chip tone="bad">{t('kit.demo.bad')}</Chip>
      <Chip tiny>{t('kit.demo.plain')}</Chip>
      <Badge>3</Badge>
      <Badge tone="ink">12</Badge>
      <Badge tone="hazard">5</Badge>
      <RoundKey aria-label={t('kit.demo.more')}>
        <Icon id="plus" size={16} />
      </RoundKey>
    </div>
  );
}

function Cards() {
  return (
    <div className="stack">
      <Card>
        <b>{t('kit.demo.card_title')}</b>
        <div className="small muted">{t('kit.demo.card_body')}</div>
      </Card>
      <Card flat>{t('kit.demo.card_body')}</Card>
      <Card tone="good" striped>
        {t('kit.demo.card_good')}
      </Card>
      <Card tone="bad" striped>
        {t('kit.demo.card_bad')}
      </Card>
      <Card unseen>{t('kit.demo.card_unseen')}</Card>
    </div>
  );
}

function List() {
  const [pick, setPick] = useState(1);
  return (
    <div>
      {[1, 2, 3].map((n) => (
        <ListButton key={n} selected={pick === n} onClick={() => setPick(n)}>
          <Icon id="candidate" size={16} />
          <div className="grow">
            <div>{t('kit.demo.row_name', { n })}</div>
            <div className="small muted">{t('kit.demo.row_sub', { hp: 30 - n * 5 })}</div>
          </div>
          <Chip tone={n === 3 ? 'bad' : 'good'}>{n === 3 ? t('kit.demo.bad') : t('kit.demo.good')}</Chip>
        </ListButton>
      ))}
      <ListRow small>
        <div className="grow">{t('kit.demo.row_name', { n: 4 })}</div>
        <Button small>{t('kit.demo.row_act')}</Button>
      </ListRow>
      <Empty>{t('kit.demo.empty')}</Empty>
    </div>
  );
}

function TabsDemo() {
  const [tab, setTab] = useState<'squad' | 'all' | 'recruit'>('squad');
  const [seg, setSeg] = useState<'all' | 'home' | 'out'>('all');
  return (
    <div className="stack">
      <Tabs
        items={[
          { id: 'squad', name: t('kit.demo.tab_squad') },
          { id: 'all', name: t('kit.demo.tab_all') },
          { id: 'recruit', name: t('kit.demo.tab_recruit'), badge: <Badge>2</Badge> },
        ]}
        current={tab}
        onPick={setTab}
      />
      <div>
        <Segmented
        items={[
          { id: 'all', name: t('kit.demo.seg_all') },
          { id: 'home', name: t('kit.demo.seg_home') },
          { id: 'out', name: t('kit.demo.seg_out') },
        ]}
        current={seg}
        onPick={setSeg}
        />
      </div>
    </div>
  );
}

function Bars() {
  const [n, setN] = useState(2);
  return (
    <div className="stack">
      <Bar value={7} max={10} tone="good" />
      <Bar value={4} max={10} tone="warn" />
      <Bar value={2} max={10} tone="bad" />
      <HpShieldBar hp={6} max={10} shield={3} tone="good" />
      <div>
        <Stepper onLess={() => setN(n - 1)} onMore={() => setN(n + 1)} lessOff={n <= 0} moreOff={n >= 5} lessLabel={t('kit.demo.less')} moreLabel={t('kit.demo.more_n')}>
          {t('kit.demo.count', { n })}
        </Stepper>
      </div>
    </div>
  );
}

function DialogDemo() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>{t('kit.demo.open_dialog')}</Button>
      {open ? (
        <Dialog
          title={t('kit.demo.dialog_title')}
          onClose={() => setOpen(false)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setOpen(false)}>
                {t('kit.demo.cancel')}
              </Button>
              <Button variant="primary" onClick={() => setOpen(false)}>
                {t('kit.demo.ok')}
              </Button>
            </>
          }
        >
          {t('kit.demo.dialog_body')}
        </Dialog>
      ) : null}
    </>
  );
}

function Nav() {
  const [cur, setCur] = useState<'map' | 'team' | 'build' | 'bag'>('map');
  return (
    <NavBar
      label={t('kit.demo.nav')}
      current={cur}
      onGo={setCur}
      items={[
        { id: 'map', name: t('kit.demo.nav_map'), icon: 'map' },
        { id: 'team', name: t('kit.demo.nav_team'), icon: 'hire', badge: <Badge>1</Badge> },
        { id: 'build', name: t('kit.demo.nav_build'), icon: 'fac-workshop' },
        { id: 'bag', name: t('kit.demo.nav_bag'), icon: 'equip' },
      ]}
    />
  );
}

/** 每个部件摆在它在游戏里实际出现的那种底上：纸面是面板和卡片里，石面是地图上和栏里。 */
const PAPER: [string, () => ReactNode][] = [
  ['kit.sec.button', () => <Buttons />],
  ['kit.sec.tag', () => <Tags />],
  ['kit.sec.card', () => <Cards />],
  ['kit.sec.list', () => <List />],
  ['kit.sec.tabs', () => <TabsDemo />],
  ['kit.sec.bar', () => <Bars />],
  ['kit.sec.dialog', () => <DialogDemo />],
  [
    'kit.sec.section',
    () => (
      <Section title={t('kit.sec.section')} icon="map" hint={t('kit.demo.section_hint')} tone="hazard">
        {t('kit.demo.section_body')}
      </Section>
    ),
  ],
];
const STONE: [string, () => ReactNode][] = [
  ['kit.sec.primary', () => <Primary />],
  ['kit.sec.nav', () => <Nav />],
  ['kit.sec.tag', () => <Tags />],
  ['kit.sec.bar', () => <Bars />],
];

function Column({ title, demos, className }: { title: string; demos: [string, () => ReactNode][]; className: string }) {
  return (
    <div className={'kit-col ' + className}>
      <h2>{title}</h2>
      {demos.map(([k, f]) => (
        <Demo key={k} title={t(k as Parameters<typeof t>[0])}>
          {f()}
        </Demo>
      ))}
    </div>
  );
}

export function KitGallery() {
  return (
    <div className="kit-gallery">
      <h1>{t('kit.title')}</h1>
      <p className="small">{t('kit.intro')}</p>
      <div className="kit-cols">
        <Column title={t('kit.surface.paper')} demos={PAPER} className="work" />
        <Column title={t('kit.surface.stone')} demos={STONE} className="kit-stone" />
      </div>
    </div>
  );
}

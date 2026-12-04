//! 一个实体实际带着什么、各自从哪来（docs/design-v2-tag-flow.md 第 5 节，实现规格第 3 步）。
//!
//! 东西放在容器里，容器挂在另一个东西上，顺着往上是一条链（装备 → 宿主 → 小队 → 组织）。
//! 定义上的“给出”（`defs::Give`）说一样东西往哪传；这里按链现算，不存：
//!
//! - 向上几层：从下面的来源收，离来源几步就算几步，路过的每一层都得到；
//! - 向下几层：从上面的来源收（来源可以从它往上 `from` 层的那一个往下传），可限槽的种类、
//!   限带某类别标签、限能上场出战的；
//! - 同层：同一个容器里的其他来源，可限挨着站、同一列（队列里）。
//!
//! 规矩：只从来源数距离，收到的不再转传（只读来源**定义上**的给出）；同一条被动几处给来只算
//! 一次；准入（容器收不收它）只看自己的和从下面传上来的（[`admitted`]），不看从上面、旁边传来
//! 的。空间上的和给对手的还没有执行（第 6 步、第 3e 步）。
//!
//! 链怎么走是规则层的通用代码（`rules::place::up`、`down`）；某个实体名下有哪些容器是这个游戏
//! 的事（[`held`]）。

use crate::data::content;
use crate::data::defs::{EntityDef, Gift, PeerPick, SlotKind, Toward};
use crate::kernel::entity::{ContainerId, EntityId, Store};
use crate::mech::query::{role, row_column, touching, FACTION, LAND, MAP, SHELF, SQUADS};
use crate::mech::state::State;
use crate::rules::place::{down, up};
use std::sync::OnceLock;

/// 一样收到的东西、它的来源（给出它的那个实体）和从哪个方向来。
#[derive(Clone, Debug, PartialEq)]
pub struct Carried<'a> {
    pub gift: &'a Gift,
    pub from: EntityId,
    pub dir: Dir,
}

/// 从哪个方向传来。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Dir {
    /// 从下面（装在它身上的）向上传来。
    Below,
    /// 从上面（它所在的容器链上）向下传来。
    Above,
    /// 同一个容器里的旁边给的。
    Beside,
    /// 给对面的：这场战斗的对手（每个敌人）。
    Foes,
}

/// 实体 `id` 名下有哪些容器（往下走的时候用）：组织的学说栏、领地（街区）、小队和地图（不在街区
/// 里的格子），街区的格子，小队的队列，格子的建筑槽和驻守槽，队员的装备槽。
pub fn held(store: &Store<State>, id: EntityId) -> Vec<ContainerId> {
    let mut v = Vec::new();
    if id == FACTION {
        v.extend([SHELF, LAND, SQUADS, MAP]);
    }
    let Some(e) = store.get(id) else {
        return v;
    };
    if let Some(d) = &e.state.district {
        v.push(d.zone);
    }
    if let Some(t) = &e.state.ground {
        v.extend([t.site, t.guard]);
    }
    if let Some(s) = &e.state.squad {
        v.push(s.lineup);
    }
    v.extend(e.state.gear);
    v
}

/// 一个容器是哪种槽（只有声明过的槽有：装备槽）。
fn slot_kind(store: &Store<State>, c: ContainerId) -> Option<SlotKind> {
    (store.container(c)?.role == role::GEAR).then_some(SlotKind::Gear)
}

fn def_of(store: &Store<State>, id: EntityId) -> Option<&'static EntityDef> {
    content().def(&store.get(id)?.def)
}

/// 内容里的给出能传多远（每次现算时只走这么远）：向上最多几步，向下的来源最多从往上几层起，
/// 有没有同层的、有没有向上给类别标签的。
struct Reach {
    up: Option<u8>,
    down_from: Option<u8>,
    peers: bool,
    up_cats: bool,
}

fn reach() -> &'static Reach {
    static R: OnceLock<Reach> = OnceLock::new();
    R.get_or_init(|| {
        let mut r = Reach {
            up: None,
            down_from: None,
            peers: false,
            up_cats: false,
        };
        for g in content().defs.values().flat_map(|d| &d.gives) {
            match &g.to {
                Toward::Up(n) => {
                    let n = match n {
                        crate::data::defs::Reach::Steps(k) => *k,
                        crate::data::defs::Reach::End(_) => u8::MAX,
                    };
                    r.up = Some(r.up.unwrap_or(0).max(n));
                    r.up_cats |= matches!(g.give, Gift::Cat(_));
                }
                Toward::Down(d) => r.down_from = Some(r.down_from.unwrap_or(0).max(d.from)),
                Toward::Peers(_) => r.peers = true,
                Toward::Space(_) | Toward::Foes(_) | Toward::Side(_) => {}
            }
        }
        r
    })
}

fn steps(n: u8) -> Option<u8> {
    (n != u8::MAX).then_some(n)
}

/// 一条链往下的轻量描述：一个定义，和它名下容器里装着的（各自再往下），不带整张实体表
/// （实现规格第 10 节）。局面里的东西由 [`Rig::of`] 从实体表抄出来；“假如槽里是这些”的试装、
/// 测价、候选人卡片直接写（[`Rig::items`]）。往上给的东西够不够得着，两条路都由 [`gifts_up`]
/// 按同一条规矩算。
#[derive(Clone, Debug)]
pub struct Rig<'a> {
    pub def: &'a str,
    /// The entity it is, when it is one (a what-if has none).
    pub id: Option<EntityId>,
    /// What is in its containers, container by container, each in order.
    pub below: Vec<Rig<'a>>,
}

impl<'a> Rig<'a> {
    /// Something of definition `def`, nothing in its slots.
    pub fn plain(def: &'a str) -> Rig<'a> {
        Rig {
            def,
            id: None,
            below: vec![],
        }
    }

    /// Things of definitions `items` sitting in a slot each (a what-if).
    pub fn items(items: impl IntoIterator<Item = &'a str>) -> Vec<Rig<'a>> {
        items.into_iter().map(Rig::plain).collect()
    }

    /// Entity `id` as it is in the table, with what is below it at most `n` levels down
    /// (`None`: all the way).
    pub fn of(store: &'a Store<State>, id: EntityId, n: Option<u8>) -> Rig<'a> {
        let def = store.get(id).map_or("", |e| e.def.as_str());
        let below = match n {
            Some(0) => vec![],
            _ => held(store, id)
                .into_iter()
                .flat_map(|c| store.within(c).map(|(_, x)| x).collect::<Vec<_>>())
                .map(|x| Rig::of(store, x, n.map(|k| k - 1)))
                .collect(),
        };
        Rig {
            def,
            id: Some(id),
            below,
        }
    }
}

/// Everything in `below` (things one level down) and under them, nearest first, each with how many
/// steps down it is (1 for `below` itself); the same level container by container, in order.
pub fn levels<'r, 'a>(below: &'r [Rig<'a>]) -> Vec<(&'r Rig<'a>, u8)> {
    let mut out = Vec::new();
    let mut level: Vec<&Rig> = below.iter().collect();
    let mut d = 1u8;
    while !level.is_empty() {
        out.extend(level.iter().map(|r| (*r, d)));
        level = level.iter().flat_map(|r| r.below.iter()).collect();
        d = d.saturating_add(1);
    }
    out
}

/// What reaches whoever has `below` under it from below: what each thing there gives “up” far
/// enough to get there, nearest first, with the thing that gives it.
pub fn gifts_up<'r, 'a>(below: &'r [Rig<'a>]) -> Vec<(&'r Rig<'a>, &'static Gift)> {
    let mut out = Vec::new();
    for (src, d) in levels(below) {
        let Some(def) = content().def(src.def) else {
            continue;
        };
        for g in &def.gives {
            if matches!(&g.to, Toward::Up(r) if r.covers(d)) {
                out.push((src, &g.give));
            }
        }
    }
    out
}

/// The passives among [`gifts_up`], with the definition each comes from.
pub fn passives_up<'r, 'a>(
    below: &'r [Rig<'a>],
) -> impl Iterator<Item = (&'a str, &'static crate::data::sentence::Sentence)> + 'r {
    gifts_up(below).into_iter().filter_map(|(r, g)| match g {
        Gift::Passive(s) => Some((r.def, s)),
        _ => None,
    })
}

/// 从下面传上来的：`id` 下面的来源定义上“向上”给、够得着 `id` 的。先近后远。
fn from_below(store: &Store<State>, id: EntityId, out: &mut Vec<Carried<'static>>) {
    let Some(n) = reach().up else {
        return;
    };
    let rig = Rig::of(store, id, steps(n));
    for (src, gift) in gifts_up(&rig.below) {
        if let Some(from) = src.id {
            out.push(Carried {
                gift,
                from,
                dir: Dir::Below,
            });
        }
    }
}

/// 从上面传下来的：`id` 往上第 `d` 层的那一个，是某个来源“向下”的起点（来源自己，或来源往上
/// `from` 层），`d` 在范围里，限定也对得上。先近后远。
fn from_above(store: &Store<State>, id: EntityId, out: &mut Vec<Carried<'static>>) {
    let at = store.get(id).and_then(|e| e.at).map(|p| p.container);
    let field = at.is_some_and(|c| on_field(store, c));
    above(store, Some(id), def_of(store, id), at, field, out);
}

/// Whether something in container `c` stands on the field when it fights: anywhere but a tile's
/// building slots and the depot, where what can fight only supports (`report::Deploy`).
fn on_field(store: &Store<State>, c: ContainerId) -> bool {
    store
        .container(c)
        .is_none_or(|c| !matches!(c.role, role::SITE | role::DEPOT))
}

/// [`from_above`] for something of definition `me` standing in container `at` (`id`: the entity,
/// when it is one; a source never gives to itself), on the field or only supporting (`field`).
fn above(
    store: &Store<State>,
    id: Option<EntityId>,
    me: Option<&EntityDef>,
    at: Option<ContainerId>,
    field: bool,
    out: &mut Vec<Carried<'static>>,
) {
    let Some(max_from) = reach().down_from else {
        return;
    };
    let Some(owner) = at.and_then(|c| store.container(c)).and_then(|c| c.owner) else {
        return;
    };
    let my_slot = at.and_then(|c| slot_kind(store, c));
    let chain = std::iter::once((owner, 1)).chain(
        up(store, owner, None)
            .into_iter()
            .map(|(e, d)| (e, d.saturating_add(1))),
    );
    for (start, d) in chain {
        // The sources that start here: itself, and what is `k` levels below it.
        let mut sources: Vec<(EntityId, u8)> = vec![(start, 0)];
        if max_from > 0 {
            sources.extend(
                down(store, start, Some(max_from), |e| held(store, e))
                    .into_iter()
                    .map(|(e, k, _)| (e, k)),
            );
        }
        for (src, k) in sources {
            if Some(src) == id {
                continue;
            }
            let Some(def) = def_of(store, src) else {
                continue;
            };
            for g in &def.gives {
                let Toward::Down(dn) = &g.to else {
                    continue;
                };
                let fits = dn.from == k
                    && dn.n.covers(d)
                    && dn.slot.is_none_or(|s| my_slot == Some(s))
                    && dn
                        .with
                        .as_deref()
                        .is_none_or(|t| me.is_some_and(|m| m.has_tag(t)))
                    && (!dn.fighters || field && me.is_some_and(|m| m.fighter.is_some()));
                if fits {
                    out.push(Carried {
                        gift: &g.give,
                        from: src,
                        dir: Dir::Above,
                    });
                }
            }
        }
    }
}

/// What `id` (or, for a unit that is nobody outside a battle, something of definition `def`) gets
/// from above when it stands in container `at` — where it is, or where it is measured as if it
/// stood (the militia and the HQ guard stand for the tile they defend; `medic::max_hp` is “in a
/// route fight”) — on the field or only supporting (`field`: the battle's side says which).
pub fn from_above_at(
    store: &Store<State>,
    id: Option<EntityId>,
    def: &str,
    at: ContainerId,
    field: bool,
) -> Vec<Carried<'static>> {
    let mut out = Vec::new();
    above(store, id, content().def(def), Some(at), field, &mut out);
    once(out)
}

/// What a battle fought from container `home` hands each foe (`Toward::Foes`): every source held
/// by `home`'s owner or by anything above it (a doctrine on the faction's shelf reaches every
/// fight the faction's people fight), the nearest first; the same passive from several sources
/// once. (Only one level down, to each foe, is written today: `Give::problems`.)
pub fn to_foes(store: &Store<State>, home: ContainerId) -> Vec<Carried<'static>> {
    let mut out = Vec::new();
    let Some(owner) = store.container(home).and_then(|c| c.owner) else {
        return out;
    };
    let chain = std::iter::once(owner).chain(up(store, owner, None).into_iter().map(|(e, _)| e));
    for a in chain {
        for (src, _, _) in down(store, a, Some(1), |e| held(store, e)) {
            let Some(def) = def_of(store, src) else {
                continue;
            };
            for g in &def.gives {
                if matches!(&g.to, Toward::Foes(f) if f.down == 1) {
                    out.push(Carried {
                        gift: &g.give,
                        from: src,
                        dir: Dir::Foes,
                    });
                }
            }
        }
    }
    once(out)
}

/// 从旁边给的：同一个容器里的来源“同层”给的（队列里可限挨着站、同一列）。
fn from_beside(store: &Store<State>, id: EntityId, out: &mut Vec<Carried<'static>>) {
    if !reach().peers {
        return;
    }
    let Some(at) = store.get(id).and_then(|e| e.at) else {
        return;
    };
    let lineup = store
        .container(at.container)
        .is_some_and(|c| c.role == role::LINEUP);
    for (slot, src) in store.within(at.container) {
        if src == id {
            continue;
        }
        let Some(def) = def_of(store, src) else {
            continue;
        };
        for g in &def.gives {
            let Toward::Peers(pick) = &g.to else {
                continue;
            };
            let place = |s: Option<u16>| s.map(row_column);
            let (a, b) = (place(at.slot), place(slot));
            let ok = match pick {
                PeerPick::All => true,
                PeerPick::Adjacent => lineup && a.zip(b).is_some_and(|(a, b)| touching(a, b)),
                PeerPick::SameColumn => lineup && a.zip(b).is_some_and(|(a, b)| a.1 == b.1),
            };
            if ok {
                out.push(Carried {
                    gift: &g.give,
                    from: src,
                    dir: Dir::Beside,
                });
            }
        }
    }
}

/// 实体 `id` 收到的一切（不含它自己定义上的）：从下面传上来的，从上面传下来的，从旁边给的，
/// 各自先近后远。同一条被动几处给来只留第一处。
pub fn received(store: &Store<State>, id: EntityId) -> Vec<Carried<'static>> {
    let mut out = Vec::new();
    from_below(store, id, &mut out);
    from_above(store, id, &mut out);
    from_beside(store, id, &mut out);
    once(out)
}

/// The same passive given from several places counts once (the first).
fn once(mut out: Vec<Carried<'static>>) -> Vec<Carried<'static>> {
    let mut seen: Vec<&Gift> = Vec::new();
    out.retain(|c| {
        if !matches!(c.gift, Gift::Passive(_)) {
            return true;
        }
        if seen.contains(&c.gift) {
            return false;
        }
        seen.push(c.gift);
        true
    });
    out
}

/// 准入用的类别：实体 `id` 带不带类别标签 `cat`，只看它自己定义上的和从下面传上来的（规矩 4：
/// 不看从上面、旁边给的，否则会“放进去才有资格、有资格才能放进去”）。
pub fn admitted(store: &Store<State>, id: EntityId, cat: &str) -> bool {
    if def_of(store, id).is_some_and(|d| d.has_tag(cat)) {
        return true;
    }
    if !reach().up_cats {
        return false;
    }
    let mut below = Vec::new();
    from_below(store, id, &mut below);
    below
        .iter()
        .any(|c| matches!(c.gift, Gift::Cat(t) if t == cat))
}

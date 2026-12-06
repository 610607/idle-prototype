//! 小集市（#296）：不打仗的回合制小游戏，再加上一场和它联动的架。只用可复用层（`tests/layers.rs`
//! 的 `small_games_use_only_the_reusable_layers` 拦），用来验收 `rules::turns` 不只是给战斗用的，
//! 而且几种回合制能混在同一条时间线上、互相影响。
//!
//! 出价：一个卖主一批货，几个商人轮流出价，每轮各一点行动点，一次加一档；卖主心里有个底价，
//! 低于底价的出价被拒。被拒的商人下一次轮到时可以接着加价，也可以动手（脾气差的会动手）。
//!
//! 打架：动手的商人和卖主另走一套回合（打架的回合），商人身边的狗挂在主人身上，紧跟着主人咬
//! （`Turns::attached`）。卖主挨打掉血，还手打人；被打倒的商人退出集市。
//!
//! 联动：卖主的底价随血量往下走（底价 × 剩下的血 ÷ 满血）。不管是出价还是挨打之后，卖主都看一眼
//! “当前最高价 ≥ 现在的底价”，够了就接受这个出价，成交。成交的是最高价的那个人，不一定是动手的
//! 那个。成交以后出价和打架两局都了结。两局各走各的节奏：打架每个时刻一回合，出价每隔几个时刻
//! 才一轮（`every`），节奏不同，结局也不同。

use idle_engine::rules::turns;
use idle_engine::rules::turns::{Beat, Decide, Flow, Question, Session, Turns};
use idle_engine::rules::turns::{Preset, Replay};

/// 一个商人。
#[derive(Clone, Debug)]
struct Merchant {
    coins: i32,
    hp: i32,
    atk: i32,
    /// 身边的狗咬一口掉多少血；没有狗是 0。
    dog: i32,
    /// 被拒以后会不会动手。
    temper: bool,
    ap: i32,
    dog_ap: i32,
    /// 出价被拒过。
    rejected: bool,
    /// 正在打架（不出价）。
    brawling: bool,
    /// 退出了集市（钱不够了、不出了、或者被打倒了）。
    out: bool,
}

fn merchant(coins: i32, hp: i32, atk: i32, dog: i32, temper: bool) -> Merchant {
    Merchant {
        coins,
        hp,
        atk,
        dog,
        temper,
        ap: 0,
        dog_ap: 0,
        rejected: false,
        brawling: false,
        out: false,
    }
}

/// 局面：出价和打架读写的是同一份。
#[derive(Clone, Debug)]
struct Market {
    /// 满血时的底价。
    reserve: i32,
    /// 一次加价加多少。
    step: i32,
    hp: i32,
    max_hp: i32,
    seller_atk: i32,
    seller_ap: i32,
    merchants: Vec<Merchant>,
    /// 当前最高价：谁、多少。
    best: Option<(usize, i32)>,
    /// 成交：谁、多少、成交时卖主还剩多少血。
    deal: Option<(usize, i32, i32)>,
    /// 现在是第几个时刻（记进日志）。
    tick: u32,
    log: Vec<String>,
    /// 选择者停在这一问上。
    paused: Option<BidAsk>,
}

impl Market {
    fn new(reserve: i32, merchants: Vec<Merchant>) -> Self {
        Market {
            reserve,
            step: 10,
            hp: 100,
            max_hp: 100,
            seller_atk: 8,
            seller_ap: 0,
            merchants,
            best: None,
            deal: None,
            tick: 0,
            log: Vec::new(),
            paused: None,
        }
    }

    /// 现在的底价：随血量往下走。
    fn floor(&self) -> i32 {
        self.reserve * self.hp.max(0) / self.max_hp
    }

    fn note(&mut self, s: String) {
        self.log.push(format!("t{} {s}", self.tick));
    }

    /// 卖主看一眼最高价够不够现在的底价，够了就成交。出价和挨打之后都看（两局联动的地方）。
    fn react(&mut self) {
        if self.deal.is_some() {
            return;
        }
        let Some((who, price)) = self.best else {
            return;
        };
        if price >= self.floor() {
            self.deal = Some((who, price, self.hp));
            self.merchants[who].coins -= price;
            let floor = self.floor();
            self.note(format!("seller takes {price} from m{who} (floor {floor})"));
        }
    }

    fn brawlers(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.merchants.len()).filter(|&i| self.merchants[i].brawling)
    }
}

// ---- 出价 ------------------------------------------------------------------

/// 出价这一局里轮到一个商人时能做的事。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Bid {
    Raise(i32),
    Fight,
    Pass,
}

/// 一问：谁、优先表会怎么选、能选什么。
#[derive(Clone, Debug, PartialEq, Eq)]
struct BidAsk {
    who: usize,
    preset: Bid,
    options: Vec<Bid>,
}

impl Question for BidAsk {
    type Pick = Bid;
    fn preset(&self) -> Bid {
        self.preset.clone()
    }
}

struct Bidding<'m, 'd> {
    m: &'m mut Market,
    decide: &'d mut dyn Decide<BidAsk>,
}

impl Bidding<'_, '_> {
    fn ask(&self, who: usize) -> BidAsk {
        let me = &self.m.merchants[who];
        let next = self.m.best.map_or(self.m.step, |(_, p)| p + self.m.step);
        let mut options = Vec::new();
        if me.coins >= next {
            options.push(Bid::Raise(next));
        }
        if me.rejected {
            options.push(Bid::Fight);
        }
        options.push(Bid::Pass);
        let preset = if me.rejected && me.temper {
            Bid::Fight
        } else {
            options[0].clone()
        };
        BidAsk {
            who,
            preset,
            options,
        }
    }
}

impl Turns for Bidding<'_, '_> {
    type Who = usize;
    /// 出价这一局怎么了结：成交了。
    type End = ();

    fn segments(&self) -> usize {
        1
    }

    fn rounds(&self) -> u32 {
        12
    }

    fn open_segment(&mut self, _: usize) {
        self.m.note("bidding opens".into());
    }

    fn open_round(&mut self, _: usize, round: u32) {
        for x in &mut self.m.merchants {
            x.ap = 1;
        }
        self.m.note(format!("bid round {round}"));
    }

    fn settled(&self) -> Option<()> {
        self.m.deal.map(|_| ())
    }

    fn order(&mut self) -> Vec<usize> {
        // 钱多的先出价，一样多按先来后到。
        let mut v: Vec<usize> = (0..self.m.merchants.len())
            .filter(|&i| !self.m.merchants[i].out)
            .collect();
        v.sort_by(|&a, &b| {
            self.m.merchants[b]
                .coins
                .cmp(&self.m.merchants[a].coins)
                .then(a.cmp(&b))
        });
        v
    }

    fn attached(&self, _: usize) -> Vec<usize> {
        Vec::new()
    }

    fn may_go(&self, _: usize) -> bool {
        true
    }

    fn turn(&mut self, who: usize, _: Option<usize>) -> Flow {
        let me = &self.m.merchants[who];
        if me.out || me.brawling || me.ap == 0 {
            return Flow::Go;
        }
        let ask = self.ask(who);
        let Some(pick) = self.decide.decide(&ask) else {
            self.m.paused = Some(ask);
            return Flow::Halt;
        };
        let pick = if ask.options.contains(&pick) {
            pick
        } else {
            ask.preset.clone()
        };
        self.m.merchants[who].ap -= 1;
        match pick {
            Bid::Raise(p) => {
                self.m.best = Some((who, p));
                self.m.note(format!("m{who} bids {p}"));
                self.m.react();
                if self.m.deal.is_none() {
                    self.m.merchants[who].rejected = true;
                    let floor = self.m.floor();
                    self.m
                        .note(format!("seller turns m{who} down (floor {floor})"));
                }
            }
            Bid::Fight => {
                self.m.merchants[who].brawling = true;
                self.m.note(format!("m{who} starts a fight"));
            }
            Bid::Pass => {
                self.m.merchants[who].out = true;
                self.m.note(format!("m{who} walks away"));
            }
        }
        Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {}

    fn close_segment(&mut self, _: usize, end: Option<()>) -> Flow {
        if end.is_none() {
            self.m.note("bidding closes without a sale".into());
        }
        Flow::Go
    }
}

// ---- 打架 ------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Fighter {
    Seller,
    Merchant(usize),
    /// 挂在商人身上的狗。
    Dog(usize),
}

/// 打架这一局怎么了结。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Brawled {
    /// 成交了（出价那边，或者卖主挨了打以后接受了）。
    Sold,
    /// 动手的都被打倒了。
    Repelled,
}

struct Brawl<'m>(&'m mut Market);

impl Turns for Brawl<'_> {
    type Who = Fighter;
    type End = Brawled;

    fn segments(&self) -> usize {
        1
    }

    fn rounds(&self) -> u32 {
        30
    }

    fn open_segment(&mut self, _: usize) {
        self.0.note("a fight breaks out".into());
    }

    fn open_round(&mut self, _: usize, _: u32) {
        let m = &mut *self.0;
        m.seller_ap = 1;
        for x in &mut m.merchants {
            x.ap = 1;
            x.dog_ap = 1;
        }
    }

    fn settled(&self) -> Option<Brawled> {
        if self.0.deal.is_some() {
            Some(Brawled::Sold)
        } else if self.0.brawlers().next().is_none() {
            Some(Brawled::Repelled)
        } else {
            None
        }
    }

    fn order(&mut self) -> Vec<Fighter> {
        let mut v: Vec<Fighter> = self.0.brawlers().map(Fighter::Merchant).collect();
        v.push(Fighter::Seller);
        v
    }

    fn attached(&self, host: Fighter) -> Vec<Fighter> {
        match host {
            Fighter::Merchant(i) if self.0.merchants[i].dog > 0 => vec![Fighter::Dog(i)],
            _ => Vec::new(),
        }
    }

    fn may_go(&self, who: Fighter) -> bool {
        match who {
            Fighter::Dog(i) => self.0.merchants[i].brawling,
            _ => true,
        }
    }

    fn turn(&mut self, who: Fighter, _: Option<Fighter>) -> Flow {
        let m = &mut *self.0;
        match who {
            Fighter::Merchant(i) | Fighter::Dog(i) => {
                let dog = matches!(who, Fighter::Dog(_));
                let x = &mut m.merchants[i];
                let (ap, hit) = if dog {
                    (&mut x.dog_ap, x.dog)
                } else {
                    (&mut x.ap, x.atk)
                };
                if *ap == 0 || !x.brawling {
                    return Flow::Go;
                }
                *ap -= 1;
                m.hp -= hit;
                let who = if dog {
                    format!("m{i}'s dog")
                } else {
                    format!("m{i}")
                };
                let hp = m.hp;
                m.note(format!("{who} hits the seller for {hit} (hp {hp})"));
                m.react();
            }
            Fighter::Seller => {
                if m.seller_ap == 0 {
                    return Flow::Go;
                }
                m.seller_ap -= 1;
                // 还手打血最多的那个动手的人。
                let Some(t) = m.brawlers().max_by_key(|&i| (m.merchants[i].hp, i)) else {
                    return Flow::Go;
                };
                m.merchants[t].hp -= m.seller_atk;
                let (atk, hp) = (m.seller_atk, m.merchants[t].hp);
                m.note(format!("seller hits m{t} for {atk} (hp {hp})"));
                if hp <= 0 {
                    m.merchants[t].brawling = false;
                    m.merchants[t].out = true;
                    m.note(format!("m{t} is knocked out"));
                }
            }
        }
        Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {}

    fn close_segment(&mut self, _: usize, end: Option<Brawled>) -> Flow {
        self.0.note(format!("the fight ends: {end:?}"));
        Flow::Go
    }
}

// ---- 时间线 ----------------------------------------------------------------

/// 推一局到这一轮收尾（或者它走完、停下）。
fn one_round<T: Turns>(s: &mut Session<T::Who, T::End>, game: &mut T) -> Beat<T::Who> {
    loop {
        match s.next(game) {
            b @ (Beat::RoundOver | Beat::Done | Beat::Halted) => return b,
            _ => {}
        }
    }
}

/// 同一条时间线：每个时刻打架走一回合（有人在打的话），每隔 `every` 个时刻出价走一轮。选择者停下
/// 时交回那一问。
fn play(m: &mut Market, every: u32, decide: &mut dyn Decide<BidAsk>) -> Result<(), BidAsk> {
    let mut bids: Session<usize, ()> = Session::new();
    let mut brawl: Option<Session<Fighter, Brawled>> = None;
    for tick in 0..120 {
        m.tick = tick;
        if brawl.as_ref().is_none_or(|s| s.over()) && m.brawlers().next().is_some() {
            brawl = Some(Session::new());
        }
        if let Some(s) = brawl.as_mut().filter(|s| !s.over()) {
            one_round(s, &mut Brawl(m));
        }
        if m.deal.is_some() {
            break;
        }
        if tick % every == 0 && !bids.over() {
            let beat = one_round(
                &mut bids,
                &mut Bidding {
                    m: &mut *m,
                    decide: &mut *decide,
                },
            );
            if beat == Beat::Halted {
                return Err(m.paused.take().expect("halted on a question"));
            }
        }
        let fighting = brawl.as_ref().is_some_and(|s| !s.over());
        if m.deal.is_some() || (bids.over() && !fighting) {
            break;
        }
    }
    Ok(())
}

/// 一个脾气差但钱少的商人带着狗，一个钱多脾气好的；卖主满血时底价 200，谁都出不起。
fn quarrel() -> Market {
    Market::new(
        200,
        vec![merchant(60, 70, 6, 4, true), merchant(90, 50, 3, 0, false)],
    )
}

fn auto(mut m: Market, every: u32) -> Market {
    play(&mut m, every, &mut Preset).unwrap();
    m
}

#[test]
fn a_fair_price_sells_without_a_fight() {
    let m = auto(
        Market::new(
            50,
            vec![
                merchant(100, 50, 5, 0, false),
                merchant(80, 50, 5, 0, false),
            ],
        ),
        1,
    );
    let (who, price, hp) = m.deal.expect("sold");
    assert_eq!(price, 50, "the first bid at the floor takes it");
    assert_eq!(hp, m.max_hp, "nobody was hurt");
    assert_eq!(m.merchants[who].coins + price, [100, 80][who]);
    // 两个都脾气好：被拒了接着加价，到底价就成交，没人动手。
    assert!(!m.log.iter().any(|l| l.contains("hits")), "{:#?}", m.log);
}

#[test]
fn the_hurt_seller_takes_the_best_bid_even_from_the_one_who_did_not_fight() {
    let m = auto(quarrel(), 2);
    let (who, price, hp) = m.deal.expect("sold");
    // 动手的是 m0，最高价是 m1 的：挨打改了出价那边的结局。
    assert!(
        m.log.iter().any(|l| l == "t0 m0 bids 10") || m.log.iter().any(|l| l.contains("m0 bids"))
    );
    assert!(
        m.log.iter().any(|l| l.contains("m0 starts a fight")),
        "{:#?}",
        m.log
    );
    assert_eq!(who, 1, "{:#?}", m.log);
    assert!(hp < m.max_hp && price < m.reserve, "{:#?}", m.log);
    assert!(
        price >= m.reserve * hp / m.max_hp,
        "sold at or above the floor of the moment"
    );
    assert_eq!(m.merchants[0].coins, 60, "the fighter paid nothing");
    // 狗跟着主人咬（挂着的跟着宿主），成交以后两局都了结。
    let dog = m
        .log
        .iter()
        .position(|l| l.contains("m0's dog hits"))
        .expect("the dog bit");
    assert!(
        m.log[dog - 1].contains("m0 hits the seller"),
        "the dog goes right after its master"
    );
    let sale = m
        .log
        .iter()
        .position(|l| l.contains("seller takes"))
        .unwrap();
    assert!(
        !m.log[sale + 1..]
            .iter()
            .any(|l| l.contains("hits") || l.contains("bids")),
        "nothing happens after the sale: {:#?}",
        &m.log[sale..]
    );
}

#[test]
fn the_rhythm_between_the_two_changes_the_story() {
    let quick = auto(quarrel(), 1);
    let slow = auto(quarrel(), 4);
    assert_eq!(
        quick.log,
        auto(quarrel(), 1).log,
        "the same rhythm, the same story"
    );
    assert_eq!(slow.log, auto(quarrel(), 4).log);
    // 出价快：卖主还剩 40 血时以 80 卖给 m1；出价慢：m1 只叫到 40，卖主挨到 20 血才肯卖。
    assert_eq!(quick.deal, Some((1, 80, 40)));
    assert_eq!(slow.deal, Some((1, 40, 20)));
    assert_ne!(
        quick.deal, slow.deal,
        "bidding slower against the same fight sells differently:\n{:#?}\n{:#?}",
        quick.log, slow.log
    );
}

#[test]
fn stepping_with_the_preset_matches_running_it_through() {
    for every in [1, 2, 4] {
        let whole = auto(quarrel(), every);
        let mut picks: Vec<Bid> = Vec::new();
        let stepped = loop {
            let mut m = quarrel();
            match play(&mut m, every, &mut Replay::new(&picks)) {
                Ok(()) => break m,
                Err(ask) => picks.push(ask.preset),
            }
        };
        assert!(!picks.is_empty());
        assert_eq!(stepped.log, whole.log, "every {every}");
        assert_eq!(stepped.deal, whole.deal);
    }
}

#[test]
fn a_player_who_keeps_bidding_instead_of_fighting_changes_both_games() {
    // 同一局，m0 每一问都不动手、只加价（出不起就退出）：没有架打，卖主满血，m1 出不到底价。
    struct Calm;
    impl Decide<BidAsk> for Calm {
        fn decide(&mut self, ask: &BidAsk) -> Option<Bid> {
            Some(
                ask.options
                    .iter()
                    .find(|o| **o != Bid::Fight)
                    .unwrap()
                    .clone(),
            )
        }
    }
    let mut m = quarrel();
    play(&mut m, 2, &mut Calm).unwrap();
    assert_eq!(m.deal, None, "{:#?}", m.log);
    assert!(!m.log.iter().any(|l| l.contains("fight")), "{:#?}", m.log);
    assert_eq!(m.hp, m.max_hp);
    // 而回合骨架本身一口气推到底和一步步推是同一件事。
    let mut whole = quarrel();
    let mut g = Bidding {
        m: &mut whole,
        decide: &mut Calm,
    };
    assert_eq!(turns::run(&mut g), Beat::Done);
}

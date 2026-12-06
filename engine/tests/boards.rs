//! 每张图带自己的棋盘（#245 第三步）：几张大小不同的图在同一个线程里交替推进，结果和每张图
//! 单独推进逐字节相同；暂停其中一张不影响别的。
//!
//! 家、远征两张大地图（15×15、21×21），两张小地图（9×9、15×15）。小地图还没有自己的局面
//! 类型（#257 以后才有），先用小尺寸的随机图代替，证明几何不串。

use idle_engine::client::api::Engine;
use idle_engine::data::board::Board;
use idle_engine::mech::intent::Command;

const T0: i64 = 1_700_000_000;
const HOURS: i64 = 30;

fn maps() -> Vec<(u64, Board)> {
    let b = |w, h| Board {
        w,
        h,
        hq: [w / 2, h / 2],
    };
    vec![
        (11, b(15, 15)),
        (12, b(21, 21)),
        (13, b(9, 9)),
        (14, b(15, 15)),
    ]
}

fn open(seed: u64, board: Board) -> Engine {
    let mut e = Engine::new(seed, T0, "test");
    e.state.cycle.board = board;
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    // 第一队循环出击到总部东边一格（走路线、打仗、占格都要用棋盘的几何）。
    let g = board.grid();
    let to = g.idx(board.hq[0] + 1, board.hq[1]).unwrap();
    let squad = e.state.cycle.squad_ids()[0];
    e.command(&Command::Sortie {
        squad,
        anchors: vec![to],
        repeat: true,
    })
    .unwrap();
    e
}

#[test]
fn maps_of_different_sizes_do_not_share_their_board() {
    // 单独推进：一张跑完再跑下一张。
    let alone: Vec<String> = maps()
        .into_iter()
        .map(|(seed, b)| {
            let mut e = open(seed, b);
            for h in 1..=HOURS {
                e.advance(T0 + h * 3600);
            }
            e.save()
        })
        .collect();
    // 交替推进：每张一次推一小时，按图轮流。
    let mut all: Vec<Engine> = maps().into_iter().map(|(s, b)| open(s, b)).collect();
    for h in 1..=HOURS {
        for e in &mut all {
            e.advance(T0 + h * 3600);
        }
    }
    for (k, e) in all.iter().enumerate() {
        assert!(e.save() == alone[k], "map {k} differs when interleaved");
        // 真的推进了：时间到了，也出了事。
        assert_eq!(e.state.time, T0 + HOURS * 3600);
        assert!(e.state.events.len() > 5, "map {k}: nothing happened");
    }
    // 每张图的格子数是它自己的大小，画面也按它给。
    for (e, (_, b)) in all.iter_mut().zip(maps()) {
        assert_eq!(e.state.cycle.tiles().count(), (b.w * b.h) as usize);
        let v = e.view();
        assert_eq!(v.tiles.len(), (b.w * b.h) as usize);
        // 画面带着这张图的棋盘给客户端画格子（#245 第四步）；和默认的一样时省掉。
        let json = serde_json::to_value(&v).unwrap();
        if b == *idle_engine::data::board::default_board() {
            assert!(json.get("board").is_none());
        } else {
            assert_eq!(json["board"]["w"], b.w);
            assert_eq!(json["board"]["hq"][0], b.hq[0]);
        }
    }
}

#[test]
fn pausing_one_map_leaves_the_others_alone() {
    // 第二张图一直不推进（暂停）：别的图和四张一起推进时逐字节相同。
    let mut all: Vec<Engine> = maps().into_iter().map(|(s, b)| open(s, b)).collect();
    let mut held: Vec<Engine> = maps().into_iter().map(|(s, b)| open(s, b)).collect();
    let frozen = held[1].save();
    for h in 1..=HOURS {
        for e in &mut all {
            e.advance(T0 + h * 3600);
        }
        for (k, e) in held.iter_mut().enumerate() {
            if k != 1 {
                e.advance(T0 + h * 3600);
            }
        }
    }
    for k in [0, 2, 3] {
        assert!(
            all[k].save() == held[k].save(),
            "map {k} moved with map 1 paused"
        );
    }
    assert!(held[1].save() == frozen);
}

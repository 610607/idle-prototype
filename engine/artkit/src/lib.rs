//! 立体像素出图。部件是三维小形体（球、椭球、圆角盒、胶囊、柱、环、八面体），按配方拼起来、
//! 转到配方给的角度，逐像素求光照，再量化到色板（`art/palette.txt`）的五级色阶。规格见 `art/README.md`。
//!
//! 出图工具（`node art/tools/render.mjs` 调 `examples/render.rs`）和网页现算（编成 WebAssembly，
//! `web/src/art/`）用的都是这一份，所以同一个配方在哪里算都是同一张图。为此：
//! - 三角函数和乘方走 `libm`，不用平台数学库；不用 `hypot`（各家写法不同）。
//! - 算式的先后和括号照原样写，不让编译器换序（Rust 不会自动合并乘加）。
//!
//! 改这里会改所有出图：改完跑 `cargo test --profile fast -p artkit`，它逐像素对照 `art/out/` 里预出的图。

use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

#[cfg(not(target_arch = "wasm32"))]
pub mod files;
#[cfg(feature = "wasm")]
mod wasm;

/// 文件名前缀就是图层；画在同一点上时，排在后面的图层的上色（paint）盖住前面的。
pub const LAYERS: [&str; 10] = [
    "base", "body", "outfit", "face", "hair", "roof", "head", "gear", "sign", "fx",
];
const SLOTS: &str = "123456";
const TYPES: [&str; 7] = [
    "sphere",
    "ellipsoid",
    "box",
    "capsule",
    "cylinder",
    "torus",
    "octa",
];

pub type Rgb = [u8; 3];

// ---- 色板 ----

#[derive(Clone, Debug)]
pub struct Ramp {
    pub cols: [Rgb; 5],
    pub shiny: bool,
    pub glow: bool,
}
pub type Ramps = HashMap<String, Ramp>;

fn hex(h: &str) -> Result<Rgb, String> {
    let b = |i: usize| {
        u8::from_str_radix(h.get(i..i + 2).unwrap_or(""), 16)
            .map_err(|_| format!("palette.txt: 颜色写错了 {h}"))
    };
    Ok([b(1)?, b(3)?, b(5)?])
}

/// 读色板文本：每行“名字 五个颜色 [shiny] [glow]”，`# ` 之后是注释。
pub fn parse_palette(text: &str) -> Result<Ramps, String> {
    let mut ramps = Ramps::new();
    for line in text.split('\n') {
        // 去掉第一个“# 加空白”起的注释
        let cut = line
            .char_indices()
            .find(|&(i, c)| {
                c == '#'
                    && line[i + 1..]
                        .chars()
                        .next()
                        .is_some_and(char::is_whitespace)
            })
            .map(|(i, _)| i);
        let t = line[..cut.unwrap_or(line.len())].trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut it = t.split_whitespace();
        let name = it.next().unwrap_or_default();
        let rest: Vec<&str> = it.collect();
        let cols: Vec<&str> = rest
            .iter()
            .copied()
            .filter(|c| c.starts_with('#'))
            .collect();
        if cols.len() != 5 {
            return Err(format!("palette.txt: {name} 要五个颜色"));
        }
        let mut c = [[0; 3]; 5];
        for (k, h) in cols.iter().enumerate() {
            c[k] = hex(h)?;
        }
        ramps.insert(
            name.to_string(),
            Ramp {
                cols: c,
                shiny: rest.contains(&"shiny"),
                glow: rest.contains(&"glow"),
            },
        );
    }
    Ok(ramps)
}

// ---- 形体 ----

fn rad(d: f64) -> f64 {
    (d * std::f64::consts::PI) / 180.0
}
#[inline]
fn len3(x: f64, y: f64, z: f64) -> f64 {
    (x * x + y * y + z * z).sqrt()
}
#[inline]
fn len2(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}
/// 局部→部件空间 R = Rz·Ry·Rx；存它的转置，把点转回局部。
fn rot_inv(rot: [f64; 3]) -> [f64; 9] {
    let [ax, ay, az] = rot;
    let (cx, sx, cy, sy, cz, sz) = (
        libm::cos(rad(ax)),
        libm::sin(rad(ax)),
        libm::cos(rad(ay)),
        libm::sin(rad(ay)),
        libm::cos(rad(az)),
        libm::sin(rad(az)),
    );
    let r = [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ];
    [
        r[0][0], r[1][0], r[2][0], r[0][1], r[1][1], r[2][1], r[0][2], r[1][2], r[2][2],
    ]
}

#[derive(Clone, Debug)]
enum Kind {
    Sphere,
    Ellipsoid {
        rx: f64,
        ry: f64,
        rz: f64,
    },
    Box {
        hx: f64,
        hy: f64,
        hz: f64,
    },
    Capsule {
        a: [f64; 3],
        ba: [f64; 3],
        bb: f64,
        r1: f64,
        r2: f64,
    },
    Cylinder {
        h: f64,
    },
    Torus {
        big: f64,
    },
    Octa {
        tall: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Add,
    Sub,
    Isect,
    Paint,
}

/// 一个形体：距离函数的参数，加上包围球（球外 f(p) >= a*(|p-c| - R)，场景用它跳过改变不了结果的形体）。
#[derive(Clone, Debug)]
struct Shape {
    kind: Kind,
    o: [f64; 3],
    m: [f64; 9],
    r: f64,
    round: f64,
    op: Op,
    blend: f64,
    mat: Option<String>,
    // 上色用
    shade: i64,
    tone: Option<i64>,
    on: Option<Vec<String>>,
    // 包围球
    bc: [f64; 3],
    br: f64,
    ba: f64,
    // 纹理（织纹、砖缝）和摆放（配方里给部件挪位、缩放、转向）
    pat: Option<Box<Pattern>>,
    place: Option<Box<Place>>,
}

/// 纹理：缝里的地方把表面往里推一点（距离至少 0.5），出图时就是一道暗线。坐标是部件自己的。
#[derive(Clone, Debug)]
struct Pattern {
    kind: PatKind,
    p: f64,
    w: f64,
    l: f64,
    o: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PatKind {
    Rows,
    Cols,
    Planks,
    Bricks,
    Cobble,
    None,
}

#[inline]
fn md(a: f64, m: f64) -> f64 {
    ((a % m) + m) % m
}

impl Pattern {
    fn parse(v: &Value, at: &str) -> Result<Self, String> {
        let kind = match v.get("type").and_then(Value::as_str) {
            Some("rows") => PatKind::Rows,
            Some("cols") => PatKind::Cols,
            Some("planks") => PatKind::Planks,
            Some("bricks") => PatKind::Bricks,
            Some("cobble") => PatKind::Cobble,
            _ => PatKind::None,
        };
        Ok(Pattern {
            kind,
            p: num(v, "p").unwrap_or(2.0),
            w: num(v, "w").unwrap_or(0.5),
            l: num(v, "L").unwrap_or(4.0),
            o: match v.get("o") {
                Some(o) => vec3(o, at)?,
                None => [0.0; 3],
            },
        })
    }

    #[inline]
    fn inside(&self, x: f64, y: f64, z: f64) -> bool {
        let (x, y, z) = (x - self.o[0], y - self.o[1], z - self.o[2]);
        let (p, w) = (self.p, self.w);
        match self.kind {
            PatKind::Rows => md(y, p) < w,
            PatKind::Cols => md(x + z, p) < w,
            PatKind::Planks => md(x, p) < w || md(z, p) < w,
            PatKind::Bricks => {
                let row = (y / p).floor();
                md(y, p) < w || md(x + z + ((row % 2.0) * self.l) / 2.0, self.l) < w
            }
            PatKind::Cobble => {
                let r = (z / p).floor();
                md(z, p) < w || md(x + ((r % 2.0) * p) / 2.0, p) < w
            }
            PatKind::None => false,
        }
    }
}

/// 配方里摆放的部件：先平移到 a，绕竖轴转（cos、sin），再整体缩放 k。
#[derive(Clone, Debug)]
struct Place {
    a: [f64; 3],
    k: f64,
    c: f64,
    s: f64,
}

impl Shape {
    #[inline]
    fn f(&self, x: f64, y: f64, z: f64) -> f64 {
        if let Some(pl) = &self.place {
            let (lx, ly, lz) = (
                (x - pl.a[0]) / pl.k,
                (y - pl.a[1]) / pl.k,
                (z - pl.a[2]) / pl.k,
            );
            return self.fp(lx * pl.c - lz * pl.s, ly, lx * pl.s + lz * pl.c) * pl.k;
        }
        self.fp(x, y, z)
    }

    #[inline]
    fn fp(&self, x: f64, y: f64, z: f64) -> f64 {
        let f = self.raw(x, y, z);
        match &self.pat {
            Some(p) if !p.inside(x, y, z) => f.max(0.5),
            _ => f,
        }
    }

    #[inline]
    fn raw(&self, x: f64, y: f64, z: f64) -> f64 {
        if let Kind::Capsule { a, ba, bb, r1, r2 } = self.kind {
            let (px, py, pz) = (x - a[0], y - a[1], z - a[2]);
            let h = f64::min(
                1.0,
                f64::max(0.0, (px * ba[0] + py * ba[1] + pz * ba[2]) / bb),
            );
            return len3(px - ba[0] * h, py - ba[1] * h, pz - ba[2] * h) - (r1 + (r2 - r1) * h);
        }
        let m = &self.m;
        let (wx, wy, wz) = (x - self.o[0], y - self.o[1], z - self.o[2]);
        let px = m[0] * wx + m[1] * wy + m[2] * wz;
        let py = m[3] * wx + m[4] * wy + m[5] * wz;
        let pz = m[6] * wx + m[7] * wy + m[8] * wz;
        let (r, round) = (self.r, self.round);
        match self.kind {
            Kind::Sphere => len3(px, py, pz) - r,
            Kind::Ellipsoid { rx, ry, rz } => {
                let k0 = len3(px / rx, py / ry, pz / rz);
                let k1 = len3(px / (rx * rx), py / (ry * ry), pz / (rz * rz));
                if k1 == 0.0 {
                    -rx.min(ry).min(rz)
                } else {
                    (k0 * (k0 - 1.0)) / k1
                }
            }
            Kind::Box { hx, hy, hz } => {
                let (qx, qy, qz) = (
                    px.abs() - hx + round,
                    py.abs() - hy + round,
                    pz.abs() - hz + round,
                );
                len3(qx.max(0.0), qy.max(0.0), qz.max(0.0)) + f64::min(qx.max(qy).max(qz), 0.0)
                    - round
            }
            Kind::Cylinder { h } => {
                let dx = len2(px, pz) - r + round;
                let dy = py.abs() - h + round;
                f64::min(dx.max(dy), 0.0) + len2(dx.max(0.0), dy.max(0.0)) - round
            }
            Kind::Torus { big } => len2(len2(px, pz) - big, py) - r,
            Kind::Octa { tall } => (px.abs() + py.abs() / tall + pz.abs() - r) * 0.57735,
            Kind::Capsule { .. } => unreachable!(),
        }
    }
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}
fn vec3(v: &Value, what: &str) -> Result<[f64; 3], String> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{what}: 要三个数"))?;
    let g = |i: usize| a[i].as_f64().ok_or_else(|| format!("{what}: 要三个数"));
    Ok([g(0)?, g(1)?, g(2)?])
}

fn make_shape(s: &Value, mirror: bool, at: &str) -> Result<Shape, String> {
    let ty = TYPES
        .iter()
        .copied()
        .find(|t| s.get(*t).is_some())
        .ok_or_else(|| format!("{at}: 形体要写类型（{}）", TYPES.join("、")))?;
    let flip = |p: [f64; 3]| if mirror { [-p[0], p[1], p[2]] } else { p };
    let op = match s.get("op").and_then(Value::as_str) {
        Some("sub") => Op::Sub,
        Some("isect") => Op::Isect,
        Some("paint") => Op::Paint,
        _ => Op::Add,
    };
    let mut rot = match s.get("rot") {
        Some(r) => vec3(r, at)?,
        None => [0.0; 3],
    };
    if mirror {
        rot = [rot[0], -rot[1], -rot[2]];
    }
    let rv = s.get("r");
    let r = rv.and_then(Value::as_f64).unwrap_or(1.0);
    let round = num(s, "round").unwrap_or(0.0);
    let mut shape = Shape {
        kind: Kind::Sphere,
        o: [0.0; 3],
        m: rot_inv(rot),
        r,
        round,
        op,
        blend: num(s, "blend").unwrap_or(0.0),
        mat: s.get("mat").and_then(Value::as_str).map(str::to_string),
        shade: s.get("shade").and_then(Value::as_i64).unwrap_or(0),
        tone: s.get("tone").and_then(Value::as_i64),
        on: s.get("on").and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        }),
        bc: [0.0; 3],
        br: r,
        ba: 1.0,
        pat: match s.get("pattern") {
            Some(v) if !v.is_null() => Some(Box::new(Pattern::parse(v, at)?)),
            _ => None,
        },
        place: None,
    };
    if ty == "capsule" {
        // capsule: [起点, 终点]，r 可以是 [起点半径, 终点半径]
        let ends = s[ty]
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or_else(|| format!("{at}: capsule 要起点和终点"))?;
        let a = flip(vec3(&ends[0], at)?);
        let b = flip(vec3(&ends[1], at)?);
        let (r1, r2) = match rv.and_then(Value::as_array) {
            Some(rr) if rr.len() == 2 => {
                (rr[0].as_f64().unwrap_or(1.0), rr[1].as_f64().unwrap_or(1.0))
            }
            _ => (r, r),
        };
        let ba = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let bb = ba[0] * ba[0] + ba[1] * ba[1] + ba[2] * ba[2];
        shape.kind = Kind::Capsule { a, ba, bb, r1, r2 };
        shape.bc = [
            (a[0] + b[0]) / 2.0,
            (a[1] + b[1]) / 2.0,
            (a[2] + b[2]) / 2.0,
        ];
        shape.br = bb.sqrt() / 2.0 + r1.max(r2);
        return Ok(shape);
    }
    shape.o = flip(vec3(&s[ty], at)?);
    shape.bc = shape.o;
    match ty {
        "sphere" => {}
        "ellipsoid" => {
            let [rx, ry, rz] = vec3(rv.ok_or_else(|| format!("{at}: ellipsoid 要 r"))?, at)?;
            shape.kind = Kind::Ellipsoid { rx, ry, rz };
            let big = rx.max(ry).max(rz);
            shape.br = big;
            let k = rx.min(ry).min(rz) / big;
            shape.ba = k * k;
        }
        "box" => {
            let [hx, hy, hz] = vec3(
                s.get("size").ok_or_else(|| format!("{at}: box 要 size"))?,
                at,
            )?;
            shape.kind = Kind::Box { hx, hy, hz };
            shape.br = len3(hx, hy, hz);
        }
        "cylinder" => {
            // 竖轴；h 是半高，转向用 rot
            let h = num(s, "h").unwrap_or(1.0);
            shape.kind = Kind::Cylinder { h };
            shape.br = len2(r, h);
        }
        "torus" => {
            // 竖轴；R 大半径，r 管半径
            let big = num(s, "R").unwrap_or(4.0);
            shape.kind = Kind::Torus { big };
            shape.br = big + r;
        }
        _ => {
            let tall = num(s, "tall").unwrap_or(1.0);
            shape.kind = Kind::Octa { tall };
            let t = tall.max(1.0);
            shape.br = r * t;
            shape.ba = 0.57735 / t;
        }
    }
    Ok(shape)
}

// ---- 部件 ----

#[derive(Clone, Debug)]
pub struct Part {
    pub id: String,
    pub rig: String,
    pub layer: usize,
    solids: Vec<Shape>,
    paints: Vec<Shape>,
    /// 这件东西占住的空间（部件 JSON 的 `covers`，写法和 shapes 一样，不带颜色）：配方里排在它
    /// 前面、也就是先穿上的部件（底座除外）落在这里的部分切掉，帽子下的头发、外套里的衣领就不会穿出来。
    covers: Vec<Shape>,
}
pub type Parts = HashMap<String, Part>;

/// 建一个部件。`id` 是“套/部件名”（文件名去掉 `.json`），`src` 是部件 JSON。
pub fn build_part(ramps: &Ramps, id: &str, src: &Value) -> Result<Part, String> {
    let (rig, name) = id
        .split_once('/')
        .ok_or_else(|| format!("{id}: 部件名要写成 套/名字"))?;
    let layer = name.split('-').next().unwrap_or_default();
    let layer = LAYERS
        .iter()
        .position(|l| *l == layer)
        .ok_or_else(|| format!("{id}: 文件名要以图层开头（{}）", LAYERS.join("、")))?;
    let (mut solids, mut paints) = (Vec::new(), Vec::new());
    for s in src
        .get("shapes")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{id}: 没有 shapes"))?
    {
        let mirror = s.get("mirror").and_then(Value::as_bool).unwrap_or(false);
        for flip in if mirror {
            &[false, true][..]
        } else {
            &[false][..]
        } {
            let sh = make_shape(s, *flip, id)?;
            if sh.op != Op::Sub && !(sh.op == Op::Paint && sh.mat.is_none()) {
                let mat = sh.mat.as_deref().unwrap_or("");
                if !(mat.len() == 1 && SLOTS.contains(mat) || ramps.contains_key(mat)) {
                    return Err(format!("{id}: 不认识的颜色 {mat}"));
                }
            }
            if sh.op == Op::Paint {
                paints.push(sh)
            } else {
                solids.push(sh)
            }
        }
    }
    let mut covers = Vec::new();
    for s in src
        .get("covers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let mirror = s.get("mirror").and_then(Value::as_bool).unwrap_or(false);
        for flip in if mirror {
            &[false, true][..]
        } else {
            &[false][..]
        } {
            let sh = make_shape(s, *flip, id)?;
            if sh.op == Op::Paint {
                return Err(format!("{id}: covers 里不能有 paint"));
            }
            covers.push(sh);
        }
    }
    Ok(Part {
        id: id.to_string(),
        rig: rig.to_string(),
        layer,
        solids,
        paints,
        covers,
    })
}

/// 建一批部件：`files` 的键是“套/部件名”。
pub fn build_parts(ramps: &Ramps, files: &serde_json::Map<String, Value>) -> Result<Parts, String> {
    files
        .iter()
        .map(|(id, src)| Ok((id.clone(), build_part(ramps, id, src)?)))
        .collect()
}

// ---- 场景 ----

#[inline]
fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = f64::max(k - (a - b).abs(), 0.0) / k;
    f64::min(a, b) - h * h * k * 0.25
}

/// 一串形体（加、减、交）的距离，不剔除、不管颜色：`covers` 用。
fn shapes_d(list: &[Shape], x: f64, y: f64, z: f64) -> f64 {
    let mut d = f64::INFINITY;
    for s in list {
        let e = s.f(x, y, z);
        d = match s.op {
            Op::Sub if s.blend != 0.0 => -smin(-d, e, s.blend),
            Op::Sub => d.max(-e),
            Op::Isect => d.max(e),
            _ if s.blend != 0.0 => smin(d, e, s.blend),
            _ => d.min(e),
        };
    }
    d
}

/// 部件的距离下界：所有“加”的形体的包围球下界取最小，再减去融合可能多挖的量。
/// 减、交只会让距离变大，所以不算它们。
struct PartBound {
    adds: Vec<([f64; 3], f64, f64)>,
    margin: f64,
}

struct Scene<'a> {
    parts: Vec<&'a Part>,
    bounds: Vec<PartBound>,
    /// 每个部件在配方里排第几（穿的先后），和它被哪些部件的 `covers` 切（那些部件的序号）。
    under: Vec<Vec<usize>>,
    /// 配方的 `cut`：底座（base 图层）以外的部件只留这个高度以上的（y 朝下，留 y <= cut），
    /// 棋子底座上冒出来的半身像就不会从底座里穿出来。
    cut: Option<f64>,
}

impl<'a> Scene<'a> {
    fn new(parts: Vec<&'a Part>, order: Vec<usize>, cut: Option<f64>) -> Self {
        let under = (0..parts.len())
            .map(|i| {
                if parts[i].layer == 0 {
                    return vec![];
                }
                (0..parts.len())
                    .filter(|&j| j != i && order[j] > order[i] && !parts[j].covers.is_empty())
                    .collect()
            })
            .collect();
        let bounds = parts
            .iter()
            .map(|p| {
                let adds: Vec<&Shape> = p.solids.iter().filter(|s| s.op == Op::Add).collect();
                PartBound {
                    adds: adds.iter().map(|s| (s.bc, s.br, s.ba)).collect(),
                    margin: adds.iter().map(|s| s.blend / 4.0).sum::<f64>() + 1e-9,
                }
            })
            .collect();
        Scene {
            parts,
            bounds,
            under,
            cut,
        }
    }

    /// 一个部件在这点的距离和颜色：部件内按顺序加/减/交。
    /// 形体级剔除：下界说明这个形体改变不了 d（加：比 d 远出 blend 以上；减：挖不到这里），跳过，结果逐位相同。
    #[inline]
    fn part(&self, i: usize, x: f64, y: f64, z: f64) -> (f64, Option<&'a str>) {
        let mut d = f64::INFINITY;
        let mut m: Option<&'a str> = None;
        for s in &self.parts[i].solids {
            if s.op != Op::Isect {
                let dc = len3(x - s.bc[0], y - s.bc[1], z - s.bc[2]) - s.br;
                if dc > 0.0 {
                    let lb = s.ba * dc;
                    let skip = if s.op == Op::Sub {
                        lb >= -d + s.blend
                    } else {
                        lb - d >= s.blend && lb > d
                    };
                    if skip {
                        continue;
                    }
                }
            }
            let e = s.f(x, y, z);
            match s.op {
                Op::Sub => {
                    d = if s.blend != 0.0 {
                        -smin(-d, e, s.blend)
                    } else {
                        d.max(-e)
                    }
                }
                Op::Isect => d = d.max(e),
                _ => {
                    if e < d {
                        m = s.mat.as_deref();
                    }
                    d = if s.blend != 0.0 {
                        smin(d, e, s.blend)
                    } else {
                        d.min(e)
                    };
                }
            }
        }
        // 后穿的东西占住的空间切掉（减），只会让距离变大，剔除用的下界照样成立。
        for &j in &self.under[i] {
            d = d.max(-shapes_d(&self.parts[j].covers, x, y, z));
        }
        // 切掉 cut 以下：和半空间 y <= cut 取交。只会让距离变大，剔除用的下界照样成立。
        if let Some(c) = self.cut {
            if self.parts[i].layer != 0 {
                d = d.max(y - c);
            }
        }
        (d, m)
    }

    /// 部件之间取并集。返回（距离, 颜色, 部件序号）。
    /// 部件级剔除：先算各部件的下界，挑下界最小的先算出真距离 U，下界已经大于 U 的部件一定输，跳过。
    fn at(&self, x: f64, y: f64, z: f64) -> (f64, Option<&'a str>, usize) {
        let n = self.parts.len();
        let mut lo = [0.0f64; 16];
        let mut lo_vec;
        let lo: &mut [f64] = if n <= 16 {
            &mut lo[..n]
        } else {
            lo_vec = vec![0.0; n];
            &mut lo_vec
        };
        let (mut kmin, mut lmin) = (usize::MAX, f64::INFINITY);
        for (i, b) in self.bounds.iter().enumerate() {
            let mut l = f64::INFINITY;
            for &(c, r, a) in &b.adds {
                let dc = len3(x - c[0], y - c[1], z - c[2]) - r;
                if dc <= 0.0 {
                    l = f64::NEG_INFINITY;
                    break;
                }
                let v = a * dc;
                if v < l {
                    l = v;
                }
            }
            l -= b.margin;
            lo[i] = l;
            if l < lmin {
                lmin = l;
                kmin = i;
            }
        }
        let (mut u, mut first) = (f64::INFINITY, (f64::INFINITY, None));
        if kmin != usize::MAX {
            first = self.part(kmin, x, y, z);
            u = first.0;
        }
        let (mut best, mut mat, mut who) = (f64::INFINITY, None, usize::MAX);
        for i in 0..n {
            let (d, m) = if i == kmin {
                first
            } else {
                if lo[i] > u {
                    continue;
                }
                self.part(i, x, y, z)
            };
            if d < best {
                best = d;
                mat = m;
                who = i;
            }
        }
        (best, mat, who)
    }

    #[inline]
    fn d(&self, x: f64, y: f64, z: f64) -> f64 {
        self.at(x, y, z).0
    }
}

// ---- 配方和出图 ----

fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = len3(v[0], v[1], v[2]);
    [v[0] / l, v[1] / l, v[2] / l]
}
#[inline]
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 配方的宽高：size 写一个数是正方形，写 [宽, 高] 是长方形。
pub fn dims(recipe: &Value) -> (usize, usize) {
    match recipe.get("size") {
        Some(Value::Array(a)) if a.len() == 2 => (
            a[0].as_u64().unwrap_or(48) as usize,
            a[1].as_u64().unwrap_or(48) as usize,
        ),
        Some(v) => {
            let n = v.as_u64().unwrap_or(48) as usize;
            (n, n)
        }
        None => (48, 48),
    }
}

struct Hit<'r> {
    ramp: &'r str,
    v: f64,
    spec: f64,
    shift: i64,
    tone: Option<i64>,
    depth: f64,
    who: usize,
    facing: f64,
}

#[derive(Clone)]
struct Px<'r> {
    ramp: &'r str,
    tone: i64,
    depth: f64,
    who: usize,
}

/// 出一张图：逐像素颜色（行优先），`None` 是透明。配方的默认值要先并好（组的 defaults）。
pub fn render(recipe: &Value, parts: &Parts, ramps: &Ramps) -> Result<Vec<Option<Rgb>>, String> {
    let id = recipe.get("id").and_then(Value::as_str).unwrap_or("?");
    let (n_w, m_h) = dims(recipe);
    let zoom = num(recipe, "zoom").unwrap_or(1.0);
    let rig = recipe.get("rig").and_then(Value::as_str).unwrap_or("");
    let find = |p: &str| -> Result<&Part, String> {
        let key = if p.contains('/') {
            p.to_string()
        } else {
            format!("{rig}/{p}")
        };
        parts.get(&key).ok_or_else(|| format!("{id}: 没有部件 {p}"))
    };
    // 每个部件：本体（摆放过的是一份改过坐标的副本），和它自己的阴影分级（没写就用配方的）。
    let mut list: Vec<(Cow<Part>, Option<f64>, Option<i64>, usize)> = Vec::new();
    for p in recipe
        .get("parts")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{id}: 没有 parts"))?
    {
        if let Some(name) = p.as_str() {
            let n = list.len();
            list.push((Cow::Borrowed(find(name)?), None, None, n));
            continue;
        }
        let name = p
            .get("p")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{id}: 部件要写名字"))?;
        let n = list.len();
        list.push((
            Cow::Owned(place(find(name)?, p, id)?),
            num(p, "cel"),
            p.get("steps").and_then(Value::as_i64),
            n,
        ));
    }
    list.sort_by_key(|p| p.0.layer); // 稳定排序，同图层保持配方里的先后
    let cel_of = |who: usize| {
        list.get(who)
            .and_then(|e| e.1)
            .or_else(|| num(recipe, "cel"))
    };
    let steps_of = |who: usize| {
        list.get(who)
            .and_then(|e| e.2)
            .or_else(|| recipe.get("steps").and_then(Value::as_i64))
    };
    let slots = recipe.get("slots");
    let resolve = |m: &str| -> Result<&str, String> {
        let name = if m.len() == 1 && SLOTS.contains(m) {
            slots
                .and_then(|s| s.get(m))
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{id}: 用了换色槽 {m}，配方没给"))?
        } else {
            m
        };
        ramps
            .get_key_value(name)
            .map(|(k, _)| k.as_str())
            .ok_or_else(|| format!("{id}: 色板里没有 {name}"))
    };
    let paints: Vec<&Shape> = list.iter().flat_map(|p| p.0.paints.iter()).collect();
    let scene = Scene::new(
        list.iter().map(|p| &*p.0).collect(),
        list.iter().map(|p| p.3).collect(),
        num(recipe, "cut"),
    );

    // 转成四分之三侧面：脸朝画面左侧（迎光），yaw 是度数。
    let yaw = rad(num(recipe, "yaw").unwrap_or(28.0));
    let pitch = rad(num(recipe, "pitch").unwrap_or(6.0));
    let (cy, sy, cp, sp) = (
        libm::cos(yaw),
        libm::sin(yaw),
        libm::cos(pitch),
        libm::sin(pitch),
    );
    let to_obj = |[x, y, z]: [f64; 3]| {
        let y1 = y * cp - z * sp;
        let z1 = y * sp + z * cp;
        [x * cy + z1 * sy, y1, -x * sy + z1 * cy]
    };
    // 镜头空间：x 右、y 下、z 朝观众。光从左上前方来，冷色反光从右后方来。
    let light = match recipe.get("light") {
        Some(v) => norm(vec3(v, id)?),
        None => norm([-0.62, -0.72, 0.55]),
    };
    let l = to_obj(light);
    let (ambient, key, bounce_k) = (
        num(recipe, "ambient").unwrap_or(0.2),
        num(recipe, "key").unwrap_or(0.8),
        num(recipe, "bounceK").unwrap_or(0.18),
    );
    // 点光源：[位置, 强度 k, 半径 r]，越近越亮，到半径为零。
    let mut points = Vec::new();
    for pt in recipe
        .get("points")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        points.push((
            vec3(pt.get("at").unwrap_or(&Value::Null), id)?,
            num(pt, "k").unwrap_or(0.0),
            num(pt, "r").unwrap_or(1.0),
        ));
    }
    let b = to_obj(norm([0.9, 0.1, -0.2]));
    let v = to_obj([0.0, 0.0, 1.0]);
    let dir = to_obj([0.0, 0.0, -1.0]);
    let hh = norm([l[0] + v[0], l[1] + v[1], l[2] + v[2]]);
    let oy = num(recipe, "offset").unwrap_or(0.0);

    let shade = |p: [f64; 3], mat: Option<&str>, who: usize, t: f64| -> Result<Hit, String> {
        let e = 0.15;
        let d = |x, y, z| scene.d(x, y, z);
        let n = norm([
            d(p[0] + e, p[1], p[2]) - d(p[0] - e, p[1], p[2]),
            d(p[0], p[1] + e, p[2]) - d(p[0], p[1] - e, p[2]),
            d(p[0], p[1], p[2] + e) - d(p[0], p[1], p[2] - e),
        ]);
        let (mut shift, mut tone) = (0, None);
        let base = mat;
        let mut mat = mat;
        for s in &paints {
            if let Some(on) = &s.on {
                if !on.iter().any(|o| Some(o.as_str()) == base) {
                    continue;
                }
            }
            if s.f(p[0], p[1], p[2]) < 0.0 {
                if s.mat.is_some() {
                    mat = s.mat.as_deref();
                }
                shift = s.shade;
                tone = s.tone;
            }
        }
        let ramp = resolve(mat.unwrap_or(""))?;
        // 投影：沿光线方向走，碰到东西就挡光（软边）。
        let mut lit: f64 = 1.0;
        let mut s = 0.6;
        let mut i = 0;
        while i < 48 && s < 30.0 {
            let h = d(
                p[0] + n[0] * 0.05 + l[0] * s,
                p[1] + n[1] * 0.05 + l[1] * s,
                p[2] + n[2] * 0.05 + l[2] * s,
            );
            lit = lit.min((10.0 * h) / s);
            if lit < 0.02 {
                break;
            }
            s += h.max(0.15);
            i += 1;
        }
        let lit = f64::max(0.0, f64::min(1.0, lit));
        // 遮蔽：沿法线往外探，探不远就是缝隙、下巴底下这种角落。
        let mut ao = 0.0;
        for i in 1..=4 {
            let fi = i as f64;
            ao += (fi * 0.7
                - d(
                    p[0] + n[0] * fi * 0.7,
                    p[1] + n[1] * fi * 0.7,
                    p[2] + n[2] * fi * 0.7,
                ))
                / f64::from(1u32 << i);
        }
        let ao = f64::max(0.0, 1.0 - ao * 0.9);
        let diff = f64::max(0.0, (dot(n, l) + 0.2) / 1.2);
        let spec = if ramps[ramp].shiny {
            libm::pow(f64::max(0.0, dot(n, hh)), 28.0) * lit
        } else {
            0.0
        };
        let bounce = f64::max(0.0, dot(n, b)) * libm::pow(1.0 - f64::max(0.0, dot(n, v)), 0.5);
        let mut val = (ambient + key * diff * lit) * (0.6 + 0.4 * ao) + bounce_k * bounce;
        for &(at, k, r) in &points {
            let (dx, dy, dz) = (at[0] - p[0], at[1] - p[1], at[2] - p[2]);
            let dl = len3(dx, dy, dz);
            let nd = f64::max(0.0, (n[0] * dx + n[1] * dy + n[2] * dz) / dl);
            val += k * nd * f64::max(0.0, 1.0 - dl / r) * (0.5 + 0.5 * ao);
        }
        Ok(Hit {
            ramp,
            v: val,
            spec,
            shift,
            tone,
            depth: t,
            who,
            facing: dot(n, v),
        })
    };
    let sample = |cx: f64, cyy: f64| -> Result<Option<Hit>, String> {
        let o = to_obj([cx, cyy + oy, 40.0]);
        let mut t = 0.0;
        let mut i = 0;
        while i < 160 && t < 80.0 {
            let p = [o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t];
            let (dist, mat, who) = scene.at(p[0], p[1], p[2]);
            if dist < 0.01 {
                return shade(p, mat, who, t).map(Some);
            }
            t += f64::max(dist * 0.8, 0.01);
            i += 1;
        }
        Ok(None)
    };

    let (nf, mf) = (n_w as f64, m_h as f64);
    // shadow: 地面高度（模型的 y）：不画东西本身，只出它落在这块地面上的影子，单色（墨线色）；
    // 网页把这张半透明地垫在东西下面。东西底下被自己挡住的那块也算影子。
    if let Some(gy) = num(recipe, "shadow") {
        let ink_name = recipe.get("ink").and_then(Value::as_str).unwrap_or("ink");
        let ink = ramps
            .get(ink_name)
            .ok_or_else(|| format!("{id}: 色板里没有 {ink_name}"))?
            .cols[0];
        let shaded = |cx: f64, cyy: f64| -> bool {
            let o = to_obj([cx, cyy + oy, 40.0]);
            if dir[1].abs() < 1e-9 {
                return false;
            }
            let t = (gy - o[1]) / dir[1];
            if t < 0.0 {
                return false;
            }
            let p = [o[0] + dir[0] * t, gy, o[2] + dir[2] * t];
            let mut s = 0.3;
            let mut i = 0;
            while i < 96 && s < 60.0 {
                let h = scene.d(p[0] + l[0] * s, p[1] + l[1] * s, p[2] + l[2] * s);
                if h < 0.02 {
                    return true;
                }
                s += h.max(0.1);
                i += 1;
            }
            false
        };
        let mut img = Vec::with_capacity(n_w * m_h);
        for j in 0..m_h {
            for i in 0..n_w {
                let n = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                    .iter()
                    .filter(|(sx, sy)| {
                        shaded(
                            (i as f64 + sx - nf / 2.0) / zoom,
                            (j as f64 + sy - mf / 2.0) / zoom,
                        )
                    })
                    .count();
                img.push((n >= 2).then_some(ink));
            }
        }
        return Ok(img);
    }
    // 2×2 采样：过半命中才算画上；颜色取多数。
    let mut px: Vec<Option<Px>> = Vec::with_capacity(n_w * m_h);
    for j in 0..m_h {
        for i in 0..n_w {
            let mut hits = Vec::with_capacity(4);
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                if let Some(h) = sample(
                    (i as f64 + sx - nf / 2.0) / zoom,
                    (j as f64 + sy - mf / 2.0) / zoom,
                )? {
                    hits.push(h);
                }
            }
            if hits.len() < 2 {
                px.push(None);
                continue;
            }
            // 票数最多的颜色；平票取先出现的
            let mut count: Vec<(&str, usize)> = Vec::new();
            for h in &hits {
                match count.iter_mut().find(|c| c.0 == h.ramp) {
                    Some(c) => c.1 += 1,
                    None => count.push((h.ramp, 1)),
                }
            }
            let ramp = count
                .iter()
                .fold(count[0], |a, &c| if c.1 > a.1 { c } else { a })
                .0;
            let hs: Vec<&Hit> = hits.iter().filter(|h| h.ramp == ramp).collect();
            let avg = |k: fn(&Hit) -> f64| hs.iter().fold(0.0, |a, h| a + k(h)) / hs.len() as f64;
            let h0 = hs[0];
            let mut tone: i64 = if ramps[ramp].glow {
                if avg(|h| h.facing) > 0.75 {
                    4
                } else {
                    3
                }
            } else {
                let v = avg(|h| h.v);
                let cel = cel_of(h0.who).filter(|c| *c != 0.0 && !c.is_nan());
                let t = if let Some(c) = cel {
                    if v < c {
                        1
                    } else {
                        3
                    }
                } else if steps_of(h0.who) == Some(3) {
                    if v < 0.36 {
                        1
                    } else if v < 0.7 {
                        2
                    } else {
                        3
                    }
                } else if v < 0.3 {
                    0
                } else if v < 0.46 {
                    1
                } else if v < 0.64 {
                    2
                } else if v < 0.86 {
                    3
                } else {
                    4
                };
                if avg(|h| h.spec) > 0.45 {
                    4
                } else {
                    t
                }
            };
            // 五官这种细线：哪个子采样点画到了就算这一格的。
            let line = hs
                .iter()
                .fold(h0, |a, h| if h.shift < a.shift { h } else { a });
            if let Some(t) = line.tone {
                tone = t;
            }
            tone = (tone + line.shift).clamp(0, 4);
            let depth = hs.iter().map(|h| h.depth).fold(f64::INFINITY, f64::min);
            px.push(Some(Px {
                ramp,
                tone,
                depth,
                who: h0.who,
            }));
        }
    }
    let at = |i: isize, j: isize| -> Option<&Px> {
        if i < 0 || j < 0 || i >= n_w as isize || j >= m_h as isize {
            None
        } else {
            px[j as usize * n_w + i as usize].as_ref()
        }
    };
    const NB: [(isize, isize); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    // 部件交界处深度跳得多，后面那一格压到最暗，前后才分得开。
    let mut out = px.clone();
    for j in 0..m_h as isize {
        for i in 0..n_w as isize {
            let Some(p) = at(i, j) else { continue };
            if ramps[p.ramp].glow {
                continue;
            }
            for (di, dj) in NB {
                if let Some(q) = at(i + di, j + dj) {
                    if q.who != p.who && p.depth - q.depth > 2.5 {
                        let o = out[j as usize * n_w + i as usize].as_mut().unwrap();
                        o.tone = o.tone.min(1);
                    }
                }
            }
        }
    }
    // edge: "flat"：贴着空白的那一圈取里面那格的色级（法线在边上会歪，按格拼的地板拼起来会出一圈暗线）。
    if recipe.get("edge").and_then(Value::as_str) == Some("flat") {
        let snap = out.clone();
        let get = |i: isize, j: isize| -> Option<&Px> {
            if i < 0 || j < 0 || i >= n_w as isize || j >= m_h as isize {
                None
            } else {
                snap[j as usize * n_w + i as usize].as_ref()
            }
        };
        for j in 0..m_h as isize {
            for i in 0..n_w as isize {
                let Some(p) = get(i, j) else { continue };
                for (di, dj) in NB {
                    if get(i + di, j + dj).is_some() {
                        continue;
                    }
                    if let Some(q) = get(i - di, j - dj).filter(|q| q.ramp == p.ramp) {
                        out[j as usize * n_w + i as usize].as_mut().unwrap().tone = q.tone;
                        break;
                    }
                }
            }
        }
    }
    // 外轮廓：墨线；挨着自发光的地方用发光色的暗级，像光晕。
    let ink_name = recipe.get("ink").and_then(Value::as_str).unwrap_or("ink");
    let ink = ramps
        .get(ink_name)
        .ok_or_else(|| format!("{id}: 色板里没有 {ink_name}"))?
        .cols[0];
    // 外轮廓：默认墨线；sel 用相邻那块自己色阶的最暗级；none 不描（按格拼的墙，接缝处不出线）。
    let sel = recipe.get("outline").and_then(Value::as_str) == Some("sel");
    let bare = recipe.get("outline").and_then(Value::as_str) == Some("none");
    let mood = Mood::of(recipe.get("mood").and_then(Value::as_str));
    let mut img = Vec::with_capacity(n_w * m_h);
    for j in 0..m_h as isize {
        for i in 0..n_w as isize {
            if let Some(p) = &out[j as usize * n_w + i as usize] {
                let r = &ramps[p.ramp];
                let c = r.cols[p.tone as usize];
                img.push(Some(if r.glow {
                    c
                } else {
                    mood.apply(c, p.tone as usize)
                }));
                continue;
            }
            let nb: Vec<&Px> = NB.iter().filter_map(|&(a, b)| at(i + a, j + b)).collect();
            if nb.is_empty() || bare {
                img.push(None);
            } else {
                img.push(Some(match nb.iter().find(|q| ramps[q.ramp].glow) {
                    Some(g) => ramps[g.ramp].cols[1],
                    None if sel => ramps[nb[0].ramp].cols[0],
                    None => ink,
                }));
            }
        }
    }
    Ok(img)
}

/// 摆放一个部件：配方里写成 `{"p": 名字, "at": [x,y,z], "s": 缩放, "yaw": 度数, "slots": {旧色: 新色}}`。
fn place(base: &Part, p: &Value, id: &str) -> Result<Part, String> {
    let a = match p.get("at") {
        Some(v) => vec3(v, id)?,
        None => [0.0; 3],
    };
    let k = num(p, "s").unwrap_or(1.0);
    let yr = rad(num(p, "yaw").unwrap_or(0.0));
    let (c, s) = (libm::cos(yr), libm::sin(yr));
    let slots = p.get("slots");
    let remap = |m: &String| -> String {
        slots
            .and_then(|sl| sl.get(m.as_str()))
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| m.clone())
    };
    let wrap = |sh: &Shape| -> Shape {
        let mut sh = sh.clone();
        sh.mat = sh.mat.as_ref().map(&remap);
        sh.on = sh.on.map(|on| on.iter().map(&remap).collect());
        let b = sh.bc;
        sh.bc = [
            a[0] + k * (b[0] * c + b[2] * s),
            a[1] + k * b[1],
            a[2] + k * (-b[0] * s + b[2] * c),
        ];
        sh.br *= k;
        sh.place = Some(Box::new(Place { a, k, c, s }));
        sh
    };
    Ok(Part {
        id: base.id.clone(),
        rig: base.rig.clone(),
        layer: base.layer,
        solids: base.solids.iter().map(wrap).collect(),
        paints: base.paints.iter().map(wrap).collect(),
        covers: base.covers.iter().map(wrap).collect(),
    })
}

/// 整张图的色调：把每一级往一个颜色混一点（自发光不混）。
enum Mood {
    None,
    Warm,
    Dusk,
    Cold,
    Toy,
}

fn mix(a: Rgb, b: [f64; 3], t: f64) -> Rgb {
    // 和 JS 的 Math.round 一样：.5 往上取
    let m = |x: u8, y: f64| (f64::from(x) + (y - f64::from(x)) * t + 0.5).floor() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

impl Mood {
    fn of(m: Option<&str>) -> Self {
        match m {
            Some("warm") => Mood::Warm,
            Some("dusk") => Mood::Dusk,
            Some("cold") => Mood::Cold,
            Some("toy") => Mood::Toy,
            _ => Mood::None,
        }
    }

    fn apply(&self, c: Rgb, tone: usize) -> Rgb {
        match self {
            Mood::None => c,
            Mood::Warm => {
                let sh = [0.42, 0.3, 0.12, 0.06, 0.1][tone];
                let to = if tone >= 3 {
                    [255.0, 222.0, 170.0]
                } else if tone == 2 {
                    [190.0, 120.0, 80.0]
                } else {
                    [92.0, 46.0, 36.0]
                };
                mix(c, to, sh)
            }
            Mood::Dusk => {
                // 傍晚：整体压暗，绿退下去；暗部往梅紫，亮部往橙（小镇傍晚版，#530）
                let (to, sh, dim) = [
                    ([40.0, 22.0, 52.0], 0.5, [0.58, 0.52, 0.72]),
                    ([62.0, 34.0, 74.0], 0.45, [0.6, 0.54, 0.72]),
                    ([96.0, 66.0, 116.0], 0.38, [0.6, 0.58, 0.76]),
                    ([170.0, 120.0, 150.0], 0.3, [0.64, 0.62, 0.76]),
                    ([230.0, 180.0, 160.0], 0.22, [0.7, 0.68, 0.78]),
                ][tone];
                let m = mix(c, to, sh);
                let d = |x: u8, k: f64| (f64::from(x) * k + 0.5).floor() as u8;
                [d(m[0], dim[0]), d(m[1], dim[1]), d(m[2], dim[2])]
            }
            Mood::Cold => mix(c, [40.0, 48.0, 80.0], [0.25, 0.2, 0.15, 0.1, 0.05][tone]),
            Mood::Toy => {
                let lift = mix(
                    c,
                    [255.0, 236.0, 214.0],
                    [0.1, 0.16, 0.18, 0.18, 0.12][tone],
                );
                mix(lift, [120.0, 64.0, 52.0], [0.3, 0.18, 0.0, 0.0, 0.0][tone])
            }
        }
    }
}

/// 出图成 RGBA（透明处全 0），给网页和出图工具用。
pub fn render_rgba(
    recipe: &Value,
    parts: &Parts,
    ramps: &Ramps,
) -> Result<(usize, usize, Vec<u8>), String> {
    let (w, h) = dims(recipe);
    let img = render(recipe, parts, ramps)?;
    let mut out = vec![0u8; w * h * 4];
    for (k, c) in img.iter().enumerate() {
        if let Some(c) = c {
            out[k * 4..k * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    Ok((w, h, out))
}

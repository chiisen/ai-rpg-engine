//! 地圖產生器：依種類產生一張保證可通行的草稿地圖，讓 AI 從草稿開始修，而不是從零畫 ASCII。

#![allow(clippy::needless_range_loop)] // 格子座標用索引寫比較好讀

use std::collections::{BTreeMap, VecDeque};

use crate::model::{Block, LegendEntry, MapDef, SpawnBlock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapKind {
    Village,
    Forest,
    Cave,
}

impl MapKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "village" => Ok(Self::Village),
            "forest" => Ok(Self::Forest),
            "cave" => Ok(Self::Cave),
            _ => Err(format!("kind 只能是 village、forest 或 cave，收到「{s}」")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    North,
    South,
    East,
    West,
}

impl Side {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "north" => Ok(Self::North),
            "south" => Ok(Self::South),
            "east" => Ok(Self::East),
            "west" => Ok(Self::West),
            _ => Err(format!("出口只能是 north、south、east、west，收到「{s}」")),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
        }
    }
}

pub struct GenOptions {
    pub id: String,
    pub name: Option<String>,
    pub kind: MapKind,
    pub width: usize,
    pub height: usize,
    pub seed: u64,
    pub exits: Vec<Side>,
}

/// 產生結果：地圖、實際用的種子、出口格座標。
pub struct Generated {
    pub map: MapDef,
    pub seed: u64,
    /// (方向, x, y)：邊緣上可以走出去的格子。
    pub exits: Vec<(&'static str, usize, usize)>,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }
}

type Grid = Vec<Vec<u8>>;

const WALKABLE: &[u8] = b".,g";

fn walkable(c: u8) -> bool {
    WALKABLE.contains(&c) || c.is_ascii_digit()
}

/// 產生地圖；不通的話換種子重試，最多 30 次。
pub fn generate(o: &GenOptions) -> Result<Generated, String> {
    if !(8..=64).contains(&o.width) || !(6..=48).contains(&o.height) {
        return Err("寬度要在 8～64、高度要在 6～48 之間".into());
    }
    let mut exits = o.exits.clone();
    exits.sort();
    exits.dedup();
    for attempt in 0..30u64 {
        let seed = o.seed.wrapping_add(attempt);
        if let Some(g) = try_generate(o, &exits, seed) {
            return Ok(g);
        }
    }
    Err("試了 30 個種子都產生不出可通行的地圖，請換大小或種類".into())
}

fn exit_cell(side: Side, w: usize, h: usize) -> ((usize, usize), (usize, usize)) {
    let (cx, cy) = (w / 2, h / 2);
    match side {
        Side::North => ((cx, 0), (cx, 1)),
        Side::South => ((cx, h - 1), (cx, h - 2)),
        Side::West => ((0, cy), (1, cy)),
        Side::East => ((w - 1, cy), (w - 2, cy)),
    }
}

fn try_generate(o: &GenOptions, exits: &[Side], seed: u64) -> Option<Generated> {
    let (w, h) = (o.width, o.height);
    let mut r = Rng(seed ^ 0x5EED);
    let (border, path) = match o.kind {
        MapKind::Village => (b'#', b','),
        MapKind::Forest => (b'T', b','),
        MapKind::Cave => (b'#', b'.'),
    };
    let mut g: Grid = vec![vec![b'.'; w]; h];
    // 底：洞窟先用細胞自動機長出岩壁
    if o.kind == MapKind::Cave {
        for row in g.iter_mut() {
            for c in row.iter_mut() {
                if r.chance(0.45) {
                    *c = b'#';
                }
            }
        }
        for _ in 0..4 {
            let prev = g.clone();
            for y in 0..h {
                for x in 0..w {
                    let mut walls = 0;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                            let outside = nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32;
                            if outside || prev[ny as usize][nx as usize] == b'#' {
                                walls += 1;
                            }
                        }
                    }
                    g[y][x] = if walls >= 5 { b'#' } else { b'.' };
                }
            }
        }
    }
    for x in 0..w {
        g[0][x] = border;
        g[h - 1][x] = border;
    }
    for row in g.iter_mut() {
        row[0] = border;
        row[w - 1] = border;
    }
    // 中心：村莊是廣場、森林是空地、洞窟是一塊空間
    let (cx, cy) = (w / 2, h / 2);
    let plaza = match o.kind {
        MapKind::Village => path,
        _ => b'.',
    };
    for y in cy.saturating_sub(1)..=(cy + 1).min(h - 2) {
        for x in cx.saturating_sub(1)..=(cx + 1).min(w - 2) {
            g[y][x] = plaza;
        }
    }
    // 出口與通往中心的小路
    let mut exit_cells = Vec::new();
    let mut spawns: Vec<(String, usize, usize)> = vec![("default".into(), cx, cy)];
    for &side in exits {
        let ((ex, ey), (ix, iy)) = exit_cell(side, w, h);
        g[ey][ex] = path;
        carve(&mut g, &mut r, (ix, iy), (cx, cy), path);
        exit_cells.push((side.name(), ex, ey));
        spawns.push((format!("from_{}", side.name()), ix, iy));
    }
    // 裝飾：只放在一般地面上，不擋路
    let reserved = |x: usize, y: usize, g: &Grid| {
        g[y][x] != b'.'
            || spawns
                .iter()
                .any(|(_, sx, sy)| sx.abs_diff(x) <= 1 && sy.abs_diff(y) <= 1)
            || (x.abs_diff(cx) <= 2 && y.abs_diff(cy) <= 2)
    };
    let near_path = |x: usize, y: usize, g: &Grid| {
        [(0i32, -1i32), (0, 1), (-1, 0), (1, 0)]
            .iter()
            .any(|(dx, dy)| {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                g.get(ny as usize).and_then(|r| r.get(nx as usize)) == Some(&path)
            })
    };
    match o.kind {
        MapKind::Village => {
            // 水池
            let (pw, ph) = (3 + r.below(2), 2 + r.below(2));
            for _ in 0..20 {
                let (px, py) = (1 + r.below(w - pw - 2), 1 + r.below(h - ph - 2));
                let ok = (py..py + ph + 1).all(|y| {
                    (px.saturating_sub(1)..px + pw + 1)
                        .all(|x| !reserved(x, y, &g) && !near_path(x, y, &g))
                });
                if ok {
                    for row in g.iter_mut().skip(py).take(ph) {
                        for c in row.iter_mut().skip(px).take(pw) {
                            *c = b'~';
                        }
                    }
                    break;
                }
            }
            // 房子（issue #73）：3×2，門在下面一列中間，門前要能走
            let houses = if w * h >= 150 { 2 } else { 1 };
            let mut placed = 0;
            for _ in 0..40 {
                if placed >= houses || w < 7 || h < 6 {
                    break;
                }
                let (hx, hy) = (1 + r.below(w - 5), 2 + r.below(h - 4));
                // 房子本身加四周一圈都要是空地，門前那格要能走
                let free = (hy.saturating_sub(2)..=hy + 1).all(|y| {
                    (hx.saturating_sub(1)..=hx + 3).all(|x| y < h && x < w && !reserved(x, y, &g))
                });
                let front = hy + 1 < h - 1 && walkable(g[hy + 1][hx + 1]);
                if free && front {
                    for y in hy - 1..=hy {
                        for x in hx..hx + 3 {
                            g[y][x] = b'h';
                        }
                    }
                    g[hy][hx] = b'H';
                    g[hy][hx + 1] = b'.';
                    placed += 1;
                }
            }
            // 角落的樹
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let corner = (x <= 2 || x >= w - 3) && (y <= 2 || y >= h - 3);
                    let edge = x == 1 || y == 1 || x == w - 2 || y == h - 2;
                    let p = if corner {
                        0.6
                    } else if edge {
                        0.25
                    } else {
                        0.0
                    };
                    if p > 0.0 && !reserved(x, y, &g) && !near_path(x, y, &g) && r.chance(p) {
                        g[y][x] = b'T';
                    }
                }
            }
        }
        MapKind::Forest => {
            // 留幾塊空地（issue #72）：森林才不會整片塞滿樹
            let n_clear = (w * h / 120).max(1);
            let clearings: Vec<(usize, usize)> = (0..n_clear)
                .map(|_| {
                    (
                        2 + r.below(w.saturating_sub(4).max(1)),
                        2 + r.below(h.saturating_sub(4).max(1)),
                    )
                })
                .collect();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    if reserved(x, y, &g) || near_path(x, y, &g) {
                        continue;
                    }
                    let open = clearings.iter().any(|&(cx, cy)| {
                        let (dx, dy) = (x as f32 - cx as f32, (y as f32 - cy as f32) * 1.4);
                        dx * dx + dy * dy < 6.5
                    });
                    if open {
                        continue;
                    }
                    if r.chance(0.30) {
                        g[y][x] = b'T';
                    } else if r.chance(0.35) {
                        g[y][x] = b'g';
                    }
                }
            }
        }
        MapKind::Cave => {}
    }
    // 出生點放到格子上（數字暫代，之後換成 legend 字母）
    for (i, (_, x, y)) in spawns.iter().enumerate() {
        g[*y][*x] = b'0' + i as u8;
    }
    // 檢查：所有出生點和出口都從預設出生點走得到
    let reach = flood(&g, (cx, cy));
    let all_ok = spawns.iter().all(|(_, x, y)| reach[*y][*x])
        && exit_cells.iter().all(|(_, x, y)| reach[*y][*x]);
    if !all_ok {
        return None;
    }
    // 洞窟：走不到的小洞填成岩壁
    if o.kind == MapKind::Cave {
        for y in 0..h {
            for x in 0..w {
                if walkable(g[y][x]) && !reach[y][x] {
                    g[y][x] = b'#';
                }
            }
        }
    }

    let floor = if o.kind == MapKind::Cave {
        "floor_stone"
    } else {
        "grass"
    };
    let mut legend: BTreeMap<String, LegendEntry> = BTreeMap::new();
    let mut rows = Vec::new();
    for row in &g {
        let mut s = String::new();
        for &c in row {
            let ch = if c.is_ascii_digit() {
                let i = (c - b'0') as usize;
                let letter = if i == 0 {
                    '@'
                } else {
                    match spawns[i].0.as_str() {
                        "from_north" => 'N',
                        "from_south" => 'S',
                        "from_east" => 'E',
                        _ => 'W',
                    }
                };
                legend.insert(
                    letter.to_string(),
                    LegendEntry::Block(Block::Spawn(SpawnBlock {
                        spawn: spawns[i].0.clone(),
                        tile: None,
                    })),
                );
                letter
            } else {
                c as char
            };
            s.push(ch);
        }
        rows.push(s);
    }
    let tile_of = |c: u8| -> &'static str {
        match (c, o.kind) {
            (b'#', _) => "wall",
            (b'.', MapKind::Cave) => "floor_stone",
            (b'.', _) => "grass",
            (b',', _) => "dirt",
            (b'g', _) => "grass_tall",
            (b'T', _) => "tree",
            (b'~', _) => "water",
            _ => "grass",
        }
    };
    if g.iter().flatten().any(|&c| c == b'H') {
        legend.insert(
            "H".into(),
            LegendEntry::Block(Block::Building(crate::model::BuildingBlock {
                building: crate::model::BuildingStyle::House,
                width: Some(3),
                height: Some(2),
                door: None,
                wall: None,
                roof: None,
                tile: None,
            })),
        );
    }
    for row in &g {
        for &c in row {
            if !c.is_ascii_digit() && c != b'H' {
                legend
                    .entry((c as char).to_string())
                    .or_insert_with(|| LegendEntry::Tile(tile_of(c).to_string()));
            }
        }
    }
    let default_name = match o.kind {
        MapKind::Village => "新的村莊",
        MapKind::Forest => "新的森林",
        MapKind::Cave => "新的洞窟",
    };
    let music = match o.kind {
        MapKind::Village => "town",
        MapKind::Forest => "forest",
        MapKind::Cave => "cave",
    };
    Some(Generated {
        map: MapDef {
            cutscenes: Vec::new(),
            id: o.id.clone(),
            name: Some(o.name.clone().unwrap_or_else(|| default_name.to_string())),
            music: Some(music.to_string()),
            ambient: None,
            no_dash: false,
            lights: Vec::new(),
            floor: Some(floor.to_string()),
            grid: rows,
            legend,
            neighbors: None,
            weather: None,
            tint: None,
            overlay: Vec::new(),
            regions: Vec::new(),
            region: Default::default(),
            battle_background: None,
        },
        seed,
        exits: exit_cells,
    })
}

/// 往目標挖一條小路，橫走、直走隨機交替。
fn carve(g: &mut Grid, r: &mut Rng, from: (usize, usize), to: (usize, usize), path: u8) {
    let (mut x, mut y) = from;
    let (w, h) = (g[0].len(), g.len());
    loop {
        if g[y][x] != path && !(x == 0 || y == 0 || x == w - 1 || y == h - 1) {
            g[y][x] = path;
        }
        if (x, y) == to {
            break;
        }
        let horizontal = if x == to.0 {
            false
        } else if y == to.1 {
            true
        } else {
            r.chance(0.5)
        };
        if horizontal {
            x = if to.0 > x { x + 1 } else { x - 1 };
        } else {
            y = if to.1 > y { y + 1 } else { y - 1 };
        }
    }
}

fn flood(g: &Grid, start: (usize, usize)) -> Vec<Vec<bool>> {
    let (w, h) = (g[0].len(), g.len());
    let mut seen = vec![vec![false; w]; h];
    let mut q = VecDeque::from([start]);
    seen[start.1][start.0] = true;
    while let Some((x, y)) = q.pop_front() {
        for (dx, dy) in [(0i32, -1i32), (0, 1), (-1, 0), (1, 0)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let (nx, ny) = (nx as usize, ny as usize);
            if !seen[ny][nx] && walkable(g[ny][nx]) {
                seen[ny][nx] = true;
                q.push_back((nx, ny));
            }
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{template_project, validate};

    #[test]
    fn twenty_seeds_each_kind_are_valid_and_connected() {
        for kind in [MapKind::Village, MapKind::Forest, MapKind::Cave] {
            for seed in 0..20 {
                let o = GenOptions {
                    id: "gen_test".into(),
                    name: None,
                    kind,
                    width: 16 + (seed as usize % 3) * 4,
                    height: 10 + (seed as usize % 2) * 4,
                    seed,
                    exits: vec![Side::North, Side::South, Side::East, Side::West],
                };
                let g = generate(&o).unwrap_or_else(|e| panic!("{kind:?} {seed}: {e}"));
                assert_eq!(g.map.grid.len(), o.height);
                assert!(g.map.grid.iter().all(|r| r.len() == o.width));
                assert_eq!(g.exits.len(), 4);
                let mut p = template_project(None);
                p.maps.insert("gen_test".into(), g.map.clone());
                let r = validate(&p);
                assert!(
                    r.ok(),
                    "{kind:?} {seed}: {:?}\n{}",
                    r.errors,
                    g.map.grid.join("\n")
                );
                // 每個出口在邊上，而且是可以走的地面
                let game = crate::compile(&p);
                let m = &game.maps["gen_test"];
                for (_, x, y) in &g.exits {
                    let t = m.tile(*x as i32, *y as i32).unwrap();
                    assert!(game.walkable_tile(t), "{kind:?} {seed}: 出口 {t}");
                }
                assert_eq!(m.spawns.len(), 5);
            }
        }
    }

    #[test]
    fn rejects_bad_sizes_and_names() {
        let o = GenOptions {
            id: "x".into(),
            name: None,
            kind: MapKind::Village,
            width: 4,
            height: 4,
            seed: 1,
            exits: vec![],
        };
        assert!(generate(&o).is_err());
        assert!(MapKind::parse("castle").is_err());
        assert!(Side::parse("up").is_err());
    }

    #[test]
    fn same_seed_same_map() {
        let o = GenOptions {
            id: "x".into(),
            name: None,
            kind: MapKind::Forest,
            width: 20,
            height: 12,
            seed: 42,
            exits: vec![Side::East],
        };
        assert_eq!(
            generate(&o).unwrap().map.grid,
            generate(&o).unwrap().map.grid
        );
    }
}

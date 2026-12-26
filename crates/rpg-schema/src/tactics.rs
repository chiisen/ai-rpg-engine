//! 戰術格子戰鬥（戰棋，v0.9.0，issue #43）的戰場：地形、單位位置、移動範圍與距離。
//! 指令、傷害、狀態異常都沿用 battle.rs 的回合制，這裡只管格子。

use std::collections::{BTreeSet, VecDeque};

use crate::model::Enemy;

/// 隊員每回合能走的格數。
pub const MEMBER_MOVE: u32 = 4;
/// 站在樹林裡受到的傷害倍率。
pub const FOREST_GUARD: f64 = 0.75;
/// 戰場的大小限制（驗證也用）。
pub const MAX_W: usize = 16;
pub const MAX_H: usize = 10;

/// 不寫 field 時用的戰場。
pub const DEFAULT_FIELD: [&str; 6] = [
    "..........",
    ".a.T....e.",
    ".a...#..e.",
    ".a..T...e.",
    ".a.~~...e.",
    "......T...",
];

/// 戰場的地形。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Plain,
    /// 樹林：移動花 2 步，受到的傷害減兩成五。
    Forest,
    Rock,
    Water,
}

impl Ground {
    pub fn from_char(c: char) -> Option<Ground> {
        Some(match c {
            '.' | 'a' | 'e' => Ground::Plain,
            'T' => Ground::Forest,
            '#' => Ground::Rock,
            '~' => Ground::Water,
            _ => return None,
        })
    }

    pub fn passable(self) -> bool {
        matches!(self, Ground::Plain | Ground::Forest)
    }

    fn cost(self) -> u32 {
        if self == Ground::Forest {
            2
        } else {
            1
        }
    }
}

/// 戰術戰場與雙方的位置。
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub w: i32,
    pub h: i32,
    pub ground: Vec<Ground>,
    /// 每位隊員的位置（編號同 Engine::member）。
    pub members: Vec<(i32, i32)>,
    /// 每隻怪的位置（編號同 Battle::enemies）。
    pub foes: Vec<(i32, i32)>,
    pub foe_move: Vec<u32>,
    pub foe_range: Vec<u32>,
    /// 移動階段的游標。
    pub cursor: (i32, i32),
    /// 這位隊員移動前的位置（取消時回去）。
    pub from: (i32, i32),
    /// 這位隊員能走到的格子。
    pub reach: Vec<(i32, i32)>,
}

/// 兩格的距離（只能上下左右走）。
pub fn dist(a: (i32, i32), b: (i32, i32)) -> u32 {
    a.0.abs_diff(b.0) + a.1.abs_diff(b.1)
}

impl Grid {
    /// 建立戰場：field 是空的就用內建戰場。起始位置不夠時，放在最近的空格。
    pub fn new(field: &[String], members: usize, foes: &[Enemy]) -> Grid {
        let rows: Vec<String> = if field.is_empty() {
            DEFAULT_FIELD.iter().map(|s| s.to_string()).collect()
        } else {
            field.to_vec()
        };
        let h = rows.len().max(1) as i32;
        let w = rows
            .iter()
            .map(|r| r.chars().count())
            .max()
            .unwrap_or(1)
            .max(1) as i32;
        let mut ground = vec![Ground::Plain; (w * h) as usize];
        let (mut a, mut e) = (Vec::new(), Vec::new());
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                let p = (x as i32, y as i32);
                ground[(p.1 * w + p.0) as usize] = Ground::from_char(c).unwrap_or(Ground::Plain);
                match c {
                    'a' => a.push(p),
                    'e' => e.push(p),
                    _ => {}
                }
            }
        }
        if a.is_empty() {
            a.push((0, h / 2));
        }
        if e.is_empty() {
            e.push((w - 1, h / 2));
        }
        let mut g = Grid {
            w,
            h,
            ground,
            members: Vec::new(),
            foes: Vec::new(),
            foe_move: foes.iter().map(|f| f.moves()).collect(),
            foe_range: foes.iter().map(|f| f.range()).collect(),
            cursor: (0, 0),
            from: (0, 0),
            reach: Vec::new(),
        };
        let mut used = BTreeSet::new();
        for i in 0..members {
            let p = g.place(a.get(i).copied().unwrap_or(a[0]), &used);
            used.insert(p);
            g.members.push(p);
        }
        for i in 0..foes.len() {
            let p = g.place(e.get(i).copied().unwrap_or(e[0]), &used);
            used.insert(p);
            g.foes.push(p);
        }
        g
    }

    /// 從 want 開始找最近、能站、沒人用的格子。
    fn place(&self, want: (i32, i32), used: &BTreeSet<(i32, i32)>) -> (i32, i32) {
        let mut seen = BTreeSet::from([want]);
        let mut q = VecDeque::from([want]);
        while let Some(p) = q.pop_front() {
            if self.ground(p).passable() && !used.contains(&p) {
                return p;
            }
            for n in neighbors(p) {
                if self.inside(n) && seen.insert(n) {
                    q.push_back(n);
                }
            }
        }
        want
    }

    pub fn inside(&self, p: (i32, i32)) -> bool {
        p.0 >= 0 && p.1 >= 0 && p.0 < self.w && p.1 < self.h
    }

    /// 地形；格子外當作岩石。
    pub fn ground(&self, p: (i32, i32)) -> Ground {
        if self.inside(p) {
            self.ground[(p.1 * self.w + p.0) as usize]
        } else {
            Ground::Rock
        }
    }

    /// 從 start 走 steps 步以內能停的格子（不能穿過或停在別的單位上），依距離排序，第一格是 start。
    pub fn reachable(
        &self,
        start: (i32, i32),
        steps: u32,
        blocked: &BTreeSet<(i32, i32)>,
    ) -> Vec<(i32, i32)> {
        let mut best = std::collections::BTreeMap::from([(start, 0u32)]);
        let mut order = vec![start];
        let mut q = VecDeque::from([start]);
        while let Some(p) = q.pop_front() {
            let used = best[&p];
            for n in neighbors(p) {
                let g = self.ground(n);
                if !g.passable() || blocked.contains(&n) {
                    continue;
                }
                let c = used + g.cost();
                if c > steps || best.get(&n).is_some_and(|&b| b <= c) {
                    continue;
                }
                if !best.contains_key(&n) {
                    order.push(n);
                }
                best.insert(n, c);
                q.push_back(n);
            }
        }
        order.sort_by_key(|p| best[p]);
        order
    }

    /// 地形影響的傷害倍率。
    pub fn cover(&self, p: (i32, i32)) -> f64 {
        if self.ground(p) == Ground::Forest {
            FOREST_GUARD
        } else {
            1.0
        }
    }
}

pub fn neighbors(p: (i32, i32)) -> [(i32, i32); 4] {
    [
        (p.0, p.1 - 1),
        (p.0, p.1 + 1),
        (p.0 - 1, p.1),
        (p.0 + 1, p.1),
    ]
}

/// 驗證 field：寬高、字元、雙方能不能碰面。回傳錯誤訊息。
pub fn check_field(rows: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if rows.is_empty() {
        return out;
    }
    let w = rows[0].chars().count();
    if rows.iter().any(|r| r.chars().count() != w) {
        out.push("field 每一列要一樣長".into());
    }
    if !(4..=MAX_W).contains(&w) || !(3..=MAX_H).contains(&rows.len()) {
        out.push(format!(
            "field 大小要在 4×3 到 {MAX_W}×{MAX_H} 之間（現在 {w}×{}）",
            rows.len()
        ));
    }
    for r in rows {
        if let Some(c) = r.chars().find(|c| Ground::from_char(*c).is_none()) {
            out.push(format!("field 有不認得的字元「{c}」（只能用 . T # ~ a e）"));
            return out;
        }
    }
    let count = |ch: char| rows.iter().map(|r| r.matches(ch).count()).sum::<usize>();
    if count('a') == 0 || count('e') == 0 {
        out.push("field 要有至少一個 a（我方）和一個 e（敵方）".into());
        return out;
    }
    if !out.is_empty() {
        return out;
    }
    // 我方走得到敵方旁邊嗎
    let g = Grid::new(rows, 0, &[]);
    let find = |ch: char| {
        rows.iter().enumerate().find_map(|(y, r)| {
            r.chars()
                .position(|c| c == ch)
                .map(|x| (x as i32, y as i32))
        })
    };
    let (a, e) = (find('a').unwrap(), find('e').unwrap());
    let all = g.reachable(a, u32::MAX / 2, &BTreeSet::new());
    if !all.iter().any(|p| dist(*p, e) <= 1) {
        out.push("field 的我方走不到敵方旁邊（被岩石或水隔開了）".into());
    }
    out
}

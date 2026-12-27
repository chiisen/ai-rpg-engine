//! 全專案驗證。錯誤會擋下寫入，警告不會。

use std::collections::{BTreeMap, BTreeSet};

use crate::issue::{suggest, valid_id, Issue, Report};
use crate::model::*;
use crate::project::Project;

/// 驗證整個專案（合併後的狀態）。
pub fn validate(p: &Project) -> Report {
    let mut v = Validator::new(p);
    v.run();
    let mut r = v.report;
    // 格式沒錯時再做語意檢查（軟鎖、旗標永遠不成立…），結果放在警告裡
    if r.ok() {
        r.warnings.extend(crate::lint::lint(p));
    }
    r
}

struct Validator<'a> {
    p: &'a Project,
    report: Report,
    tiles: BTreeMap<String, bool>,
    /// 地圖 → 出生點名稱
    spawns: BTreeMap<String, BTreeSet<String>>,
    npcs: BTreeMap<String, String>,
    item_sources: BTreeSet<String>,
    items_needed: Vec<(String, String)>,
    encounter_refs: BTreeSet<String>,
    map_targets: BTreeSet<String>,
    raw_scripts: usize,
    /// 編譯好的擴充腳本（issue #64），檢查 plugin 指令與條件呼叫的函式在不在。
    plugins: crate::plugins::Plugins,
}

impl<'a> Validator<'a> {
    fn new(p: &'a Project) -> Self {
        let mut tiles: BTreeMap<String, bool> = BUILTIN_TILES
            .iter()
            .map(|(n, w)| (n.to_string(), *w))
            .collect();
        for (n, t) in &p.config.tiles {
            tiles.insert(n.clone(), t.walkable);
        }
        Self {
            p,
            report: Report::default(),
            tiles,
            spawns: BTreeMap::new(),
            npcs: BTreeMap::new(),
            item_sources: BTreeSet::new(),
            items_needed: Vec::new(),
            encounter_refs: BTreeSet::new(),
            map_targets: BTreeSet::new(),
            raw_scripts: 0,
            plugins: crate::plugins::Plugins::build(&p.plugins),
        }
    }

    fn err(&mut self, code: &str, path: impl Into<String>, msg: impl Into<String>) {
        self.report.error(Issue::new(code, path, msg));
    }

    fn missing<'b, I: IntoIterator<Item = &'b str>>(
        &mut self,
        what: &str,
        id: &str,
        path: &str,
        candidates: I,
    ) {
        let hint = suggest(id, candidates);
        self.report
            .error(Issue::new("unknown_reference", path, format!("{what} {id} 不存在")).hint(hint));
    }

    fn check_id(&mut self, id: &str, path: &str) {
        if !valid_id(id) {
            self.report.error(
                Issue::new("invalid_id", path, format!("ID「{id}」格式不對"))
                    .hint("ID 必須是小寫英文字母開頭，只能用小寫英文、數字、底線，最長 48 字"),
            );
        }
    }

    fn run(&mut self) {
        // 先收集各地圖的出生點與 NPC，供跨檔案引用檢查。
        self.collect_globals();
        self.check_config();
        self.check_plugins();
        let names: Vec<String> = self.p.config.characters.keys().cloned().collect();
        for n in names {
            self.check_id(&n, &format!("project.json.characters.{n}"));
        }
        let map_ids: Vec<String> = self.p.maps.keys().cloned().collect();
        for id in &map_ids {
            self.check_map(id);
            self.check_cutscenes(id);
        }
        self.check_dialogues();
        self.check_quests();
        self.check_data();
        self.check_reachability();
        if self.raw_scripts > 0 {
            self.report.warn(
                Issue::new(
                    "raw_script_used",
                    "",
                    format!("萬用後門 script 積木用了 {} 次", self.raw_scripts),
                )
                .hint("如果常用同一種寫法，考慮升級成正式積木"),
            );
        }
    }

    fn collect_globals(&mut self) {
        for (mid, m) in &self.p.maps {
            let mut names = BTreeSet::new();
            for (letter, e) in &m.legend {
                match e {
                    LegendEntry::Block(Block::Spawn(s)) => {
                        if !names.insert(s.spawn.clone()) {
                            self.report.error(Issue::new(
                                "duplicate_id",
                                format!("maps/{mid}.legend.{letter}"),
                                format!("地圖 {mid} 的出生點 {} 重複", s.spawn),
                            ));
                        }
                    }
                    LegendEntry::Block(Block::Npc(n)) => {
                        if let Some(prev) = self.npcs.insert(n.npc.clone(), mid.clone()) {
                            self.report.error(Issue::new(
                                "duplicate_id",
                                format!("maps/{mid}.legend.{letter}"),
                                format!("NPC {} 已經在地圖 {prev} 定義過", n.npc),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            self.spawns.insert(mid.clone(), names);
        }
    }

    /// 介面設定（v0.8.8）：顏色格式與數值範圍。
    /// 共用事件：ID、指令、自動條件，以及互相呼叫的無限迴圈。
    fn check_common_events(&mut self) {
        let events = self.p.config.common_events.clone();
        for (id, ce) in &events {
            let base = format!("project.common_events.{id}");
            self.check_id(id, &base);
            self.check_steps(&ce.steps, &format!("{base}.steps"));
            if let Some(w) = &ce.auto_when {
                self.check_condition(w, &format!("{base}.auto_when"));
            }
        }
        // 找環：A 呼叫 B、B 又呼叫 A
        fn calls(steps: &[Step], out: &mut Vec<String>) {
            for s in steps {
                match s {
                    Step::Call { event } => out.push(event.clone()),
                    Step::If {
                        then, otherwise, ..
                    }
                    | Step::Random {
                        then, otherwise, ..
                    } => {
                        calls(then, out);
                        calls(otherwise, out);
                    }
                    Step::Timer { on_end, .. } => calls(on_end, out),
                    _ => {}
                }
            }
        }
        let graph: BTreeMap<String, Vec<String>> = events
            .iter()
            .map(|(id, ce)| {
                let mut v = Vec::new();
                calls(&ce.steps, &mut v);
                (id.clone(), v)
            })
            .collect();
        for start in graph.keys() {
            let mut stack = vec![(start.clone(), vec![start.clone()])];
            let mut seen = BTreeSet::new();
            while let Some((at, path)) = stack.pop() {
                for next in graph.get(&at).into_iter().flatten() {
                    if next == start {
                        let mut chain = path.clone();
                        chain.push(next.clone());
                        self.report.error(
                            Issue::new(
                                "call_loop",
                                format!("project.common_events.{start}"),
                                format!("共用事件會無限互相呼叫：{}", chain.join(" → ")),
                            )
                            .hint("把其中一個 call 改成條件成立才呼叫（if），或拆掉這個環"),
                        );
                        return;
                    }
                    if seen.insert(next.clone()) {
                        let mut p = path.clone();
                        p.push(next.clone());
                        stack.push((next.clone(), p));
                    }
                }
            }
        }
    }

    fn check_ui(&mut self) {
        let ui = self.p.config.ui.clone();
        for (k, v) in ui.colors.entries() {
            if let Some(v) = v {
                if parse_color(v).is_none() {
                    self.report.error(
                        Issue::new(
                            "invalid_value",
                            format!("project.json.ui.colors.{k}"),
                            format!("顏色「{v}」看不懂"),
                        )
                        .hint("寫成 \"#RRGGBB\" 或 \"#RRGGBBAA\"，例如 \"#ffd27a\""),
                    );
                }
            }
        }
        if let Some(f) = ui.font_scale {
            if !(0.8..=1.3).contains(&f) {
                self.err(
                    "invalid_value",
                    "project.json.ui.font_scale",
                    "font_scale 要在 0.8 到 1.3 之間",
                );
            }
        }
        if let Some(f) = ui.dialogue.font_size {
            if !(12.0..=24.0).contains(&f) {
                self.err(
                    "invalid_value",
                    "project.json.ui.dialogue.font_size",
                    "font_size 要在 12 到 24 之間",
                );
            }
        }
    }

    fn check_config(&mut self) {
        self.check_ui();
        self.check_common_events();
        let gen_colors: Vec<(String, Option<String>)> = self
            .p
            .config
            .monsters
            .iter()
            .flat_map(|(n, m)| {
                [
                    (format!("project.monsters.{n}.color"), Some(m.color.clone())),
                    (format!("project.monsters.{n}.color2"), m.color2.clone()),
                ]
            })
            .chain(self.p.config.tile_gen.iter().flat_map(|(n, t)| {
                [
                    (format!("project.tile_gen.{n}.color"), Some(t.color.clone())),
                    (format!("project.tile_gen.{n}.color2"), t.color2.clone()),
                ]
            }))
            .collect();
        for (path, c) in gen_colors {
            if let Some(c) = c {
                if crate::effects::parse_color(&c).is_none() {
                    self.err("invalid_value", path, format!("顏色 {c} 要寫成 #RRGGBB"));
                }
            }
        }
        let effects = self.p.config.effects.clone();
        for (name, fx) in &effects {
            let base = format!("project.effects.{name}");
            for (field, c) in [("color", Some(&fx.color)), ("color2", fx.color2.as_ref())] {
                if let Some(c) = c {
                    if crate::effects::parse_color(c).is_none() {
                        self.err(
                            "invalid_value",
                            format!("{base}.{field}"),
                            format!("顏色 {c} 要寫成 #RRGGBB"),
                        );
                    }
                }
            }
            if fx
                .count
                .is_some_and(|n| n == 0 || n > crate::effects::MAX_PARTICLES)
            {
                self.err(
                    "invalid_value",
                    format!("{base}.count"),
                    format!("粒子數量要在 1 到 {} 之間", crate::effects::MAX_PARTICLES),
                );
            }
        }
        if let Some(col) = self
            .p
            .config
            .title_screen
            .as_ref()
            .and_then(|t| t.color.clone())
        {
            if !col.starts_with('#') || crate::model::parse_tint(&col).is_none() {
                self.err(
                    "invalid_value",
                    "project.title_screen.color".to_string(),
                    format!("不認得的顏色 {col}：用 #RRGGBB"),
                );
            }
        }
        let c = &self.p.config;
        if let Some(t) = c.tile_size {
            if !crate::model::TILE_SIZES.contains(&t) {
                self.report.error(
                    Issue::new(
                        "bad_tile_size",
                        "project.tile_size",
                        format!("格子大小 {t} 不支援"),
                    )
                    .hint("tile_size 只能是 16、32 或 48".to_string()),
                );
            }
        }
        if !self.p.maps.contains_key(&c.start.map) {
            let hint = suggest(&c.start.map, self.p.maps.keys().map(String::as_str));
            self.report.error(
                Issue::new(
                    "start_missing",
                    "project.start.map",
                    format!("起點地圖 {} 不存在", c.start.map),
                )
                .hint(hint),
            );
        } else if !self.spawns[&c.start.map].contains(&c.start.spawn) {
            self.report.error(Issue::new(
                "start_missing",
                "project.start.spawn",
                format!("起點地圖 {} 沒有出生點 {}", c.start.map, c.start.spawn),
            ));
        }
        self.map_targets.insert(c.start.map.clone());
        for (i, s) in c.player.items.iter().enumerate() {
            self.item_sources.insert(s.item.clone());
            self.check_item_ref(&s.item, &format!("project.player.items[{i}]"));
        }
        let tile_names: Vec<String> = c.tiles.keys().cloned().collect();
        for n in tile_names {
            self.check_id(&n, &format!("project.tiles.{n}"));
        }
        if c.player.hp <= 0 {
            self.err("invalid_value", "project.player.hp", "玩家 HP 必須大於 0");
        }
    }

    fn check_tile(&mut self, name: &str, path: &str) {
        if !self.tiles.contains_key(name) {
            let hint = suggest(name, self.tiles.keys().map(String::as_str));
            self.report.error(
                Issue::new("unknown_tile", path, format!("圖塊 {name} 不存在"))
                    .hint(format!("{hint}；自訂圖塊請寫在 project.json 的 tiles")),
            );
        }
    }

    fn walkable(&self, tile: &str) -> bool {
        self.tiles.get(tile).copied().unwrap_or(false)
    }

    fn check_picture_nums(&mut self, scale: Option<f32>, opacity: Option<f32>, sp: &str) {
        if scale.is_some_and(|s| !(s > 0.0 && s <= 16.0)) {
            self.err(
                "invalid_value",
                format!("{sp}.scale"),
                "scale 要大於 0、最多 16",
            );
        }
        if opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
            self.err(
                "invalid_value",
                format!("{sp}.opacity"),
                "opacity 要在 0 到 1 之間",
            );
        }
    }

    fn check_battle_cond(&mut self, c: &crate::model::BattleCond, p: &str) {
        if c.hp_below.is_some_and(|r| !(0.0..=1.0).contains(&r)) {
            self.err(
                "invalid_value",
                format!("{p}.hp_below"),
                "hp_below 要在 0 到 1 之間（HP 比例）",
            );
        }
        if c.every == Some(0) {
            self.err("invalid_value", format!("{p}.every"), "every 至少 1");
        }
    }

    fn check_secs(&mut self, seconds: Option<f32>, sp: &str) {
        if seconds.is_some_and(|s| !(0.0..=10.0).contains(&s)) {
            self.err(
                "invalid_value",
                format!("{sp}.seconds"),
                "seconds 要在 0 到 10 之間",
            );
        }
    }

    /// 光源（issue #70）：位置在地圖裡、顏色格式、半徑範圍；圖塊的 light 也檢查顏色。
    fn check_lights(&mut self, mid: &str) {
        let m = &self.p.maps[mid];
        let base = format!("maps/{mid}");
        let h = m.grid.len() as i32;
        let w = m.grid.first().map(|r| r.chars().count()).unwrap_or(0) as i32;
        let mut problems = Vec::new();
        for (i, l) in m.lights.iter().enumerate() {
            let p = format!("{base}.lights[{i}]");
            if l.x < 0 || l.y < 0 || l.x >= w || l.y >= h {
                problems.push(Issue::new(
                    "invalid_value",
                    p.clone(),
                    format!("光源 ({}, {}) 在地圖外（{w}×{h}）", l.x, l.y),
                ));
            }
            if let Some(c) = &l.color {
                if crate::effects::parse_color(c).is_none() {
                    problems.push(Issue::new(
                        "invalid_value",
                        format!("{p}.color"),
                        format!("顏色 {c} 要寫成 #RRGGBB"),
                    ));
                }
            }
            if l.radius.is_some_and(|r| !(0.5..=12.0).contains(&r)) {
                problems.push(Issue::new(
                    "invalid_value",
                    format!("{p}.radius"),
                    "radius 要在 0.5 到 12 格之間",
                ));
            }
        }
        for p in problems {
            self.report.error(p);
        }
    }

    /// 多格建築（issue #73）：整棟要在地圖裡，佔的格子不能放其他積木（門那一格可以放 door）。
    fn check_buildings(&mut self, mid: &str) {
        let m = &self.p.maps[mid];
        let base = format!("maps/{mid}");
        let rows: Vec<Vec<char>> = m.grid.iter().map(|r| r.chars().collect()).collect();
        let w = rows.first().map(|r| r.len()).unwrap_or(0) as i32;
        let mut problems = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.iter().enumerate() {
                let Some(LegendEntry::Block(Block::Building(b))) = m.legend.get(&ch.to_string())
                else {
                    continue;
                };
                let d = crate::compile::BuildingDraw {
                    x: x as i32,
                    y: y as i32,
                    block: b.clone(),
                };
                let (bw, bh) = b.size();
                if x as i32 + bw > w || y as i32 + 1 - bh < 0 {
                    problems.push(Issue::new(
                        "building_out_of_map",
                        format!("{base}.grid[{y}]"),
                        format!(
                            "建築「{ch}」在 ({x}, {y})，往上 {bh} 格、往右 {bw} 格會超出地圖（字母放在建築的左下角）"
                        ),
                    ));
                    continue;
                }
                for (cx, cy) in d.cells() {
                    if (cx, cy) == (x as i32, y as i32) {
                        continue;
                    }
                    let other = rows[cy as usize][cx as usize];
                    if let Some(LegendEntry::Block(ob)) = m.legend.get(&other.to_string()) {
                        if !matches!(ob, Block::Building(_)) || other != *ch {
                            problems.push(Issue::new(
                                "block_under_building",
                                format!("{base}.grid[{cy}]"),
                                format!(
                                    "({cx}, {cy}) 的「{other}」（{}）被建築「{ch}」蓋住了；門在最下面一列第 {} 格",
                                    ob.kind(),
                                    b.door_x().map(|d| d.to_string()).unwrap_or_else(|| "（沒有門）".into())
                                ),
                            ));
                        }
                    }
                }
                for (field, c) in [("wall", &b.wall), ("roof", &b.roof)] {
                    if let Some(c) = c {
                        if crate::effects::parse_color(c).is_none() {
                            problems.push(Issue::new(
                                "invalid_value",
                                format!("{base}.legend.{ch}.{field}"),
                                format!("顏色 {c} 要寫成 #RRGGBB"),
                            ));
                        }
                    }
                }
            }
        }
        for p in problems {
            self.report.error(p);
        }
    }

    fn check_map(&mut self, mid: &str) {
        self.check_buildings(mid);
        self.check_lights(mid);
        let m = &self.p.maps[mid];
        let base = format!("maps/{mid}");
        if !m.overlay.is_empty() {
            let op = format!("{base}.overlay");
            if m.overlay.len() != m.grid.len() {
                self.err(
                    "invalid_value",
                    op.clone(),
                    format!(
                        "overlay 要和 grid 一樣 {} 列，現在 {} 列",
                        m.grid.len(),
                        m.overlay.len()
                    ),
                );
            }
            let width = m.grid.first().map(|r| r.chars().count()).unwrap_or(0);
            for (y, row) in m.overlay.iter().enumerate() {
                if row.chars().count() != width {
                    self.err(
                        "invalid_value",
                        format!("{op}[{y}]"),
                        format!("每列要 {width} 個字，這列 {} 個", row.chars().count()),
                    );
                }
                for ch in row.chars() {
                    if ch == '.' || ch == ' ' {
                        continue;
                    }
                    match m.legend.get(&ch.to_string()) {
                        Some(crate::model::LegendEntry::Tile(t)) => {
                            let t = t.clone();
                            self.check_tile(&t, &format!("{op}[{y}]"));
                        }
                        Some(_) => self.err(
                            "invalid_value",
                            format!("{op}[{y}]"),
                            format!("上層的 {ch} 對到積木；上層只能放圖塊"),
                        ),
                        None => self.err(
                            "unknown_reference",
                            format!("{op}[{y}]"),
                            format!("上層的 {ch} 不在 legend 裡（沒東西用 . ）"),
                        ),
                    }
                }
            }
        }
        if !m.regions.is_empty() || !m.region.is_empty() {
            let rp = format!("{base}.regions");
            let width = m.grid.first().map(|r| r.chars().count()).unwrap_or(0);
            if !m.regions.is_empty() && m.regions.len() != m.grid.len() {
                self.err(
                    "invalid_value",
                    rp.clone(),
                    format!(
                        "regions 要和 grid 一樣 {} 列，現在 {} 列",
                        m.grid.len(),
                        m.regions.len()
                    ),
                );
            }
            let mut used = std::collections::BTreeSet::new();
            for (y, row) in m.regions.iter().enumerate() {
                if row.chars().count() != width {
                    self.err(
                        "invalid_value",
                        format!("{rp}[{y}]"),
                        format!("每列要 {width} 個字，這列 {} 個", row.chars().count()),
                    );
                }
                used.extend(
                    row.chars()
                        .filter(|c| *c != '.' && *c != ' ')
                        .map(String::from),
                );
            }
            let regions: Vec<(String, crate::model::RegionDef)> = m
                .region
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (k, r) in regions {
                let p = format!("{base}.region.{k}");
                if !used.contains(&k) {
                    self.report.warn(Issue::new(
                        "unused_region",
                        &p,
                        format!("區域 {k} 沒有出現在 regions 裡"),
                    ));
                }
                for (i, enc) in r.encounters.iter().enumerate() {
                    self.encounter_refs.insert(enc.clone());
                    if !self.p.encounters.contains_key(enc) {
                        self.missing(
                            "遇敵組合",
                            enc,
                            &format!("{p}.encounters[{i}]"),
                            self.p.encounters.keys().map(String::as_str),
                        );
                    }
                }
                if r.rate.is_some_and(|x| !(0.0..=1.0).contains(&x)) {
                    self.err(
                        "invalid_value",
                        format!("{p}.rate"),
                        "rate 要在 0 到 1 之間",
                    );
                }
                self.check_steps(&r.on_enter, &format!("{p}.on_enter"));
            }
        }
        if let Some(t) = &m.tint {
            if crate::model::parse_tint(t).is_none() {
                self.err(
                    "invalid_value",
                    format!("{base}.tint"),
                    format!("不認得的色調 {t}：用 dusk、night、sepia、dark、none 或 #RRGGBBAA"),
                );
            }
        }
        self.check_id(mid, &base);
        self.check_tile(m.floor(), &format!("{base}.floor"));
        if let Some(nb) = &m.neighbors {
            for (side, target) in nb.all() {
                let np = format!("{base}.neighbors.{side}");
                self.map_targets.insert(target.clone());
                match self.p.maps.get(target) {
                    None => {
                        let hint = suggest(target, self.p.maps.keys().map(String::as_str));
                        self.report.error(
                            Issue::new(
                                "unknown_reference",
                                np,
                                format!("相鄰地圖 {target} 不存在"),
                            )
                            .hint(hint),
                        );
                    }
                    Some(t) => {
                        let back = match side {
                            "north" => "south",
                            "south" => "north",
                            "east" => "west",
                            _ => "east",
                        };
                        let returns = t.neighbors.as_ref().and_then(|n| {
                            n.all()
                                .into_iter()
                                .find(|(s, _)| *s == back)
                                .map(|(_, m)| m.clone())
                        });
                        if returns.as_deref() != Some(mid) {
                            self.report.warn(
                                Issue::new(
                                    "neighbor_one_way",
                                    np,
                                    format!("地圖 {target} 的 {back} 沒有接回 {mid}，玩家走過去會回不來"),
                                )
                                .hint(format!("在 {target} 加上 \"neighbors\": {{\"{back}\": \"{mid}\"}}")),
                            );
                        }
                    }
                }
            }
        }
        if m.grid.is_empty() {
            self.err("grid_empty", format!("{base}.grid"), "grid 不能是空的");
            return;
        }
        let width = m.grid[0].chars().count();
        let mut counts: BTreeMap<char, usize> = BTreeMap::new();
        for (y, row) in m.grid.iter().enumerate() {
            let len = row.chars().count();
            if len != width {
                self.report.error(
                    Issue::new(
                        "grid_row_length",
                        format!("{base}.grid[{y}]"),
                        format!("第 {y} 列有 {len} 個字元，第 0 列有 {width} 個"),
                    )
                    .hint("每列字元數必須相同"),
                );
            }
            for (x, ch) in row.chars().enumerate() {
                if !('!'..='~').contains(&ch) {
                    self.report.error(
                        Issue::new(
                            "grid_bad_char",
                            format!("{base}.grid[{y}]"),
                            format!("第 {y} 列第 {x} 欄的字元「{ch}」不是 ASCII 可列印字元"),
                        )
                        .hint("grid 只能用 ASCII 可列印字元，不能用空白或中文"),
                    );
                }
                *counts.entry(ch).or_default() += 1;
            }
        }
        for key in m.legend.keys() {
            if key.chars().count() != 1 {
                self.err(
                    "legend_key",
                    format!("{base}.legend.{key}"),
                    format!("legend 的鍵「{key}」必須剛好是一個字元"),
                );
            }
        }
        let legend_chars: BTreeSet<char> =
            m.legend.keys().filter_map(|k| k.chars().next()).collect();
        for ch in counts.keys() {
            if ('!'..='~').contains(ch) && !legend_chars.contains(ch) {
                self.report.error(
                    Issue::new(
                        "legend_missing",
                        format!("{base}.grid"),
                        format!("grid 用到字母「{ch}」，但 legend 沒有定義"),
                    )
                    .hint("在 legend 加上這個字母，值是圖塊名稱或積木物件"),
                );
            }
        }
        let entries: Vec<(String, LegendEntry)> = m
            .legend
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, entry) in entries {
            let ch = key.chars().next().unwrap_or(' ');
            let path = format!("{base}.legend.{key}");
            let used = counts.get(&ch).copied().unwrap_or(0);
            if used == 0 {
                self.report.warn(Issue::new(
                    "legend_unused",
                    path.clone(),
                    format!("legend 的「{key}」沒有在 grid 用到"),
                ));
            }
            match entry {
                LegendEntry::Tile(t) => self.check_tile(&t, &path),
                LegendEntry::Block(b) => {
                    if b.single_instance() && used > 1 {
                        self.report.error(
                            Issue::new(
                                "single_instance_repeated",
                                path.clone(),
                                format!("{} 積木的字母「{key}」在 grid 出現 {used} 次", b.kind()),
                            )
                            .hint("npc、chest、door、spawn、script 每個字母只能出現一次；要放多個就用不同字母"),
                        );
                    }
                    let tile = b.tile().unwrap_or(m.floor()).to_string();
                    if let Some(t) = b.tile() {
                        self.check_tile(t, &format!("{path}.tile"));
                    }
                    self.check_block(mid, &key, &b, &tile, &path);
                }
            }
        }
    }

    fn check_block(&mut self, mid: &str, letter: &str, b: &Block, tile: &str, path: &str) {
        match b {
            Block::Npc(n) => {
                self.check_id(&n.npc, &format!("{path}.npc"));
                self.check_condition(&n.hidden_when, &format!("{path}.hidden_when"));
                if let Some(talk) = &n.talk {
                    match talk {
                        Talk::One(d) => self.check_dialogue_ref(d, &format!("{path}.talk")),
                        Talk::Cases(cases) => {
                            for (i, c) in cases.iter().enumerate() {
                                let cp = format!("{path}.talk[{i}]");
                                self.check_condition(&c.when, &format!("{cp}.when"));
                                self.check_dialogue_ref(&c.dialogue, &format!("{cp}.dialogue"));
                            }
                        }
                    }
                }
                if let Some(mv) = &n.movement {
                    let mp = format!("{path}.movement");
                    match mv.kind {
                        crate::model::MoveKind::Patrol => {
                            let ok = mv.path.as_deref().is_some_and(|p| {
                                !p.is_empty() && p.chars().all(|c| Dir::from_letter(c).is_some())
                            });
                            if !ok {
                                self.report.error(
                                    Issue::new(
                                        "invalid_value",
                                        format!("{mp}.path"),
                                        "patrol 要寫 path，只能用 U、D、L、R",
                                    )
                                    .hint("例如 \"RRLL\"：往右兩格再走回來"),
                                );
                            }
                        }
                        crate::model::MoveKind::Random => {
                            if mv.radius() > 10 {
                                self.err("invalid_value", format!("{mp}.radius"), "radius 最多 10");
                            }
                        }
                    }
                    if !n.solid {
                        // 穿得過去的 NPC 走動不會擋路，不用檢查
                    } else if mv.kind == crate::model::MoveKind::Random && mv.radius() == 0 {
                        self.report.warn(Issue::new(
                            "movement_no_effect",
                            mp.clone(),
                            "radius 是 0，NPC 不會移動",
                        ));
                    }
                }
            }
            Block::Chest(c) => {
                self.item_sources.insert(c.chest.clone());
                self.check_item_ref(&c.chest, &format!("{path}.chest"));
                if let Some(id) = &c.id {
                    self.check_id(id, &format!("{path}.id"));
                }
                if c.count == 0 {
                    self.err("invalid_value", format!("{path}.count"), "count 必須至少 1");
                }
            }
            Block::Door(d) => {
                self.map_targets.insert(d.door.clone());
                self.check_spawn_ref(&d.door, &d.spawn, path);
                if let Some(k) = &d.locked_by {
                    self.items_needed
                        .push((k.clone(), format!("{path}.locked_by")));
                    self.check_item_ref(k, &format!("{path}.locked_by"));
                }
            }
            Block::EncounterZone(z) => {
                let list = z.encounter_zone.to_vec();
                if list.is_empty() {
                    self.err(
                        "invalid_value",
                        format!("{path}.encounter_zone"),
                        "至少要有一個遇敵組合",
                    );
                }
                for e in list {
                    self.encounter_refs.insert(e.clone());
                    if !self.p.encounters.contains_key(&e) {
                        self.missing(
                            "遇敵組合",
                            &e,
                            &format!("{path}.encounter_zone"),
                            self.p.encounters.keys().map(String::as_str),
                        );
                    }
                }
                let r = z.rate();
                if !(0.0..=1.0).contains(&r) {
                    self.err(
                        "invalid_value",
                        format!("{path}.rate"),
                        "rate 必須介於 0 到 1",
                    );
                }
            }
            Block::Gate(g) => {
                self.check_id(&g.gate, &format!("{path}.gate"));
                self.check_condition(&g.open_when, &format!("{path}.open_when"));
                if let Some(it) = &g.open_when.has_item {
                    self.items_needed
                        .push((it.clone(), format!("{path}.open_when")));
                }
                // 同一個 gate ID 不能出現在兩張地圖
                for (other, om) in &self.p.maps {
                    if other.as_str() >= mid {
                        continue;
                    }
                    let dup = om.legend.values().any(
                        |e| matches!(e, LegendEntry::Block(Block::Gate(og)) if og.gate == g.gate),
                    );
                    if dup {
                        self.report.error(Issue::new(
                            "duplicate_id",
                            path.to_string(),
                            format!("關卡 {} 已經在地圖 {other} 定義過", g.gate),
                        ));
                    }
                }
            }
            Block::Spawn(s) => {
                self.check_id(&s.spawn, &format!("{path}.spawn"));
                if !self.walkable(tile) {
                    self.report.error(
                        Issue::new(
                            "spawn_not_walkable",
                            path.to_string(),
                            format!("出生點 {} 底下的圖塊 {tile} 不可通行", s.spawn),
                        )
                        .hint("給 spawn 積木加上可通行的 tile，或改地圖的 floor"),
                    );
                }
            }
            Block::Shop(b) => {
                if b.shop.is_empty() {
                    self.err(
                        "invalid_value",
                        format!("{path}.shop"),
                        "商店至少要賣一樣道具",
                    );
                }
                for (i, it) in b.shop.iter().enumerate() {
                    self.item_sources.insert(it.clone());
                    self.check_item_ref(it, &format!("{path}.shop[{i}]"));
                }
                if let Some(id) = &b.id {
                    self.check_id(id, &format!("{path}.id"));
                }
            }
            Block::Inn(b) => {
                if b.inn < 0 {
                    self.err("invalid_value", format!("{path}.inn"), "旅館價格不能是負數");
                }
                if let Some(id) = &b.id {
                    self.check_id(id, &format!("{path}.id"));
                }
            }
            Block::Sign(b) => {
                if b.sign.trim().is_empty() {
                    self.err(
                        "invalid_value",
                        format!("{path}.sign"),
                        "告示牌文字不能是空的",
                    );
                }
                if let Some(id) = &b.id {
                    self.check_id(id, &format!("{path}.id"));
                }
            }
            Block::SavePoint(b) => {
                if !b.save_point {
                    self.report.warn(Issue::new(
                        "invalid_value",
                        format!("{path}.save_point"),
                        "save_point 寫 false 沒有意義；不要存檔點就把這個積木拿掉",
                    ));
                }
                if let Some(id) = &b.id {
                    self.check_id(id, &format!("{path}.id"));
                }
            }
            Block::Building(_) => {}
            Block::Vehicle(b) => {
                self.check_id(&b.vehicle, &format!("{path}.vehicle"));
                for (i, t) in b.on.iter().enumerate() {
                    self.check_tile(t, &format!("{path}.on[{i}]"));
                }
                self.check_condition(&b.board_when, &format!("{path}.board_when"));
                let under = Block::Vehicle(b.clone())
                    .tile()
                    .unwrap_or("water")
                    .to_string();
                if !b.on_tiles().contains(&under.as_str()) {
                    self.report.warn(Issue::new(
                        "vehicle_off_route",
                        path.to_string(),
                        format!(
                            "載具 {} 停在 {under} 上，但只能在 {} 上行駛",
                            b.vehicle,
                            b.on_tiles().join("、")
                        ),
                    ));
                }
            }
            Block::Script(s) => {
                self.raw_scripts += 1;
                if let Some(id) = &s.id {
                    self.check_id(id, &format!("{path}.id"));
                }
                let steps = s.script.clone();
                self.check_steps(&steps, &format!("{path}.script"));
            }
        }
        let _ = letter;
    }

    fn check_spawn_ref(&mut self, map: &str, spawn: &str, path: &str) {
        match self.spawns.get(map) {
            None => {
                let hint = suggest(map, self.p.maps.keys().map(String::as_str));
                self.report.error(
                    Issue::new("unknown_reference", path, format!("地圖 {map} 不存在")).hint(hint),
                );
            }
            Some(names) if !names.contains(spawn) => {
                let hint = format!(
                    "地圖 {map} 的出生點：{}",
                    names.iter().cloned().collect::<Vec<_>>().join("、")
                );
                self.report.error(
                    Issue::new(
                        "unknown_reference",
                        path,
                        format!("地圖 {map} 沒有出生點 {spawn}"),
                    )
                    .hint(format!(
                        "{hint}；在目標地圖放一個 {{\"spawn\": \"{spawn}\"}} 積木"
                    )),
                );
            }
            _ => {}
        }
    }

    fn check_item_ref(&mut self, id: &str, path: &str) {
        if !self.p.items.contains_key(id) {
            self.missing("道具", id, path, self.p.items.keys().map(String::as_str));
        }
    }

    fn check_dialogue_ref(&mut self, id: &str, path: &str) {
        if !self.p.dialogues.contains_key(id) {
            self.missing(
                "對話",
                id,
                path,
                self.p.dialogues.keys().map(String::as_str),
            );
        }
    }

    /// 外掛檔（issue #64）：名稱格式、腳本能不能編譯。
    fn check_plugins(&mut self) {
        let names: Vec<String> = self.p.plugins.keys().cloned().collect();
        for n in names {
            let path = crate::plugins::plugin_path(&n);
            self.check_id(&n, &path);
            if let Some(e) = self.plugins.errors.get(&n).cloned() {
                self.report.error(
                    Issue::new("plugin_error", path, format!("外掛腳本有錯：{e}"))
                        .hint("外掛用 Rhai 寫：https://rhai.rs/book/"),
                );
            }
        }
    }

    /// plugin 指令或條件呼叫的「外掛.函式」要存在，而且是兩個參數（game, args）的公開函式。
    fn check_plugin_call(&mut self, call: &str, path: &str) {
        let Some((p, f)) = crate::plugins::split_call(call) else {
            self.report.error(
                Issue::new("invalid_value", path, format!("run「{call}」格式不對"))
                    .hint("寫成「外掛.函式」，例如 guide.reward"),
            );
            return;
        };
        if !self.plugins.has_plugin(p) {
            self.missing("外掛", p, path, self.p.plugins.keys().map(String::as_str));
        } else if !self.plugins.errors.contains_key(p) && !self.plugins.has_fn(call) {
            self.report.error(
                Issue::new(
                    "unknown_reference",
                    path,
                    format!("外掛 {p} 沒有函式 {f}(game, args)"),
                )
                .hint("函式要有兩個參數 game、args，而且不能是 private"),
            );
        }
    }

    fn check_condition(&mut self, c: &Condition, path: &str) {
        if let Some(pc) = &c.plugin {
            self.check_plugin_call(&pc.run, &format!("{path}.plugin.run"));
        }
        let compares = c.at_least.is_some() || c.below.is_some() || c.equals.is_some();
        match (&c.var, compares) {
            (Some(v), _) if v.is_empty() => self.err("invalid_value", path, "var 不能是空字串"),
            (Some(_), false) => self.err(
                "condition_shape",
                path,
                "var 要搭配 at_least、below 或 equals 其中一個",
            ),
            (None, true) => self.err(
                "condition_shape",
                path,
                "at_least、below、equals 只能和 var 一起用",
            ),
            _ => {}
        }
        if let Some(it) = &c.has_item {
            self.check_item_ref(it, &format!("{path}.has_item"));
        } else if c.count.is_some() {
            self.err("condition_shape", path, "count 只能和 has_item 一起用");
        }
        match (&c.quest, &c.state) {
            (Some(q), Some(_)) => {
                if !self.p.quests.contains_key(q) {
                    self.missing(
                        "任務",
                        q,
                        &format!("{path}.quest"),
                        self.p.quests.keys().map(String::as_str),
                    );
                }
            }
            (Some(_), None) => self.err("condition_shape", path, "quest 條件必須同時寫 state"),
            (None, Some(_)) => self.err("condition_shape", path, "state 必須和 quest 一起用"),
            _ => {}
        }
        for (name, list) in [("all", &c.all), ("any", &c.any)] {
            if let Some(list) = list {
                for (i, sub) in list.iter().enumerate() {
                    self.check_condition(sub, &format!("{path}.{name}[{i}]"));
                }
            }
        }
        if let Some(m) = &c.in_party {
            if !self.p.config.companions.contains_key(m) {
                self.missing(
                    "夥伴",
                    m,
                    &format!("{path}.in_party"),
                    self.p.config.companions.keys().map(String::as_str),
                );
            }
        }
    }

    /// 過場劇情（v0.8.8）：ID 不重複、條件與指令正確。
    fn check_cutscenes(&mut self, mid: &str) {
        let list = self.p.maps[mid].cutscenes.clone();
        let mut ids = BTreeSet::new();
        for (i, c) in list.iter().enumerate() {
            let base = format!("maps/{mid}.cutscenes[{i}]");
            self.check_id(&c.id, &base);
            if !ids.insert(c.id.clone()) {
                self.err(
                    "duplicate_id",
                    base.clone(),
                    format!("地圖 {mid} 的過場 {} 重複", c.id),
                );
            }
            if c.steps.is_empty() {
                self.err(
                    "invalid_value",
                    format!("{base}.steps"),
                    "過場至少要有一個指令",
                );
            }
            if let Some(w) = &c.when {
                self.check_condition(w, &format!("{base}.when"));
            }
            self.check_steps(&c.steps, &format!("{base}.steps"));
        }
    }

    /// 過場指令的 who：player 或存在的 NPC ID。
    fn check_who(&mut self, who: &str, path: &str) {
        if who != "player" && !self.npcs.contains_key(who) {
            let mut all: Vec<&str> = vec!["player"];
            all.extend(self.npcs.keys().map(String::as_str));
            let hint = suggest(who, all);
            self.report.error(
                Issue::new("unknown_reference", path, format!("NPC {who} 不存在")).hint(hint),
            );
        }
    }

    fn check_steps(&mut self, steps: &[Step], path: &str) {
        for (i, s) in steps.iter().enumerate() {
            let sp = format!("{path}[{i}]");
            match s {
                Step::Say { dialogue } => self.check_dialogue_ref(dialogue, &sp),
                Step::GiveItem { item, .. } => {
                    self.item_sources.insert(item.clone());
                    self.check_item_ref(item, &sp);
                }
                Step::TakeItem { item, .. } => self.check_item_ref(item, &sp),
                Step::Teleport { map, spawn } => {
                    self.map_targets.insert(map.clone());
                    self.check_spawn_ref(map, spawn, &sp);
                }
                Step::Battle { encounter } => {
                    self.encounter_refs.insert(encounter.clone());
                    if !self.p.encounters.contains_key(encounter) {
                        self.missing(
                            "遇敵組合",
                            encounter,
                            &sp,
                            self.p.encounters.keys().map(String::as_str),
                        );
                    }
                }
                Step::If {
                    when,
                    then,
                    otherwise,
                } => {
                    self.check_condition(when, &format!("{sp}.when"));
                    self.check_steps(then, &format!("{sp}.then"));
                    self.check_steps(otherwise, &format!("{sp}.else"));
                }
                Step::SetFlag { flag, .. } => {
                    if flag.is_empty() {
                        self.err("invalid_value", sp, "flag 不能是空字串");
                    }
                }
                Step::InputName {
                    who,
                    max,
                    suggestions,
                } => {
                    if who != "player" && !self.p.config.companions.contains_key(who) {
                        self.missing(
                            "夥伴",
                            who,
                            &format!("{sp}.who"),
                            self.p.config.companions.keys().map(String::as_str),
                        );
                    }
                    let m = max.unwrap_or(8);
                    if !(1..=16).contains(&m) {
                        self.err(
                            "invalid_value",
                            format!("{sp}.max"),
                            "max 要在 1 到 16 之間",
                        );
                    }
                    if suggestions
                        .iter()
                        .any(|s| s.trim().is_empty() || s.chars().count() > m as usize)
                    {
                        self.err(
                            "invalid_value",
                            format!("{sp}.suggestions"),
                            format!("建議名字不能是空的，也不能超過 max（{m} 個字）"),
                        );
                    }
                }
                Step::InputNumber { var, digits } => {
                    if var.is_empty() {
                        self.err("invalid_value", sp.clone(), "var 不能是空字串");
                    }
                    if !(1..=8).contains(&digits.unwrap_or(4)) {
                        self.err(
                            "invalid_value",
                            format!("{sp}.digits"),
                            "digits 要在 1 到 8 之間",
                        );
                    }
                }
                Step::Plugin { run, .. } => self.check_plugin_call(run, &format!("{sp}.run")),
                Step::Call { event } => {
                    if !self.p.config.common_events.contains_key(event) {
                        self.missing(
                            "共用事件",
                            event,
                            &sp,
                            self.p.config.common_events.keys().map(String::as_str),
                        );
                    }
                }
                Step::SetVar { var, .. } => {
                    if var.is_empty() {
                        self.err("invalid_value", sp, "var 不能是空字串");
                    }
                }
                Step::Random {
                    chance,
                    then,
                    otherwise,
                } => {
                    if !(0.0..=1.0).contains(chance) {
                        self.err(
                            "invalid_value",
                            format!("{sp}.chance"),
                            "chance 要在 0 到 1 之間",
                        );
                    }
                    self.check_steps(then, &format!("{sp}.then"));
                    self.check_steps(otherwise, &format!("{sp}.else"));
                }
                Step::Timer {
                    action,
                    seconds,
                    on_end,
                } => {
                    if *action == crate::model::TimerAction::Start {
                        match seconds {
                            None => self.err(
                                "missing_field",
                                format!("{sp}.seconds"),
                                "timer start 要給 seconds（倒數幾秒）",
                            ),
                            Some(v) if !(*v > 0.0 && *v <= 86_400.0) => self.err(
                                "invalid_value",
                                format!("{sp}.seconds"),
                                "seconds 要大於 0、最多 86400（一天）",
                            ),
                            _ => {}
                        }
                    } else if seconds.is_some() || !on_end.is_empty() {
                        self.report.warn(Issue::new(
                            "unused_field",
                            &sp,
                            "timer stop 不用 seconds 和 on_end，會被忽略",
                        ));
                    }
                    self.check_steps(on_end, &format!("{sp}.on_end"));
                }
                Step::Sound { name } => {
                    let known = self.p.config.sounds.contains_key(name)
                        || crate::synth::builtin_sound(name).is_some();
                    if !known {
                        let mut all: Vec<&str> = crate::synth::SOUND_EVENTS.to_vec();
                        all.extend(self.p.config.sounds.keys().map(String::as_str));
                        self.report.error(
                            Issue::new("unknown_reference", sp, format!("音效 {name} 不存在"))
                                .hint(suggest(name, all)),
                        );
                    }
                }
                Step::JoinParty { member } | Step::LeaveParty { member } => {
                    if !self.p.config.companions.contains_key(member) {
                        self.missing(
                            "夥伴",
                            member,
                            &sp,
                            self.p.config.companions.keys().map(String::as_str),
                        );
                    }
                }
                Step::Move { who, path } => {
                    self.check_who(who, &format!("{sp}.who"));
                    if path.is_empty() || !path.chars().all(|c| Dir::from_letter(c).is_some()) {
                        self.report.error(
                            Issue::new(
                                "invalid_value",
                                format!("{sp}.path"),
                                format!("path「{path}」只能用 U、D、L、R"),
                            )
                            .hint("例如 \"UUR\"：往上兩格再往右一格"),
                        );
                    }
                }
                Step::Face { who, .. } => self.check_who(who, &format!("{sp}.who")),
                Step::Camera { to, who } => {
                    if let Some(w) = who {
                        self.check_who(w, &format!("{sp}.who"));
                    }
                    if to.is_some() && who.is_some() {
                        self.err("invalid_value", sp, "camera 的 to 和 who 只能擇一");
                    }
                }
                Step::Fade { seconds, .. } => {
                    if seconds.is_some_and(|s| !(0.0..=10.0).contains(&s)) {
                        self.err(
                            "invalid_value",
                            format!("{sp}.seconds"),
                            "seconds 要在 0 到 10 之間",
                        );
                    }
                }
                Step::Shake { power, seconds } => {
                    if power.is_some_and(|p| !(0.0..=32.0).contains(&p)) {
                        self.err(
                            "invalid_value",
                            format!("{sp}.power"),
                            "power 要在 0 到 32 之間",
                        );
                    }
                    self.check_secs(*seconds, &sp);
                }
                Step::Flash { color, seconds } => {
                    if let Some(c) = color {
                        if crate::model::parse_flash(c).is_none() {
                            self.err(
                                "invalid_value",
                                format!("{sp}.color"),
                                format!("不認得的顏色 {c}：用 white、red、yellow、blue、black 或 #RRGGBB"),
                            );
                        }
                    }
                    self.check_secs(*seconds, &sp);
                }
                Step::Tint { tint, seconds } => {
                    if tint != "map" && crate::model::parse_tint(tint).is_none() {
                        self.err(
                            "invalid_value",
                            format!("{sp}.tint"),
                            format!("不認得的色調 {tint}：用 dusk、night、sepia、dark、none、map 或 #RRGGBBAA"),
                        );
                    }
                    self.check_secs(*seconds, &sp);
                }
                Step::Weather { .. } | Step::Ending { .. } => {}
                Step::ShowPicture {
                    id,
                    image,
                    text,
                    scale,
                    opacity,
                    seconds,
                    ..
                } => {
                    if id.is_empty() || id == "all" {
                        self.err("invalid_value", format!("{sp}.id"), "id 不能是空字串或 all");
                    }
                    if image.is_some() == text.is_some() {
                        self.err(
                            "invalid_value",
                            sp.clone(),
                            "show_picture 要給 image（圖片）或 text（標題卡）其中一個",
                        );
                    }
                    self.check_picture_nums(*scale, *opacity, &sp);
                    self.check_secs(*seconds, &sp);
                }
                Step::MovePicture {
                    id,
                    scale,
                    opacity,
                    seconds,
                    ..
                } => {
                    if id.is_empty() {
                        self.err("invalid_value", format!("{sp}.id"), "id 不能是空字串");
                    }
                    self.check_picture_nums(*scale, *opacity, &sp);
                    self.check_secs(*seconds, &sp);
                }
                Step::HidePicture { seconds, .. } => self.check_secs(*seconds, &sp),
                Step::Wait { seconds } => {
                    if !(0.0..=10.0).contains(seconds) {
                        self.err(
                            "invalid_value",
                            format!("{sp}.seconds"),
                            "seconds 要在 0 到 10 之間",
                        );
                    }
                }
                Step::Toast { .. } | Step::GiveGold { .. } | Step::TakeGold { .. } | Step::Heal => {
                }
            }
        }
    }

    fn check_dialogues(&mut self) {
        let ids: Vec<String> = self.p.dialogues.keys().cloned().collect();
        for id in &ids {
            let d = self.p.dialogues[id].clone();
            let base = format!("dialogues.{id}");
            self.check_id(id, &base);
            if d.lines.is_empty() && d.choices.is_empty() {
                self.err(
                    "dialogue_empty",
                    base.clone(),
                    "對話至少要有一句 lines 或一個 choices",
                );
            }
            for (i, c) in d.choices.iter().enumerate() {
                let cp = format!("{base}.choices[{i}]");
                if let Some(n) = &c.next {
                    self.check_dialogue_ref(n, &format!("{cp}.next"));
                }
                self.check_steps(&c.actions, &format!("{cp}.do"));
                self.check_condition(&c.when, &format!("{cp}.when"));
            }
        }
        // 對話循環只警告
        for start in &ids {
            let mut seen = BTreeSet::new();
            let mut stack = vec![start.clone()];
            let mut cycle = false;
            while let Some(cur) = stack.pop() {
                if !seen.insert(cur.clone()) {
                    continue;
                }
                if let Some(d) = self.p.dialogues.get(&cur) {
                    for c in &d.choices {
                        if let Some(n) = &c.next {
                            if n == start {
                                cycle = true;
                            }
                            stack.push(n.clone());
                        }
                    }
                }
            }
            if cycle {
                self.report.warn(
                    Issue::new(
                        "dialogue_cycle",
                        format!("dialogues.{start}"),
                        format!("對話 {start} 透過選項的 next 會繞回自己"),
                    )
                    .hint("重複對話是正常的；只要確定有選項可以離開就好"),
                );
            }
        }
    }

    fn check_quests(&mut self) {
        let ids: Vec<String> = self.p.quests.keys().cloned().collect();
        for id in ids {
            let q = self.p.quests[&id].clone();
            let base = format!("quests.{id}");
            self.check_id(&id, &base);
            if !self.npcs.contains_key(&q.giver) {
                let names: Vec<String> = self.npcs.keys().cloned().collect();
                self.missing(
                    "NPC",
                    &q.giver,
                    &format!("{base}.giver"),
                    names.iter().map(String::as_str),
                );
            }
            self.check_condition(&q.requires, &format!("{base}.requires"));
            self.check_dialogue_ref(&q.offer, &format!("{base}.offer"));
            if let Some(d) = self.p.dialogues.get(&q.offer) {
                if !d.choices.is_empty() {
                    self.report.error(
                        Issue::new(
                            "quest_offer_has_choices",
                            format!("{base}.offer"),
                            format!("任務的 offer 對話 {} 不能有自己的選項", q.offer),
                        )
                        .hint("引擎會自動加上接受／拒絕選項；把 choices 拿掉，選項文字可用 accept_label、decline_label 改"),
                    );
                }
            }
            for (field, d) in [
                ("in_progress", &q.in_progress),
                ("turn_in", &q.turn_in),
                ("after", &q.after),
            ] {
                if let Some(d) = d {
                    self.check_dialogue_ref(d, &format!("{base}.{field}"));
                }
            }
            if q.objectives.is_empty() {
                self.err(
                    "invalid_value",
                    format!("{base}.objectives"),
                    "任務至少要有一個目標",
                );
            }
            for (i, o) in q.objectives.iter().enumerate() {
                let op = format!("{base}.objectives[{i}]");
                let n = [o.defeat.is_some(), o.collect.is_some(), o.talk.is_some()]
                    .iter()
                    .filter(|x| **x)
                    .count();
                if n != 1 {
                    self.report.error(Issue::new(
                        "objective_shape",
                        op.clone(),
                        "目標必須剛好寫 defeat、collect、talk 其中一個",
                    ));
                }
                if o.count == 0 {
                    self.err("invalid_value", format!("{op}.count"), "count 必須至少 1");
                }
                if let Some(e) = &o.defeat {
                    if !self.p.enemies.contains_key(e) {
                        self.missing(
                            "怪物",
                            e,
                            &format!("{op}.defeat"),
                            self.p.enemies.keys().map(String::as_str),
                        );
                    } else {
                        let in_any = self.p.encounters.values().any(|en| en.enemies.contains(e));
                        if !in_any {
                            self.report.warn(Issue::new(
                                "enemy_not_encountered",
                                format!("{op}.defeat"),
                                format!("怪物 {e} 不在任何遇敵組合裡，玩家打不到"),
                            ));
                        }
                    }
                }
                if let Some(it) = &o.collect {
                    self.items_needed
                        .push((it.clone(), format!("{op}.collect")));
                    self.check_item_ref(it, &format!("{op}.collect"));
                }
                if let Some(n) = &o.talk {
                    if !self.npcs.contains_key(n) {
                        let names: Vec<String> = self.npcs.keys().cloned().collect();
                        self.missing(
                            "NPC",
                            n,
                            &format!("{op}.talk"),
                            names.iter().map(String::as_str),
                        );
                    }
                }
            }
            self.check_steps(&q.on_accept, &format!("{base}.on_accept"));
            self.check_steps(&q.on_complete, &format!("{base}.on_complete"));
            for (i, s) in q.rewards.items.iter().enumerate() {
                self.item_sources.insert(s.item.clone());
                self.check_item_ref(&s.item, &format!("{base}.rewards.items[{i}]"));
            }
        }
    }

    fn check_data(&mut self) {
        let items: Vec<String> = self.p.items.keys().cloned().collect();
        for id in items {
            self.check_id(&id, &format!("data/items.{id}"));
        }
        let enemies: Vec<Enemy> = self.p.enemies.values().cloned().collect();
        for e in enemies {
            let base = format!("data/enemies.{}", e.id);
            self.check_id(&e.id, &base);
            if e.hp <= 0 {
                self.err("invalid_value", format!("{base}.hp"), "怪物 HP 必須大於 0");
            }
            if let Some(d) = &e.drop {
                self.item_sources.insert(d.clone());
                self.check_item_ref(d, &format!("{base}.drop"));
            }
            if let Some(r) = e.drop_rate {
                if !(0.0..=1.0).contains(&r) {
                    self.err(
                        "invalid_value",
                        format!("{base}.drop_rate"),
                        "drop_rate 必須介於 0 到 1",
                    );
                }
            }
        }
        let encs: Vec<Encounter> = self.p.encounters.values().cloned().collect();
        for en in encs {
            let base = format!("data/encounters.{}", en.id);
            self.check_id(&en.id, &base);
            // 戰鬥事件（issue #56）
            for (i, ev) in en.events.iter().enumerate() {
                let ep = format!("{base}.events[{i}]");
                self.check_battle_cond(&ev.when, &format!("{ep}.when"));
                if ev.when.enemy.is_some_and(|k| k >= en.enemies.len().min(4)) {
                    self.err(
                        "invalid_value",
                        format!("{ep}.when.enemy"),
                        format!("這場只有 {} 隻怪（從 0 開始數）", en.enemies.len().min(4)),
                    );
                }
                for (j, id) in ev.summon.iter().chain(ev.transform.iter()).enumerate() {
                    if !self.p.enemies.contains_key(id) {
                        self.missing(
                            "怪物",
                            id,
                            &format!("{ep}[{j}]"),
                            self.p.enemies.keys().map(String::as_str),
                        );
                    }
                }
                if ev.say.is_empty() && ev.summon.is_empty() && ev.transform.is_none() {
                    self.report.warn(Issue::new(
                        "empty_event",
                        &ep,
                        "事件沒有 say、summon 或 transform，不會有任何效果",
                    ));
                }
            }
            if en.enemies.is_empty() {
                self.err(
                    "invalid_value",
                    format!("{base}.enemies"),
                    "至少要有一隻怪物",
                );
            }
            if en.enemies.len() > 4 {
                self.report.warn(
                    Issue::new(
                        "too_many_enemies",
                        format!("{base}.enemies"),
                        format!(
                            "一場戰鬥最多 4 隻怪，第 5 隻以後不會出現（目前 {} 隻）",
                            en.enemies.len()
                        ),
                    )
                    .hint("把組合拆成兩個遇敵組合，放進同一個 encounter_zone"),
                );
            }
            for m in crate::tactics::check_field(&en.field) {
                self.err("invalid_field", format!("{base}.field"), m);
            }
            if !en.field.is_empty() && !en.tactics {
                self.report.warn(
                    Issue::new(
                        "field_unused",
                        format!("{base}.field"),
                        "寫了 field 但 tactics 不是 true，這場還是一般回合制",
                    )
                    .hint("要用戰術格子戰鬥就加上 \"tactics\": true"),
                );
            }
            for e in &en.enemies {
                if !self.p.enemies.contains_key(e) {
                    self.missing(
                        "怪物",
                        e,
                        &format!("{base}.enemies"),
                        self.p.enemies.keys().map(String::as_str),
                    );
                }
            }
            self.check_steps(&en.on_win, &format!("{base}.on_win"));
        }
        let skills: Vec<Skill> = self.p.skills.values().cloned().collect();
        for sk in skills {
            let base = format!("data/skills.{}", sk.id);
            self.check_id(&sk.id, &base);
            if let Some(fx) = &sk.effect {
                let builtin = ["fire", "ice", "thunder", "poison", "heal", "slash"];
                if !builtin.contains(&fx.as_str()) && !self.p.config.effects.contains_key(fx) {
                    let hint = suggest(
                        fx,
                        builtin
                            .iter()
                            .copied()
                            .chain(self.p.config.effects.keys().map(String::as_str)),
                    );
                    self.report.error(
                        Issue::new(
                            "unknown_ref",
                            format!("{base}.effect"),
                            format!("找不到特效 {fx}：內建 fire、ice、thunder、poison、heal、slash，或寫在 project.json 的 effects"),
                        )
                        .hint(hint),
                    );
                }
            }
            if sk.mp < 0 {
                self.err("invalid_value", format!("{base}.mp"), "mp 不能是負數");
            }
            match sk.kind {
                SkillKind::Attack if sk.power() <= 0.0 => self.err(
                    "invalid_value",
                    format!("{base}.power"),
                    "攻擊技能的 power 必須大於 0",
                ),
                SkillKind::Heal if sk.heal <= 0 => self.report.error(
                    Issue::new(
                        "invalid_value",
                        format!("{base}.heal"),
                        "回復技能的 heal 必須大於 0",
                    )
                    .hint("例如 \"heal\": 30"),
                ),
                SkillKind::Status if sk.inflict.is_none() => self.report.error(
                    Issue::new(
                        "invalid_value",
                        format!("{base}.inflict"),
                        "狀態技能要寫 inflict（附加的狀態）",
                    )
                    .hint("poison（中毒）、paralysis（麻痺）、sleep（睡眠）"),
                ),
                SkillKind::Buff if sk.buff.is_none() => self.report.error(
                    Issue::new(
                        "invalid_value",
                        format!("{base}.buff"),
                        "能力增減技能要寫 buff",
                    )
                    .hint("例如 \"buff\": {\"stat\": \"attack\", \"rate\": 1.3, \"turns\": 3}"),
                ),
                _ => {}
            }
            if let Some(bf) = &sk.buff {
                if !(bf.rate > 0.0 && bf.rate <= 4.0) || bf.rate == 1.0 {
                    self.err(
                        "invalid_value",
                        format!("{base}.buff.rate"),
                        "buff.rate 要在 0 到 4 之間、不能是 1（大於 1 加、小於 1 減）",
                    );
                }
            }
            if let Some(r) = sk.inflict_rate {
                if !(r > 0.0 && r <= 1.0) {
                    self.err(
                        "invalid_value",
                        format!("{base}.inflict_rate"),
                        "inflict_rate 要在 0 到 1 之間（不含 0）",
                    );
                }
            }
        }
        // 職業與裝備欄位（issue #55）
        let classes = self.p.config.classes.clone();
        for (cid, c) in &classes {
            for (i, l) in c.skills.iter().enumerate() {
                self.check_skill_ref(&l.skill, &format!("project.classes.{cid}.skills[{i}]"));
            }
        }
        let mut class_refs: Vec<(String, String)> = Vec::new();
        if let Some(c) = &self.p.config.player.class {
            class_refs.push(("project.player.class".into(), c.clone()));
        }
        for (id, comp) in &self.p.config.companions {
            if let Some(c) = &comp.class {
                class_refs.push((format!("project.companions.{id}.class"), c.clone()));
            }
        }
        for (path, c) in class_refs {
            if !classes.contains_key(&c) {
                self.missing("職業", &c, &path, classes.keys().map(String::as_str));
            }
        }
        for it in self.p.items.values().cloned().collect::<Vec<_>>() {
            if it.slot.is_some() && it.equip_slot().is_none() {
                self.err(
                    "invalid_value",
                    format!("data/items.{}.slot", it.id),
                    "只有 weapon、armor 種類的道具能寫 slot",
                );
            }
        }
        for e in self.p.enemies.values().cloned().collect::<Vec<Enemy>>() {
            let base = format!("data/enemies.{}", e.id);
            for (i, a) in e.actions.iter().enumerate() {
                let ap = format!("{base}.actions[{i}]");
                if let Some(sk) = &a.skill {
                    self.check_skill_ref(sk, &format!("{ap}.skill"));
                }
                if let Some(c) = &a.when {
                    self.check_battle_cond(c, &format!("{ap}.when"));
                }
            }
            for (el, m) in &e.elements {
                if !(0.0..=10.0).contains(m) {
                    self.err(
                        "invalid_value",
                        format!("{base}.elements.{el}"),
                        "屬性倍率要在 0 到 10 之間（2 是弱點、0.5 是抗性、0 是無效）",
                    );
                }
            }
            for (k, v) in [("evade", e.evade), ("crit", e.crit)] {
                if v.is_some_and(|x| !(0.0..=1.0).contains(&x)) {
                    self.err(
                        "invalid_value",
                        format!("{base}.{k}"),
                        format!("{k} 要在 0 到 1 之間"),
                    );
                }
            }
        }
        let enemies: Vec<Enemy> = self.p.enemies.values().cloned().collect();
        for e in enemies {
            for (i, sk) in e.skills.iter().enumerate() {
                self.check_skill_ref(sk, &format!("data/enemies.{}.skills[{i}]", e.id));
            }
        }
        let learn = self.p.config.player.skills.clone();
        for (i, l) in learn.iter().enumerate() {
            self.check_skill_ref(&l.skill, &format!("project.player.skills[{i}]"));
        }
        let comps: Vec<(String, Companion)> = self
            .p
            .config
            .companions
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (id, c) in comps {
            let base = format!("project.companions.{id}");
            self.check_id(&id, &base);
            if c.hp <= 0 {
                self.err("invalid_value", format!("{base}.hp"), "夥伴 HP 必須大於 0");
            }
            for (i, l) in c.skills.iter().enumerate() {
                self.check_skill_ref(&l.skill, &format!("{base}.skills[{i}]"));
            }
        }
    }

    fn check_skill_ref(&mut self, id: &str, path: &str) {
        if !self.p.skills.contains_key(id) {
            self.missing("技能", id, path, self.p.skills.keys().map(String::as_str));
        }
    }

    fn check_reachability(&mut self) {
        let maps: Vec<String> = self.p.maps.keys().cloned().collect();
        for m in maps {
            if !self.map_targets.contains(&m) {
                self.report.warn(Issue::new(
                    "map_unreachable",
                    format!("maps/{m}"),
                    format!("地圖 {m} 不是起點，也沒有任何門或傳送通往它"),
                ));
            }
        }
        let needed = std::mem::take(&mut self.items_needed);
        for (item, path) in needed {
            if self.p.items.contains_key(&item) && !self.item_sources.contains(&item) {
                self.report.warn(Issue::new(
                    "item_no_source",
                    path,
                    format!("需要道具 {item}，但寶箱、獎勵、掉落、指令都拿不到它"),
                ));
            }
        }
        let _ = &self.encounter_refs;
    }
}

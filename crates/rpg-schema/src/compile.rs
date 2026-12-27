//! 積木展開：把專案展開成執行期用的「編譯後遊戲」。
//!
//! 地圖的字母 grid 變成圖塊陣列、出生點座標、實例清單與遇敵區；
//! 執行期（rpg-core）只認得這裡的結構。

use std::collections::BTreeMap;

use crate::model::*;
use crate::project::Project;

#[derive(Debug, Clone, PartialEq)]
pub struct TileInfo {
    pub walkable: bool,
    pub sprite: String,
    /// 與不同圖塊交界處自動畫邊緣。
    pub autotile: bool,
    pub ladder: bool,
    pub bush: bool,
    pub damage: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InstanceKind {
    Npc(NpcBlock),
    Chest(ChestBlock),
    Door(DoorBlock),
    Gate(GateBlock),
    Script(ScriptBlock),
    Shop(ShopBlock),
    Inn(InnBlock),
    Sign(SignBlock),
    SavePoint(SavePointBlock),
    Vehicle(VehicleBlock),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    /// 存檔用的實例 ID。
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub kind: InstanceKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub encounters: Vec<String>,
    pub rate: f64,
}

/// 建築佔的格子用的圖塊名稱。
pub const BUILDING_TILE: &str = "__building";

/// 一棟建築：左下角 (x, y)、寬高、門的位置與外觀。
#[derive(Debug, Clone, PartialEq)]
pub struct BuildingDraw {
    pub x: i32,
    pub y: i32,
    pub block: crate::model::BuildingBlock,
}

impl BuildingDraw {
    /// 建築佔的格子（門那一格除外）。
    pub fn cells(&self) -> Vec<(i32, i32)> {
        let (w, h) = self.block.size();
        let door = self.block.door_x();
        let mut v = Vec::new();
        for dy in 0..h {
            for dx in 0..w {
                if dy == 0 && Some(dx) == door {
                    continue;
                }
                v.push((self.x + dx, self.y - dy));
            }
        }
        v
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledMap {
    pub id: String,
    pub name: String,
    pub width: i32,
    pub height: i32,
    /// 每格的圖塊名稱（列優先）。
    pub cells: Vec<String>,
    pub spawns: BTreeMap<String, (i32, i32)>,
    pub instances: Vec<Instance>,
    /// 每格屬於哪個遇敵區。
    pub zone_at: Vec<Option<usize>>,
    pub zones: Vec<Zone>,
    /// 無縫相鄰的地圖。
    pub neighbors: Neighbors,
    pub weather: Option<crate::model::WeatherKind>,
    pub tint: Option<String>,
    /// 上層圖塊（每格一個，沒有是 None），畫在角色上面。
    pub overlay: Vec<Option<String>>,
    /// 每格的區域字母（issue #51）。
    pub region_at: Vec<Option<char>>,
    /// 多格建築（issue #73）：畫的時候用；佔的格子已經換成不能走的 building 圖塊。
    pub buildings: Vec<BuildingDraw>,
}

impl CompiledMap {
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.width && y < self.height
    }
    pub fn index(&self, x: i32, y: i32) -> usize {
        (y * self.width + x) as usize
    }
    pub fn tile(&self, x: i32, y: i32) -> Option<&str> {
        if self.in_bounds(x, y) {
            Some(&self.cells[self.index(x, y)])
        } else {
            None
        }
    }
    pub fn instance_at(&self, x: i32, y: i32) -> impl Iterator<Item = &Instance> {
        self.instances.iter().filter(move |i| i.x == x && i.y == y)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledGame {
    pub project: Project,
    pub maps: BTreeMap<String, CompiledMap>,
    pub tiles: BTreeMap<String, TileInfo>,
    /// 編譯好的擴充腳本（issue #64）。
    pub plugins: crate::plugins::Plugins,
}

impl CompiledGame {
    pub fn walkable_tile(&self, tile: &str) -> bool {
        self.tiles.get(tile).map(|t| t.walkable).unwrap_or(false)
    }
    pub fn item_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.project
            .items
            .get(id)
            .map(|i| i.name.as_str())
            .unwrap_or(id)
    }
}

/// 展開專案。呼叫前應先通過驗證；未通過時無效的部分會被略過。
pub fn compile(p: &Project) -> CompiledGame {
    let mut tiles: BTreeMap<String, TileInfo> = BUILTIN_TILES
        .iter()
        .map(|(n, w)| {
            (
                n.to_string(),
                TileInfo {
                    walkable: *w,
                    sprite: n.to_string(),
                    autotile: BUILTIN_AUTOTILES.contains(n),
                    ladder: false,
                    // 內建的高草就是草叢
                    bush: *n == "grass_tall",
                    damage: 0,
                },
            )
        })
        .collect();
    // 建築佔的格子（issue #73）：不能走，底下畫草地（建築圖會整塊蓋住，草地才不會在四周拼出泥土邊）
    tiles.insert(
        BUILDING_TILE.to_string(),
        TileInfo {
            walkable: false,
            sprite: "grass".into(),
            autotile: false,
            ladder: false,
            bush: false,
            damage: 0,
        },
    );
    for (n, t) in &p.config.tiles {
        tiles.insert(
            n.clone(),
            TileInfo {
                walkable: t.walkable,
                sprite: t.sprite.clone().unwrap_or_else(|| n.clone()),
                autotile: t.autotile,
                ladder: t.ladder,
                bush: t.bush,
                damage: t.damage.unwrap_or(0),
            },
        );
    }
    let maps = p
        .maps
        .iter()
        .map(|(id, m)| (id.clone(), compile_map(m)))
        .collect();
    CompiledGame {
        project: p.clone(),
        maps,
        tiles,
        plugins: crate::plugins::Plugins::build(&p.plugins),
    }
}

fn compile_map(m: &MapDef) -> CompiledMap {
    let height = m.grid.len() as i32;
    let width = m.grid.first().map(|r| r.chars().count()).unwrap_or(0) as i32;
    let mut cells = vec![m.floor().to_string(); (width * height).max(0) as usize];
    let mut zone_at = vec![None; cells.len()];
    let mut zones: Vec<Zone> = Vec::new();
    let mut zone_of_letter: BTreeMap<char, usize> = BTreeMap::new();
    let mut spawns = BTreeMap::new();
    let mut instances = Vec::new();
    let mut buildings: Vec<BuildingDraw> = Vec::new();
    for (y, row) in m.grid.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if x as i32 >= width {
                continue;
            }
            let (x, y) = (x as i32, y as i32);
            let idx = (y * width + x) as usize;
            let key = ch.to_string();
            let Some(entry) = m.legend.get(&key) else {
                continue;
            };
            match entry {
                LegendEntry::Tile(t) => cells[idx] = t.clone(),
                LegendEntry::Block(b) => {
                    cells[idx] = b.tile().unwrap_or(m.floor()).to_string();
                    let auto_id = format!("{}.{}", m.id, ch);
                    let kind = match b {
                        Block::Spawn(s) => {
                            spawns.insert(s.spawn.clone(), (x, y));
                            None
                        }
                        Block::EncounterZone(z) => {
                            let zi = *zone_of_letter.entry(ch).or_insert_with(|| {
                                zones.push(Zone {
                                    encounters: z.encounter_zone.to_vec(),
                                    rate: z.rate(),
                                });
                                zones.len() - 1
                            });
                            zone_at[idx] = Some(zi);
                            None
                        }
                        Block::Npc(n) => Some((n.npc.clone(), InstanceKind::Npc(n.clone()))),
                        Block::Chest(c) => Some((
                            c.id.clone().unwrap_or(auto_id),
                            InstanceKind::Chest(c.clone()),
                        )),
                        Block::Door(d) => Some((
                            d.id.clone().unwrap_or(auto_id),
                            InstanceKind::Door(d.clone()),
                        )),
                        Block::Gate(g) => Some((g.gate.clone(), InstanceKind::Gate(g.clone()))),
                        Block::Script(s) => Some((
                            s.id.clone().unwrap_or(auto_id),
                            InstanceKind::Script(s.clone()),
                        )),
                        Block::Shop(b) => Some((
                            b.id.clone().unwrap_or(auto_id),
                            InstanceKind::Shop(b.clone()),
                        )),
                        Block::Inn(b) => Some((
                            b.id.clone().unwrap_or(auto_id),
                            InstanceKind::Inn(b.clone()),
                        )),
                        Block::Sign(b) => Some((
                            b.id.clone().unwrap_or(auto_id),
                            InstanceKind::Sign(b.clone()),
                        )),
                        Block::SavePoint(b) => Some((
                            b.id.clone().unwrap_or(auto_id),
                            InstanceKind::SavePoint(b.clone()),
                        )),
                        Block::Vehicle(b) => {
                            Some((b.vehicle.clone(), InstanceKind::Vehicle(b.clone())))
                        }
                        Block::Building(b) => {
                            buildings.push(BuildingDraw {
                                x,
                                y,
                                block: b.clone(),
                            });
                            None
                        }
                    };
                    if let Some((id, kind)) = kind {
                        instances.push(Instance { id, x, y, kind });
                    }
                }
            }
        }
    }
    // 建築佔的格子換成不能走的 building 圖塊（門那一格照舊）
    for b in &buildings {
        for (x, y) in b.cells() {
            if x >= 0 && y >= 0 && x < width && y < height {
                cells[(y * width + x) as usize] = BUILDING_TILE.to_string();
            }
        }
    }
    CompiledMap {
        id: m.id.clone(),
        name: m.name.clone().unwrap_or_else(|| m.id.clone()),
        width,
        height,
        cells,
        spawns,
        instances,
        zone_at,
        zones,
        neighbors: m.neighbors.clone().unwrap_or_default(),
        weather: m.weather,
        tint: m.tint.clone(),
        buildings,
        region_at: {
            let mut o = vec![None; (width * height) as usize];
            for (y, row) in m.regions.iter().enumerate().take(height as usize) {
                for (x, ch) in row.chars().enumerate().take(width as usize) {
                    if ch != '.' && ch != ' ' {
                        o[y * width as usize + x] = Some(ch);
                    }
                }
            }
            o
        },
        overlay: {
            let mut o = vec![None; (width * height) as usize];
            for (y, row) in m.overlay.iter().enumerate().take(height as usize) {
                for (x, ch) in row.chars().enumerate().take(width as usize) {
                    if ch == '.' || ch == ' ' {
                        continue;
                    }
                    if let Some(LegendEntry::Tile(t)) = m.legend.get(&ch.to_string()) {
                        o[y * width as usize + x] = Some(t.clone());
                    }
                }
            }
            o
        },
    }
}

//! 專案：讀寫 game_data 目錄、批次變更。

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::issue::Issue;
use crate::model::*;
use crate::table::{parse_table, to_table};

/// 相對路徑 → 檔案內容。
pub type Files = BTreeMap<String, String>;

pub const PROJECT_FILE: &str = "project.json";
pub const DIALOGUES_FILE: &str = "dialogues.json";
pub const QUESTS_FILE: &str = "quests.json";
pub const ITEMS_FILE: &str = "data/items.json";
pub const ENEMIES_FILE: &str = "data/enemies.json";
pub const ENCOUNTERS_FILE: &str = "data/encounters.json";
pub const SKILLS_FILE: &str = "data/skills.json";

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub config: ProjectConfig,
    pub maps: BTreeMap<String, MapDef>,
    pub dialogues: BTreeMap<String, Dialogue>,
    pub quests: BTreeMap<String, Quest>,
    pub items: BTreeMap<String, Item>,
    pub enemies: BTreeMap<String, Enemy>,
    pub encounters: BTreeMap<String, Encounter>,
    pub skills: BTreeMap<String, Skill>,
    /// 翻譯：語言代碼（例如 en）→ 原文 → 譯文。檔案是 locales/{語言}.json。
    pub locales: BTreeMap<String, BTreeMap<String, String>>,
    /// 擴充腳本（issue #64）：外掛名稱 → Rhai 原始碼。檔案是 plugins/{名稱}.rhai。
    pub plugins: BTreeMap<String, String>,
}

fn parse_json<T: DeserializeOwned>(path: &str, text: &str) -> Result<T, Issue> {
    let de = &mut serde_json::Deserializer::from_str(text);
    serde_path_to_error::deserialize(de).map_err(|e| {
        let inner = e.path().to_string();
        let at = if inner == "." || inner.is_empty() {
            path.to_string()
        } else {
            format!("{path}.{inner}")
        };
        Issue::new("parse_error", at, format!("JSON 格式錯誤：{}", e.inner()))
    })
}

fn parse_rows<T: DeserializeOwned>(path: &str, text: &str) -> Result<Vec<T>, Issue> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| Issue::new("parse_error", path, format!("JSON 格式錯誤：{e}")))?;
    parse_table(&v).map_err(|e| Issue::new("table_shape", path, e))
}

fn keyed<T, F: Fn(&T) -> String>(
    path: &str,
    list: Vec<T>,
    key: F,
    issues: &mut Vec<Issue>,
) -> BTreeMap<String, T> {
    let mut m = BTreeMap::new();
    for x in list {
        let k = key(&x);
        if m.contains_key(&k) {
            issues.push(Issue::new("duplicate_id", path, format!("ID {k} 重複")));
        }
        m.insert(k, x);
    }
    m
}

fn pretty(v: &impl Serialize) -> String {
    let mut s = serde_json::to_string_pretty(v).unwrap_or_default();
    s.push('\n');
    s
}

impl Project {
    /// 從檔案集合解析。任何檔案有錯就回傳全部錯誤。
    pub fn parse_files(files: &Files) -> Result<Project, Vec<Issue>> {
        let mut issues = Vec::new();
        let config = match files.get(PROJECT_FILE) {
            None => {
                issues.push(Issue::new(
                    "start_missing",
                    PROJECT_FILE,
                    "缺少 project.json",
                ));
                None
            }
            Some(t) => parse_json::<ProjectConfig>(PROJECT_FILE, t)
                .map_err(|e| issues.push(e))
                .ok(),
        };
        let mut maps = BTreeMap::new();
        for (path, text) in files {
            let Some(rest) = path.strip_prefix("maps/") else {
                continue;
            };
            let Some(stem) = rest.strip_suffix(".json") else {
                continue;
            };
            if stem.contains('/') {
                continue;
            }
            match parse_json::<MapDef>(path, text) {
                Ok(m) => {
                    if m.id != stem {
                        issues.push(
                            Issue::new(
                                "map_id_mismatch",
                                path.clone(),
                                format!("地圖 id「{}」與檔名「{stem}」不一致", m.id),
                            )
                            .hint("地圖檔名必須等於地圖 id"),
                        );
                    }
                    maps.insert(stem.to_string(), m);
                }
                Err(e) => issues.push(e),
            }
        }
        let mut locales = BTreeMap::new();
        for (path, text) in files {
            let Some(lang) = path
                .strip_prefix("locales/")
                .and_then(|r| r.strip_suffix(".json"))
            else {
                continue;
            };
            if lang.contains('/') {
                continue;
            }
            match parse_json::<BTreeMap<String, String>>(path, text) {
                Ok(m) => {
                    locales.insert(lang.to_string(), m);
                }
                Err(e) => issues.push(e),
            }
        }
        let plugins: BTreeMap<String, String> = files
            .iter()
            .filter_map(|(path, text)| {
                crate::plugins::plugin_name(path).map(|n| (n.to_string(), text.clone()))
            })
            .collect();
        let dialogues = match files.get(DIALOGUES_FILE) {
            None => BTreeMap::new(),
            Some(t) => parse_json(DIALOGUES_FILE, t)
                .map_err(|e| issues.push(e))
                .unwrap_or_default(),
        };
        let quests = match files.get(QUESTS_FILE) {
            None => BTreeMap::new(),
            Some(t) => parse_json(QUESTS_FILE, t)
                .map_err(|e| issues.push(e))
                .unwrap_or_default(),
        };
        let items: Vec<Item> = match files.get(ITEMS_FILE) {
            None => Vec::new(),
            Some(t) => parse_rows(ITEMS_FILE, t)
                .map_err(|e| issues.push(e))
                .unwrap_or_default(),
        };
        let enemies: Vec<Enemy> = match files.get(ENEMIES_FILE) {
            None => Vec::new(),
            Some(t) => parse_rows(ENEMIES_FILE, t)
                .map_err(|e| issues.push(e))
                .unwrap_or_default(),
        };
        let encounters: Vec<Encounter> = match files.get(ENCOUNTERS_FILE) {
            None => Vec::new(),
            Some(t) => parse_rows(ENCOUNTERS_FILE, t)
                .map_err(|e| issues.push(e))
                .unwrap_or_default(),
        };
        let skills: Vec<Skill> = match files.get(SKILLS_FILE) {
            None => Vec::new(),
            Some(t) => parse_rows(SKILLS_FILE, t)
                .map_err(|e| issues.push(e))
                .unwrap_or_default(),
        };
        let skills = keyed(SKILLS_FILE, skills, |x| x.id.clone(), &mut issues);
        let items = keyed(ITEMS_FILE, items, |x| x.id.clone(), &mut issues);
        let enemies = keyed(ENEMIES_FILE, enemies, |x| x.id.clone(), &mut issues);
        let encounters = keyed(ENCOUNTERS_FILE, encounters, |x| x.id.clone(), &mut issues);
        match config {
            Some(config) if issues.is_empty() => Ok(Project {
                config,
                maps,
                dialogues,
                quests,
                items,
                enemies,
                encounters,
                skills,
                locales,
                plugins,
            }),
            _ => Err(issues),
        }
    }

    /// 轉成檔案集合（引擎儲存格式）。
    pub fn to_files(&self) -> Files {
        let mut f = Files::new();
        f.insert(PROJECT_FILE.into(), pretty(&self.config));
        for (id, m) in &self.maps {
            f.insert(format!("maps/{id}.json"), map_to_text(m));
        }
        f.insert(DIALOGUES_FILE.into(), pretty(&self.dialogues));
        f.insert(QUESTS_FILE.into(), pretty(&self.quests));
        let items: Vec<&Item> = self.items.values().collect();
        f.insert(ITEMS_FILE.into(), pretty(&to_table(&items)));
        let enemies: Vec<&Enemy> = self.enemies.values().collect();
        f.insert(ENEMIES_FILE.into(), pretty(&to_table(&enemies)));
        let enc: Vec<&Encounter> = self.encounters.values().collect();
        f.insert(ENCOUNTERS_FILE.into(), pretty(&to_table(&enc)));
        if !self.skills.is_empty() {
            let skills: Vec<&Skill> = self.skills.values().collect();
            f.insert(SKILLS_FILE.into(), pretty(&to_table(&skills)));
        }
        for (lang, m) in &self.locales {
            f.insert(format!("locales/{lang}.json"), pretty(m));
        }
        for (name, src) in &self.plugins {
            f.insert(crate::plugins::plugin_path(name), src.clone());
        }
        f
    }

    /// 從 game_data 目錄讀取。
    pub fn load_dir(dir: &Path) -> Result<Project, Vec<Issue>> {
        let files = read_dir_files(dir).map_err(|e| {
            vec![Issue::new(
                "io_error",
                dir.display().to_string(),
                format!("讀取目錄失敗：{e}"),
            )]
        })?;
        Project::parse_files(&files)
    }

    /// 寫入 game_data 目錄：只寫有變動的檔案（先寫暫存檔再改名），並刪除已不存在的地圖檔。
    pub fn save_dir(&self, dir: &Path) -> std::io::Result<Vec<String>> {
        let new_files = self.to_files();
        let old_files = read_dir_files(dir).unwrap_or_default();
        let mut written = Vec::new();
        for (rel, text) in &new_files {
            if old_files.get(rel) == Some(text) {
                continue;
            }
            let target = dir.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = target.with_extension("json.tmp");
            std::fs::write(&tmp, text)?;
            std::fs::rename(&tmp, &target)?;
            written.push(rel.clone());
        }
        for rel in old_files.keys() {
            if (rel.starts_with("maps/")
                || rel.starts_with("locales/")
                || rel.starts_with(crate::plugins::PLUGIN_DIR))
                && !new_files.contains_key(rel)
            {
                std::fs::remove_file(dir.join(rel))?;
                written.push(rel.clone());
            }
        }
        Ok(written)
    }

    /// 批次套用變更。只改記憶體中的專案；驗證由呼叫端對合併後的結果做。
    pub fn apply(&mut self, changes: &[Change]) -> Result<Vec<String>, Vec<Issue>> {
        let mut issues = Vec::new();
        let mut changed = Vec::new();
        for (i, c) in changes.iter().enumerate() {
            let at = format!("changes[{i}]");
            match self.apply_one(c, &at) {
                Ok(mut keys) => changed.append(&mut keys),
                Err(e) => issues.push(e),
            }
        }
        if issues.is_empty() {
            changed.sort();
            changed.dedup();
            Ok(changed)
        } else {
            Err(issues)
        }
    }

    fn apply_one(&mut self, c: &Change, at: &str) -> Result<Vec<String>, Issue> {
        let kind = c.kind.as_str();
        match c.op {
            Op::Delete if c.kind == Kind::Ui => {
                // 刪除 ui：回到預設外觀（不用給 id）
                self.config.ui = Default::default();
                Ok(vec!["ui".into()])
            }
            Op::Delete => {
                let id =
                    c.id.clone()
                        .ok_or_else(|| Issue::new("change_shape", at, "delete 必須提供 id"))?;
                let removed = match c.kind {
                    Kind::Project => {
                        return Err(Issue::new("change_shape", at, "project 不能刪除"))
                    }
                    Kind::Ui => {
                        self.config.ui = Default::default();
                        true
                    }
                    Kind::CommonEvent => self.config.common_events.remove(&id).is_some(),
                    Kind::Class => self.config.classes.remove(&id).is_some(),
                    Kind::Map => self.maps.remove(&id).is_some(),
                    Kind::Dialogue => self.dialogues.remove(&id).is_some(),
                    Kind::Quest => self.quests.remove(&id).is_some(),
                    Kind::Item => self.items.remove(&id).is_some(),
                    Kind::Enemy => self.enemies.remove(&id).is_some(),
                    Kind::Encounter => self.encounters.remove(&id).is_some(),
                    Kind::Skill => self.skills.remove(&id).is_some(),
                    Kind::Locale => self.locales.remove(&id).is_some(),
                    Kind::Plugin => self.plugins.remove(&id).is_some(),
                };
                if !removed {
                    return Err(Issue::new(
                        "unknown_reference",
                        at,
                        format!("要刪除的 {kind} {id} 不存在"),
                    ));
                }
                Ok(vec![format!("{kind}:{id}")])
            }
            Op::Upsert => {
                let data = c
                    .data
                    .clone()
                    .ok_or_else(|| Issue::new("change_shape", at, "upsert 必須提供 data"))?;
                let dpath = format!("{at}.data");
                let parse_err = |e: serde_json::Error| {
                    Issue::new(
                        "parse_error",
                        dpath.clone(),
                        format!("{kind} 格式錯誤：{e}"),
                    )
                    .hint(format!("可用 get_schema 取得 {kind} 的 JSON Schema"))
                };
                match c.kind {
                    Kind::Project => {
                        self.config = serde_json::from_value(data).map_err(parse_err)?;
                        Ok(vec!["project".into()])
                    }
                    Kind::Ui => {
                        self.config.ui = serde_json::from_value(data).map_err(parse_err)?;
                        Ok(vec!["ui".into()])
                    }
                    Kind::Plugin => {
                        let Some(id) = c.id.clone() else {
                            return Err(Issue::new(
                                "change_shape",
                                at,
                                "plugin 的 upsert 要寫 id（外掛名稱）",
                            ));
                        };
                        let src = match &data {
                            Value::String(s) => s.clone(),
                            Value::Object(o) => match o.get("source") {
                                Some(Value::String(s)) => s.clone(),
                                _ => return Err(Issue::new(
                                    "change_shape",
                                    dpath,
                                    "plugin 的 data 是 Rhai 原始碼字串，或 {\"source\": \"...\"}",
                                )),
                            },
                            _ => {
                                return Err(Issue::new(
                                    "change_shape",
                                    dpath,
                                    "plugin 的 data 是 Rhai 原始碼字串，或 {\"source\": \"...\"}",
                                ))
                            }
                        };
                        self.plugins.insert(id.clone(), src);
                        Ok(vec![format!("plugin:{id}")])
                    }
                    Kind::CommonEvent => {
                        let Some(id) = c.id.clone() else {
                            return Err(Issue::new(
                                "change_shape",
                                at,
                                "common_event 的 upsert 要寫 id",
                            ));
                        };
                        let x: crate::model::CommonEvent =
                            serde_json::from_value(data).map_err(parse_err)?;
                        self.config.common_events.insert(id.clone(), x);
                        Ok(vec![format!("common_event:{id}")])
                    }
                    Kind::Class => {
                        let Some(id) = c.id.clone() else {
                            return Err(Issue::new("change_shape", at, "class 的 upsert 要寫 id"));
                        };
                        let x: crate::model::ClassDef =
                            serde_json::from_value(data).map_err(parse_err)?;
                        self.config.classes.insert(id.clone(), x);
                        Ok(vec![format!("class:{id}")])
                    }
                    Kind::Locale => {
                        let lang = c.id.clone().ok_or_else(|| {
                            Issue::new("change_shape", at, "locale 必須用 id 指定語言代碼，例如 en")
                        })?;
                        if !crate::i18n::valid_lang(&lang) {
                            return Err(Issue::new(
                                "invalid_id",
                                at,
                                format!("語言代碼「{lang}」格式不對"),
                            )
                            .hint("用小寫的語言代碼，例如 en、ja、zh-tw"));
                        }
                        let m: BTreeMap<String, String> =
                            serde_json::from_value(data).map_err(parse_err)?;
                        let n = m.len();
                        self.locales.entry(lang.clone()).or_default().extend(m);
                        Ok(vec![format!("locale:{lang}（{n} 句）")])
                    }
                    Kind::Map => {
                        let mut data = data;
                        if let (Some(id), Value::Object(o)) = (&c.id, &mut data) {
                            o.entry("id").or_insert_with(|| Value::String(id.clone()));
                        }
                        let m: MapDef = serde_json::from_value(data).map_err(parse_err)?;
                        if let Some(id) = &c.id {
                            if id != &m.id {
                                return Err(Issue::new(
                                    "change_shape",
                                    at,
                                    format!("id「{id}」與 data.id「{}」不一致", m.id),
                                ));
                            }
                        }
                        let key = format!("map:{}", m.id);
                        self.maps.insert(m.id.clone(), m);
                        Ok(vec![key])
                    }
                    Kind::Dialogue | Kind::Quest => {
                        // data 可以是單一條目（搭配 id），或 {id: 條目, ...} 的多筆。
                        let entries: Vec<(String, Value)> = match (&c.id, data) {
                            (Some(id), d) => vec![(id.clone(), d)],
                            (None, Value::Object(o)) => o.into_iter().collect(),
                            (None, _) => {
                                return Err(Issue::new(
                                    "change_shape",
                                    at,
                                    "沒有 id 時，data 必須是 {id: 條目} 物件",
                                ))
                            }
                        };
                        let mut keys = Vec::new();
                        for (id, d) in entries {
                            if c.kind == Kind::Dialogue {
                                let x: Dialogue = serde_json::from_value(d).map_err(parse_err)?;
                                self.dialogues.insert(id.clone(), x);
                            } else {
                                let x: Quest = serde_json::from_value(d).map_err(parse_err)?;
                                self.quests.insert(id.clone(), x);
                            }
                            keys.push(format!("{kind}:{id}"));
                        }
                        Ok(keys)
                    }
                    Kind::Item => upsert_rows(&mut self.items, data, c.id.as_deref(), kind, &dpath),
                    Kind::Enemy => {
                        upsert_rows(&mut self.enemies, data, c.id.as_deref(), kind, &dpath)
                    }
                    Kind::Encounter => {
                        upsert_rows(&mut self.encounters, data, c.id.as_deref(), kind, &dpath)
                    }
                    Kind::Skill => {
                        upsert_rows(&mut self.skills, data, c.id.as_deref(), kind, &dpath)
                    }
                }
            }
        }
    }
}

trait HasId {
    fn id(&self) -> &str;
}
impl HasId for Item {
    fn id(&self) -> &str {
        &self.id
    }
}
impl HasId for Enemy {
    fn id(&self) -> &str {
        &self.id
    }
}
impl HasId for Encounter {
    fn id(&self) -> &str {
        &self.id
    }
}
impl HasId for Skill {
    fn id(&self) -> &str {
        &self.id
    }
}

fn upsert_rows<T: DeserializeOwned + HasId>(
    map: &mut BTreeMap<String, T>,
    data: Value,
    id: Option<&str>,
    kind: &str,
    at: &str,
) -> Result<Vec<String>, Issue> {
    let mut data = data;
    if let (Some(id), Value::Object(o)) = (id, &mut data) {
        if !o.contains_key("cols") {
            o.entry("id")
                .or_insert_with(|| Value::String(id.to_string()));
        }
    }
    let rows: Vec<T> = parse_table(&data).map_err(|e| {
        Issue::new("table_shape", at, format!("{kind}：{e}"))
            .hint(format!("可用 get_schema 取得 {kind} 的欄位"))
    })?;
    let mut keys = Vec::new();
    for r in rows {
        keys.push(format!("{kind}:{}", r.id()));
        map.insert(r.id().to_string(), r);
    }
    Ok(keys)
}

/// 地圖寫出時讓 grid 一列一行，方便 diff。
fn map_to_text(m: &MapDef) -> String {
    let v = serde_json::to_value(m).unwrap_or(Value::Null);
    let Value::Object(o) = v else {
        return pretty(m);
    };
    let mut out = String::from("{\n");
    let n = o.len();
    for (i, (k, val)) in o.iter().enumerate() {
        out.push_str(&format!(
            "  {}: ",
            serde_json::to_string(k).unwrap_or_default()
        ));
        match (k.as_str(), val) {
            ("grid", Value::Array(rows)) => {
                out.push_str("[\n");
                for (j, r) in rows.iter().enumerate() {
                    out.push_str("    ");
                    out.push_str(&serde_json::to_string(r).unwrap_or_default());
                    if j + 1 < rows.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str("  ]");
            }
            ("legend", Value::Object(leg)) => {
                out.push_str("{\n");
                for (j, (lk, lv)) in leg.iter().enumerate() {
                    out.push_str(&format!(
                        "    {}: {}",
                        serde_json::to_string(lk).unwrap_or_default(),
                        serde_json::to_string(lv).unwrap_or_default()
                    ));
                    if j + 1 < leg.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str("  }");
            }
            _ => out.push_str(&serde_json::to_string(val).unwrap_or_default()),
        }
        if i + 1 < n {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

/// 讀取目錄下所有 .json（相對路徑用 / 分隔）。
pub fn read_dir_files(dir: &Path) -> std::io::Result<Files> {
    let mut files = Files::new();
    fn walk(base: &Path, cur: &Path, files: &mut Files) -> std::io::Result<()> {
        for entry in std::fs::read_dir(cur)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() {
                // .history 這類隱藏資料夾不是專案資料
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                walk(base, &p, files)?;
            } else if p.extension().is_some_and(|e| e == "json" || e == "rhai") {
                let rel = p
                    .strip_prefix(base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                // .rhai 只認 plugins/ 底下的外掛（issue #64）
                if p.extension().is_some_and(|e| e == "rhai")
                    && crate::plugins::plugin_name(&rel).is_none()
                {
                    continue;
                }
                files.insert(rel, std::fs::read_to_string(&p)?);
            }
        }
        Ok(())
    }
    walk(dir, dir, &mut files)?;
    Ok(files)
}

// ───────────────────────── 批次變更 ─────────────────────────

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// 新增或覆蓋。
    Upsert,
    /// 刪除（需要 id）。
    Delete,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Project,
    Map,
    Dialogue,
    Quest,
    Item,
    Enemy,
    Encounter,
    /// 技能（data/skills.json）。
    Skill,
    /// 翻譯表：id 是語言代碼（例如 en），data 是 {原文: 譯文}；upsert 會合併進現有的表。
    Locale,
    /// 介面外觀（project.json 的 ui）：只換這一段，不用重送整份 project（v0.8.8）。
    Ui,
    /// 共用事件（project.json 的 common_events）：id 是事件 ID，data 是 {steps, auto_when}（v0.10.0）。
    CommonEvent,
    /// 職業（project.json 的 classes）：id 是職業 ID，data 是 {name, growth, skills, equip}（v0.10.0）。
    Class,
    /// 擴充腳本（issue #64）：id 是外掛名稱，data 是 Rhai 原始碼字串（或 {"source": "..."}），
    /// 存成 plugins/{id}.rhai。
    Plugin,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Project => "project",
            Kind::Map => "map",
            Kind::Dialogue => "dialogue",
            Kind::Quest => "quest",
            Kind::Item => "item",
            Kind::Enemy => "enemy",
            Kind::Encounter => "encounter",
            Kind::Skill => "skill",
            Kind::Locale => "locale",
            Kind::Ui => "ui",
            Kind::CommonEvent => "common_event",
            Kind::Class => "class",
            Kind::Plugin => "plugin",
        }
    }
}

/// 一筆變更。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub op: Op,
    pub kind: Kind,
    /// 條目 ID。delete 必填；upsert 時 map/dialogue/quest 可用來指定 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// upsert 的內容。item/enemy/encounter 可用表格式 {cols, rows} 一次寫多筆。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// 依種類回傳單一條目的 JSON Schema。
pub fn schema_for_kind(kind: Kind) -> Value {
    let s = match kind {
        Kind::Project => schemars::schema_for!(ProjectConfig),
        Kind::Map => schemars::schema_for!(MapDef),
        Kind::Dialogue => schemars::schema_for!(Dialogue),
        Kind::Quest => schemars::schema_for!(Quest),
        Kind::Item => schemars::schema_for!(Item),
        Kind::Enemy => schemars::schema_for!(Enemy),
        Kind::Encounter => schemars::schema_for!(Encounter),
        Kind::Skill => schemars::schema_for!(Skill),
        Kind::Locale => schemars::schema_for!(BTreeMap<String, String>),
        Kind::Ui => schemars::schema_for!(crate::model::UiConfig),
        Kind::CommonEvent => schemars::schema_for!(crate::model::CommonEvent),
        Kind::Class => schemars::schema_for!(crate::model::ClassDef),
        Kind::Plugin => {
            return serde_json::json!({
                "type": "string",
                "description": "Rhai 原始碼。指令 fn 名稱(game, args) 回傳指令陣列；條件 fn 名稱(game, args) 回傳 true/false；可選 fn info() 回傳說明。"
            })
        }
    };
    serde_json::to_value(s).unwrap_or(Value::Null)
}

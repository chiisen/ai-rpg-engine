//! 擴充腳本（issue #64）：專案的 `plugins/<名稱>.rhai`。
//!
//! 腳本用 [Rhai](https://rhai.rs) 寫，在沙盒裡跑：不能讀寫檔案、不能載入其他模組、不能 eval，
//! 每次呼叫有運算次數與遞迴深度上限。腳本函式都是「看遊戲狀態、回傳結果」的純函式：
//!
//! - 自訂指令：`fn 名稱(game, args)` 回傳指令陣列（例如 `[#{cmd: "give_gold", amount: 10}]`），
//!   引擎接著執行這些指令；回傳 `()` 就是不做事。事件裡寫 `{"cmd": "plugin", "run": "外掛.名稱", "args": {...}}`。
//! - 自訂條件：`fn 名稱(game, args)` 回傳 true／false。條件裡寫 `{"plugin": {"run": "外掛.名稱", "args": {...}}}`。
//! - 說明（可省略）：`fn info()` 回傳 `#{description, commands: [...], conditions: [...]}`，
//!   每一項是 `#{name, description, args: #{參數: 說明}}`；MCP 的 list_plugins 會列出來。
//!
//! `game` 是唯讀的遊戲狀態：map、x、y、name、level、gold、hp、max_hp、mp、max_mp、
//! steps、play_seconds、flags（旗標與數值變數）、items（道具數量）、party（夥伴 ID）、quests（任務狀態）。

use std::collections::BTreeMap;
use std::sync::Arc;

use rhai::{Dynamic, Engine, Scope, AST};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::model::Step;

/// 專案裡放外掛的資料夾。
pub const PLUGIN_DIR: &str = "plugins/";
/// 外掛檔的副檔名。
pub const PLUGIN_EXT: &str = ".rhai";
/// 一次指令最多回傳幾個指令。
pub const MAX_STEPS: usize = 200;

/// 外掛檔的路徑。
pub fn plugin_path(name: &str) -> String {
    format!("{PLUGIN_DIR}{name}{PLUGIN_EXT}")
}

/// 從檔案路徑取出外掛名稱（不是外掛檔就回傳 None）。
pub fn plugin_name(path: &str) -> Option<&str> {
    path.strip_prefix(PLUGIN_DIR)?
        .strip_suffix(PLUGIN_EXT)
        .filter(|n| !n.is_empty() && !n.contains('/'))
}

/// 拆開「外掛.函式」。
pub fn split_call(call: &str) -> Option<(&str, &str)> {
    let (p, f) = call.split_once('.')?;
    (!p.is_empty() && !f.is_empty() && !f.contains('.')).then_some((p, f))
}

/// 沙盒設定好的腳本引擎。
fn sandbox() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(200_000);
    e.set_max_call_levels(32);
    e.set_max_expr_depths(64, 32);
    e.set_max_string_size(10_000);
    e.set_max_array_size(10_000);
    e.set_max_map_size(10_000);
    e.disable_symbol("eval");
    // print、debug 不輸出（遊戲畫面看不到，也不讓腳本往終端機寫東西）
    e.on_print(|_| {});
    e.on_debug(|_, _, _| {});
    e
}

/// 外掛提供的一個指令或條件。
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct PluginFn {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
}

/// 一個外掛的說明（MCP list_plugins）。
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct PluginInfo {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// info() 寫的指令；沒寫 info() 時是所有公開的雙參數函式。
    pub commands: Vec<PluginFn>,
    pub conditions: Vec<PluginFn>,
    /// 腳本有錯時的訊息。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 編譯好的外掛。複製很便宜（共用同一份）。
#[derive(Clone, Default)]
pub struct Plugins {
    engine: Option<Arc<Engine>>,
    asts: BTreeMap<String, Arc<AST>>,
    /// 編譯失敗的外掛：名稱 → 錯誤訊息。
    pub errors: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
}

impl std::fmt::Debug for Plugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugins")
            .field("plugins", &self.sources.keys().collect::<Vec<_>>())
            .field("errors", &self.errors)
            .finish()
    }
}

impl PartialEq for Plugins {
    fn eq(&self, other: &Self) -> bool {
        self.sources == other.sources
    }
}

impl Plugins {
    /// 編譯專案的所有外掛（名稱 → 原始碼）。
    pub fn build(sources: &BTreeMap<String, String>) -> Plugins {
        if sources.is_empty() {
            return Plugins::default();
        }
        let engine = sandbox();
        let mut asts = BTreeMap::new();
        let mut errors = BTreeMap::new();
        for (name, src) in sources {
            match engine.compile(src) {
                Ok(ast) => {
                    asts.insert(name.clone(), Arc::new(ast));
                }
                Err(e) => {
                    errors.insert(name.clone(), e.to_string());
                }
            }
        }
        Plugins {
            engine: Some(Arc::new(engine)),
            asts,
            errors,
            sources: sources.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// 這個外掛有沒有這個雙參數的公開函式。
    pub fn has_fn(&self, call: &str) -> bool {
        let Some((p, f)) = split_call(call) else {
            return false;
        };
        self.asts.get(p).is_some_and(|ast| {
            ast.iter_functions()
                .any(|m| m.name == f && m.params.len() == 2 && !is_private(&m))
        })
    }

    /// 有這個外掛（不管有沒有編譯成功）。
    pub fn has_plugin(&self, name: &str) -> bool {
        self.sources.contains_key(name)
    }

    fn call(&self, call: &str, game: &Value, args: &Map<String, Value>) -> Result<Dynamic, String> {
        let (p, f) = split_call(call).ok_or_else(|| format!("{call}：要寫成「外掛.函式」"))?;
        let (Some(engine), Some(ast)) = (&self.engine, self.asts.get(p)) else {
            return Err(match self.errors.get(p) {
                Some(e) => format!("外掛 {p} 有錯：{e}"),
                None => format!("找不到外掛 {p}"),
            });
        };
        let g = rhai::serde::to_dynamic(game).map_err(|e| e.to_string())?;
        let a = rhai::serde::to_dynamic(Value::Object(args.clone())).map_err(|e| e.to_string())?;
        engine
            .call_fn::<Dynamic>(&mut Scope::new(), ast, f, (g, a))
            .map_err(|e| format!("{call}：{e}"))
    }

    /// 執行自訂指令，回傳要接著執行的指令。
    pub fn run_command(
        &self,
        call: &str,
        game: &Value,
        args: &Map<String, Value>,
    ) -> Result<Vec<Step>, String> {
        let out = self.call(call, game, args)?;
        if out.is_unit() {
            return Ok(Vec::new());
        }
        let list: Vec<Dynamic> = if out.is_array() {
            out.into_array().map_err(|t| format!("{call}：回傳 {t}"))?
        } else if out.is_map() {
            vec![out]
        } else {
            return Err(format!(
                "{call}：要回傳指令陣列，結果是 {}",
                out.type_name()
            ));
        };
        if list.len() > MAX_STEPS {
            return Err(format!("{call}：一次最多回傳 {MAX_STEPS} 個指令"));
        }
        list.iter()
            .enumerate()
            .map(|(i, d)| {
                rhai::serde::from_dynamic::<Step>(d)
                    .map_err(|e| format!("{call} 回傳的第 {} 個指令不對：{e}", i + 1))
            })
            .collect()
    }

    /// 執行自訂條件。
    pub fn run_condition(
        &self,
        call: &str,
        game: &Value,
        args: &Map<String, Value>,
    ) -> Result<bool, String> {
        let out = self.call(call, game, args)?;
        out.as_bool()
            .map_err(|t| format!("{call}：條件要回傳 true 或 false，結果是 {t}"))
    }

    /// 試跑一個外掛函式（MCP run_plugin 用），原樣回傳結果。
    pub fn try_call(
        &self,
        call: &str,
        game: &Value,
        args: &Map<String, Value>,
    ) -> Result<Value, String> {
        let out = self.call(call, game, args)?;
        rhai::serde::from_dynamic::<Value>(&out)
            .map_err(|e| format!("{call}：結果轉不成 JSON：{e}"))
    }

    /// 所有外掛的說明。
    pub fn catalog(&self) -> Vec<PluginInfo> {
        self.sources
            .keys()
            .map(|name| {
                let mut info = PluginInfo {
                    name: name.clone(),
                    error: self.errors.get(name).cloned(),
                    ..Default::default()
                };
                let (Some(engine), Some(ast)) = (&self.engine, self.asts.get(name)) else {
                    return info;
                };
                let has_info = ast
                    .iter_functions()
                    .any(|m| m.name == "info" && m.params.is_empty());
                if has_info {
                    match engine.call_fn::<Dynamic>(&mut Scope::new(), ast, "info", ()) {
                        Ok(d) => match rhai::serde::from_dynamic::<Value>(&d) {
                            Ok(v) => fill_info(&mut info, &v),
                            Err(e) => info.error = Some(format!("info() 回傳的格式不對：{e}")),
                        },
                        Err(e) => info.error = Some(format!("info() 執行失敗：{e}")),
                    }
                } else {
                    info.commands = ast
                        .iter_functions()
                        .filter(|m| m.params.len() == 2 && !is_private(m))
                        .map(|m| PluginFn {
                            name: m.name.to_string(),
                            ..Default::default()
                        })
                        .collect();
                }
                info
            })
            .collect()
    }
}

fn is_private(m: &rhai::ScriptFnMetadata) -> bool {
    matches!(m.access, rhai::FnAccess::Private)
}

fn fill_info(info: &mut PluginInfo, v: &Value) {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    info.description = text(v, "description");
    let list = |k: &str| -> Vec<PluginFn> {
        v.get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|f| PluginFn {
                        name: text(f, "name"),
                        description: text(f, "description"),
                        args: f
                            .get("args")
                            .and_then(Value::as_object)
                            .map(|m| {
                                m.iter()
                                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    info.commands = list("commands");
    info.conditions = list("conditions");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plugins(src: &str) -> Plugins {
        let mut m = BTreeMap::new();
        m.insert("demo".to_string(), src.to_string());
        Plugins::build(&m)
    }

    #[test]
    fn command_returns_steps() {
        let p = plugins(
            r#"fn reward(game, args) { [#{cmd: "give_gold", amount: args.amount * game.level}] }"#,
        );
        let args = json!({"amount": 5}).as_object().unwrap().clone();
        let steps = p
            .run_command("demo.reward", &json!({"level": 3}), &args)
            .unwrap();
        assert_eq!(steps, vec![Step::GiveGold { amount: 15 }]);
        assert!(p.has_fn("demo.reward"));
        assert!(!p.has_fn("demo.nope"));
    }

    #[test]
    fn condition_returns_bool() {
        let p = plugins(r#"fn rich(game, args) { game.gold >= args.min }"#);
        let args = json!({"min": 100}).as_object().unwrap().clone();
        assert!(p
            .run_condition("demo.rich", &json!({"gold": 150}), &args)
            .unwrap());
        assert!(!p
            .run_condition("demo.rich", &json!({"gold": 50}), &args)
            .unwrap());
    }

    #[test]
    fn sandbox_stops_endless_loops_and_eval() {
        let p = plugins("fn spin(game, args) { loop {} } fn ev(game, args) { eval(\"1\") }");
        let a = Map::new();
        assert!(p.run_command("demo.spin", &json!({}), &a).is_err());
        assert!(p.run_command("demo.ev", &json!({}), &a).is_err() || !p.errors.is_empty());
    }

    #[test]
    fn bad_script_is_reported() {
        let p = plugins("fn broken(game, args) { ");
        assert!(p.errors.contains_key("demo"));
        assert!(p.catalog()[0].error.is_some());
    }
}

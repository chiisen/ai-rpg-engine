//! 表格式陣列：{"cols": [...], "rows": [[...], ...]}。
//!
//! 讀取時也接受單一物件或物件陣列；寫出時一律轉成表格式。

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

/// 把表格式（或物件、物件陣列）轉成物件清單。錯誤訊息帶列號。
pub fn table_to_objects(v: &Value) -> Result<Vec<Map<String, Value>>, String> {
    match v {
        Value::Object(o) if o.contains_key("cols") || o.contains_key("rows") => {
            let cols = o
                .get("cols")
                .and_then(Value::as_array)
                .ok_or("表格式缺少 cols 陣列")?;
            let cols: Vec<String> = cols
                .iter()
                .map(|c| {
                    c.as_str()
                        .map(str::to_string)
                        .ok_or("cols 的元素必須是字串")
                })
                .collect::<Result<_, _>>()?;
            if !cols.iter().any(|c| c == "id") {
                return Err("cols 必須包含 id".into());
            }
            for k in o.keys() {
                if k != "cols" && k != "rows" {
                    return Err(format!("表格式只能有 cols 與 rows，多了 {k}"));
                }
            }
            let rows = match o.get("rows") {
                None => return Ok(Vec::new()),
                Some(r) => r.as_array().ok_or("rows 必須是陣列")?,
            };
            let mut out = Vec::new();
            for (i, row) in rows.iter().enumerate() {
                let row = row
                    .as_array()
                    .ok_or_else(|| format!("rows[{i}] 必須是陣列"))?;
                if row.len() > cols.len() {
                    return Err(format!(
                        "rows[{i}] 有 {} 個值，比 cols 的 {} 個多",
                        row.len(),
                        cols.len()
                    ));
                }
                let mut m = Map::new();
                for (c, val) in cols.iter().zip(row.iter()) {
                    if !val.is_null() {
                        m.insert(c.clone(), val.clone());
                    }
                }
                out.push(m);
            }
            Ok(out)
        }
        Value::Object(o) => Ok(vec![o.clone()]),
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, x)| {
                x.as_object()
                    .cloned()
                    .ok_or_else(|| format!("[{i}] 必須是物件"))
            })
            .collect(),
        Value::Null => Ok(Vec::new()),
        _ => Err("必須是表格式 {cols, rows}、物件或物件陣列".into()),
    }
}

/// 解析成型別清單；錯誤訊息帶列號與欄位。
pub fn parse_table<T: DeserializeOwned>(v: &Value) -> Result<Vec<T>, String> {
    let objs = table_to_objects(v)?;
    objs.into_iter()
        .enumerate()
        .map(|(i, o)| {
            let id = o
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            serde_json::from_value(Value::Object(o))
                .map_err(|e| format!("第 {i} 列（id={id}）：{e}"))
        })
        .collect()
}

/// 寫成表格式。欄位順序依第一次出現的順序（id 永遠第一）。尾端的 null 省略。
pub fn to_table<T: Serialize>(items: &[T]) -> Value {
    let objs: Vec<Map<String, Value>> = items
        .iter()
        .filter_map(|x| serde_json::to_value(x).ok())
        .filter_map(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .collect();
    let mut cols: Vec<String> = vec!["id".into()];
    for o in &objs {
        for k in o.keys() {
            if !cols.contains(k) {
                cols.push(k.clone());
            }
        }
    }
    let rows: Vec<Value> = objs
        .iter()
        .map(|o| {
            let mut row: Vec<Value> = cols
                .iter()
                .map(|c| o.get(c).cloned().unwrap_or(Value::Null))
                .collect();
            while row.last().is_some_and(Value::is_null) {
                row.pop();
            }
            Value::Array(row)
        })
        .collect();
    let mut m = Map::new();
    m.insert(
        "cols".into(),
        Value::Array(cols.into_iter().map(Value::String).collect()),
    );
    m.insert("rows".into(), Value::Array(rows));
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Item;
    use serde_json::json;

    #[test]
    fn roundtrip() {
        let v = json!({"cols": ["id", "name", "kind", "price", "heal", "attack"],
            "rows": [["potion_hp", "治療藥水", "consumable", 20, 40],
                     ["sword_iron", "鐵劍", "weapon", 120, null, 8]]});
        let items: Vec<Item> = parse_table(&v).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].heal, 40);
        assert_eq!(items[1].attack, 8);
        let back = to_table(&items);
        let again: Vec<Item> = parse_table(&back).unwrap();
        assert_eq!(items, again);
    }

    #[test]
    fn single_object_and_errors() {
        let items: Vec<Item> = parse_table(&json!({"id": "herb", "name": "藥草"})).unwrap();
        assert_eq!(items[0].id, "herb");
        assert!(parse_table::<Item>(&json!({"cols": ["name"], "rows": []})).is_err());
        assert!(parse_table::<Item>(&json!({"cols": ["id"], "rows": [["a", 1]]})).is_err());
        assert!(
            parse_table::<Item>(&json!({"cols": ["id", "nmae"], "rows": [["a", "x"]]})).is_err()
        );
    }
}

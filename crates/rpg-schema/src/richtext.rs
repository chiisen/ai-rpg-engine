//! 對話文字控制碼（v0.10.0，issue #60）：顏色、道具圖示、停頓、顯示速度。
//!
//! 寫法（AI 好寫、驗證抓得到拼錯）：
//! - `{color:red}…{/color}`：換顏色，名稱或 `#RRGGBB`
//! - `{icon:道具ID}`：插入道具圖示
//! - `{wait:0.5}`：逐字顯示時停頓幾秒
//! - `{speed:fast}`：之後的字顯示速度（slow、normal、fast、instant）
//!
//! `{player}`、`{gold}`、`{var:名稱}` 由引擎先代入，不在這裡處理。

/// 文字的一段。
#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    Text { s: String, color: Option<[f32; 4]> },
    Icon(String),
    Wait(f32),
    Speed(f32),
}

/// 每秒顯示幾個字。
pub fn speed_cps(name: &str) -> Option<f32> {
    Some(match name {
        "slow" => 18.0,
        "normal" => 40.0,
        "fast" => 90.0,
        "instant" => f32::INFINITY,
        _ => return None,
    })
}

/// 顏色名稱或 #RRGGBB。
pub fn color(name: &str) -> Option<[f32; 4]> {
    let named = match name {
        "red" => [0.86, 0.22, 0.20, 1.0],
        "orange" => [0.93, 0.55, 0.16, 1.0],
        "yellow" | "gold" => [0.93, 0.74, 0.20, 1.0],
        "green" => [0.24, 0.62, 0.26, 1.0],
        "blue" => [0.22, 0.45, 0.85, 1.0],
        "purple" => [0.58, 0.32, 0.78, 1.0],
        "gray" | "grey" => [0.50, 0.50, 0.52, 1.0],
        "white" => [1.0, 1.0, 1.0, 1.0],
        "black" => [0.08, 0.08, 0.10, 1.0],
        _ => return crate::model::parse_color(name),
    };
    Some(named)
}

/// 一個 {…} 控制碼的內容；不是控制碼就回傳 None（照原樣當文字）。
enum Code {
    Color(Option<[f32; 4]>),
    EndColor,
    Icon(String),
    Wait(f32),
    Speed(f32),
}

fn code(inner: &str) -> Result<Code, String> {
    if inner == "/color" {
        return Ok(Code::EndColor);
    }
    let (k, v) = inner
        .split_once(':')
        .ok_or_else(|| format!("不認得的控制碼 {{{inner}}}"))?;
    match k {
        "color" => color(v).map(|c| Code::Color(Some(c))).ok_or_else(|| {
            format!("顏色「{v}」不認得（可用 red、green、blue、yellow、gray… 或 #RRGGBB）")
        }),
        "icon" if !v.is_empty() => Ok(Code::Icon(v.to_string())),
        "wait" => v
            .parse::<f32>()
            .ok()
            .filter(|s| (0.0..=5.0).contains(s))
            .map(Code::Wait)
            .ok_or_else(|| format!("wait 要是 0 到 5 秒（現在是「{v}」）")),
        "speed" => speed_cps(v)
            .map(Code::Speed)
            .ok_or_else(|| format!("speed 只能是 slow、normal、fast、instant（現在是「{v}」）")),
        _ => Err(format!("不認得的控制碼 {{{inner}}}")),
    }
}

/// 拆成一段一段；不認得的 {…} 照原樣當文字。
pub fn parse(s: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut col: Option<[f32; 4]> = None;
    let mut rest = s;
    let flush = |cur: &mut String, out: &mut Vec<Span>, col: Option<[f32; 4]>| {
        if !cur.is_empty() {
            out.push(Span::Text {
                s: std::mem::take(cur),
                color: col,
            });
        }
    };
    while let Some(i) = rest.find('{') {
        cur.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else {
            cur.push_str(&rest[i..]);
            rest = "";
            break;
        };
        let inner = &after[..j];
        match code(inner) {
            Ok(c) => {
                flush(&mut cur, &mut out, col);
                match c {
                    Code::Color(c) => col = c,
                    Code::EndColor => col = None,
                    Code::Icon(id) => out.push(Span::Icon(id)),
                    Code::Wait(t) => out.push(Span::Wait(t)),
                    Code::Speed(v) => out.push(Span::Speed(v)),
                }
            }
            Err(_) => cur.push_str(&rest[i..i + j + 2]),
        }
        rest = &after[j + 1..];
    }
    cur.push_str(rest);
    flush(&mut cur, &mut out, col);
    out
}

/// 拿掉控制碼的純文字（提示訊息、記錄檔用）；圖示換成空字串。
pub fn plain(s: &str) -> String {
    parse(s)
        .into_iter()
        .filter_map(|sp| match sp {
            Span::Text { s, .. } => Some(s),
            _ => None,
        })
        .collect()
}

/// 檢查文字裡的控制碼：拼錯、顏色沒關。回傳問題描述。
pub fn check(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open = 0i32;
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else { break };
        let inner = &after[..j];
        let engine_slot = matches!(inner, "player" | "gold") || inner.starts_with("var:");
        if !engine_slot {
            match code(inner) {
                Ok(Code::Color(_)) => open += 1,
                Ok(Code::EndColor) => open -= 1,
                Ok(_) => {}
                Err(e) => out.push(e),
            }
        }
        rest = &after[j + 1..];
    }
    if open > 0 {
        out.push("{color:…} 沒有用 {/color} 結束".into());
    } else if open < 0 {
        out.push("{/color} 比 {color:…} 多".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codes() {
        let v = parse("拿到{color:red}火焰劍{/color}{icon:sword}！{wait:0.5}{speed:fast}好快");
        assert!(matches!(&v[0], Span::Text { s, color: None } if s == "拿到"));
        assert!(matches!(&v[1], Span::Text { s, color: Some(_) } if s == "火焰劍"));
        assert_eq!(v[2], Span::Icon("sword".into()));
        assert!(matches!(&v[3], Span::Text { s, color: None } if s == "！"));
        assert_eq!(v[4], Span::Wait(0.5));
        assert_eq!(v[5], Span::Speed(90.0));
        assert_eq!(plain("拿到{color:#ff0000}劍{/color}"), "拿到劍");
        assert_eq!(plain("{unknown} 照留"), "{unknown} 照留");
    }

    #[test]
    fn checks_mistakes() {
        assert!(check("{color:red}紅{/color} {player} {var:x}").is_empty());
        assert_eq!(check("{colr:red}").len(), 1);
        assert_eq!(check("{color:pinky}").len(), 1);
        assert_eq!(check("{color:red}沒關").len(), 1);
        assert_eq!(check("{wait:9}").len(), 1);
    }
}

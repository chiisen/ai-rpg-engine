//! 網頁連本機 rpg-mcp（issue #78）：AI 在本機改專案，網頁（遊樂場）的遊戲畫面跟著變。
//!
//! `rpg-mcp --web`（或環境變數 RPG_MCP_WEB=1）在 127.0.0.1:7878 開 WebSocket（`--web-port` 換埠）。
//! - **本機**（預設，只聽 127.0.0.1）：不用配對，靠檢查 Origin（只收允許的網站）和 Host
//!   （只收 localhost／127.0.0.1，擋 DNS rebinding）擋掉其他網站。
//! - **區網或通道**（`--web-lan`，聽 0.0.0.0）：一定要配對。web_status 工具產生一次性的 6 位數配對碼
//!   （2 分鐘過期、猜錯 5 次作廢）和連結 `…/playground.html#connect=ws://…&pair=碼`（# 後面不會送到網站）；
//!   配對成功後瀏覽器記住裝置憑證，之後自動連。`rpg-mcp devices list|revoke ID|clear` 管理已配對裝置。
//! - 預設只能觀看：網頁只收專案檔案。`--web-control` 才讓網頁送工具呼叫回來（一樣只動這個專案）。
//! - 網頁送來的訊息最大 64 KB；路徑限制照 #80（建議搭配 --root）。

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::Message;

/// 預設的埠。
pub const DEFAULT_PORT: u16 = 7878;
/// 網頁送來的訊息最大多少位元組。
const MAX_IN: usize = 64 * 1024;
/// 配對碼幾秒過期。
const PAIR_SECONDS: u64 = 120;
/// 配對碼最多猜錯幾次。
const PAIR_TRIES: u32 = 5;
/// 預設允許的網站（另外用 --web-origin 加）。
const ORIGINS: &[&str] = &["https://chiisen.github.io"];
/// 遊樂場的網址。
const PLAYGROUND: &str = "https://chiisen.github.io/ai-rpg-engine/playground.html";

/// 啟動選項。
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub port: u16,
    pub lan: bool,
    pub control: bool,
    pub origins: Vec<String>,
}

impl Options {
    /// 從命令列與環境變數讀；沒有 --web 就回傳 None。
    pub fn from_env() -> Option<Options> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let has = |f: &str| args.iter().any(|a| a == f);
        let value = |f: &str| {
            args.iter()
                .position(|a| a == f)
                .and_then(|i| args.get(i + 1).cloned())
        };
        let env_on = std::env::var("RPG_MCP_WEB").is_ok_and(|v| v == "1");
        if !(has("--web") || has("--web-lan") || env_on) {
            return None;
        }
        let mut origins: Vec<String> = ORIGINS.iter().map(|s| s.to_string()).collect();
        for (i, a) in args.iter().enumerate() {
            if a == "--web-origin" {
                if let Some(o) = args.get(i + 1) {
                    origins.push(o.trim_end_matches('/').to_string());
                }
            }
        }
        Some(Options {
            port: value("--web-port")
                .and_then(|p| p.parse().ok())
                .unwrap_or(DEFAULT_PORT),
            lan: has("--web-lan"),
            control: has("--web-control"),
            origins,
        })
    }
}

struct Pairing {
    code: String,
    made: Instant,
    wrong: u32,
}

struct Shared {
    opts: Options,
    project: Option<PathBuf>,
    /// 上次送出的檔案（JSON 字串，比較有沒有變）。
    last: String,
    clients: Vec<Sender<String>>,
    pairing: Option<Pairing>,
    error: Option<String>,
}

static SHARED: OnceLock<Arc<Mutex<Shared>>> = OnceLock::new();

fn shared() -> Option<&'static Arc<Mutex<Shared>>> {
    SHARED.get()
}

/// 遊樂場的網址，帶入指定的埠（沒指定時遊樂場維持預設的 7878）。
pub fn playground_url(port: u16) -> String {
    format!("{PLAYGROUND}#connect=ws://127.0.0.1:{port}")
}

/// 開始聽連線（在背景執行緒）；指定埠被占用時往後找下一個可用的埠，回傳實際的埠。
pub fn start(opts: Options) -> Option<u16> {
    let ip = if opts.lan { "0.0.0.0" } else { "127.0.0.1" };
    let mut listener = None;
    let mut last_err: Option<std::io::Error> = None;
    let mut picked = opts.port;
    if opts.port == 0 {
        match TcpListener::bind(format!("{ip}:0")) {
            Ok(l) => {
                let p = l.local_addr().map(|a| a.port()).unwrap_or(0);
                listener = Some(l);
                picked = p;
            }
            Err(e) => last_err = Some(e),
        }
    } else {
        // issue #92：7878 被占用就自動用下一個可用的埠；其他啟動錯誤（例如沒有權限）就停下來回報。
        for p in opts.port..=u16::MAX {
            match TcpListener::bind(format!("{ip}:{p}")) {
                Ok(l) => {
                    listener = Some(l);
                    picked = p;
                    break;
                }
                Err(e) if e.kind() == ErrorKind::AddrInUse => last_err = Some(e),
                Err(e) => {
                    last_err = Some(e);
                    break;
                }
            }
        }
    }
    let s = Arc::new(Mutex::new(Shared {
        opts: opts.clone(),
        project: None,
        last: String::new(),
        clients: Vec::new(),
        pairing: None,
        error: None,
    }));
    if SHARED.set(s.clone()).is_err() {
        return listener.and_then(|l| l.local_addr().ok().map(|a| a.port()));
    }
    let addr = format!("{ip}:{picked}");
    match listener {
        Some(listener) => {
            if let Ok(mut g) = s.lock() {
                g.opts.port = picked;
            }
            crate::log::line(&format!(
                "網頁連線：聽 {addr}（{}，{}）",
                if opts.lan {
                    "區網要配對"
                } else {
                    "只限本機"
                },
                if opts.control {
                    "網頁可以送指令"
                } else {
                    "只能觀看"
                }
            ));
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    std::thread::spawn(move || {
                        if let Err(e) = serve(stream) {
                            crate::log::line(&format!("網頁連線結束：{e}"));
                        }
                    });
                }
            });
            std::thread::spawn(watch_loop);
            Some(picked)
        }
        None => {
            let e = last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "沒有可用的埠".into());
            crate::log::line(&format!("網頁連線：{addr} 開不起來：{e}"));
            if let Ok(mut g) = s.lock() {
                g.error = Some(format!(
                    "{addr} 開不起來：{e}（埠被佔用時會自動往後找下一個；仍失敗請看錯誤原因）"
                ));
            }
            None
        }
    }
}

/// 工具動到某個專案：網頁改看這個專案，並馬上檢查有沒有變。
pub fn touch(project_dir: &str) {
    let Some(s) = shared() else {
        return;
    };
    if let Ok(mut g) = s.lock() {
        let p = PathBuf::from(project_dir);
        if g.project.as_ref() != Some(&p) {
            g.project = Some(p);
            g.last.clear();
        }
    }
    push_if_changed();
}

fn project_files(dir: &Path) -> Option<String> {
    let data = if dir.join("project.json").is_file() {
        dir.to_path_buf()
    } else {
        dir.join("game_data")
    };
    let p = rpg_schema::Project::load_dir(&data).ok()?;
    serde_json::to_string(&p.to_files()).ok()
}

/// 專案檔案變了就送給所有網頁。
fn push_if_changed() {
    let Some(s) = shared() else {
        return;
    };
    let dir = match s.lock() {
        Ok(g) if !g.clients.is_empty() => g.project.clone(),
        _ => return,
    };
    let Some(dir) = dir else {
        return;
    };
    let Some(files) = project_files(&dir) else {
        return;
    };
    if let Ok(mut g) = s.lock() {
        if g.last == files {
            return;
        }
        g.last = files.clone();
        let msg = format!(r#"{{"type":"files","files":{files}}}"#);
        g.clients.retain(|c| c.send(msg.clone()).is_ok());
    }
}

/// 檔案也可能被別的程式改（編輯器、AI 直接寫檔）：每秒看一次。
fn watch_loop() {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        push_if_changed();
    }
}

fn origin_ok(opts: &Options, origin: Option<&str>) -> bool {
    let Some(o) = origin else {
        return false;
    };
    let o = o.trim_end_matches('/');
    if opts.origins.iter().any(|a| a == o) {
        return true;
    }
    // 本機開的網頁（rpg-player 匯出的網頁版、serve.bat）
    ["http://localhost", "http://127.0.0.1"].iter().any(|h| {
        o == *h
            || o.strip_prefix(h)
                .and_then(|r| r.strip_prefix(':'))
                .is_some_and(|p| p.parse::<u16>().is_ok())
    })
}

fn host_ok(opts: &Options, host: Option<&str>) -> bool {
    if opts.lan {
        // 區網或通道：Host 是什麼都可能，靠配對保護
        return true;
    }
    let Some(h) = host else {
        return false;
    };
    let port = opts.port.to_string();
    ["127.0.0.1", "localhost"]
        .iter()
        .any(|n| h == *n || h == format!("{n}:{port}"))
}

fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    let _ = getrandom::fill(&mut b);
    b
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

// ───────────────────────── 已配對的裝置 ─────────────────────────

/// 已配對裝置的檔案：rpg-mcp 旁邊的 rpg-mcp-devices.json（只存憑證的雜湊）。
pub fn devices_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("rpg-mcp-devices.json")))
        .unwrap_or_else(|| PathBuf::from("rpg-mcp-devices.json"))
}

fn load_devices() -> BTreeMap<String, Value> {
    std::fs::read_to_string(devices_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_devices(d: &BTreeMap<String, Value>) {
    let text = serde_json::to_string_pretty(d).unwrap_or_default();
    let _ = std::fs::write(devices_path(), text);
}

/// 列出已配對裝置（不含憑證）。
pub fn list_devices() -> Vec<Value> {
    load_devices()
        .into_iter()
        .map(|(id, v)| json!({"id": id, "name": v["name"], "paired": v["paired"]}))
        .collect()
}

/// `rpg-mcp devices list|revoke ID|clear`：回傳要印出的文字。
pub fn devices_cli(args: &[String]) -> String {
    match args.first().map(String::as_str) {
        Some("revoke") => {
            let Some(id) = args.get(1) else {
                return "用法：rpg-mcp devices revoke <裝置 ID>".into();
            };
            let mut d = load_devices();
            if d.remove(id).is_some() {
                save_devices(&d);
                format!("已撤銷裝置 {id}")
            } else {
                format!("沒有裝置 {id}")
            }
        }
        Some("clear") => {
            save_devices(&BTreeMap::new());
            "已清掉所有配對的裝置".into()
        }
        _ => {
            let list = list_devices();
            if list.is_empty() {
                "還沒有配對的裝置".into()
            } else {
                list.iter()
                    .map(|v| {
                        format!(
                            "{}  {}  {}",
                            v["id"].as_str().unwrap_or(""),
                            v["paired"].as_str().unwrap_or(""),
                            v["name"].as_str().unwrap_or("")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
    }
}

// ───────────────────────── 狀態與配對碼（web_status 工具） ─────────────────────────

/// 這台電腦在區網的 IP（UDP 不會真的送出封包）。
fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:80").ok()?;
    s.local_addr().ok().map(|a: SocketAddr| a.ip().to_string())
}

/// web_status：網頁連線的狀態；區網模式時產生新的配對碼與連結。
pub fn status() -> Value {
    let Some(s) = shared() else {
        return json!({
            "running": false,
            "hint": "啟動 rpg-mcp 時加 --web（只限本機）或 --web-lan（區網，要配對），網頁的遊樂場就能連進來看畫面",
        });
    };
    let Ok(mut g) = s.lock() else {
        return json!({"running": false});
    };
    let opts = g.opts.clone();
    let host = if opts.lan {
        lan_ip().unwrap_or_else(|| "這台電腦的IP".into())
    } else {
        "127.0.0.1".into()
    };
    let ws = format!("ws://{host}:{}", opts.port);
    let mut out = json!({
        "running": g.error.is_none(),
        "error": g.error,
        "address": ws,
        "mode": if opts.lan { "lan（要配對）" } else { "local（只限本機，不用配對）" },
        "control": opts.control,
        "project": g.project.as_ref().map(|p| p.display().to_string()),
        "connected_pages": g.clients.len(),
        "devices": list_devices(),
    });
    if opts.lan {
        let code = format!(
            "{:06}",
            u32::from_le_bytes(random_bytes(4).try_into().unwrap_or([0; 4])) % 1_000_000
        );
        g.pairing = Some(Pairing {
            code: code.clone(),
            made: Instant::now(),
            wrong: 0,
        });
        out["pair_code"] = json!(code);
        out["pair_link"] = json!(format!("{PLAYGROUND}#connect={ws}&pair={code}"));
        out["pair_note"] = json!("配對碼只能用一次、2 分鐘內有效。https 的網頁（GitHub Pages）連不到區網的 ws:// 位址（瀏覽器擋混合內容）：區網裡要用 http 開的網頁版（serve.bat），或用通道（Cloudflare Tunnel 等）把 connect= 後面換成通道的 wss:// 網址");
    } else {
        out["link"] = json!(format!("{PLAYGROUND}#connect={ws}"));
    }
    out
}

/// 檢查配對碼：對了就作廢並回傳 true。
fn try_pair(code: &str) -> Result<(), &'static str> {
    let s = shared().ok_or("沒有開網頁連線")?;
    let mut g = s.lock().map_err(|_| "內部錯誤")?;
    let Some(p) = &mut g.pairing else {
        return Err("沒有有效的配對碼，請 AI 用 web_status 產生新的");
    };
    if p.made.elapsed() > Duration::from_secs(PAIR_SECONDS) {
        g.pairing = None;
        return Err("配對碼過期了，請產生新的");
    }
    if p.code == code {
        g.pairing = None;
        return Ok(());
    }
    p.wrong += 1;
    if p.wrong >= PAIR_TRIES {
        g.pairing = None;
        return Err("猜錯太多次，配對碼作廢了，請產生新的");
    }
    Err("配對碼不對")
}

// ───────────────────────── 一條連線 ─────────────────────────

fn serve(stream: TcpStream) -> Result<(), String> {
    let s = shared().ok_or("沒有設定")?.clone();
    let opts = s.lock().map_err(|e| e.to_string())?.opts.clone();
    let peer = stream
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_default();
    let mut ua = String::new();
    let check = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let h = |k: &str| req.headers().get(k).and_then(|v| v.to_str().ok());
        ua = h("user-agent").unwrap_or("").chars().take(80).collect();
        if !origin_ok(&opts, h("origin")) || !host_ok(&opts, h("host")) {
            let mut e = ErrorResponse::new(Some("這個網站不能連到 rpg-mcp".into()));
            *e.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            return Err(e);
        }
        Ok(resp)
    };
    let mut cfg = WebSocketConfig::default();
    cfg.max_message_size = Some(MAX_IN);
    cfg.max_frame_size = Some(MAX_IN);
    let mut ws = tungstenite::accept_hdr_with_config(stream, check, Some(cfg))
        .map_err(|e| format!("{peer} 握手失敗：{e}"))?;
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(200)))
        .map_err(|e| e.to_string())?;
    crate::log::line(&format!("網頁連線：{peer} 連上了"));

    // 等第一則 hello（本機模式不用驗證；區網模式要裝置憑證或配對碼）
    let deadline = Instant::now() + Duration::from_secs(30);
    let hello = loop {
        match ws.read() {
            Ok(Message::Text(t)) => break serde_json::from_str::<Value>(&t).unwrap_or_default(),
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
        if Instant::now() > deadline {
            return Err("太久沒打招呼".into());
        }
    };
    let mut welcome = json!({"type": "welcome", "control": opts.control, "mode": if opts.lan { "lan" } else { "local" }});
    if opts.lan {
        let token = hello["token"].as_str().unwrap_or("");
        let known = !token.is_empty()
            && load_devices()
                .values()
                .any(|v| v["hash"].as_str() == Some(&token_hash(token)));
        if !known {
            let code = hello["pair"].as_str().unwrap_or("");
            if let Err(why) = try_pair(code) {
                let _ = ws.send(Message::text(
                    json!({"type": "error", "message": why}).to_string(),
                ));
                return Ok(());
            }
            // 配對成功：發一張這台裝置的憑證（rpg-mcp 只存雜湊）
            let token = hex(&random_bytes(32));
            let id = hex(&random_bytes(4));
            let mut d = load_devices();
            d.insert(
                id.clone(),
                json!({"hash": token_hash(&token), "name": ua, "paired": unix_now()}),
            );
            save_devices(&d);
            welcome["device"] = json!({"id": id, "token": token});
            crate::log::line(&format!("網頁連線：裝置 {id} 配對成功"));
        }
    }
    ws.send(Message::text(welcome.to_string()))
        .map_err(|e| e.to_string())?;

    let (tx, rx): (Sender<String>, Receiver<String>) = channel();
    if let Ok(mut g) = s.lock() {
        g.last.clear();
        g.clients.push(tx);
    }
    push_if_changed();

    loop {
        while let Ok(msg) = rx.try_recv() {
            ws.send(Message::text(msg)).map_err(|e| e.to_string())?;
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let reply = handle_page(&opts, &t);
                ws.send(Message::text(reply.to_string()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn unix_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// 網頁送來的訊息：觀看模式只回 pong；--web-control 才能叫工具（只動目前的專案）。
fn handle_page(opts: &Options, text: &str) -> Value {
    let msg: Value = serde_json::from_str(text).unwrap_or_default();
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    match msg["type"].as_str() {
        Some("tool") if opts.control => {
            let Some(dir) = shared()
                .and_then(|s| s.lock().ok())
                .and_then(|g| g.project.clone())
            else {
                return json!({"type": "tool_result", "id": id, "ok": false, "result": {"error": "rpg-mcp 還沒打開任何專案"}});
            };
            let name = msg["tool"].as_str().unwrap_or("");
            // 網頁不能叫會啟動程式或讀其他檔案的工具
            const BLOCKED: &[&str] = &[
                "init_project",
                "launch_preview",
                "export_game",
                "replay_report",
            ];
            if BLOCKED.contains(&name) {
                return json!({"type": "tool_result", "id": id, "ok": false, "result": {"error": format!("網頁不能使用 {name}")}});
            }
            let mut args = msg["args"].clone();
            if !args.is_object() {
                args = json!({});
            }
            args["project_dir"] = json!(dir.display().to_string());
            let mut state = crate::tools::State::default();
            let res = crate::tools::call(&mut state, name, args);
            let (ok, mut result) = match res {
                Ok(v) => (true, v),
                Err(v) => (false, v),
            };
            if let Some(o) = result.as_object_mut() {
                o.remove(crate::tools::IMAGE_KEY);
            }
            push_if_changed();
            json!({"type": "tool_result", "id": id, "ok": ok, "result": result})
        }
        Some("tool") => {
            json!({"type": "tool_result", "id": id, "ok": false, "result": {"error": "只開了觀看；rpg-mcp 要加 --web-control 才能從網頁叫工具"}})
        }
        _ => json!({"type": "pong", "id": id}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_and_host_checks() {
        let o = Options {
            port: 7878,
            lan: false,
            control: false,
            origins: vec!["https://chiisen.github.io".into()],
        };
        assert!(origin_ok(&o, Some("https://chiisen.github.io")));
        assert!(origin_ok(&o, Some("http://localhost:8080")));
        assert!(origin_ok(&o, Some("http://127.0.0.1")));
        assert!(!origin_ok(&o, Some("https://evil.example")));
        assert!(!origin_ok(&o, Some("http://localhost.evil.example")));
        assert!(!origin_ok(
            &o,
            Some("https://chiisen.github.io.evil.example")
        ));
        assert!(!origin_ok(&o, None));
        assert!(host_ok(&o, Some("127.0.0.1:7878")));
        assert!(host_ok(&o, Some("localhost:7878")));
        // DNS rebinding：別的網域指到 127.0.0.1
        assert!(!host_ok(&o, Some("evil.example:7878")));
        assert!(!host_ok(&o, None));
        let lan = Options { lan: true, ..o };
        assert!(host_ok(&lan, Some("my-tunnel.example")));
        assert_eq!(
            playground_url(7879),
            "https://chiisen.github.io/ai-rpg-engine/playground.html#connect=ws://127.0.0.1:7879"
        );
    }
}

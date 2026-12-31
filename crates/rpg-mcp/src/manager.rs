//! 連線管理頁（issue #92）：列出這台電腦上執行中的 rpg-mcp、關閉單一連線或全部關閉。
//!
//! - 每個以管道啟動的 rpg-mcp 會在 `instances/` 寫一筆自己的資料，並在 127.0.0.1 的隨機埠開一個
//!   只收本機、要權杖的控制端點（GET /alive、POST /shutdown）。
//! - 直接雙擊（標準輸入是主控台）或加 `--manager` 時，這個程序開管理頁 HTTP 服務並用瀏覽器打開；
//!   管理頁本身不是連線，不會列在清單裡。
//! - 關閉一律通知對方程序「自己結束」：控制端點設定關閉旗標，對方的 stdio 迴圈等進行中的工具
//!   呼叫（含寫檔）做完才移除自己的資料並返回 main，不由管理頁依 PID 強制結束。
//! - 管理頁與控制端點都只聽 127.0.0.1，檢查 Host、Origin，並要求每次啟動隨機產生的權杖；
//!   頁面上的專案名稱、路徑、用戶端名稱等一律先經過 HTML 跳脫。

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 管理頁與控制端點的請求大小上限。
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 64 * 1024;
/// 等對方程序真的結束最多等多久。
const CLOSE_TIMEOUT: Duration = Duration::from_secs(60);
const PAGE_TEMPLATE: &str = include_str!("manager_page.html");

/// 每個執行中的 rpg-mcp 寫在 `instances/<id>.json` 的資料。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub pid: u32,
    pub started: u64,
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub client_version: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub web_port: Option<u16>,
    pub control_port: u16,
    pub control_token: String,
    pub mcp_version: String,
    /// 管理頁本身也是登記的一員；清單不顯示它，但「全部關閉」會一起結束它。
    #[serde(default)]
    pub manager: bool,
    /// 啟動時這個 PID 的程序身分（Windows 建立時間／Linux starttime），用來判斷 PID 是否被別的程式沿用。
    #[serde(default)]
    pub pid_identity: Option<u64>,
}

// ───────────────────────── 進行中的工作與關閉旗標 ─────────────────────────

/// 一個程序的關閉流程：先記下進行中的工具呼叫，關閉要求進來時等它們做完，再返回 main。
pub struct Lifecycle {
    active: Mutex<usize>,
    idle: Condvar,
    shutdown: AtomicBool,
    ack: AtomicBool,
}

impl Lifecycle {
    pub fn new() -> Self {
        Lifecycle {
            active: Mutex::new(0),
            idle: Condvar::new(),
            shutdown: AtomicBool::new(false),
            ack: AtomicBool::new(false),
        }
    }

    /// 進入一個工具呼叫；離開時自動扣掉。
    pub fn enter(&self) -> ActiveGuard<'_> {
        if let Ok(mut n) = self.active.lock() {
            *n += 1;
        }
        ActiveGuard { lc: self }
    }

    pub fn wait_idle(&self) {
        if let Ok(mut n) = self.active.lock() {
            while *n > 0 {
                match self.idle.wait(n) {
                    Ok(g) => n = g,
                    Err(_) => return,
                }
            }
        }
    }

    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown.load(Ordering::SeqCst)
    }

    pub fn mark_shutdown_ack(&self) {
        self.ack.store(true, Ordering::SeqCst);
    }

    /// 等控制端點把回應送出去，避免程序太早結束讓對方收不到回應。
    pub fn wait_shutdown_ack(&self, limit: Duration) {
        let deadline = Instant::now() + limit;
        while !self.ack.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self::new()
    }
}

pub struct ActiveGuard<'a> {
    lc: &'a Lifecycle,
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut n) = self.lc.active.lock() {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.lc.idle.notify_all();
            }
        }
    }
}

static LIFECYCLE: OnceLock<Lifecycle> = OnceLock::new();

pub fn lifecycle() -> &'static Lifecycle {
    LIFECYCLE.get_or_init(Lifecycle::new)
}

/// 所有工具呼叫都掛這個守衛；關閉要求進來時會等它做完才讓程序結束。
pub fn active_guard() -> ActiveGuard<'static> {
    lifecycle().enter()
}

pub fn shutdown_requested() -> bool {
    lifecycle().shutdown_requested()
}

pub fn wait_idle() {
    lifecycle().wait_idle();
}

pub fn wait_shutdown_ack() {
    lifecycle().wait_shutdown_ack(Duration::from_secs(1));
}

// ───────────────────────── 自己的連線資料 ─────────────────────────

static SELF: OnceLock<Mutex<Option<Instance>>> = OnceLock::new();

fn self_cell() -> &'static Mutex<Option<Instance>> {
    SELF.get_or_init(|| Mutex::new(None))
}

/// 狀態資料夾：預設在系統暫存資料夾的 `rpg-mcp-manager`（Unix 上依使用者分開放），
/// 可用 `RPG_MCP_STATE_DIR` 隔離測試。
pub fn state_dir() -> PathBuf {
    if let Ok(v) = std::env::var("RPG_MCP_STATE_DIR") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    #[cfg(windows)]
    {
        std::env::temp_dir().join("rpg-mcp-manager")
    }
    #[cfg(not(windows))]
    {
        if let Some(d) = std::env::var_os("XDG_RUNTIME_DIR") {
            return PathBuf::from(d).join("rpg-mcp-manager");
        }
        use sha2::{Digest, Sha256};
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_default();
        let home = std::env::var("HOME").unwrap_or_default();
        let hash = Sha256::digest(format!("{user}\0{home}").as_bytes());
        let tag: String = hash.iter().take(6).map(|b| format!("{b:02x}")).collect();
        std::env::temp_dir().join(format!("rpg-mcp-manager-{tag}"))
    }
}

fn instances_dir() -> PathBuf {
    state_dir().join("instances")
}

fn registry_path(id: &str) -> PathBuf {
    instances_dir().join(format!("{id}.json"))
}

fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_instance(inst: &Instance) -> Result<(), String> {
    let dir = instances_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("建立狀態資料夾失敗：{e}"))?;
    #[cfg(unix)]
    if let Some(state) = dir.parent() {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(state, fs::Permissions::from_mode(0o700));
    }
    let target = dir.join(format!("{}.json", inst.id));
    let tmp = dir.join(format!("{}.json.tmp-{}", inst.id, std::process::id()));
    let text = serde_json::to_vec(inst).map_err(|e| e.to_string())?;
    fs::write(&tmp, &text).map_err(|e| format!("寫入連線資料失敗：{e}"))?;
    if fs::rename(&tmp, &target).is_err() {
        // Windows 上目標存在時 rename 不一定能覆蓋，先刪再換。
        let _ = fs::remove_file(&target);
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("更新連線資料失敗：{e}"));
        }
    }
    Ok(())
}

fn update_self<F: FnOnce(&mut Instance)>(f: F) {
    let cell = self_cell();
    let Ok(mut g) = cell.lock() else {
        return;
    };
    let Some(inst) = g.as_mut() else {
        return;
    };
    f(inst);
    let copy = inst.clone();
    drop(g);
    if let Err(e) = write_instance(&copy) {
        crate::log::line(&e);
    }
}

/// 記下 MCP 用戶端的 initialize clientInfo（名稱與版本）。
pub fn set_client(name: &str, version: &str) {
    let name = name.trim();
    let version = version.trim();
    if name.is_empty() && version.is_empty() {
        return;
    }
    update_self(|inst| {
        inst.client = name.to_string();
        inst.client_version = version.to_string();
    });
}

/// 記下工具呼叫用到的專案：顯示資料夾名稱與完整路徑。
pub fn set_project(project_dir: &str) {
    let (name, path) = project_info(project_dir);
    update_self(|inst| {
        inst.project = name;
        inst.path = path;
    });
}

fn project_info(project_dir: &str) -> (String, String) {
    let p = PathBuf::from(project_dir);
    let abs = strip_verbatim(p.canonicalize().unwrap_or_else(|_| {
        if p.is_absolute() {
            p.clone()
        } else {
            std::env::current_dir().unwrap_or_default().join(&p)
        }
    }));
    // project_dir 可以直接指到 game_data；顯示時統一回到專案根資料夾。
    let is_game_data = abs.join("project.json").is_file()
        || abs
            .file_name()
            .is_some_and(|n| n == std::ffi::OsStr::new("game_data"));
    let root = if is_game_data {
        abs.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| abs.clone())
    } else {
        abs
    };
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| root.display().to_string());
    (name, root.display().to_string())
}

/// Windows 的 canonicalize 會加上 `\\?\` 前綴；顯示給使用者時拿掉。
fn strip_verbatim(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(s) = p.to_str() {
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    p
}

/// 以管道啟動時呼叫：登記這筆連線並開始聽本機控制端點。
pub fn register(web_port: Option<u16>) -> Result<(), String> {
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| format!("控制端點開不起來：{e}"))?;
    let control_port = listener
        .local_addr()
        .map_err(|e| format!("控制端點位址失敗：{e}"))?
        .port();
    let (project, path) = match crate::guard::root() {
        Some(root) => {
            let root = strip_verbatim(root.to_path_buf());
            let name = root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| root.display().to_string());
            (name, root.display().to_string())
        }
        None => (String::new(), String::new()),
    };
    let inst = Instance {
        id: random_hex(8),
        pid: std::process::id(),
        started: unix_now(),
        client: String::new(),
        client_version: String::new(),
        project,
        path,
        web_port,
        control_port,
        control_token: random_hex(32),
        mcp_version: env!("CARGO_PKG_VERSION").to_string(),
        manager: false,
        pid_identity: process_identity(std::process::id()),
    };
    write_instance(&inst)?;
    if let Ok(mut g) = self_cell().lock() {
        *g = Some(inst.clone());
    }
    let id = inst.id.clone();
    let token = inst.control_token.clone();
    thread::spawn(move || control_loop(listener, id, token, control_port));
    Ok(())
}

/// 管理頁本身登記到同一份狀態資料夾，讓其他管理頁的「全部關閉」也能結束它。
fn register_manager(port: u16, token: &str) -> Result<String, String> {
    let inst = Instance {
        id: random_hex(8),
        pid: std::process::id(),
        started: unix_now(),
        client: String::new(),
        client_version: String::new(),
        project: String::new(),
        path: String::new(),
        web_port: None,
        control_port: port,
        control_token: token.to_string(),
        mcp_version: env!("CARGO_PKG_VERSION").to_string(),
        manager: true,
        pid_identity: process_identity(std::process::id()),
    };
    write_instance(&inst)?;
    if let Ok(mut g) = self_cell().lock() {
        *g = Some(inst.clone());
    }
    Ok(inst.id)
}

fn own_instance_id() -> Option<String> {
    self_cell()
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|i| i.id.clone()))
}

/// 程序結束前把自己的資料移除，讓管理頁不會繼續列出它。
pub fn unregister() {
    if let Ok(mut g) = self_cell().lock() {
        if let Some(inst) = g.take() {
            let _ = fs::remove_file(registry_path(&inst.id));
        }
    }
}

/// 雙擊 rpg-mcp.exe 或加 `--manager` 時進入管理頁模式。
pub fn is_manager_mode(args: &[String], stdin_is_terminal: bool) -> bool {
    args.iter().any(|a| a == "--manager") || stdin_is_terminal
}

fn control_loop(listener: TcpListener, id: String, token: String, port: u16) {
    for stream in listener.incoming().flatten() {
        let id = id.clone();
        let token = token.clone();
        thread::spawn(move || {
            let _ = handle_control(stream, &id, &token, port);
        });
    }
}

fn handle_control(mut stream: TcpStream, id: &str, token: &str, port: u16) -> std::io::Result<()> {
    set_timeouts(&stream);
    let Some(req) = read_request(&mut stream)? else {
        return Ok(());
    };
    let auth = host_matches(req.header("host"), port)
        && origin_matches(req.header("origin"), port)
        && req.header("x-rpg-token") == Some(token);
    if !auth {
        return respond_json(
            &mut stream,
            403,
            &json!({"error": "只接受本機管理頁的授權請求"}),
        );
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/alive") => respond_json(
            &mut stream,
            200,
            &json!({"id": id, "pid": std::process::id()}),
        ),
        ("POST", "/shutdown") => {
            lifecycle().request_shutdown();
            respond_json(&mut stream, 202, &json!({"closing": true, "id": id}))?;
            lifecycle().mark_shutdown_ack();
            crate::log::line("收到管理頁的關閉通知，做完目前的工作後結束");
            Ok(())
        }
        _ => respond_json(&mut stream, 404, &json!({"error": "沒有這個端點"})),
    }
}

// ───────────────────────── HTTP 小工具 ─────────────────────────

struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, key: &str) -> Option<&str> {
        self.headers.get(key).map(String::as_str)
    }

    fn query(&self, key: &str) -> Option<&str> {
        self.query.get(key).map(String::as_str)
    }
}

fn set_timeouts(stream: &TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                match (hi, lo) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 3;
                    }
                    _ => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<HttpRequest>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > MAX_HEAD {
            return Ok(None);
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let Some(request_line) = lines.next() else {
        return Ok(None);
    };
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Ok(None);
    };
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let (path_raw, query_raw) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    let mut query = HashMap::new();
    for pair in query_raw.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        query.insert(pct_decode(k), pct_decode(v));
    }
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_BODY);
    let body_start = header_end + 4;
    let mut body = if body_start <= buf.len() {
        buf[body_start..].to_vec()
    } else {
        Vec::new()
    };
    while body.len() < content_len {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_len);
    Ok(Some(HttpRequest {
        method: method.to_string(),
        path: pct_decode(path_raw),
        query,
        headers,
        body,
    }))
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn respond_json(stream: &mut TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
    respond(
        stream,
        status,
        "application/json; charset=utf-8",
        value.to_string().as_bytes(),
    )
}

fn respond_html(stream: &mut TcpStream, status: u16, html: &str) -> std::io::Result<()> {
    stream.write_all(
        format!(
            "HTTP/1.1 {status} {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
             Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'\r\n\
             Connection: close\r\n\r\n",
            if status == 200 { "OK" } else { "Forbidden" },
            html.len()
        )
        .as_bytes(),
    )?;
    stream.write_all(html.as_bytes())?;
    stream.flush()
}

/// 管理頁或控制端點只收自己這個埠的 Host（127.0.0.1 或 localhost）。
fn host_matches(host: Option<&str>, port: u16) -> bool {
    matches!(
        host,
        Some(h) if h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")
    )
}

/// 只收本機同源的 Origin（http://127.0.0.1:埠 或 http://localhost:埠）。
fn origin_matches(origin: Option<&str>, port: u16) -> bool {
    matches!(
        origin,
        Some(o) if o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}")
    )
}

/// 對本機的端點送一個小請求（管理頁呼叫對方的控制端點時用）。
fn http_request(
    port: u16,
    method: &str,
    path: &str,
    token: &str,
    body: &str,
    timeout: Duration,
) -> std::io::Result<(u16, String)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\n\
         X-RPG-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp)?;
    let text = String::from_utf8_lossy(&resp);
    let status = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    Ok((status, body))
}

// ───────────────────────── 清單、關閉與等待 ─────────────────────────

/// 探測的結果：連不上時，只有確定的 PID 狀態才決定是「沒回應」還是「已結束」。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PidState {
    Alive,
    Dead,
    Unknown,
}

enum Probe {
    Alive,
    Unresponsive,
    Dead,
}

/// 清算單上的一筆：程序還活著但控制端點沒回應時仍保留，頁面會標明「沒有回應」。
#[derive(Clone, Debug)]
struct Entry {
    inst: Instance,
    responsive: bool,
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;

    #[repr(C)]
    pub struct FileTime {
        pub low: u32,
        pub high: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> Handle;
        pub fn GetExitCodeProcess(process: Handle, exit_code: *mut u32) -> i32;
        pub fn GetProcessTimes(
            process: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        pub fn CloseHandle(object: Handle) -> i32;
    }

    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
}

#[cfg(windows)]
fn pid_state(pid: u32) -> PidState {
    const STILL_ACTIVE: u32 = 259;
    if pid == 0 {
        return PidState::Dead;
    }
    unsafe {
        let handle = win::OpenProcess(win::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            // ERROR_INVALID_PARAMETER（87）：系統上沒有這個 PID；其他錯誤（例如沒有權限）無法確定。
            return match std::io::Error::last_os_error().raw_os_error() {
                Some(87) => PidState::Dead,
                _ => PidState::Unknown,
            };
        }
        let mut code = 0u32;
        let ok = win::GetExitCodeProcess(handle, &mut code);
        win::CloseHandle(handle);
        if ok == 0 {
            PidState::Unknown
        } else if code == STILL_ACTIVE {
            PidState::Alive
        } else {
            PidState::Dead
        }
    }
}

#[cfg(windows)]
fn process_identity(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = win::OpenProcess(win::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut creation = win::FileTime { low: 0, high: 0 };
        let mut exit = win::FileTime { low: 0, high: 0 };
        let mut kernel = win::FileTime { low: 0, high: 0 };
        let mut user = win::FileTime { low: 0, high: 0 };
        let ok = win::GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user);
        win::CloseHandle(handle);
        if ok == 0 {
            None
        } else {
            Some((u64::from(creation.high) << 32) | u64::from(creation.low))
        }
    }
}

#[cfg(unix)]
fn pid_state(pid: u32) -> PidState {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    if pid == 0 || pid > i32::MAX as u32 {
        return PidState::Dead;
    }
    // Linux 上已結束但還沒被父程序收走的程序（zombie）仍佔著 PID；看 /proc 的狀態欄位。
    #[cfg(target_os = "linux")]
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        if let Some(end) = stat.rfind(')') {
            if let Some(state) = stat[end + 1..].trim_start().chars().next() {
                if matches!(state, 'Z' | 'X' | 'x') {
                    return PidState::Dead;
                }
            }
        }
    }
    let r = unsafe { kill(pid as i32, 0) };
    if r == 0 {
        return PidState::Alive;
    }
    match std::io::Error::last_os_error().raw_os_error() {
        Some(3) => PidState::Dead,  // ESRCH
        Some(1) => PidState::Alive, // EPERM：程序存在，只是沒有權限送訊號
        _ => PidState::Unknown,
    }
}

#[cfg(target_os = "linux")]
fn process_identity(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let end = stat.rfind(')')?;
    // ')' 後面從第 3 欄（state）開始算；starttime 是第 22 欄，所以索引是 22 - 3 = 19。
    stat[end + 1..]
        .split_whitespace()
        .nth(19)?
        .parse::<u64>()
        .ok()
}

#[cfg(all(unix, not(target_os = "linux")))]
fn process_identity(_pid: u32) -> Option<u64> {
    None
}

#[cfg(not(any(windows, unix)))]
fn pid_state(_pid: u32) -> PidState {
    PidState::Unknown
}

#[cfg(not(any(windows, unix)))]
fn process_identity(_pid: u32) -> Option<u64> {
    None
}

/// 確定原本登記的那個程序已經結束：PID 不存在，或同一個 PID 現在是別的程序（身分不同）。
/// 無法取得身分時保守回 false，維持保留登記的行為；這裡只查詢，不會碰目前的程序。
fn process_gone(inst: &Instance) -> bool {
    if pid_state(inst.pid) == PidState::Dead {
        return true;
    }
    match (inst.pid_identity, process_identity(inst.pid)) {
        (Some(saved), Some(current)) => saved != current,
        _ => false,
    }
}

fn probe_alive(inst: &Instance) -> bool {
    if inst.control_port == 0 || !valid_id(&inst.id) {
        return false;
    }
    match http_request(
        inst.control_port,
        "GET",
        "/alive",
        &inst.control_token,
        "",
        Duration::from_millis(600),
    ) {
        Ok((200, body)) => serde_json::from_str::<Value>(&body)
            .ok()
            .is_some_and(|v| v["id"].as_str() == Some(inst.id.as_str())),
        _ => false,
    }
}

/// 先確認是不是原本那個程序；原本的已結束或探測失敗時，PID 還活著才標成「沒有回應」。
fn probe_instance(inst: &Instance) -> Probe {
    if process_gone(inst) {
        return Probe::Dead;
    }
    if probe_alive(inst) {
        Probe::Alive
    } else {
        Probe::Unresponsive
    }
}

/// 讀出所有登記；確定的死程序才清掉資料檔，沒有回應的活程序保留並標記。
fn scan_entries() -> Vec<Entry> {
    let dir = instances_dir();
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(inst) = serde_json::from_str::<Instance>(&text) else {
            continue;
        };
        match probe_instance(&inst) {
            Probe::Alive => out.push(Entry {
                inst,
                responsive: true,
            }),
            Probe::Unresponsive => out.push(Entry {
                inst,
                responsive: false,
            }),
            Probe::Dead => {
                let _ = fs::remove_file(&path);
            }
        }
    }
    out.sort_by(|a, b| {
        a.inst
            .started
            .cmp(&b.inst.started)
            .then(a.inst.pid.cmp(&b.inst.pid))
    });
    out
}

/// 這台電腦上活著的連線（不含管理頁本身）。
fn live_instances() -> Vec<Entry> {
    scan_entries()
        .into_iter()
        .filter(|e| !e.inst.manager)
        .collect()
}

fn all_live_entries() -> Vec<Entry> {
    scan_entries()
}

/// 已經開啟且還有回應的管理頁；第二次雙擊時沿用它的頁面。
fn find_existing_manager() -> Option<Instance> {
    all_live_entries()
        .into_iter()
        .filter(|e| e.inst.manager && e.responsive)
        .map(|e| e.inst)
        .min_by_key(|i| i.started)
}

fn manager_url(inst: &Instance) -> String {
    format!(
        "http://127.0.0.1:{}/?token={}",
        inst.control_port, inst.control_token
    )
}

fn instance_label(inst: &Instance) -> String {
    if inst.manager {
        "管理頁".to_string()
    } else if inst.project.is_empty() {
        "尚未開啟專案".to_string()
    } else {
        inst.project.clone()
    }
}

fn read_instance_file(id: &str) -> Option<Instance> {
    if !valid_id(id) {
        return None;
    }
    let text = fs::read_to_string(registry_path(id)).ok()?;
    let inst: Instance = serde_json::from_str(&text).ok()?;
    (inst.id == id).then_some(inst)
}

enum ShutdownSend {
    Sent,
    Gone,
    Failed(String),
}

fn send_shutdown(inst: &Instance) -> ShutdownSend {
    let path = if inst.manager {
        "/host-shutdown"
    } else {
        "/shutdown"
    };
    match http_request(
        inst.control_port,
        "POST",
        path,
        &inst.control_token,
        "{}",
        Duration::from_millis(1200),
    ) {
        Ok((202 | 200, _)) => ShutdownSend::Sent,
        Ok((status, _)) => ShutdownSend::Failed(format!("HTTP {status}")),
        Err(e) => {
            if process_gone(inst) {
                ShutdownSend::Gone
            } else {
                // PID 還活著（或無法確定）就不能把連不上當成已結束。
                ShutdownSend::Failed(format!("沒有回應：{e}"))
            }
        }
    }
}

/// 等對方程序真的結束：自己的資料檔不見了，控制埠也不再接受連線（程序已釋放執行檔）。
fn wait_gone(inst: &Instance) -> Result<(), String> {
    let deadline = Instant::now() + CLOSE_TIMEOUT;
    loop {
        let alive = probe_alive(inst);
        if !alive && !registry_path(&inst.id).exists() {
            return Ok(());
        }
        // 通知已送出後程序確定結束（例如崩潰、或 PID 被別的程式沿用）卻留下登記檔，可以安全清掉。
        if !alive && process_gone(inst) {
            let _ = fs::remove_file(registry_path(&inst.id));
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "等了 {} 秒，rpg-mcp（PID {}）還沒有結束",
                CLOSE_TIMEOUT.as_secs(),
                inst.pid
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn close_one(id: &str) -> Result<(), String> {
    let Some(inst) = read_instance_file(id) else {
        return Err("找不到這筆連線，可能已經結束了".into());
    };
    if inst.manager {
        return Err("這是管理頁本身，不能只關閉它".into());
    }
    match probe_instance(&inst) {
        Probe::Dead => {
            let _ = fs::remove_file(registry_path(id));
            Ok(())
        }
        Probe::Alive | Probe::Unresponsive => match send_shutdown(&inst) {
            ShutdownSend::Sent => wait_gone(&inst),
            ShutdownSend::Gone => {
                let _ = fs::remove_file(registry_path(&inst.id));
                Ok(())
            }
            ShutdownSend::Failed(e) => Err(format!("沒有送出關閉通知：{e}")),
        },
    }
}

fn close_all() -> Result<usize, String> {
    let self_id = own_instance_id();
    let live: Vec<Entry> = all_live_entries()
        .into_iter()
        .filter(|e| Some(&e.inst.id) != self_id.as_ref())
        .collect();
    let mut targets = Vec::new();
    let mut errors = Vec::new();
    for entry in &live {
        let inst = &entry.inst;
        match send_shutdown(inst) {
            ShutdownSend::Sent => targets.push(inst.clone()),
            ShutdownSend::Gone => {
                let _ = fs::remove_file(registry_path(&inst.id));
            }
            ShutdownSend::Failed(e) => {
                errors.push(format!(
                    "{}（PID {}）無法通知關閉：{e}",
                    instance_label(inst),
                    inst.pid
                ));
            }
        }
    }
    // 先全部送出關閉通知，再一起等它們自己結束。
    for inst in &targets {
        if let Err(e) = wait_gone(inst) {
            errors.push(format!("{}（PID {}）：{e}", instance_label(inst), inst.pid));
        }
    }
    if errors.is_empty() {
        Ok(live.len())
    } else {
        Err(errors.join("；"))
    }
}

// ───────────────────────── 管理頁本身 ─────────────────────────

fn browser_command(url: &str) -> Command {
    if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    }
}

fn open_browser(url: &str) -> Result<(), String> {
    browser_command(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("開瀏覽器失敗：{e}"))
}

static HOST_STOP: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn host_stop() -> &'static (Mutex<bool>, Condvar) {
    HOST_STOP.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

fn signal_host_stop() {
    let (m, cv) = host_stop();
    if let Ok(mut g) = m.lock() {
        *g = true;
        cv.notify_all();
    }
}

fn wait_host_stop() {
    let (m, cv) = host_stop();
    if let Ok(mut g) = m.lock() {
        while !*g {
            match cv.wait(g) {
                Ok(n) => g = n,
                Err(_) => return,
            }
        }
    }
}

/// 雙擊或 `--manager` 時執行：沿用已開啟的管理頁，否則開新的管理頁服務、用瀏覽器打開，
/// 等到「全部關閉」完成才返回。
pub fn run_host(open_browser_flag: bool) -> Result<(), String> {
    // 同一份狀態資料夾已經有管理頁在跑：直接打開它，不再多開一個會卡住 exe 的管理頁程序。
    if let Some(existing) = find_existing_manager() {
        let url = manager_url(&existing);
        println!("管理頁：{url}");
        let _ = std::io::stdout().flush();
        crate::log::line(&format!(
            "沿用已開啟的管理頁：http://127.0.0.1:{}（權杖不寫入記錄）",
            existing.control_port
        ));
        if open_browser_flag {
            if let Err(e) = open_browser(&url) {
                crate::log::line(&e);
                eprintln!("{e}");
            }
        }
        return Ok(());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("管理頁開不起來：{e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("管理頁位址失敗：{e}"))?
        .port();
    let token = random_hex(32);
    let id = register_manager(port, &token)?;
    let id2 = id.clone();
    let token2 = token.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let id = id2.clone();
            let token = token2.clone();
            thread::spawn(move || {
                let _ = handle_host(stream, &id, &token, port);
            });
        }
    });
    let url = format!("http://127.0.0.1:{port}/?token={token}");
    println!("管理頁：{url}");
    let _ = std::io::stdout().flush();
    // 記錄檔只寫不含權杖的資訊（issue #92 第 2 輪）。
    crate::log::line(&format!(
        "管理頁已啟動：http://127.0.0.1:{port}（權杖不寫入記錄）"
    ));
    if open_browser_flag {
        if let Err(e) = open_browser(&url) {
            crate::log::line(&e);
            eprintln!("{e}");
        }
    }
    wait_host_stop();
    unregister();
    Ok(())
}

fn token_ok(req: &HttpRequest, token: &str) -> bool {
    req.query("token") == Some(token) || req.header("x-rpg-token") == Some(token)
}

fn handle_host(mut stream: TcpStream, id: &str, token: &str, port: u16) -> std::io::Result<()> {
    set_timeouts(&stream);
    let Some(req) = read_request(&mut stream)? else {
        return Ok(());
    };
    if !host_matches(req.header("host"), port) {
        return respond_json(&mut stream, 403, &json!({"error": "Host 不對"}));
    }
    let page = req.method == "GET" && (req.path == "/" || req.path == "/index.html");
    if page {
        // 瀏覽器直接開頁面時通常沒有 Origin；有 Origin 的話也只收本機同源。
        let origin_allowed = match req.header("origin") {
            Some(o) => origin_matches(Some(o), port),
            None => true,
        };
        if !token_ok(&req, token) || !origin_allowed {
            return respond_json(&mut stream, 403, &json!({"error": "需要有效的權杖"}));
        }
        let conns = live_instances();
        return respond_html(&mut stream, 200, &render_page(token, &conns));
    }
    // 其他 API（列清單、關閉）一律要同源 Origin 與權杖，其他網站不能呼叫。
    if !origin_matches(req.header("origin"), port) || !token_ok(&req, token) {
        return respond_json(
            &mut stream,
            403,
            &json!({"error": "只接受本機管理頁的授權請求"}),
        );
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/alive") => respond_json(
            &mut stream,
            200,
            &json!({"id": id, "pid": std::process::id()}),
        ),
        ("POST", "/host-shutdown") => {
            // 其他管理頁的「全部關閉」會呼叫這裡，讓這個管理頁程序自己收工。
            respond_json(&mut stream, 202, &json!({"closing": true, "id": id}))?;
            let _ = stream.shutdown(Shutdown::Both);
            signal_host_stop();
            Ok(())
        }
        ("GET", "/api/connections") => {
            let conns = live_instances();
            let list: Vec<Value> = conns
                .iter()
                .map(|c| {
                    let inst = &c.inst;
                    json!({
                        "id": inst.id,
                        "pid": inst.pid,
                        "started": inst.started,
                        "client": client_text(&inst.client, &inst.client_version),
                        "project": inst.project,
                        "path": inst.path,
                        "port": inst.web_port,
                        "mcp_version": inst.mcp_version,
                        "playground_url": inst.web_port.map(crate::web::playground_url),
                        "responsive": c.responsive,
                    })
                })
                .collect();
            respond_json(&mut stream, 200, &json!({"connections": list}))
        }
        ("POST", "/api/close") => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let id = body["id"].as_str().unwrap_or("");
            if id.is_empty() {
                return respond_json(
                    &mut stream,
                    400,
                    &json!({"ok": false, "error": "缺少連線 ID"}),
                );
            }
            match close_one(id) {
                Ok(()) => respond_json(&mut stream, 200, &json!({"ok": true, "closed": id})),
                Err(e) => {
                    let status = if e.contains("找不到") { 404 } else { 500 };
                    respond_json(&mut stream, status, &json!({"ok": false, "error": e}))
                }
            }
        }
        ("POST", "/api/close-all") => match close_all() {
            Ok(n) => {
                respond_json(&mut stream, 200, &json!({"ok": true, "closed": n}))?;
                // 回應真的送出去、其他程序也都結束了，管理頁這個程序才收工。
                let _ = stream.shutdown(Shutdown::Both);
                signal_host_stop();
                Ok(())
            }
            Err(e) => respond_json(&mut stream, 500, &json!({"ok": false, "error": e})),
        },
        _ => respond_json(&mut stream, 404, &json!({"error": "沒有這個端點"})),
    }
}

// ───────────────────────── 頁面內容（全部先跳脫） ─────────────────────────

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// 把 MCP initialize 回報的用戶端名稱變成好讀的文字；不認得就照原樣顯示。
pub fn client_text(name: &str, version: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return "尚未回報（MCP 用戶端尚未初始化）".into();
    }
    let pretty = match name.to_ascii_lowercase().as_str() {
        "claude-code" | "claude_code" => "Claude Code".to_string(),
        "claude-desktop" | "claude_desktop" | "claude-ai" => "Claude Desktop".to_string(),
        _ => name.to_string(),
    };
    let version = version.trim();
    if version.is_empty() {
        pretty
    } else {
        format!("{pretty} {version}")
    }
}

fn card_html(e: &Entry) -> String {
    let c = &e.inst;
    let id = escape_html(&c.id);
    let client = escape_html(&client_text(&c.client, &c.client_version));
    let project = if c.project.is_empty() {
        "尚未開啟專案".to_string()
    } else {
        escape_html(&c.project)
    };
    let path = if c.path.is_empty() {
        "尚未開啟專案".to_string()
    } else {
        escape_html(&c.path)
    };
    let pid = c.pid;
    let port_text = match c.web_port {
        Some(p) => p.to_string(),
        None => "無（沒有 --web）".to_string(),
    };
    let web_attr = c.web_port.map(|p| p.to_string()).unwrap_or_default();
    let play = match c.web_port {
        Some(p) => {
            let url = escape_html(&crate::web::playground_url(p));
            format!(
                r#"<button type="button" class="primary" data-action="play" data-url="{url}" aria-label="開遊樂場：{project}，Port {p}">開遊樂場</button>"#
            )
        }
        None => format!(
            r#"<button type="button" class="primary" data-action="play" data-url="" disabled title="這個 rpg-mcp 沒有加 --web，沒有網頁埠，不能開遊樂場" aria-label="開遊樂場（停用）：{project} 沒有 --web">開遊樂場</button>"#
        ),
    };
    let mcp_version = escape_html(&c.mcp_version);
    let (class, status) = if e.responsive {
        ("conn", String::new())
    } else {
        (
            "conn unresponsive",
            r#"<div class="conn-status" role="status">沒有回應（可能忙碌中，先保留在清單；關閉時會再試一次）</div>"#.to_string(),
        )
    };
    format!(
        r#"<li class="{class}" data-id="{id}" data-project="{project}" data-web-port="{web_attr}" data-pid="{pid}">
  <div class="conn-head">
    <h2><span class="proj-label">專案</span>{project}</h2>
    <span class="port-chip">Port {port_text}</span>
  </div>
  {status}
  <dl>
    <dt>連線程式與版本</dt><dd>{client}</dd>
    <dt>完整路徑</dt><dd class="path">{path}</dd>
    <dt>Port</dt><dd class="mono">{port_text}</dd>
    <dt>rpg-mcp 版本</dt><dd>{mcp_version}</dd>
    <dt>啟動時間</dt><dd><time data-started="{started}">—</time></dd>
    <dt>PID</dt><dd class="mono">{pid}</dd>
  </dl>
  <div class="conn-actions">{play}<button type="button" class="danger" data-action="close">關閉</button></div>
</li>"#,
        started = c.started,
    )
}

/// 產生管理頁 HTML；所有動態文字都經過 `escape_html`，權杖用 JSON 字串放入 JS。
fn render_page(token: &str, conns: &[Entry]) -> String {
    let main = if conns.is_empty() {
        r#"<ul class="list" id="list" hidden></ul>
<div class="state" id="empty">
  <h2 id="emptyTitle" tabindex="-1">目前沒有執行中的連線</h2>
  <p>雙擊 rpg-mcp.exe 會打開這個管理頁；由 Claude 啟動時不會跳出畫面，只會在背景執行。</p>
</div>"#
            .to_string()
    } else {
        let cards: String = conns.iter().map(card_html).collect();
        format!(
            r#"<ul class="list" id="list">{cards}</ul>
<div class="state" id="empty" hidden>
  <h2 id="emptyTitle" tabindex="-1">目前沒有執行中的連線</h2>
  <p>雙擊 rpg-mcp.exe 會打開這個管理頁；由 Claude 啟動時不會跳出畫面，只會在背景執行。</p>
</div>"#
        )
    };
    let token_js = serde_json::to_string(token).unwrap_or_else(|_| "\"\"".to_string());
    PAGE_TEMPLATE
        .replace("__TOKEN__", &token_js)
        .replace("__COUNT__", &conns.len().to_string())
        .replace("__MAIN__", &main)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn sample(web_port: Option<u16>) -> Instance {
        Instance {
            id: "0123456789abcdef".into(),
            pid: 4321,
            started: 1_767_000_000,
            client: "claude-code".into(),
            client_version: "2.1.358".into(),
            project: "demo".into(),
            path: "C:\\Projects\\demo".into(),
            web_port,
            control_port: 50000,
            control_token: "secret".into(),
            mcp_version: "0.15.0".into(),
            manager: false,
            pid_identity: None,
        }
    }

    fn entry(web_port: Option<u16>) -> Entry {
        Entry {
            inst: sample(web_port),
            responsive: true,
        }
    }

    #[test]
    fn host_and_origin_checks() {
        assert!(host_matches(Some("127.0.0.1:7878"), 7878));
        assert!(host_matches(Some("localhost:7878"), 7878));
        assert!(!host_matches(Some("evil.example:7878"), 7878));
        assert!(!host_matches(Some("127.0.0.1:7879"), 7878));
        assert!(!host_matches(None, 7878));
        assert!(origin_matches(Some("http://127.0.0.1:7878"), 7878));
        assert!(origin_matches(Some("http://localhost:7878"), 7878));
        assert!(!origin_matches(Some("https://evil.example"), 7878));
        assert!(!origin_matches(Some("http://localhost:9999"), 7878));
        assert!(!origin_matches(Some("http://127.0.0.1:9999"), 7878));
        assert!(!origin_matches(None, 7878));
    }

    #[test]
    fn tokens_are_random_each_launch() {
        let a = random_hex(32);
        let b = random_hex(32);
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
        let id = random_hex(8);
        assert!(valid_id(&id));
        assert!(!valid_id("../escape"));
    }

    #[test]
    fn manager_mode_follows_stdin_and_flag() {
        let empty: Vec<String> = Vec::new();
        assert!(is_manager_mode(&empty, true), "主控台輸入要開管理頁");
        assert!(!is_manager_mode(&empty, false), "管道輸入不能跳畫面");
        let flag = vec!["--manager".to_string()];
        assert!(is_manager_mode(&flag, false));
        let web = vec!["--web".to_string()];
        assert!(!is_manager_mode(&web, false));
        assert!(is_manager_mode(&web, true));
    }

    #[test]
    fn html_escapes_every_displayed_field() {
        let mut bad = entry(Some(7879));
        bad.inst.client = "<img src=x onerror=alert(1)>".into();
        bad.inst.client_version = "\"2.0\"".into();
        bad.inst.project = "<script>alert('project')</script>".into();
        bad.inst.path = "C:\\x\\<b>path</b>".into();
        let html = render_page("tok", &[bad]);
        assert!(!html.contains("<img src=x"));
        assert!(!html.contains("<script>alert('project')</script>"));
        assert!(!html.contains("<b>path</b>"));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt; &quot;2.0&quot;"));
        assert!(html.contains("&lt;script&gt;alert(&#39;project&#39;)&lt;/script&gt;"));
        assert!(html.contains("C:\\x\\&lt;b&gt;path&lt;/b&gt;"));
        // 頁面本身只有內嵌的 JS、CSS，沒有被注入的標籤。
        assert_eq!(html.matches("<img").count(), 0);
        assert_eq!(html.matches("<b>").count(), 0);
    }

    #[test]
    fn page_marks_missing_web_port_and_builds_playground_url() {
        let no_web = entry(None);
        let with_web = entry(Some(7879));
        let html = render_page("tok", &[no_web, with_web]);
        assert!(html.contains("無（沒有 --web）"));
        assert!(html.contains("沒有加 --web，沒有網頁埠，不能開遊樂場"));
        assert!(html.contains("disabled title=\"這個 rpg-mcp 沒有加 --web"));
        assert!(html.contains("playground.html#connect=ws://127.0.0.1:7879"));
        assert!(html.contains("Port 7879"));
    }

    #[test]
    fn empty_page_can_close_the_manager_itself() {
        let html = render_page("tok", &[]);
        assert!(
            html.contains("id=\"count\"><strong id=\"countNum\">0</strong>")
                || html.contains(">0</strong>")
        );
        assert!(html.contains("目前沒有執行中的連線"));
        assert!(
            html.contains("id=\"closeAll\">"),
            "沒有連線時仍要能按全部關閉來結束管理頁"
        );
        assert!(!html.contains("id=\"closeAll\" disabled"));
        assert!(html.contains("關閉管理頁？"));
        assert!(html.contains("目前沒有執行中的連線。"));
        assert!(html.contains("關閉後這個管理頁會結束"));
    }

    #[test]
    fn unresponsive_connection_is_kept_and_marked() {
        let mut e = entry(Some(7878));
        e.responsive = false;
        let html = render_page("tok", &[e]);
        assert!(html.contains("沒有回應"), "頁面要標明沒有回應");
        assert!(html.contains("conn unresponsive"));
        assert!(html.contains("id=\"countNum\">1<"));
    }

    #[test]
    fn page_has_refresh_button() {
        let html = render_page("tok", &[entry(Some(7878))]);
        assert!(html.contains("id=\"refresh\""));
        assert!(html.contains("重新整理"));
        assert!(html.contains("location.reload()"));
    }

    #[test]
    fn pid_state_knows_current_process_and_zero() {
        assert_eq!(pid_state(std::process::id()), PidState::Alive);
        assert_eq!(pid_state(0), PidState::Dead);
    }

    #[test]
    fn process_identity_is_stable_for_current_process() {
        let me = std::process::id();
        let first = process_identity(me);
        if cfg!(any(windows, target_os = "linux")) {
            assert!(first.is_some(), "這個平台要能取得程序身分");
            assert_eq!(process_identity(me), first);
            let mut old = sample(None);
            old.pid = me;
            old.pid_identity = first.map(|x| x.wrapping_add(1));
            assert!(process_gone(&old), "不同身分要視為原本的程序已結束");
            old.pid_identity = first;
            assert!(!process_gone(&old), "同一身分不能當成已結束");
        }
        let mut unknown = sample(None);
        unknown.pid = me;
        unknown.pid_identity = None;
        assert!(!process_gone(&unknown), "沒有身分資訊時要保守保留");
    }

    #[test]
    fn client_names_are_known_or_kept_as_reported() {
        assert_eq!(client_text("claude-code", "2.1.358"), "Claude Code 2.1.358");
        assert_eq!(client_text("claude-ai", "1.4.2"), "Claude Desktop 1.4.2");
        assert_eq!(client_text("other-client", "0.9"), "other-client 0.9");
        assert!(client_text("", "").contains("尚未回報"));
    }

    #[test]
    fn project_info_uses_folder_name_and_full_path() {
        let dir = std::env::temp_dir().join(format!("rpg-manager-proj-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("game_data")).unwrap();
        fs::write(dir.join("game_data/project.json"), "{}").unwrap();
        let (name, path) = project_info(&dir.to_string_lossy());
        assert_eq!(name, dir.file_name().unwrap().to_string_lossy());
        let canonical = dir.canonicalize().unwrap().display().to_string();
        let expected = canonical
            .strip_prefix(r"\\?\")
            .map(|s| s.to_string())
            .unwrap_or(canonical);
        assert_eq!(path, expected);
        assert!(
            !path.starts_with(r"\\?\"),
            "不要顯示 Windows 的 \\\\?\\ 前綴"
        );
        // 指到 game_data 也認得是同一個專案
        let (name2, path2) = project_info(&dir.join("game_data").to_string_lossy());
        assert_eq!(name2, name);
        assert_eq!(path2, path);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shutdown_waits_for_active_work() {
        let lc = Lifecycle::new();
        let guard = lc.enter();
        let (tx, rx) = mpsc::channel();
        thread::scope(|s| {
            s.spawn(|| {
                lc.wait_idle();
                let _ = tx.send(true);
            });
            thread::sleep(Duration::from_millis(80));
            assert!(rx.try_recv().is_err(), "還有進行中的工作時不能先結束");
            drop(guard);
            assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false));
        });
    }

    #[test]
    fn browser_command_uses_the_platform_opener() {
        let url = "http://127.0.0.1:12345/?token=abc";
        let cmd = browser_command(url);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        if cfg!(target_os = "windows") {
            assert_eq!(cmd.get_program(), "cmd");
            assert_eq!(args, ["/C", "start", "", url]);
        } else if cfg!(target_os = "macos") {
            assert_eq!(cmd.get_program(), "open");
            assert_eq!(args, [url]);
        } else {
            assert_eq!(cmd.get_program(), "xdg-open");
            assert_eq!(args, [url]);
        }
    }

    #[test]
    fn shutdown_flag_and_ack() {
        let lc = Lifecycle::new();
        assert!(!lc.shutdown_requested());
        lc.request_shutdown();
        assert!(lc.shutdown_requested());
        lc.mark_shutdown_ack();
        lc.wait_shutdown_ack(Duration::from_millis(10));
    }
}

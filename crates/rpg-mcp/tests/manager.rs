//! 連線管理頁（issue #92）的端到端測試：用管道啟動 rpg-mcp、啟動管理頁，驗證清單、安全檢查、
//! 單一關閉、全部關閉與關閉後可覆蓋執行檔。

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const HOST: &str = "127.0.0.1";

/// Linux 上測試平行執行時，別的測試 fork 出的子程序可能暫時繼承到剛複製好的執行檔寫入 fd，
/// 這時 exec 會得到 ETXTBSY（ExecutableFileBusy）。只在這個錯誤時短暫重試，其他錯誤照樣立刻失敗。
fn spawn_retrying_busy(cmd: &mut Command) -> std::io::Result<Child> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match cmd.spawn() {
            Ok(child) => return Ok(child),
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    }
}

fn unique_dir(name: &str) -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("rpg-manager-it-{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn http(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String) {
    let mut s = TcpStream::connect((HOST, port)).unwrap();
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        req.push_str(&format!("Host: {HOST}:{port}\r\n"));
    }
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    s.write_all(req.as_bytes()).unwrap();
    s.flush().unwrap();
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).unwrap();
    let text = String::from_utf8_lossy(&resp).to_string();
    let status = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

struct Peer {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Peer {
    fn spawn(exe: &Path, state: &Path, args: &[&str]) -> Peer {
        Self::spawn_with_env(exe, state, args, &[])
    }

    fn spawn_with_env(exe: &Path, state: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Peer {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .env("RPG_MCP_STATE_DIR", state)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let mut child = spawn_retrying_busy(&mut cmd)
            .unwrap_or_else(|e| panic!("啟動 {} 失敗：{e}", exe.display()));
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Peer {
            child,
            stdin,
            stdout,
        }
    }

    fn rpc(&mut self, msg: &Value) -> Value {
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.stdout.read_line(&mut line).unwrap();
            assert!(n > 0, "rpg-mcp 沒有回應就先結束了");
            let t = line.trim();
            if !t.is_empty() {
                return serde_json::from_str(t)
                    .unwrap_or_else(|e| panic!("回應不是 JSON：{e}：{t}"));
            }
        }
    }

    fn initialize(&mut self, name: &str, version: &str) {
        let r = self.rpc(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "clientInfo": {"name": name, "version": version}}
        }));
        assert_eq!(r["result"]["serverInfo"]["name"], "rpg-mcp", "{r}");
    }

    fn init_project(&mut self, dir: &Path) {
        let r = self.rpc(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": "init_project", "arguments": {"project_dir": dir.to_string_lossy()}}
        }));
        assert_eq!(r["result"]["isError"], false, "init_project 失敗：{r}");
    }

    fn wait_exit(&mut self, secs: u64) -> Option<ExitStatus> {
        let deadline = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return Some(st);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

struct ManagerHost {
    child: Child,
    port: u16,
    token: String,
}

impl ManagerHost {
    fn spawn(exe: &Path, state: &Path) -> ManagerHost {
        let mut cmd = Command::new(exe);
        cmd.args(["--manager", "--no-open"])
            .env("RPG_MCP_STATE_DIR", state)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child =
            spawn_retrying_busy(&mut cmd).unwrap_or_else(|e| panic!("啟動管理頁失敗：{e}"));
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut url = String::new();
        let mut lines = stdout.lines();
        for _ in 0..5 {
            match lines.next() {
                Some(Ok(line)) if line.contains("管理頁：") => {
                    url = line.split("管理頁：").nth(1).unwrap().trim().to_string();
                    break;
                }
                Some(Ok(_)) => continue,
                _ => break,
            }
        }
        assert!(
            url.starts_with("http://127.0.0.1:"),
            "管理頁沒有印出網址：{url}"
        );
        let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
        let (port_s, token) = rest.split_once("/?token=").expect("管理頁網址格式不對");
        ManagerHost {
            child,
            port: port_s.parse().unwrap(),
            token: token.to_string(),
        }
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn page(&self) -> String {
        let (status, body) = http(
            self.port,
            "GET",
            &format!("/?token={}", self.token),
            &[],
            "",
        );
        assert_eq!(status, 200, "管理頁回應 {status}：{body}");
        body
    }

    fn api(&self, method: &str, path: &str, body: &str) -> (u16, Value) {
        let (status, text) = http(
            self.port,
            method,
            &format!("{path}?token={}", self.token),
            &[("Origin", &self.origin())],
            body,
        );
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({"raw": text}));
        (status, v)
    }

    fn connections(&self) -> Vec<Value> {
        let (status, v) = self.api("GET", "/api/connections", "");
        assert_eq!(status, 200, "{v}");
        v["connections"].as_array().cloned().unwrap_or_default()
    }

    fn wait_exit(&mut self, secs: u64) -> Option<ExitStatus> {
        let deadline = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return Some(st);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for ManagerHost {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// 找一個剛才確認相鄰的埠：保留 p 被佔用，讓 rpg-mcp 自動選 p+1。
fn hold_port_with_next() -> (TcpListener, u16, u16) {
    for p in 20000u16..30000 {
        let Ok(listener) = TcpListener::bind((HOST, p)) else {
            continue;
        };
        let Ok(probe) = TcpListener::bind((HOST, p + 1)) else {
            continue;
        };
        drop(probe);
        return (listener, p, p + 1);
    }
    panic!("找不到可以測試自動換埠的兩個連續埠");
}

fn free_port(not: &[u16]) -> u16 {
    for _ in 0..20 {
        let Ok(l) = TcpListener::bind((HOST, 0)) else {
            continue;
        };
        let p = l.local_addr().unwrap().port();
        drop(l);
        if !not.contains(&p) {
            return p;
        }
    }
    panic!("找不到可用的測試埠");
}

fn find_conn<'a>(list: &'a [Value], project: &str) -> &'a Value {
    list.iter()
        .find(|c| c["project"] == project)
        .unwrap_or_else(|| panic!("清單裡找不到專案 {project}：{list:?}"))
}

/// Windows 可能在程序結束後晚幾毫秒才放開執行檔；重試一小段時間，仍失敗就 panic。
fn overwrite_exe(source: &Path, target: &Path) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match fs::copy(source, target) {
            Ok(_) => return,
            Err(e) if Instant::now() < deadline => {
                let _ = e;
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => panic!("全部關閉後要能覆蓋執行檔：{e}"),
        }
    }
}

#[test]
fn manager_lists_secures_closes_and_allows_overwrite() {
    let base = unique_dir("flow");
    let state = base.join("state");
    let work = base.join("work");
    fs::create_dir_all(&work).unwrap();
    let bin_dir = base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let source_exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let exe_name = if cfg!(windows) {
        "rpg-mcp.exe"
    } else {
        "rpg-mcp"
    };
    let exe = bin_dir.join(exe_name);
    fs::copy(&source_exe, &exe).unwrap();

    // 第一個連線：指定的埠先被佔用，應該自動改用下一個可用的埠。
    let (held, busy_port, next_port) = hold_port_with_next();
    let mut peer_a = Peer::spawn(
        &exe,
        &state,
        &["--web", "--web-port", &busy_port.to_string()],
    );
    peer_a.initialize("<img src=x onerror=alert(1)>", "1.0");
    peer_a.init_project(&work.join("alpha"));

    let port_b = free_port(&[busy_port, next_port]);
    let mut peer_b = Peer::spawn(&exe, &state, &["--web", "--web-port", &port_b.to_string()]);
    peer_b.initialize("claude-code", "2.1.358");
    peer_b.init_project(&work.join("beta"));

    // 第三個連線：沒有 --web，管理頁要標明沒有網頁埠並停用開遊樂場。
    let mut peer_c = Peer::spawn(&exe, &state, &[]);
    peer_c.initialize("other-client", "0.9");
    peer_c.init_project(&work.join("gamma"));
    drop(held);

    // 自動選埠後 web_status 也會回報實際的埠。
    let ws = peer_a.rpc(&json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "web_status", "arguments": {}}
    }));
    assert_eq!(
        ws["result"]["structuredContent"]["address"],
        format!("ws://127.0.0.1:{next_port}"),
        "{ws}"
    );
    assert!(ws["result"]["structuredContent"]["link"]
        .as_str()
        .unwrap()
        .contains(&format!("#connect=ws://127.0.0.1:{next_port}")));

    let mut host = ManagerHost::spawn(&exe, &state);
    let page = host.page();
    assert!(page.contains("id=\"countNum\">3<"), "頁面要顯示 3 個連線");
    assert!(page.contains("已全部關閉，可以更新檔案"));
    assert!(page.contains("/mcp"));
    assert!(page.contains("id=\"refresh\""));
    assert!(page.contains("重新整理"));
    assert!(page.contains("Claude Code 2.1.358"));
    // 用戶端名稱（惡意 HTML）必須跳脫，不能原樣插入。
    assert!(page.contains("&lt;img src=x onerror=alert(1)&gt; 1.0"));
    assert!(!page.contains("<img src=x"));
    assert!(page.contains("alpha") && page.contains("beta") && page.contains("gamma"));
    let alpha_path = work.join("alpha").canonicalize().unwrap();
    let alpha_display = {
        let s = alpha_path.display().to_string();
        s.strip_prefix(r"\\?\").map(|t| t.to_string()).unwrap_or(s)
    };
    assert!(
        page.contains(&alpha_display),
        "頁面要有完整專案路徑：{alpha_display}"
    );
    assert!(page.contains(&format!("Port {next_port}")));
    assert!(page.contains(&format!("Port {port_b}")));
    assert!(page.contains(&format!(
        "playground.html#connect=ws://127.0.0.1:{next_port}"
    )));
    assert!(page.contains(&format!("playground.html#connect=ws://127.0.0.1:{port_b}")));
    assert!(page.contains("無（沒有 --web）"));
    assert!(page.contains("disabled title=\"這個 rpg-mcp 沒有加 --web"));
    assert!(page.contains("rpg-mcp 版本"));
    assert!(page.contains("啟動時間"));
    assert!(page.contains("PID"));

    // ── JSON 清單與安全檢查 ──
    let list = host.connections();
    assert_eq!(list.len(), 3, "{list:?}");
    let ca = find_conn(&list, "alpha").clone();
    let cb = find_conn(&list, "beta").clone();
    let cc = find_conn(&list, "gamma").clone();
    let id_a = ca["id"].as_str().unwrap().to_string();
    let id_b = cb["id"].as_str().unwrap().to_string();
    assert!(id_b.len() == 16, "連線 ID 應該是 16 位十六進位：{id_b}");
    let id_c = cc["id"].as_str().unwrap().to_string();
    assert_eq!(ca["client"], "<img src=x onerror=alert(1)> 1.0");
    assert_eq!(cb["client"], "Claude Code 2.1.358");
    assert_eq!(ca["path"], alpha_display);
    assert_eq!(ca["port"], json!(next_port));
    assert_eq!(cb["port"], json!(port_b));
    assert!(
        cc["port"].is_null(),
        "沒有 --web 的連線 port 要是 null：{cc}"
    );
    assert_eq!(
        cb["playground_url"],
        format!("https://chiisen.github.io/ai-rpg-engine/playground.html#connect=ws://127.0.0.1:{port_b}")
    );

    // 其他網站（Origin 不對）、沒有 Origin、權杖不對都不能列清單。
    let path = format!("/api/connections?token={}", host.token);
    let host_origin = host.origin();
    for (label, path, headers) in [
        ("沒有 Origin", path.as_str(), vec![]),
        (
            "邪惡 Origin",
            path.as_str(),
            vec![("Origin", "https://evil.example")],
        ),
        (
            "其他本機埠的 Origin",
            path.as_str(),
            vec![("Origin", "http://127.0.0.1:9")],
        ),
        (
            "錯的權杖",
            "/api/connections?token=wrong",
            vec![("Origin", host_origin.as_str())],
        ),
    ] {
        let (st, _) = http(host.port, "GET", path, &headers, "");
        assert_eq!(st, 403, "{label} 應該被擋");
    }

    // 頁面本身：Host 不對、沒權杖、權杖錯都要 403。
    let (st, _) = http(
        host.port,
        "GET",
        &format!("/?token={}", host.token),
        &[("Host", "evil.example")],
        "",
    );
    assert_eq!(st, 403);
    let (st, _) = http(host.port, "GET", "/", &[], "");
    assert_eq!(st, 403);
    let (st, _) = http(host.port, "GET", "/?token=nope", &[], "");
    assert_eq!(st, 403);

    // 其他網站不能呼叫關閉：Origin 不對時 403，連線還在。
    let (st, _) = http(
        host.port,
        "POST",
        &format!("/api/close?token={}", host.token),
        &[("Origin", "https://evil.example")],
        &json!({"id": id_a}).to_string(),
    );
    assert_eq!(st, 403);
    assert!(
        peer_a.child.try_wait().unwrap().is_none(),
        "被擋掉的請求不能關閉程序"
    );
    let ping = peer_a.rpc(&json!({"jsonrpc": "2.0", "id": 90, "method": "ping"}));
    assert_eq!(ping["result"], json!({}));

    // 對方的控制端點也檢查 Host、Origin 與權杖。
    let reg_a: Value = serde_json::from_str(
        &fs::read_to_string(state.join("instances").join(format!("{id_a}.json"))).unwrap(),
    )
    .unwrap();
    let ctrl_port = reg_a["control_port"].as_u64().unwrap() as u16;
    let ctrl_token = reg_a["control_token"].as_str().unwrap().to_string();
    let ctrl_origin = format!("http://127.0.0.1:{ctrl_port}");
    let ctrl_path = "/alive";
    let (st, body) = http(
        ctrl_port,
        "GET",
        ctrl_path,
        &[("Origin", &ctrl_origin), ("X-RPG-Token", &ctrl_token)],
        "",
    );
    assert_eq!(st, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["id"],
        json!(id_a)
    );
    for headers in [
        vec![("X-RPG-Token", ctrl_token.as_str())],
        vec![
            ("Origin", "https://evil.example"),
            ("X-RPG-Token", ctrl_token.as_str()),
        ],
        vec![("Origin", &ctrl_origin), ("X-RPG-Token", "wrong")],
        vec![
            ("Origin", &ctrl_origin),
            ("X-RPG-Token", &ctrl_token),
            ("Host", "evil.example"),
        ],
    ] {
        let (st, _) = http(ctrl_port, "GET", ctrl_path, &headers, "");
        assert_eq!(st, 403, "控制端點 headers {headers:?} 應該被擋");
    }
    let (st, _) = http(
        ctrl_port,
        "POST",
        "/shutdown",
        &[("Origin", &ctrl_origin), ("X-RPG-Token", "wrong")],
        "{}",
    );
    assert_eq!(st, 403);
    let ping = peer_a.rpc(&json!({"jsonrpc": "2.0", "id": 91, "method": "ping"}));
    assert_eq!(ping["result"], json!({}));

    // ── 單一關閉：確認後對方程序自己正常結束，清單移除該筆 ──
    let (st, v) = host.api("POST", "/api/close", &json!({"id": id_a}).to_string());
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["ok"], true);
    let exit_a = peer_a.wait_exit(10).expect("被關閉的 rpg-mcp 要自己結束");
    assert!(
        exit_a.success(),
        "被關閉的 rpg-mcp 要正常結束（exit code 0）：{exit_a:?}"
    );
    let list_after = host.connections();
    assert_eq!(list_after.len(), 2, "{list_after:?}");
    assert!(list_after.iter().all(|c| c["id"] != json!(id_a)));
    let page_after = host.page();
    assert!(!page_after.contains(&format!("data-id=\"{id_a}\"")));
    assert!(page_after.contains("id=\"countNum\">2<"));
    assert!(!page_after.contains(&format!("Port {next_port}")));

    // ── 異常結束的程序不會留在清單上（資料檔也會被清掉） ──
    peer_c.child.kill().unwrap();
    let _ = peer_c.child.wait();
    let list_dead = host.connections();
    assert_eq!(
        list_dead.len(),
        1,
        "被強制結束（模擬當掉）的程序要從清單消失：{list_dead:?}"
    );
    assert!(list_dead.iter().all(|c| c["id"] != json!(id_c)));
    assert!(
        !state
            .join("instances")
            .join(format!("{id_c}.json"))
            .exists(),
        "異常結束留下的資料檔要被清掉"
    );

    // ── 全部關閉：等其他程序真的結束，管理頁才結束；之後可以覆蓋執行檔 ──
    let (st, v) = host.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["ok"], true);
    let exit_b = peer_b.wait_exit(10).expect("全部關閉時其他 rpg-mcp 要結束");
    assert!(exit_b.success(), "其他 rpg-mcp 要正常結束：{exit_b:?}");
    let exit_host = host.wait_exit(10).expect("全部關閉後管理頁程序要結束");
    assert!(exit_host.success(), "管理頁程序要正常結束：{exit_host:?}");
    overwrite_exe(&source_exe, &exe);
    assert_eq!(
        fs::metadata(&exe).unwrap().len(),
        fs::metadata(&source_exe).unwrap().len()
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn second_manager_opens_existing_and_close_all_releases_exe() {
    let base = unique_dir("multi");
    let state = base.join("state");
    let work = base.join("work");
    fs::create_dir_all(&work).unwrap();
    let bin_dir = base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let source_exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let exe_name = if cfg!(windows) {
        "rpg-mcp.exe"
    } else {
        "rpg-mcp"
    };
    let exe = bin_dir.join(exe_name);
    fs::copy(&source_exe, &exe).unwrap();

    let mut peer = Peer::spawn(&exe, &state, &[]);
    peer.initialize("claude-code", "2.1.358");
    peer.init_project(&work.join("thing"));

    let mut host_a = ManagerHost::spawn(&exe, &state);
    let url_a = format!("http://127.0.0.1:{}/?token={}", host_a.port, host_a.token);

    // 第二次開啟同一份狀態資料夾：修正前會另外開一個管理頁程序，關不掉也鎖住 exe。
    let mut host_b = ManagerHost::spawn(&exe, &state);
    let url_b = format!("http://127.0.0.1:{}/?token={}", host_b.port, host_b.token);
    assert_eq!(url_b, url_a, "第二次開啟要沿用既有的管理頁");
    let exit_b = host_b
        .wait_exit(5)
        .expect("沿用既有管理頁後，第二個程序要馬上結束");
    assert!(
        exit_b.success(),
        "第二個管理頁啟動程序要正常結束：{exit_b:?}"
    );
    assert!(
        host_a.child.try_wait().unwrap().is_none(),
        "原本的管理頁要繼續開著"
    );
    // 同一份狀態資料夾只留一筆管理頁登記。
    let manager_records = fs::read_dir(state.join("instances"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
        .filter(|e| {
            fs::read_to_string(e.path())
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .is_some_and(|v| v["manager"] == json!(true))
        })
        .count();
    assert_eq!(manager_records, 1, "只該有一個管理頁在登記清單裡");

    let (st, v) = host_a.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["ok"], true);
    let exit_peer = peer.wait_exit(10).expect("全部關閉要結束連線程序");
    assert!(exit_peer.success(), "{exit_peer:?}");
    let exit_a = host_a.wait_exit(10).expect("全部關閉要結束管理頁");
    assert!(exit_a.success(), "{exit_a:?}");
    // 兩個管理頁啟動程序與連線程序都結束後，才能覆蓋同一個 exe。
    overwrite_exe(&source_exe, &exe);
    assert_eq!(
        fs::metadata(&exe).unwrap().len(),
        fs::metadata(&source_exe).unwrap().len()
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn empty_manager_page_can_close_itself() {
    let base = unique_dir("empty-close");
    let state = base.join("state");
    let bin_dir = base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let source_exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let exe_name = if cfg!(windows) {
        "rpg-mcp.exe"
    } else {
        "rpg-mcp"
    };
    let exe = bin_dir.join(exe_name);
    fs::copy(&source_exe, &exe).unwrap();

    let mut host = ManagerHost::spawn(&exe, &state);
    let page = host.page();
    assert!(page.contains("目前沒有執行中的連線"));
    assert!(
        page.contains("id=\"closeAll\">"),
        "沒有連線時全部關閉也要能按，才能結束仍佔用 exe 的管理頁"
    );
    assert!(!page.contains("id=\"closeAll\" disabled"));
    assert!(page.contains("關閉管理頁？"));
    assert!(page.contains("目前沒有執行中的連線。"));
    assert!(page.contains("關閉後這個管理頁會結束"));

    let (st, v) = host.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["ok"], json!(true));
    let exit = host.wait_exit(10).expect("沒有連線時關閉也要結束管理頁");
    assert!(exit.success(), "{exit:?}");
    overwrite_exe(&source_exe, &exe);
    drop(host);
    let _ = fs::remove_dir_all(&base);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn reused_pid_identity_is_cleaned_without_touching_new_process() {
    let base = unique_dir("reused-pid");
    let state = base.join("state");
    let work = base.join("work");
    fs::create_dir_all(&work).unwrap();
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let mut peer = Peer::spawn(&exe, &state, &[]);
    peer.initialize("claude-code", "2.1.358");
    peer.init_project(&work.join("kept"));

    let peer_file = fs::read_dir(state.join("instances"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension().and_then(|s| s.to_str()) == Some("json")
                && fs::read_to_string(p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .is_some_and(|v| v["manager"] != json!(true))
        })
        .expect("要找得到連線的登記檔");
    let rec: Value = serde_json::from_str(&fs::read_to_string(&peer_file).unwrap()).unwrap();
    let pid = rec["pid"].as_u64().unwrap();
    let identity = rec["pid_identity"].as_u64().expect("新版登記要有程序身分");
    // 模擬舊程序崩潰後，這個 PID 被另一個活著的程序沿用：同一個 PID、不同程序身分。
    let fake_id = "ffffffffffffffff";
    let fake = json!({
        "id": fake_id,
        "pid": pid,
        "started": 1_700_000_000u64,
        "client": "claude-code",
        "client_version": "2.1.358",
        "project": "ghost",
        "path": "C:\\Projects\\ghost",
        "web_port": null,
        "control_port": free_port(&[]),
        "control_token": "dead",
        "mcp_version": "0.15.0",
        "manager": false,
        "pid_identity": identity ^ 1,
    });
    let fake_path = state.join("instances").join(format!("{fake_id}.json"));
    fs::write(&fake_path, serde_json::to_vec(&fake).unwrap()).unwrap();

    let mut host = ManagerHost::spawn(&exe, &state);
    let page = host.page();
    assert!(
        !page.contains(&format!("data-id=\"{fake_id}\"")),
        "PID 被別的程序沿用時，舊登記要清掉，不能留在清單"
    );
    assert!(!page.contains("ghost"));
    assert!(!fake_path.exists(), "確定不是同一個程序後要刪除舊登記檔");
    let list = host.connections();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0]["project"], json!("kept"));

    // 沿用 PID 的新程序不能被關閉或受到影響。
    assert!(peer.child.try_wait().unwrap().is_none());
    let ping = peer.rpc(&json!({"jsonrpc": "2.0", "id": 99, "method": "ping"}));
    assert_eq!(ping["result"], json!({}));

    let (st, v) = host.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "舊登記清掉後全部關閉要成功：{v}");
    assert_eq!(v["ok"], json!(true));
    let exit_peer = peer.wait_exit(10).expect("真正的連線程序要結束");
    assert!(exit_peer.success(), "{exit_peer:?}");
    let exit_host = host.wait_exit(10).expect("管理頁要結束");
    assert!(exit_host.success(), "{exit_host:?}");
    drop(host);
    drop(peer);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn close_all_stops_another_registered_manager() {
    let base = unique_dir("two-managers");
    let state_a = base.join("state-a");
    let state_b = base.join("state-b");
    let bin_dir = base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let source_exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let exe_name = if cfg!(windows) {
        "rpg-mcp.exe"
    } else {
        "rpg-mcp"
    };
    let exe = bin_dir.join(exe_name);
    fs::copy(&source_exe, &exe).unwrap();

    let mut host_a = ManagerHost::spawn(&exe, &state_a);
    let mut host_b = ManagerHost::spawn(&exe, &state_b);
    // 把 B 管理頁的登記檔也放進 A 的狀態資料夾，模擬同一份登記裡有兩個管理頁。
    let rec_b = fs::read_dir(state_b.join("instances"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension().and_then(|s| s.to_str()) == Some("json")
                && fs::read_to_string(p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .is_some_and(|v| v["manager"] == json!(true))
        })
        .expect("管理頁 B 要有登記檔");
    fs::copy(
        &rec_b,
        state_a.join("instances").join(rec_b.file_name().unwrap()),
    )
    .unwrap();

    let (st, v) = host_a.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "全部關閉要成功：{v}");
    assert_eq!(v["ok"], json!(true));
    let exit_b = host_b.wait_exit(10).expect("全部關閉要等另一個管理頁結束");
    assert!(exit_b.success(), "{exit_b:?}");
    let exit_a = host_a.wait_exit(10).expect("自己這個管理頁也要結束");
    assert!(exit_a.success(), "{exit_a:?}");
    overwrite_exe(&source_exe, &exe);
    drop(host_a);
    drop(host_b);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn unresponsive_live_process_is_kept_and_blocks_close_all() {
    let base = unique_dir("unresponsive");
    let state = base.join("state");
    let work = base.join("work");
    fs::create_dir_all(&work).unwrap();
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let mut peer = Peer::spawn(&exe, &state, &[]);
    peer.initialize("claude-code", "2.1.358");
    peer.init_project(&work.join("kept"));
    let mut host = ManagerHost::spawn(&exe, &state);

    // 把這筆還活著的程序的登記檔改成連到一個不會回應的埠，模擬電腦忙碌時探測失敗。
    let peer_file = fs::read_dir(state.join("instances"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension().and_then(|s| s.to_str()) == Some("json")
                && fs::read_to_string(p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .is_some_and(|v| v["manager"] != json!(true))
        })
        .expect("要找得到連線的登記檔");
    let mut rec: Value = serde_json::from_str(&fs::read_to_string(&peer_file).unwrap()).unwrap();
    let id = rec["id"].as_str().unwrap().to_string();
    let blackhole = TcpListener::bind((HOST, 0)).unwrap();
    rec["control_port"] = json!(blackhole.local_addr().unwrap().port());
    fs::write(&peer_file, serde_json::to_vec(&rec).unwrap()).unwrap();
    // 之後不要再呼叫 peer 的 RPC，以免它把登記檔改回去。

    let page = host.page();
    assert!(
        page.contains(&format!("data-id=\"{id}\"")),
        "沒有回應的連線要留在頁面上"
    );
    assert!(page.contains("沒有回應"), "頁面要標明沒有回應");
    assert!(page.contains("conn unresponsive"));
    let list = host.connections();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0]["id"], json!(id));
    assert_eq!(list[0]["responsive"], json!(false));

    // 單一關閉失敗：不能刪登記檔，要回報錯誤。
    let (st, v) = host.api("POST", "/api/close", &json!({"id": id}).to_string());
    assert_eq!(st, 500, "沒有回應時單一關閉不能回報成功：{v}");
    assert_eq!(v["ok"], json!(false));
    assert!(peer_file.exists(), "不確定程序結束時不能刪登記檔");
    assert!(host.page().contains(&format!("data-id=\"{id}\"")));

    // 全部關閉也要回報沒有關閉，不可以成功、也不可以讓管理頁先結束。
    let (st, v) = host.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 500, "沒有回應時全部關閉不能回報成功：{v}");
    assert_eq!(v["ok"], json!(false));
    assert!(peer_file.exists(), "失敗的全部關閉不能刪登記檔");
    assert!(
        host.child.try_wait().unwrap().is_none(),
        "全部關閉失敗時管理頁不能先結束"
    );
    assert!(
        peer.child.try_wait().unwrap().is_none(),
        "還活著的程序不能因為探測失敗被當成已結束"
    );
    drop(blackhole);
    drop(host);
    drop(peer);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn root_shows_project_before_any_tool_call() {
    let base = unique_dir("root");
    let state = base.join("state");
    let work = base.join("work");
    let root_a = work.join("root-alpha");
    let root_b = work.join("root-beta");
    fs::create_dir_all(&root_a).unwrap();
    fs::create_dir_all(&root_b).unwrap();
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));

    let mut peer_a =
        Peer::spawn_with_env(&exe, &state, &["--root", &root_a.to_string_lossy()], &[]);
    peer_a.initialize("claude-code", "2.1.358");
    let mut peer_b = Peer::spawn_with_env(
        &exe,
        &state,
        &[],
        &[("RPG_MCP_ROOT", &root_b.to_string_lossy())],
    );
    peer_b.initialize("claude-code", "2.1.358");
    // 兩個程序都還沒有呼叫任何工具。

    let host = ManagerHost::spawn(&exe, &state);
    let list = host.connections();
    assert_eq!(list.len(), 2, "{list:?}");
    let plain = |p: &Path| {
        let s = p.canonicalize().unwrap().display().to_string();
        s.strip_prefix(r"\\?\").map(|t| t.to_string()).unwrap_or(s)
    };
    for (name, root) in [("root-alpha", &root_a), ("root-beta", &root_b)] {
        let c = find_conn(&list, name);
        assert_eq!(
            c["project"],
            json!(name),
            "有 --root 或 RPG_MCP_ROOT 時要一開始就顯示資料夾名稱：{c}"
        );
        assert_eq!(
            c["path"],
            json!(plain(root)),
            "有 --root 或 RPG_MCP_ROOT 時要一開始就顯示完整路徑：{c}"
        );
    }
    let page = host.page();
    assert!(page.contains("root-alpha") && page.contains("root-beta"));
    assert!(page.contains(&plain(&root_a)) && page.contains(&plain(&root_b)));
    assert!(
        !page.contains("尚未開啟專案"),
        "有 root 時不應顯示尚未開啟專案"
    );
    // 收尾：用管理頁關閉自己啟動的兩個程序。
    let (st, v) = host.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "{v}");
    drop(host);
    drop(peer_a);
    drop(peer_b);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn manager_log_never_contains_the_token() {
    let base = unique_dir("log");
    let state = base.join("state");
    let bin_dir = base.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let source_exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let exe_name = if cfg!(windows) {
        "rpg-mcp.exe"
    } else {
        "rpg-mcp"
    };
    let exe = bin_dir.join(exe_name);
    fs::copy(&source_exe, &exe).unwrap();

    let mut host = ManagerHost::spawn(&exe, &state);
    let log_path = bin_dir.join("rpg-mcp.log");
    let deadline = Instant::now() + Duration::from_secs(3);
    let log;
    loop {
        let current = fs::read_to_string(&log_path).unwrap_or_default();
        if current.contains("管理頁已啟動") || Instant::now() >= deadline {
            log = current;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        log.contains("管理頁已啟動"),
        "記錄檔要有管理頁啟動訊息：{log}"
    );
    assert!(
        !log.contains(&host.token),
        "記錄檔不可包含管理頁權杖：{log}"
    );
    assert!(
        !log.contains("?token="),
        "記錄檔不可包含帶權杖的網址：{log}"
    );
    let (st, v) = host.api("POST", "/api/close-all", "{}");
    assert_eq!(st, 200, "{v}");
    let exit = host.wait_exit(5).expect("全部關閉後管理頁要結束");
    assert!(exit.success(), "{exit:?}");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn shutdown_waits_for_tool_in_progress() {
    let base = unique_dir("active");
    let state = base.join("state");
    let work = base.join("work");
    fs::create_dir_all(&work).unwrap();
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_rpg-mcp"));
    let mut peer = Peer::spawn(&exe, &state, &[]);
    peer.initialize("claude-code", "2.1.358");
    peer.init_project(&work.join("slow"));
    let id_file = fs::read_dir(state.join("instances"))
        .unwrap()
        .flatten()
        .find(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
        .expect("要有連線資料檔");
    let inst: Value = serde_json::from_str(&fs::read_to_string(id_file.path()).unwrap()).unwrap();
    let ctrl_port = inst["control_port"].as_u64().unwrap() as u16;
    let ctrl_token = inst["control_token"].as_str().unwrap().to_string();
    let id = inst["id"].as_str().unwrap().to_string();

    // 送一個會跑約 2 秒的工具（diagnose 內含自動試玩與亂按／覆蓋率），在它進行中送出關閉通知。
    let slow = json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {"name": "diagnose", "arguments": {
            "project_dir": work.join("slow").to_string_lossy(), "seconds": 2.0
        }}
    });
    writeln!(peer.stdin, "{slow}").unwrap();
    peer.stdin.flush().unwrap();
    thread::sleep(Duration::from_millis(200));
    let t0 = Instant::now();
    let (st, _) = http(
        ctrl_port,
        "POST",
        "/shutdown",
        &[
            ("Origin", &format!("http://127.0.0.1:{ctrl_port}")),
            ("X-RPG-Token", &ctrl_token),
        ],
        "{}",
    );
    assert_eq!(st, 202, "關閉通知要先被接受");

    // 進行中的工具呼叫不能被關閉打斷：還是要收到完整回應。
    let mut line = String::new();
    peer.stdout.read_line(&mut line).unwrap();
    let resp: Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(
        resp["result"]["isError"], false,
        "進行中的工具要正常做完：{resp}"
    );
    let inner: Value =
        serde_json::from_str(resp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(
        inner.get("next_steps").is_some() && inner.get("coverage").is_some(),
        "diagnose 的回應要完整：{inner}"
    );
    assert!(
        t0.elapsed() >= Duration::from_millis(800),
        "關閉通知要等工具做完才生效（只等了 {:?}）",
        t0.elapsed()
    );

    let exit = peer.wait_exit(10).expect("工具做完後程序要自己結束");
    assert!(exit.success(), "{exit:?}");
    assert!(!state.join("instances").join(format!("{id}.json")).exists());
    let _ = fs::remove_dir_all(&base);
}

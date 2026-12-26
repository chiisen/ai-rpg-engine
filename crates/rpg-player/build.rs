//! 收集引擎與播放器原始碼裡所有非 ASCII 字元（介面文字、系統訊息、錯誤訊息），
//! 執行時字型只保留這些字加上專案用到的字，省下大量記憶體。

use std::collections::BTreeSet;
use std::path::Path;

fn scan(dir: &Path, out: &mut BTreeSet<char>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            scan(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            println!("cargo:rerun-if-changed={}", p.display());
            if let Ok(t) = std::fs::read_to_string(&p) {
                out.extend(t.chars().filter(|c| !c.is_ascii()));
            }
        }
    }
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut chars = BTreeSet::new();
    for d in ["src", "../rpg-core/src", "../rpg-schema/src"] {
        scan(&root.join(d), &mut chars);
    }
    let text: String = chars.into_iter().collect();
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("ui_chars.txt");
    std::fs::write(out, text).unwrap();
}

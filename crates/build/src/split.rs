//! 画面の wasm を2つに分ける（Trunk の post_build。scripts/build-release.sh が KAKITORI_SPLIT=1 を付けたときだけ）。
//!
//! アプリは `--cfg kakitori_split` のとき、トップ・ホーム以外の画面を分け目（crates/app/src/screens/split.rs）の
//! 向こうに置く。ここでは、cargo が作った wasm（`-Clink-args=--emit-relocs` 付き）を wasm_split_cli_support で
//! 最初に読む分（main）と残り（rest）に分け、Trunk と同じ wasm-bindgen・wasm-opt にかけて、Trunk が作った
//! js・wasm と入れかえる。index.html の参照（integrity も）は新しいファイルに書きかえる。
//!
//! できるファイル（どれも中身の指紋つきの名前。どれかが変われば全部の名前が変わる）:
//!   kakitori-app-<指紋>.js / kakitori-app-<指紋>_bg.wasm … 最初に読む分（index.html から読む）
//!   kakitori-split-<指紋>.js … 残りを読む小さな JS（最初の JS から読む）
//!   kakitori-rest-<指紋>.wasm … 残りの画面

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha384};

use crate::Fail;
use crate::sw::{FNV_OFFSET, fnv1a};

/// wasm_split_cli_support が書く仮の名前（あとで指紋つきの名前に置きかえる）
const LINK_NAME: &str = "./__kakitori_split__.js";
const MAIN_JS: &str = "./__kakitori_main__.js";

/// Trunk が使う wasm-opt の版（Trunk 0.22.2 の既定）
const WASM_OPT_VERSION: &str = "version_131";

pub fn run(dist: &Path) -> Result<(), Fail> {
    let root = crate::root();
    let target = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"));
    let input = target.join("wasm32-unknown-unknown/wasm-release/kakitori-app.wasm");
    let work = target.join("kakitori-split");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;

    // 1) 分ける
    let wasm = fs::read(&input).map_err(|e| format!("{} を読めません: {e}", input.display()))?;
    let main_raw = work.join("main.wasm");
    let split = wasm_split_cli_support::transform({
        let mut o = wasm_split_cli_support::Options::new(&wasm);
        o.output_dir = &work;
        o.main_out_path = &main_raw;
        o.link_name = LINK_NAME;
        o.main_module = MAIN_JS;
        o
    })
    .map_err(|e| format!("wasm を分けられませんでした: {e:?}"))?;
    drop(wasm);
    let chunks: Vec<PathBuf> = split.split_modules;
    if chunks.len() != 1 || !chunks[0].ends_with("split_rest.wasm") {
        return Err(format!("分けた wasm が想定と違います: {chunks:?}").into());
    }

    // 2) 最初に読む分を wasm-bindgen にかける（分けた側から使う関数を残す）
    let bindgen = tool_wasm_bindgen(&root)?;
    let out = work.join("bindgen");
    run_tool(
        Command::new(&bindgen)
            .arg("--target=web")
            .arg("--keep-lld-exports")
            .arg("--no-demangle")
            .arg("--no-typescript")
            .arg(format!("--out-dir={}", out.display()))
            .arg("--out-name=kakitori-app")
            .arg(&main_raw),
        "wasm-bindgen",
    )?;

    // 3) どちらも wasm-opt で小さくする（Trunk の data-wasm-opt="z" と同じ）
    let opt = tool_wasm_opt()?;
    let main_wasm = work.join("main.opt.wasm");
    let rest_wasm = work.join("rest.opt.wasm");
    for (from, to) in [
        (out.join("kakitori-app_bg.wasm"), &main_wasm),
        (chunks[0].clone(), &rest_wasm),
    ] {
        run_tool(
            Command::new(&opt)
                .arg(format!("--output={}", to.display()))
                .arg("-Oz")
                .arg(&from),
            "wasm-opt",
        )?;
    }
    let main_wasm = fs::read(&main_wasm)?;
    let rest_wasm = fs::read(&rest_wasm)?;
    let main_js = fs::read_to_string(out.join("kakitori-app.js"))?;
    let link_js = fs::read_to_string(work.join(LINK_NAME.trim_start_matches("./")))?;
    // 最初の JS の import 文だけを書きかえる（wasm の import の名前は仮の名前のまま。JS の側の対応表も同じ名前）
    let import_from = format!("from \"{LINK_NAME}\"");
    if main_js.matches(&import_from).count() != 1 || !link_js.contains(MAIN_JS) {
        return Err("分けた wasm を読む JS の形が想定と違います".into());
    }

    // 4) 指紋つきの名前を決めて、名前を書き込む
    let mut h = FNV_OFFSET;
    for part in [
        main_js.as_bytes(),
        link_js.as_bytes(),
        &main_wasm,
        &rest_wasm,
    ] {
        h = fnv1a(part, h);
    }
    let names = Names::new(h);
    let link_js = link_js
        .replace(MAIN_JS, &format!("./{}", names.main_js))
        .replace("./split_rest.wasm", &format!("./{}", names.rest_wasm));
    let main_js = main_js.replace(&import_from, &format!("from \"./{}\"", names.link_js));

    // 5) Trunk が作った js・wasm と入れかえて、index.html の参照を書きかえる
    let html_path = dist.join("index.html");
    let mut html = fs::read_to_string(&html_path)?;
    let (old_js, old_wasm) = trunk_outputs(dist)?;
    html = replace_ref(&html, &old_js, &names.main_js, main_js.as_bytes())?;
    html = replace_ref(&html, &old_wasm, &names.main_wasm, &main_wasm)?;
    // 最初の JS が読む小さな JS も、先に取りはじめる
    html = html.replacen(
        "</head>",
        &format!(
            "<link crossorigin href=/{} rel=modulepreload></head>",
            names.link_js
        ),
        1,
    );
    fs::remove_file(dist.join(&old_js))?;
    fs::remove_file(dist.join(&old_wasm))?;
    fs::write(dist.join(&names.main_js), &main_js)?;
    fs::write(dist.join(&names.main_wasm), &main_wasm)?;
    fs::write(dist.join(&names.link_js), &link_js)?;
    fs::write(dist.join(&names.rest_wasm), &rest_wasm)?;
    fs::write(&html_path, html)?;
    println!(
        "split: 最初に読む wasm {} KB・残り {} KB（{}）",
        main_wasm.len() / 1024,
        rest_wasm.len() / 1024,
        names.rest_wasm
    );
    Ok(())
}

struct Names {
    main_js: String,
    main_wasm: String,
    link_js: String,
    rest_wasm: String,
}

impl Names {
    fn new(h: u64) -> Names {
        Names {
            main_js: format!("kakitori-app-{h:016x}.js"),
            main_wasm: format!("kakitori-app-{h:016x}_bg.wasm"),
            link_js: format!("kakitori-split-{h:016x}.js"),
            rest_wasm: format!("kakitori-rest-{h:016x}.wasm"),
        }
    }
}

/// Trunk が作ったアプリの js と wasm のファイル名
fn trunk_outputs(dist: &Path) -> Result<(String, String), Fail> {
    let mut js = None;
    let mut wasm = None;
    for e in fs::read_dir(dist)?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("kakitori-app-") {
            continue;
        }
        if name.ends_with("_bg.wasm") {
            wasm = Some(name);
        } else if name.ends_with(".js") {
            js = Some(name);
        }
    }
    match (js, wasm) {
        (Some(j), Some(w)) => Ok((j, w)),
        _ => Err("Trunk が作った kakitori-app の js・wasm が見つかりません".into()),
    }
}

/// index.html の中のファイル名を置きかえ、そのファイルの integrity（sha384）も新しい中身のものにする
fn replace_ref(html: &str, old: &str, new: &str, bytes: &[u8]) -> Result<String, Fail> {
    if !html.contains(old) {
        return Err(format!("index.html に {old} がありません").into());
    }
    let mut s = html.replace(old, new);
    // Trunk は <link ... href=/名前 integrity=sha384-... rel=...> の形で書く
    let key = format!("href=/{new} integrity=");
    if let Some(at) = s.find(&key) {
        let start = at + key.len();
        let end = s[start..]
            .find([' ', '>'])
            .map(|i| start + i)
            .ok_or("index.html の integrity の形が想定と違います")?;
        let sri = format!("sha384-{}", base64(&Sha384::digest(bytes)));
        s.replace_range(start..end, &sri);
    }
    Ok(s)
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn run_tool(cmd: &mut Command, name: &str) -> Result<(), Fail> {
    let status = cmd
        .status()
        .map_err(|e| format!("{name} を動かせません: {e}"))?;
    if !status.success() {
        return Err(format!("{name} が失敗しました").into());
    }
    Ok(())
}

/// Trunk がダウンロードした道具の置き場所（Linux・macOS）
fn trunk_cache_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(x) = std::env::var_os("XDG_CACHE_HOME") {
        v.push(PathBuf::from(x).join("trunk"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        v.push(home.join(".cache/trunk"));
        v.push(home.join("Library/Caches/dev.trunkrs.trunk"));
    }
    v
}

/// PATH の中から探す
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Cargo.lock の wasm-bindgen と同じ版の wasm-bindgen（Trunk が使ったもの）
fn tool_wasm_bindgen(root: &Path) -> Result<PathBuf, Fail> {
    if let Some(p) = std::env::var_os("KAKITORI_WASM_BINDGEN") {
        return Ok(PathBuf::from(p));
    }
    let lock = fs::read_to_string(root.join("Cargo.lock"))?;
    let version = lock
        .split("[[package]]")
        .find(|p| p.contains("name = \"wasm-bindgen\"\n"))
        .and_then(|p| p.split("version = \"").nth(1))
        .and_then(|v| v.split('"').next())
        .ok_or("Cargo.lock に wasm-bindgen の版がありません")?;
    for d in trunk_cache_dirs() {
        let p = d.join(format!("wasm-bindgen-{version}/wasm-bindgen"));
        if p.is_file() {
            return Ok(p);
        }
    }
    if let Some(p) = on_path("wasm-bindgen") {
        let out = Command::new(&p).arg("--version").output()?;
        if String::from_utf8_lossy(&out.stdout).contains(version) {
            return Ok(p);
        }
    }
    Err(
        format!("wasm-bindgen {version} が見つかりません（先に Trunk でビルドしてください）")
            .into(),
    )
}

fn tool_wasm_opt() -> Result<PathBuf, Fail> {
    if let Some(p) = std::env::var_os("KAKITORI_WASM_OPT") {
        return Ok(PathBuf::from(p));
    }
    for d in trunk_cache_dirs() {
        let p = d.join(format!("wasm-opt-{WASM_OPT_VERSION}/bin/wasm-opt"));
        if p.is_file() {
            return Ok(p);
        }
    }
    on_path("wasm-opt").ok_or_else(|| "wasm-opt が見つかりません".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn replace_ref_updates_integrity() {
        let html = "<link crossorigin href=/a-1.js integrity=sha384-OLD rel=modulepreload>import \"/a-1.js\"";
        let s = replace_ref(html, "a-1.js", "b-2.js", b"x").unwrap();
        assert!(s.contains("href=/b-2.js integrity=sha384-"));
        assert!(!s.contains("OLD"));
        assert!(s.contains("import \"/b-2.js\""));
    }
}

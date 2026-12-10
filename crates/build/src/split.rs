//! 画面の wasm を分ける（Trunk の post_build。scripts/build-release.sh が KAKITORI_SPLIT=1 を付けたときだけ）。
//!
//! アプリは `--cfg kakitori_split` のとき、トップ・漢字のホーム以外の画面を分け目（crates/app/src/screens/split.rs）の
//! 向こうに置く。ここでは、cargo が作った wasm（`-Clink-args=--emit-relocs` 付き）を wasm_split_cli_support で
//! 最初に読む分（main）と分けた分に分け、Trunk と同じ wasm-bindgen・wasm-opt にかけて、Trunk が作った
//! js・wasm と入れかえる。index.html の参照（integrity も）は新しいファイルに書きかえ、英単語の画面で開いたときに
//! 英単語のホームの wasm を最初から取りはじめる小さなスクリプトを足す。
//!
//! できるファイル（どれも中身の指紋つきの名前。どれかが変われば全部の名前が変わる）:
//!   kakitori-app-<指紋>.js / kakitori-app-<指紋>_bg.wasm … 最初に読む分（index.html から読む）
//!   kakitori-split-<指紋>.js … 分けた分を読む小さな JS（最初の JS から読む）
//!   kakitori-split-vhome-<指紋>.wasm … 英単語のホーム
//!   kakitori-split-rest-<指紋>.wasm … ほかの画面
//!   kakitori-chunk-<番号>-<指紋>.wasm … 分けた分どうしで共通のコード（あれば）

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
        // 共通のコードを最初の wasm に寄せない（最初に読む量を増やさない）
        o.cost_model = Some(wasm_split_cli_support::CostModel::DisableMerging);
        o
    })
    .map_err(|e| format!("wasm を分けられませんでした: {e:?}"))?;
    drop(wasm);
    let chunks: Vec<(String, PathBuf)> = split
        .split_modules
        .into_iter()
        .map(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            (stem, p)
        })
        .collect();
    for want in ["split_rest", "split_vhome"] {
        if !chunks.iter().any(|(s, _)| s == want) {
            return Err(format!("分けた wasm に {want} がありません: {chunks:?}").into());
        }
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
    let optimize = |from: &Path, name: &str| -> Result<Vec<u8>, Fail> {
        let to = work.join(format!("{name}.opt.wasm"));
        run_tool(
            Command::new(&opt)
                .arg(format!("--output={}", to.display()))
                .arg("-Oz")
                .arg(from),
            "wasm-opt",
        )?;
        Ok(fs::read(&to)?)
    };
    let main_wasm = optimize(&out.join("kakitori-app_bg.wasm"), "main")?;
    let mut parts = Vec::new();
    for (stem, path) in &chunks {
        parts.push((stem.clone(), optimize(path, stem)?));
    }
    let main_js = fs::read_to_string(out.join("kakitori-app.js"))?;
    let link_js = fs::read_to_string(work.join(LINK_NAME.trim_start_matches("./")))?;
    // 最初の JS の import 文だけを書きかえる（wasm の import の名前は仮の名前のまま。JS の側の対応表も同じ名前）。
    // import 文は分けた wasm ごとに1つある
    let import_from = format!("from \"{LINK_NAME}\"");
    if !main_js.contains(&import_from) || !link_js.contains(MAIN_JS) {
        return Err("分けた wasm を読む JS の形が想定と違います".into());
    }

    // 4) 指紋つきの名前を決めて、名前を書き込む
    let mut h = FNV_OFFSET;
    for part in [main_js.as_bytes(), link_js.as_bytes(), &main_wasm] {
        h = fnv1a(part, h);
    }
    for (stem, bytes) in &parts {
        h = fnv1a(stem.as_bytes(), h);
        h = fnv1a(bytes, h);
    }
    let names = Names::new(h);
    let mut link_js = link_js.replace(MAIN_JS, &format!("./{}", names.main_js));
    for (stem, _) in &parts {
        let from = format!("\"./{stem}.wasm\"");
        if link_js.matches(&from).count() != 1 {
            return Err(format!("分けた wasm を読む JS に {stem} がありません").into());
        }
        link_js = link_js.replace(&from, &format!("\"./{}\"", names.part(stem)));
    }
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
    // 英単語の画面で開いたときは、英単語のホームの wasm（と共通のコード）を最初から取りはじめる。
    // 分けた分を読む JS の fetch（cors・same-origin）と同じ形の preload なので、取ったものがそのまま使われる
    let vhome: Vec<String> = split
        .prefetch_map
        .get("vhome")
        .map(|stems| {
            stems
                .iter()
                .map(|s| format!("/{}", names.part(s)))
                .collect()
        })
        .unwrap_or_default();
    html = insert_after_first_script(&html, &vhome_preload_script(&vhome))?;
    fs::remove_file(dist.join(&old_js))?;
    fs::remove_file(dist.join(&old_wasm))?;
    fs::write(dist.join(&names.main_js), &main_js)?;
    fs::write(dist.join(&names.main_wasm), &main_wasm)?;
    fs::write(dist.join(&names.link_js), &link_js)?;
    for (stem, bytes) in &parts {
        fs::write(dist.join(names.part(stem)), bytes)?;
    }
    fs::write(&html_path, html)?;
    let sizes = parts
        .iter()
        .map(|(stem, b)| format!("{stem} {} KB", b.len() / 1024))
        .collect::<Vec<_>>()
        .join("・");
    println!(
        "split: 最初に読む wasm {} KB・{sizes}",
        main_wasm.len() / 1024
    );
    Ok(())
}

/// 英単語の画面（#/en…）で開いたときに、英単語のホームの wasm を preload する小さなスクリプト
fn vhome_preload_script(urls: &[String]) -> String {
    let list = urls
        .iter()
        .map(|u| format!("\"{u}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "<script>/^#\\/en(\\/|\\?|$)/.test(location.hash)&&[{list}].forEach(function(u){{var l=document.createElement(\"link\");l.rel=\"preload\";l.as=\"fetch\";l.crossOrigin=\"anonymous\";l.href=u;document.head.appendChild(l)}})</script>"
    )
}

/// index.html の最初のスクリプト（起動を速くするもの。CSS より前にある）のすぐ後ろに入れる。
/// CSS の後ろに置くと、CSS が届くまで動かない
fn insert_after_first_script(html: &str, add: &str) -> Result<String, Fail> {
    let at = html
        .find("</script>")
        .ok_or("index.html にスクリプトがありません")?
        + "</script>".len();
    let css = html.find("rel=stylesheet").unwrap_or(usize::MAX);
    if at > css {
        return Err("index.html の最初のスクリプトが CSS より後ろにあります".into());
    }
    let mut s = html.to_string();
    s.insert_str(at, add);
    Ok(s)
}

struct Names {
    hash: u64,
    main_js: String,
    main_wasm: String,
    link_js: String,
}

impl Names {
    fn new(h: u64) -> Names {
        Names {
            hash: h,
            main_js: format!("kakitori-app-{h:016x}.js"),
            main_wasm: format!("kakitori-app-{h:016x}_bg.wasm"),
            link_js: format!("kakitori-split-{h:016x}.js"),
        }
    }

    /// 分けた wasm の名前（split_rest → kakitori-split-rest-<指紋>.wasm、chunk_3 → kakitori-chunk-3-<指紋>.wasm）
    fn part(&self, stem: &str) -> String {
        format!(
            "kakitori-{}-{:016x}.wasm",
            stem.replace('_', "-"),
            self.hash
        )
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
    fn vhome_preload_goes_before_css() {
        let html = "<title>t</title><script>a()</script><link href=/app.css rel=stylesheet>";
        let s =
            insert_after_first_script(html, &vhome_preload_script(&["/x.wasm".into()])).unwrap();
        assert!(s.starts_with("<title>t</title><script>a()</script><script>/^#\\/en(\\/|\\?|$)/.test(location.hash)&&[\"/x.wasm\"]"));
        assert!(s.ends_with("</script><link href=/app.css rel=stylesheet>"));
        assert_eq!(
            Names::new(1).part("split_rest"),
            "kakitori-split-rest-0000000000000001.wasm"
        );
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

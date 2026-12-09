//! 問題データ（教材をもとにした非公開データ）を public/data/ に用意する（仕様書 9.6）。
//! 本物は非公開リポジトリ taitan291/kakitori-data にあり、このリポジトリには入れない。
//!
//! kakitori-data のファイル（テストIDは「年-学年-定期テスト」）:
//!   - kanji/<テストID>/kanji.json … そのテストの漢字の問題
//!   - coset/coset.csv             … COCET の一覧
//!   - coset/<テストID>.json       … そのテストに出る COCET の小テストと番号
//!
//! これを kakitori_core::data_layout でまとめ、public/data/ の questions.json・vocab.json・tests.json を作る。
//! 見本は example/ にある（同じ並び。自作の漢字・英単語）。
//!
//! 取ってくる先（上から順に試す）:
//!   1. KANJI_DATA_DIR  … 手元に clone した kakitori-data のフォルダー
//!   2. KANJI_DATA_TAKEN … GitHub のトークン（kakitori-data の Contents を読めるもの）
//!   3. すでに public/data/ に3つともある … そのまま使う（手元で一度取ったもの）
//!   4. どれもない … 見本（example/）を使う
//!
//! Cloudflare Pages の本番ビルド（main）で本物が取れないときは、見本のまま公開しないよう失敗させる。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use kakitori_core::data_layout::{BuiltData, build_data, check_outputs, is_data_path};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::{Fail, root};

fn nfc(s: &str) -> String {
    s.nfc().collect()
}

const OUTPUTS: [&str; 3] = ["questions.json", "vocab.json", "tests.json"];
/// リポジトリの名前を変える前の名前（変えたあとは GitHub が新しい名前へ転送する）
const OLD_REPO: &str = "taitan291/kanji-study-dict";

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// フォルダーの中の、使うファイルを読む
pub fn read_data_dir(dir: &Path) -> Result<BTreeMap<String, String>, Fail> {
    fn walk(
        root: &Path,
        d: &Path,
        depth: usize,
        files: &mut BTreeMap<String, String>,
    ) -> Result<(), Fail> {
        let mut entries: Vec<_> = fs::read_dir(d)
            .map_err(|e| format!("{} を読めません: {e}", d.display()))?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let full = e.path();
            if full.is_dir() {
                if depth < 2 {
                    walk(root, &full, depth + 1, files)?;
                }
                continue;
            }
            let rel = full.strip_prefix(root).unwrap_or(&full);
            let path = nfc(&rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/"));
            if is_data_path(&path) {
                let text = fs::read_to_string(&full)
                    .map_err(|e| format!("{} を読めません: {e}", full.display()))?;
                files.insert(path, text);
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    walk(dir, dir, 0, &mut files)?;
    Ok(files)
}

struct GitHub {
    agent: ureq::Agent,
    repo: String,
    token: String,
}

impl GitHub {
    fn get(&self, path: &str, accept: &str) -> Result<(u16, String), Fail> {
        let url = format!("https://api.github.com/repos/{}/{path}", self.repo);
        let res = self
            .agent
            .get(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Accept", accept)
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "kanji-build")
            .call()
            .map_err(|e| format!("{url} に接続できません: {e}"))?;
        let status = res.status().as_u16();
        let body = res.into_body().read_to_string().unwrap_or_default();
        Ok((status, body))
    }
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GitHub から、使うファイルを読む
fn read_github(token: String) -> Result<BTreeMap<String, String>, Fail> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let custom_repo = var("KANJI_DATA_REPO");
    let mut gh = GitHub {
        agent,
        repo: custom_repo
            .clone()
            .unwrap_or_else(|| "taitan291/kakitori-data".into()),
        token,
    };
    let git_ref = var("KANJI_DATA_REF").unwrap_or_else(|| "main".into());
    let tree_path = format!("git/trees/{}?recursive=1", encode(&git_ref));
    let (mut status, mut body) = gh.get(&tree_path, "application/vnd.github+json")?;
    if status == 404 && custom_repo.is_none() {
        // まだ名前を変えていなければ、前の名前で取る
        eprintln!("fetch-data: {} がないので {OLD_REPO} を読みます", gh.repo);
        gh.repo = OLD_REPO.into();
        (status, body) = gh.get(&tree_path, "application/vnd.github+json")?;
    }
    if !(200..300).contains(&status) {
        return Err(format!(
            "{}@{git_ref} のファイル一覧を取得できません（HTTP {status}）。KANJI_DATA_TAKEN の権限と期限を確認してください",
            gh.repo
        )
        .into());
    }
    let tree: Value =
        serde_json::from_str(&body).map_err(|e| format!("ファイル一覧を読めません: {e}"))?;
    let paths: Vec<String> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["type"] == "blob")
        .filter_map(|t| t["path"].as_str().map(nfc))
        .filter(|p| is_data_path(p))
        .collect();
    let mut files = BTreeMap::new();
    for path in paths {
        let encoded = path.split('/').map(encode).collect::<Vec<_>>().join("/");
        let (status, text) = gh.get(
            &format!("contents/{encoded}?ref={}", encode(&git_ref)),
            "application/vnd.github.raw+json",
        )?;
        if !(200..300).contains(&status) {
            return Err(format!("{} の {path} を取得できません（HTTP {status}）", gh.repo).into());
        }
        files.insert(path, text);
    }
    println!(
        "fetch-data: {}@{git_ref} から {} 個のファイルを取得しました",
        gh.repo,
        files.len()
    );
    Ok(files)
}

fn source(out: &Path) -> Result<Option<BTreeMap<String, String>>, Fail> {
    let is_production = var("CF_PAGES").as_deref() == Some("1")
        && var("CF_PAGES_BRANCH").as_deref() == Some("main");
    if let Some(dir) = var("KANJI_DATA_DIR") {
        let p = Path::new(&dir);
        if !p.exists() {
            return Err(format!("{dir} がありません").into());
        }
        println!("fetch-data: {dir} を読みます");
        return read_data_dir(p).map(Some);
    }
    if let Some(token) = var("KANJI_DATA_TAKEN") {
        return read_github(token).map(Some);
    }
    if is_production {
        return Err("本番ビルドなのに KANJI_DATA_TAKEN がありません。Cloudflare Pages の変数とシークレットに設定してください".into());
    }
    if OUTPUTS.iter().all(|f| out.join(f).exists()) {
        println!("fetch-data: 既存の public/data/ を使います");
        return Ok(None);
    }
    println!("fetch-data: 本物のデータがないので見本（example/）を使います");
    read_data_dir(&root().join("example")).map(Some)
}

fn report_errors(what: &str, errors: &[String]) -> Result<(), Fail> {
    if errors.is_empty() {
        return Ok(());
    }
    eprintln!("{what}: {} 件のエラー", errors.len());
    for e in errors {
        eprintln!("  - {e}");
    }
    Err(format!("{what} にエラーがあります").into())
}

fn summary(d: &BuiltData) -> String {
    format!(
        "漢字 {} 問（テスト {} 個）、英単語 {} 語（テスト {} 個）",
        d.question_count(),
        d.index.kanji.len(),
        d.vocab.len(),
        d.index.coset.len()
    )
}

/// 問題データを取ってきて public/data/ に書き、3つのファイルを照らし合わせて検査する
pub fn fetch() -> Result<(), Fail> {
    let out = root().join("public/data");
    if let Some(files) = source(&out)? {
        let d = build_data(&files);
        report_errors("fetch-data: 問題データ", &d.errors)?;
        fs::create_dir_all(&out)?;
        fs::write(
            out.join("questions.json"),
            serde_json::to_string(&d.questions)?,
        )?;
        fs::write(out.join("vocab.json"), serde_json::to_string(&d.vocab)?)?;
        fs::write(out.join("tests.json"), serde_json::to_string(&d.index)?)?;
        println!("fetch-data: {}", summary(&d));
    }
    validate_outputs(&out)
}

fn read_json(path: &Path) -> Result<Value, Fail> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("{} を読めません: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("{} を JSON として読めません: {e}", path.display()).into())
}

/// public/data/ の3つのファイルを検査する（設計計画書 5.5）
pub fn validate_outputs(dir: &Path) -> Result<(), Fail> {
    let (s, errors) = check_outputs(
        &read_json(&dir.join("questions.json"))?,
        &read_json(&dir.join("vocab.json"))?,
        &read_json(&dir.join("tests.json"))?,
    );
    report_errors("public/data", &errors)?;
    println!("validate: public/data: {s} OK");
    Ok(())
}

/// 問題データのリポジトリのフォルダーを検査する
pub fn validate_dir(dir: &Path) -> Result<(), Fail> {
    let d = build_data(&read_data_dir(dir)?);
    report_errors(&dir.display().to_string(), &d.errors)?;
    println!("validate: {}: {} OK", dir.display(), summary(&d));
    Ok(())
}

//! kakitori のビルドの道具
//!
//! ```text
//! cargo run -p kakitori-build -- data              問題データを public/data/ に用意して検査する
//! cargo run -p kakitori-build -- validate [フォルダー]  public/data/（または kakitori-data のフォルダー）を検査する
//! cargo run -p kakitori-build -- post-build <dist>   フォントを使う文字だけに減らし、sw.js を作る（Trunk の post_build）
//!                                                   KAKITORI_SPLIT=1 なら、先に画面の wasm を2つに分ける（split.rs）
//! cargo run -p kakitori-build -- auth              ログイン（crates/auth）を WebAssembly にして functions/lib/ に置く
//! ```

mod data;
mod fonts;
mod hb;
mod split;
mod sw;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub type Fail = Box<dyn std::error::Error>;

/// リポジトリのいちばん上
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn run() -> Result<(), Fail> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("data") => data::fetch(),
        Some("validate") => match args.get(1) {
            Some(dir) => data::validate_dir(Path::new(dir)),
            None => data::validate_outputs(&root().join("public/data")),
        },
        Some("post-build") => {
            let dist = args
                .get(1)
                .cloned()
                .or_else(|| std::env::var("TRUNK_STAGING_DIR").ok())
                .ok_or("dist のフォルダーを指定してください")?;
            let dist = Path::new(&dist);
            // 本番のビルド（scripts/build-release.sh）では画面の wasm を2つに分ける。sw.js に入れるので先に
            if std::env::var("KAKITORI_SPLIT").is_ok_and(|v| v == "1") {
                split::run(dist)?;
            }
            // index.html を書きかえるので、フォントが先
            fonts::write(dist)?;
            sw::write(dist)
        }
        Some("auth") => auth(),
        _ => Err(
            "使い方: kakitori-build data | validate [フォルダー] | post-build <dist> | auth".into(),
        ),
    }
}

/// ログインの判断（crates/auth）を WebAssembly にして、Pages Functions から読める場所に置く
fn auth() -> Result<(), Fail> {
    let root = root();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = std::process::Command::new(cargo)
        .current_dir(&root)
        .args([
            "build",
            "--quiet",
            "--release",
            "-p",
            "kakitori-auth",
            "--target",
            "wasm32-unknown-unknown",
        ])
        .status()?;
    if !status.success() {
        return Err("crates/auth を WebAssembly にできませんでした".into());
    }
    let target = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"));
    let from = target.join("wasm32-unknown-unknown/release/kakitori_auth.wasm");
    let to = root.join("functions/lib/kakitori_auth.wasm");
    std::fs::copy(&from, &to)?;
    println!(
        "auth: {} を作りました（{} KB）",
        to.strip_prefix(&root).unwrap_or(&to).display(),
        std::fs::metadata(&to)?.len() / 1024
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kakitori-build: {e}");
            ExitCode::FAILURE
        }
    }
}

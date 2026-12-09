//! kakitori のビルドの道具
//!
//! ```text
//! cargo run -p kakitori-build -- data              問題データを public/data/ に用意して検査する
//! cargo run -p kakitori-build -- validate [フォルダー]  public/data/（または kakitori-data のフォルダー）を検査する
//! cargo run -p kakitori-build -- post-build <dist>   フォントを使う文字だけに減らし、sw.js を作る（Trunk の post_build）
//! ```

mod data;
mod fonts;
mod hb;
mod sw;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub type Fail = Box<dyn std::error::Error>;

/// リポジトリのいちばん上
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap_or_else(|_| PathBuf::from("."))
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
            let dist = args.get(1).cloned().or_else(|| std::env::var("TRUNK_STAGING_DIR").ok()).ok_or("dist のフォルダーを指定してください")?;
            let dist = Path::new(&dist);
            // index.html を書きかえるので、フォントが先
            fonts::write(dist)?;
            sw::write(dist)
        }
        _ => Err("使い方: kakitori-build data | validate [フォルダー] | post-build <dist>".into()),
    }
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

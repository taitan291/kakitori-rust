//! 同梱する文字（Noto Sans JP）をビルドのときに小さくする（設計書 2「文字とアイコン」）。
//!
//! Noto Sans JP（npm の @fontsource-variable/noto-sans-jp）は文字の範囲ごとに 124 個の woff2 に
//! 分かれている。その一つ一つを、このサイトに出る文字（crates/app/src の文言と public/data/ の問題データ）
//! だけに減らし、unicode-range も使う文字だけにする。使う文字がない範囲のファイルは入れない。
//! 字の形・太さの軸（100〜900）・縦書きの字形（vert）は元のまま。
//!
//! 出来たものは dist の fonts/ と noto-sans-jp-<指紋>.css に置き、index.html から読む。
//! 結果は target/kakitori-fonts/<文字の指紋>/ にとっておき、同じ文字なら作り直さない。
//! 文言に新しい漢字を足したら、ビルドし直せばその字も入る。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::sw::{FNV_OFFSET, fnv1a};
use crate::{Fail, hb, root};

const PKG: &str = "@fontsource-variable/noto-sans-jp";
const PKG_VERSION: &str = "5.3.1";
/// 文字を減らす道具（HarfBuzz の hb-subset の wasm）。前の版の subset-font が使っていたものと同じ
const HB_PKG: &str = "harfbuzzjs";
const HB_VERSION: &str = "1.6.4";
/// 作り方を変えたら上げる（とっておいたものを作り直す）
const SUBSET_VERSION: &str = "3";

/// 文言や問題データに書かれていないが、出る文字（打った英字、紙面の①〜⑳、かな）
pub const EXTRA_RANGES: [(u32, u32); 3] = [
    (0x20, 0x7e),     // ASCII
    (0x2460, 0x2473), // ①〜⑳（紙の小テストの番号。core の vocab/sheet.rs が作る）
    (0x3040, 0x30ff), // ひらがな・カタカナ
];

fn add_text(chars: &mut BTreeSet<u32>, text: &str) {
    chars.extend(text.chars().map(u32::from));
}

fn add_dir(chars: &mut BTreeSet<u32>, dir: &Path) -> Result<(), Fail> {
    if !dir.exists() {
        return Ok(());
    }
    for e in fs::read_dir(dir)?.flatten() {
        let p = e.path();
        if p.is_dir() {
            add_dir(chars, &p)?;
        } else if let Ok(text) = fs::read_to_string(&p) {
            add_text(chars, &text);
        }
    }
    Ok(())
}

/// このサイトに出る文字
fn used_chars(root: &Path) -> Result<BTreeSet<u32>, Fail> {
    let mut chars = BTreeSet::new();
    for (a, b) in EXTRA_RANGES {
        chars.extend(a..=b);
    }
    add_dir(&mut chars, &root.join("crates/app/src"))?;
    add_dir(&mut chars, &root.join("crates/core/src"))?;
    add_text(&mut chars, &fs::read_to_string(root.join("index.html"))?);
    add_dir(&mut chars, &root.join("public/data"))?;
    Ok(chars)
}

/// unicode-range（"U+3042-3044,U+4e00" の形）を読む。"U+4??" は ? を 0〜f にした範囲
pub fn parse_unicode_range(value: &str) -> Result<Vec<(u32, u32)>, Fail> {
    value
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|part| {
            let body = part
                .strip_prefix("U+")
                .or_else(|| part.strip_prefix("u+"))
                .ok_or_else(|| format!("unicode-range を読めません: {part}"))?;
            let hex = |s: &str| {
                u32::from_str_radix(s, 16)
                    .map_err(|_| format!("unicode-range を読めません: {part}"))
            };
            if body.contains('?') {
                return Ok((hex(&body.replace('?', "0"))?, hex(&body.replace('?', "f"))?));
            }
            match body.split_once('-') {
                Some((a, b)) => Ok((hex(a)?, hex(b)?)),
                None => {
                    let a = hex(body)?;
                    Ok((a, a))
                }
            }
        })
        .collect()
}

/// 文字コードの集まりを、続いているところはまとめて unicode-range の形にする
pub fn format_unicode_range(codes: &BTreeSet<u32>) -> String {
    let sorted: Vec<u32> = codes.iter().copied().collect();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let start = sorted[i];
        let mut end = start;
        while i + 1 < sorted.len() && sorted[i + 1] == end + 1 {
            end += 1;
            i += 1;
        }
        i += 1;
        parts.push(if start == end {
            format!("U+{start:x}")
        } else {
            format!("U+{start:x}-{end:x}")
        });
    }
    parts.join(",")
}

struct Face {
    block: String,
    file: String,
    ranges: Vec<(u32, u32)>,
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let j = s[i..].find(end)? + i;
    Some(&s[i..j])
}

fn read_faces(css: &str) -> Result<Vec<Face>, Fail> {
    let mut faces = Vec::new();
    let mut rest = css;
    while let Some(i) = rest.find("@font-face") {
        let j = rest[i..].find('}').ok_or("@font-face が閉じていません")? + i + 1;
        let block = &rest[i..j];
        let file = between(block, "url(./files/", ")")
            .ok_or_else(|| format!("@font-face を読めません: {block}"))?;
        let range = between(block, "unicode-range:", ";")
            .ok_or_else(|| format!("@font-face を読めません: {block}"))?;
        faces.push(Face {
            block: block.to_string(),
            file: file.to_string(),
            ranges: parse_unicode_range(range.trim())?,
        });
        rest = &rest[j..];
    }
    Ok(faces)
}

fn cache_root() -> PathBuf {
    root().join("target/kakitori-fonts")
}

/// npm のパッケージを取ってきて、want が名前を返したファイルだけ dir に置く（一度取ったら target/ にとっておく）
fn npm_package(
    name: &str,
    version: &str,
    check: &str,
    want: impl Fn(&str) -> Option<String>,
) -> Result<PathBuf, Fail> {
    let short = name.rsplit('/').next().unwrap_or(name);
    let dir = cache_root().join(format!("{short}-{version}"));
    if dir.join(check).exists() {
        return Ok(dir);
    }
    let url = format!("https://registry.npmjs.org/{name}/-/{short}-{version}.tgz");
    println!("fonts: {url} を取ってきます");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut body = Vec::new();
    agent
        .get(&url)
        .call()
        .map_err(|e| format!("{url} を取れません: {e}"))?
        .into_body()
        .with_config()
        .limit(200 * 1024 * 1024)
        .reader()
        .read_to_end(&mut body)?;
    let tmp = cache_root().join(format!("{short}-{version}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(&body[..]));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().to_string();
        let Some(rel) = path.strip_prefix("package/").and_then(&want) else {
            continue;
        };
        let out = tmp.join(rel);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        fs::write(out, buf)?;
    }
    if !tmp.join(check).exists() {
        return Err(format!("{url} に {check} がありません").into());
    }
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&tmp, &dir)?;
    Ok(dir)
}

/// 元のフォント（index.css と files/*-wght-normal.woff2）
fn package_dir() -> Result<PathBuf, Fail> {
    npm_package(PKG, PKG_VERSION, "index.css", |p| {
        let keep = p == "index.css"
            || p.strip_prefix("files/")
                .is_some_and(|f| f.ends_with("-wght-normal.woff2") && !f.contains('/'));
        keep.then(|| p.to_string())
    })
}

/// hb-subset の wasm
fn harfbuzz_wasm() -> Result<Vec<u8>, Fail> {
    let dir = npm_package(HB_PKG, HB_VERSION, "harfbuzz-subset.wasm", |p| {
        (p == "dist/harfbuzz-subset.wasm").then(|| "harfbuzz-subset.wasm".to_string())
    })?;
    Ok(fs::read(dir.join("harfbuzz-subset.wasm"))?)
}

/// 使う文字だけにした woff2 と CSS を作り、そのフォルダーを返す（同じ文字ならとっておいたものを使う）
fn build_subset(chars: &BTreeSet<u32>) -> Result<PathBuf, Fail> {
    let key = {
        let mut h = fnv1a(
            format!("{SUBSET_VERSION}\n{PKG_VERSION}\n").as_bytes(),
            FNV_OFFSET,
        );
        h = fnv1a(format_unicode_range(chars).as_bytes(), h);
        format!("{h:016x}")
    };
    let out = cache_root().join(format!("subset-{key}"));
    if out.join("noto-sans-jp.css").exists() {
        return Ok(out);
    }
    let pkg = package_dir()?;
    // 前に作ったものは消す
    if let Ok(list) = fs::read_dir(cache_root()) {
        for e in list.flatten() {
            if e.file_name().to_string_lossy().starts_with("subset-") {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    let tmp = cache_root().join(format!("subset-{key}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    let faces = read_faces(&fs::read_to_string(pkg.join("index.css"))?)?;
    let mut hb = hb::HbSubset::load(&harfbuzz_wasm()?)?;
    // 範囲が重なるときは、あとに書いた @font-face が先に使われる（CSS Fonts）ので、後ろから割り当てる
    let mut owner: BTreeMap<usize, BTreeSet<u32>> = BTreeMap::new();
    for &code in chars {
        if let Some(i) = faces
            .iter()
            .rposition(|f| f.ranges.iter().any(|&(a, b)| code >= a && code <= b))
        {
            owner.entry(i).or_default().insert(code);
        }
    }
    let mut blocks = Vec::new();
    let (mut before, mut after) = (0usize, 0usize);
    for (i, face) in faces.iter().enumerate() {
        let src = fs::read(pkg.join("files").join(&face.file))?;
        before += src.len();
        let Some(codes) = owner.get(&i) else { continue };
        let woff2 = (|| -> Result<Vec<u8>, Fail> {
            let ttf = woofwoof::decompress(&src).ok_or("woff2 を開けません")?;
            let sub = hb.subset(&ttf, codes)?;
            Ok(woofwoof::compress(&sub, "", 11, true).ok_or("woff2 にできません")?)
        })()
        .map_err(|e| format!("{}: {e}", face.file))?;
        after += woff2.len();
        fs::write(tmp.join(&face.file), &woff2)?;
        let range_start = face.block.find("unicode-range:").unwrap_or(0);
        let range_end = face.block[range_start..]
            .find(';')
            .map_or(face.block.len(), |j| range_start + j + 1);
        let block = format!(
            "{}unicode-range: {};{}",
            &face.block[..range_start].replace("url(./files/", "url(./"),
            format_unicode_range(codes),
            &face.block[range_end..]
        );
        blocks.push(block);
    }
    fs::write(tmp.join("noto-sans-jp.css"), blocks.join("\n"))?;
    let _ = fs::remove_dir_all(&out);
    fs::rename(&tmp, &out)?;
    println!(
        "fonts: Noto Sans JP を {} 文字・{} ファイルに減らしました（{:.2}MB → {:.2}MB）",
        chars.len(),
        blocks.len(),
        before as f64 / 1e6,
        after as f64 / 1e6
    );
    Ok(out)
}

/// dist に fonts/ と CSS を置き、index.html から読むようにする
pub fn write(dist: &Path) -> Result<(), Fail> {
    let root = root();
    if !root.join("public/data/questions.json").exists() {
        println!("fonts: public/data がないので、フォントは入れません");
        return Ok(());
    }
    let chars = used_chars(&root)?;
    let subset = build_subset(&chars)?;
    let fonts_dir = dist.join("fonts");
    fs::create_dir_all(&fonts_dir)?;
    let mut css = fs::read_to_string(subset.join("noto-sans-jp.css"))?;
    let mut files: Vec<_> = fs::read_dir(&subset)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "woff2"))
        .collect();
    files.sort();
    for p in files {
        let bytes = fs::read(&p)?;
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("font");
        let name = format!("{stem}-{:08x}.woff2", fnv1a(&bytes, FNV_OFFSET) as u32);
        fs::write(fonts_dir.join(&name), &bytes)?;
        let file = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        css = css.replace(&format!("url(./{file})"), &format!("url(/fonts/{name})"));
    }
    let css_name = format!(
        "noto-sans-jp-{:08x}.css",
        fnv1a(css.as_bytes(), FNV_OFFSET) as u32
    );
    fs::write(dist.join(&css_name), &css)?;
    let index = dist.join("index.html");
    let html = fs::read_to_string(&index)?;
    let link = format!("<link rel=\"stylesheet\" href=\"/{css_name}\" />");
    // アプリの CSS より前に読む
    let html = match html.find("<link rel=\"stylesheet\"") {
        Some(i) => format!("{}{link}\n{}", &html[..i], &html[i..]),
        None => html.replacen("</head>", &format!("{link}\n</head>"), 1),
    };
    fs::write(index, html)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_ranges() {
        assert_eq!(
            parse_unicode_range("U+3042-3044, U+4e00,U+4??").unwrap(),
            vec![(0x3042, 0x3044), (0x4e00, 0x4e00), (0x400, 0x4ff)]
        );
        let set: BTreeSet<u32> = [0x41, 0x42, 0x43, 0x45, 0x4e00].into_iter().collect();
        assert_eq!(format_unicode_range(&set), "U+41-43,U+45,U+4e00");
    }

    #[test]
    fn reads_faces() {
        let css = "/* x */\n@font-face {\n  font-family: 'Noto Sans JP Variable';\n  src: url(./files/a-0-wght-normal.woff2) format('woff2-variations');\n  unicode-range: U+25ee8,U+3000-3002;\n}\n@font-face { src: url(./files/b.woff2); unicode-range: U+41; }";
        let f = read_faces(css).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].file, "a-0-wght-normal.woff2");
        assert_eq!(f[0].ranges, vec![(0x25ee8, 0x25ee8), (0x3000, 0x3002)]);
    }
}

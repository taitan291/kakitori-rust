//! オフライン用の Service Worker（sw.js）を作る（設計計画書 4.2「PWA と Service Worker」）。
//! 前の版（vite-plugin-pwa / Workbox）と同じ動きを、手書きの sw.js でする:
//!   - 画面のファイル（js・wasm・css・html・png・svg・webmanifest）は最初に全部キャッシュする（ページが取ったものは確かめるだけ）
//!   - 新しい版は待たせておき、画面から {type: "SKIP_WAITING"} を受けたら入れ替える（前の版の画面からも同じ合図で入れ替わる）
//!   - ページを開くときは、キャッシュした /index.html を返す（/login・/logout・/data/ は除く）
//!   - 問題データ（/data/questions.json・vocab.json・tests.json）は「まずネット（4秒）、だめならキャッシュ」
//!   - フォント（/fonts/*.woff2）は「まずキャッシュ」
//!   - 前の版のキャッシュ（workbox-precache-*）は消す

use std::fs;
use std::path::Path;

use crate::Fail;

const PRECACHE_EXT: [&str; 8] = [
    "js",
    "wasm",
    "css",
    "html",
    "png",
    "svg",
    "webmanifest",
    "ico",
];

/// 中身の指紋（FNV-1a 64bit）。版の名前に使う
pub fn fnv1a(bytes: &[u8], mut h: u64) -> u64 {
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

pub const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn collect(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), Fail> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            // 問題データはネットから取る（キャッシュは実行時）、フォントは使ったものだけ
            let name = e.file_name();
            if name == "data" || name == "fonts" {
                continue;
            }
            collect(&p, base, out)?;
            continue;
        }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if !PRECACHE_EXT.contains(&ext) || p.file_name().is_some_and(|n| n == "sw.js") {
            continue;
        }
        let rel = p
            .strip_prefix(base)?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/");
        out.push((format!("/{rel}"), fs::read(&p)?));
    }
    Ok(())
}

/// dist（Trunk の作業フォルダー）に sw.js を書く
pub fn write(dist: &Path) -> Result<(), Fail> {
    let mut files = Vec::new();
    collect(dist, dist, &mut files)?;
    let mut h = FNV_OFFSET;
    for (url, bytes) in &files {
        h = fnv1a(url.as_bytes(), h);
        h = fnv1a(bytes, h);
    }
    let version = format!("{h:016x}");
    let list = files
        .iter()
        .map(|(u, _)| serde_json::to_string(u).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(",\n  ");
    let js = TEMPLATE
        .replace("__VERSION__", &version)
        .replace("__FILES__", &list);
    fs::write(dist.join("sw.js"), js)?;
    println!(
        "sw.js: {} 個のファイルを最初にキャッシュします（版 {version}）",
        files.len()
    );
    Ok(())
}

const TEMPLATE: &str = r#"// オフライン用の Service Worker（crates/build/src/sw.rs がビルドのときに作る）
const VERSION = "__VERSION__";
const PRECACHE = "kakitori-precache-" + VERSION;
const FILES = [
  __FILES__
];
const DATA = ["/data/questions.json", "/data/vocab.json", "/data/tests.json"];
const DENY = [/^\/login/, /^\/logout/, /^\/data\//];
const FONT_MAX = 200;

// ページがもう取ったファイルは、変わっていないか確かめるだけにする（no-cache。同じなら中身を取り直さない）
self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(PRECACHE).then((c) =>
      c.addAll(FILES.map((u) => new Request(u, { cache: "no-cache", credentials: "same-origin" }))),
    ),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(
        keys
          .filter(
            (k) =>
              (k.startsWith("kakitori-precache-") && k !== PRECACHE) ||
              k.startsWith("workbox-precache"),
          )
          .map((k) => caches.delete(k)),
      ),
    ),
  );
});

// 新しい版は、画面で利用者が押したときに入れ替える（前の版の画面の合図も同じ）
self.addEventListener("message", (event) => {
  if (event.data && event.data.type === "SKIP_WAITING") self.skipWaiting();
});

async function fromPrecache(request) {
  const cache = await caches.open(PRECACHE);
  return cache.match(request, { ignoreSearch: true });
}

async function networkFirst(request) {
  const cache = await caches.open("questions");
  const network = fetch(request).then((res) => {
    if (res.status === 200) cache.put(request, res.clone());
    return res;
  });
  const timeout = new Promise((resolve) => setTimeout(resolve, 4000));
  try {
    const res = await Promise.race([network, timeout]);
    if (res) return res;
  } catch (e) {
    // ネットにつながらない
  }
  const cached = await cache.match(request);
  return cached || network;
}

async function cacheFirst(request) {
  const cache = await caches.open("fonts");
  const cached = await cache.match(request);
  if (cached) return cached;
  const res = await fetch(request);
  if (res.status === 200) {
    await cache.put(request, res.clone());
    const keys = await cache.keys();
    for (const k of keys.slice(0, Math.max(0, keys.length - FONT_MAX))) await cache.delete(k);
  }
  return res;
}

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET") return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (request.mode === "navigate") {
    if (DENY.some((r) => r.test(url.pathname))) return;
    event.respondWith(
      fromPrecache("/index.html").then((res) => res || fetch(request)),
    );
    return;
  }
  if (DATA.includes(url.pathname)) {
    event.respondWith(networkFirst(request));
    return;
  }
  if (url.pathname.startsWith("/fonts/") && url.pathname.endsWith(".woff2")) {
    event.respondWith(cacheFirst(request));
    return;
  }
  if (FILES.includes(url.pathname)) {
    event.respondWith(fromPrecache(request).then((res) => res || fetch(request)));
  }
});
"#;

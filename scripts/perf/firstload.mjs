// 初回表示の速さを、いくつかの版で交互に測る（遅い回線 1.6Mbps・150ms と CPU 1/4、毎回キャッシュなし）。
// 画面の要素ができた次のフレームまでの時間（ページを開き始めてから）を、版ごとに中央値で出す。
//   node scripts/perf/firstload.mjs 名前=dist [名前=dist …]
// 環境変数: ROUNDS（既定 9）、PAGES（既定 "kanji,top"。kanji は #/kanji、top は #/、en は #/en）
import { createRequire } from "node:module";
// e2e/ の playwright（npm ci したもの）か、どこかに入っている playwright を使う
const require = createRequire(new URL("../../e2e/package.json", import.meta.url));
const { chromium } = require("playwright");
import { serve } from "./serve.mjs";

const PAGES = {
  // 漢字のホーム: 「出題する」のリンクができたとき
  kanji: { hash: "#/kanji", test: "[...document.querySelectorAll('a')].some(a => a.textContent.trim() === '出題する')" },
  // トップ: 漢字へのリンクができたとき
  top: { hash: "#/", test: "!!document.querySelector('a[href=\"#/kanji\"]')" },
  // 英単語のホーム
  en: { hash: "#/en", test: "!!document.querySelector('a[href=\"#/en/list\"]')" },
};

const versions = process.argv.slice(2).map((a, i) => {
  const [name, dir] = a.split("=");
  return { name, dir, port: 18100 + i };
});
const rounds = Number(process.env.ROUNDS ?? 9);
const pages = (process.env.PAGES ?? "kanji,top").split(",");

const servers = await Promise.all(versions.map((v) => serve(v.dir, v.port)));
// 入っている Chromium を使うとき（e2e と同じく PW_CHROMIUM）
const browser = await chromium.launch(
  process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {},
);

async function once(v, p) {
  const ctx = await browser.newContext({ viewport: { width: 390, height: 844 } });
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await cdp.send("Network.enable");
  await cdp.send("Network.setCacheDisabled", { cacheDisabled: true });
  await cdp.send("Network.emulateNetworkConditions", {
    offline: false,
    latency: 150,
    downloadThroughput: (1.6 * 1024 * 1024) / 8,
    uploadThroughput: (750 * 1024) / 8,
  });
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: 4 });
  await page.addInitScript(`(() => {
    const check = () => {
      if (window.__shown !== undefined) return;
      if (${PAGES[p].test}) {
        window.__shown = 0;
        requestAnimationFrame(() => { window.__shown = performance.now(); });
        obs.disconnect();
      }
    };
    const obs = new MutationObserver(check);
    obs.observe(document, { childList: true, subtree: true });
  })()`);
  await page.goto(`http://127.0.0.1:${v.port}/${PAGES[p].hash}`, { waitUntil: "commit" });
  await page.waitForFunction(() => window.__shown > 0, null, { timeout: 60000, polling: 50 });
  const t = await page.evaluate(() => window.__shown);
  await ctx.close();
  return t;
}

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.floor(s.length / 2)];
};

for (const p of pages) {
  const res = Object.fromEntries(versions.map((v) => [v.name, []]));
  for (let r = 0; r < rounds; r++) {
    for (const v of versions) res[v.name].push(await once(v, p));
  }
  for (const v of versions) {
    const xs = res[v.name];
    console.log(`${p}\t${v.name}\t中央値 ${median(xs).toFixed(0)}ms\t(${xs.map((x) => x.toFixed(0)).join(" ")})`);
  }
}
await browser.close();
for (const s of servers) s.close();

// 2つの版で同じ画面を開き、DOM（要素・属性・文字）と画面写真が同じかを比べる。
//   node scripts/perf/domcmp.mjs 前=dist 後=dist [hash …]（既定は #/ と #/kanji）
// 空の文字ノードとコメント（入れかわる場所の目印）は比べない。属性の順番も比べない
import { createRequire } from "node:module";
import { serve } from "./serve.mjs";
const require = createRequire(new URL("../../e2e/package.json", import.meta.url));
const { chromium } = require("playwright");

const [a, b, ...hashes] = process.argv.slice(2);
const vs = [a, b].map((x, i) => ({ name: x.split("=")[0], dir: x.split("=")[1], port: 18200 + i }));
const servers = await Promise.all(vs.map((v) => serve(v.dir, v.port)));
// 入っている Chromium を使うとき（e2e と同じく PW_CHROMIUM）
const browser = await chromium.launch(
  process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {},
);
const sizes = [
  { width: 390, height: 844 },
  { width: 810, height: 1080 },
];

const dump = () => {
  const out = [];
  const walk = (n, d) => {
    if (n.nodeType === 3) {
      if (n.data.trim() !== "") out.push(`${"  ".repeat(d)}"${n.data}"`);
      return;
    }
    if (n.nodeType !== 1) return;
    const attrs = [...n.attributes].map((x) => `${x.name}="${x.value}"`).sort().join(" ");
    out.push(`${"  ".repeat(d)}<${n.localName} ${attrs}>`);
    if (n.localName === "svg") return;
    for (const c of n.childNodes) walk(c, d + 1);
  };
  walk(document.body, 0);
  return out.join("\n");
};

let same = true;
for (const hash of hashes.length ? hashes : ["#/", "#/kanji"]) {
  for (const size of sizes) {
    const got = [];
    for (const v of vs) {
      const ctx = await browser.newContext({ viewport: size, deviceScaleFactor: 1 });
      const page = await ctx.newPage();
      await page.goto(`http://127.0.0.1:${v.port}/${hash}`);
      await page.waitForFunction(() => !document.body.textContent.includes("読み込み中"));
      await page.waitForLoadState("networkidle");
      await page.evaluate(() => document.fonts.ready);
      got.push({ dom: await page.evaluate(dump), png: await page.screenshot({ fullPage: true }) });
      await ctx.close();
    }
    const domSame = got[0].dom === got[1].dom;
    const pngSame = Buffer.compare(got[0].png, got[1].png) === 0;
    same &&= domSame && pngSame;
    console.log(`${hash} ${size.width}x${size.height}: DOM ${domSame ? "同じ" : "違う"}、画面写真 ${pngSame ? "同じ" : "違う"}`);
    if (!domSame) {
      const x = got[0].dom.split("\n"), y = got[1].dom.split("\n");
      for (let i = 0; i < Math.max(x.length, y.length); i++)
        if (x[i] !== y[i]) {
          console.log(`  ${vs[0].name}: ${x[i]}\n  ${vs[1].name}: ${y[i]}`);
          break;
        }
    }
  }
}
await browser.close();
for (const s of servers) s.close();
process.exit(same ? 0 : 1);

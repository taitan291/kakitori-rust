import { expect, test, type Page } from "@playwright/test";

// index.html は、トップ（#/）で開いたときに wasm を待たずにトップの画面を出す。
// その中身が screens/top.rs の作るものと同じか（トップを変えて index.html を直し忘れていないか）を確かめる

/** body の DOM を文字にする（template・script と、空の文字ノードは除く。属性は名前の順） */
function dump(page: Page) {
  return page.evaluate(() => {
    const out: string[] = [];
    const walk = (n: Node, d: number) => {
      if (n.nodeType === Node.TEXT_NODE) {
        const t = (n as Text).data;
        if (t.trim() !== "") out.push(`${"  ".repeat(d)}"${t}"`);
        return;
      }
      if (n.nodeType !== Node.ELEMENT_NODE) return;
      const e = n as Element;
      if (e.localName === "template" || e.localName === "script") return;
      const attrs = [...e.attributes]
        .map((a) => `${a.name}="${a.value}"`)
        .sort()
        .join(" ");
      out.push(`${"  ".repeat(d)}<${e.localName} ${attrs}>`);
      for (const c of e.childNodes) walk(c, d + 1);
    };
    walk(document.body, 0);
    return out.join("\n");
  });
}

test("トップは wasm を待たずに出し、wasm が作るものと同じ", async ({
  page,
}) => {
  await page.route(/\.wasm$/, (r) => r.abort());
  await page.goto("/#/");
  await expect(page.getByRole("link", { name: /漢字/ })).toBeVisible();
  const before = await dump(page);

  await page.unroute(/\.wasm$/);
  await page.reload();
  await page.waitForFunction(() => "wasmBindings" in window);
  await expect(page.locator("template")).toHaveCount(0);
  expect(await dump(page)).toBe(before);
});

test("トップ以外で開いたときは、先に出すトップを出さない", async ({ page }) => {
  await page.route(/\.wasm$/, (r) => r.abort());
  await page.goto("/#/kanji");
  await expect(page.locator("nav")).toHaveCount(0);
  await page.goto("/#/en/list");
  await page.reload();
  await expect(page.locator("nav")).toHaveCount(0);
});

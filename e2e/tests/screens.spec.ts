import { expect, test } from "@playwright/test";
import { drawOn, openVocabSettings } from "./helpers";

/**
 * 画面写真（設計計画書 フェーズ8）。iPad・iPhone の縦横で撮って test-results/screens/ に保存する。
 * 見比べるためのもので、合否は判定しない。
 */
const sizes = {
  "ipad-portrait": { width: 810, height: 1080 },
  "ipad-landscape": { width: 1080, height: 810 },
  "iphone-portrait": { width: 390, height: 844 },
  "iphone-landscape": { width: 844, height: 390 },
};

test.describe("画面写真", () => {
  test.skip(({ isMobile }) => isMobile, "大きさは各テストで指定する");
  // 問題は Math.random で選ぶので、決まった数を返すようにして毎回同じ問題にする（版どうしで見比べられる）
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => {
      let a = 12345;
      Math.random = () => {
        a = (a + 0x6d2b79f5) | 0;
        let t = Math.imul(a ^ (a >>> 15), 1 | a);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
      };
    });
  });

  for (const [name, viewport] of Object.entries(sizes)) {
    test(name, async ({ page }) => {
      await page.setViewportSize(viewport);
      const shot = (screen: string) =>
        page.screenshot({ path: `test-results/screens/${name}-${screen}.png` });
      await page.goto("/#/kanji");
      await shot("home");
      await page.getByRole("link", { name: "出題する" }).click();
      await page.getByRole("button", { name: /第49回/ }).click();
      await page.getByLabel("自由に決める").check();
      await page.getByLabel("問題数").fill("1");
      await shot("setup");
      await page.getByRole("button", { name: "1 問で始める" }).click();
      await drawOn(page);
      await shot("answer");
      await page.getByRole("button", { name: "採点へ進む" }).click();
      await page.getByRole("button", { name: "正解（○）" }).click();
      await shot("grading");
      await page.getByRole("button", { name: "採点を確定" }).click();
      await shot("result");
      await page.goto("/#/stats");
      await shot("stats");
      await page.goto("/#/list");
      await page.getByTestId("kanji-card").first().click();
      await shot("list");
    });
  }

  // 英単語（2026-12-15〜、Leptos をやめる書き直しで前の版と見比べるため）
  for (const [name, viewport] of Object.entries(sizes)) {
    test(`英単語 ${name}`, async ({ page }) => {
      await page.setViewportSize(viewport);
      const shot = (screen: string) =>
        page.screenshot({
          path: `test-results/screens/${name}-en-${screen}.png`,
        });
      await page.goto("/#/en");
      await openVocabSettings(page);
      await page.getByLabel("開始番号").fill("1");
      await page.getByLabel("終了番号").fill("30");
      await expect(page.getByTestId("range-words")).toContainText("30 語");
      await shot("home");

      await page.getByRole("button", { name: /^小テスト（紙面）/ }).click();
      await expect(page.getByTestId("answer-box")).toHaveCount(10);
      await shot("sheet");
      await page.getByLabel("PDF").click();
      await page.getByRole("button", { name: /1問ずつの画面で解く/ }).click();
      await page
        .getByRole("button", { name: "キーボード", exact: true })
        .click();
      await shot("write");
      for (let i = 1; i <= 10; i++) {
        await expect(page.getByTestId("progress")).toHaveText(`${i} / 10`);
        await page.getByLabel(`${i}問目の答え`).fill(i > 6 ? "ちがう" : "zzz");
        await page.getByLabel(`${i}問目の答え`).press("Enter");
      }
      await expect(
        page.getByRole("heading", { name: "自己採点" }),
      ).toBeVisible();
      await shot("grading");
      for (let i = 0; i < 4; i++)
        await page.getByRole("button", { name: "正解（○）" }).click();
      await page.getByRole("button", { name: "採点を確定" }).click();
      await expect(page.getByTestId("score")).toBeVisible();
      await shot("result");

      await page.getByRole("button", { name: "ホーム", exact: true }).click();
      await page.getByRole("button", { name: /^A 空欄（4択）/ }).click();
      await expect(page.getByTestId("progress")).toBeVisible();
      await shot("choice");
      await page.keyboard.press("1");
      await expect(page.getByTestId("feedback")).toBeVisible();
      await shot("feedback");

      await page.goto("/#/en/list");
      await page.getByRole("button", { name: "例文" }).first().click();
      await shot("list");
      await page.goto("/#/en/stats");
      await shot("stats");
    });
  }
});

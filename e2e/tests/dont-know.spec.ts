import { expect, test, type Page } from "@playwright/test";
import { drawOn, selectOnlyRound, openVocabSettings } from "./helpers";

/** 「分からない」（2026-12-08 ユーザー要望）: どの問題でも押すとすぐ正しい答えを見せ、×で記録する */

async function setRange(page: Page, from: number, to: number) {
  await page.goto("/#/en");
  await openVocabSettings(page);
  await page.getByLabel("開始番号").fill(String(from));
  await page.getByLabel("終了番号").fill(String(to));
  await expect(page.getByTestId("range-words")).toContainText(
    `${to - from + 1} 語`,
  );
  await page.getByRole("radio", { name: /^すべて/ }).check();
}

async function startKanji(page: Page, n: number, each = false) {
  await page.goto("/#/setup");
  if (each) await page.getByRole("switch", { name: "1問ずつ採点する" }).click();
  await selectOnlyRound(page, 49);
  await page.getByLabel("自由に決める").check();
  await page.getByLabel("問題数").fill(String(n));
  await page.getByRole("button", { name: `${n} 問で始める` }).click();
  await expect(page.getByTestId("progress")).toHaveText(`1 / ${n}`);
}

test("漢字（まとめて採点）: 押すと答えを見せ、採点では×のまま", async ({
  page,
}) => {
  await startKanji(page, 2);
  await page.getByTestId("dont-know").click();
  await expect(page.getByRole("heading", { name: "答え" })).toBeVisible();
  await expect(page.getByTestId("correct-kanji")).toBeVisible();
  await expect(page.getByTestId("gave-up")).toBeVisible();
  await expect(page.getByRole("button", { name: "正解（○）" })).toHaveCount(0);
  await page.getByRole("button", { name: "次の問題" }).click();

  // 次の問題は書ける
  await expect(page.getByTestId("progress")).toHaveText("2 / 2");
  await drawOn(page);
  await page.getByRole("button", { name: "採点へ進む" }).click();

  // 書いていない問題があるとは聞かない（分からないの問題は答えたことにする）
  await expect(page.getByRole("heading", { name: "自己採点" })).toBeVisible();
  await expect(page.getByTestId("progress")).toHaveText("2 / 2");
  await page.getByRole("button", { name: "正解（○）" }).click();
  await page.getByRole("button", { name: "前へ" }).click();
  await expect(page.getByTestId("gave-up")).toBeVisible();
  await page.keyboard.press("o"); // 付け直せない
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toContainText("/ 2");
  await expect(page.getByTestId("score")).toContainText("1");
});

test("漢字（1問ずつ採点）: 押すと×の答え合わせになり、次へ進める", async ({
  page,
}) => {
  await startKanji(page, 2, true);
  await page.getByTestId("dont-know").click();
  await expect(page.getByRole("heading", { name: "答え合わせ" })).toBeVisible();
  await expect(page.getByTestId("gave-up")).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("progress")).toHaveText("2 / 2");
  await page.getByTestId("dont-know").click();
  await page.getByRole("button", { name: "結果を見る" }).click();
  await expect(page.getByTestId("score")).toContainText("0");
});

test("英単語の4択（テスト・練習）とカード", async ({ page }) => {
  await setRange(page, 1, 1);
  await page.getByRole("button", { name: /^日→英（4択）/ }).click();
  await page.getByTestId("dont-know").click();
  await expect(page.getByTestId("feedback")).toContainText("分からない");
  await expect(page.getByTestId("feedback")).toContainText("apple");
  await expect(page.getByRole("button", { name: /apple/ })).toBeDisabled();
  await page.getByRole("button", { name: "結果を見る" }).click();
  await expect(page.getByTestId("score")).toHaveText(/0\s*\/\s*1/);
  await page.getByRole("button", { name: "ホーム", exact: true }).click();

  await page.getByRole("button", { name: /^A 空欄（4択）/ }).click();
  await page.keyboard.press("0");
  await expect(page.getByTestId("feedback")).toContainText("分からない");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("score")).toHaveText(/0\s*\/\s*1/);
  await page.getByRole("button", { name: "ホーム", exact: true }).click();

  await page.getByRole("button", { name: /^カード。/ }).click();
  await page.getByTestId("dont-know").click();
  await expect(page.getByTestId("feedback")).toContainText("分からない");
  await expect(page.getByText("日本語訳")).toBeVisible(); // 裏を見せる
  await page.getByRole("button", { name: "結果を見る" }).click();
  await expect(page.getByTestId("score")).toHaveText(/0\s*\/\s*1/);
});

test("英単語のテスト（書く）: 押すと答えを見せ、採点では×のまま", async ({
  page,
}) => {
  await setRange(page, 1, 2);
  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  await page.getByTestId("dont-know").click();
  await expect(page.getByTestId("correct-word")).toBeVisible();
  await expect(page.getByTestId("gave-up")).toBeVisible();
  await page.getByRole("button", { name: "次の問題" }).click();
  await drawOn(page);
  await page.getByRole("button", { name: "採点へ進む" }).click();
  await page.getByRole("button", { name: "正解（○）" }).click();
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toHaveText(/1\s*\/\s*2/);
});

test("紙の小テスト: 番号を選ぶと紙面に答えを赤で出し、採点では×のまま", async ({
  page,
}) => {
  await setRange(page, 1, 30);
  await page.getByRole("button", { name: /^小テスト（紙面）/ }).click();
  await expect(page.getByTestId("answer-box")).toHaveCount(10);
  const redTexts = () =>
    page
      .getByTestId("sheet-page")
      .locator('svg text[font-weight="700"][text-anchor="middle"]')
      .count();
  expect(await redTexts()).toBe(0);
  await page.getByTestId("dont-know").click();
  await page.getByRole("button", { name: "1問目を分からないにする" }).click();
  await expect(
    page.getByRole("button", { name: "1問目を分からないにする" }),
  ).toBeDisabled();
  await expect.poll(redTexts).toBe(1);

  await page.getByRole("button", { name: "採点へ進む" }).click();
  // 書いていない問題があると聞かれる（1問目は入らない）
  await expect(page.getByRole("dialog")).not.toContainText("1問目、");
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "採点へ進む" })
    .click();
  // 採点は○×のない最初の問題（2問目）から。1問目は×で決まり
  await expect(page.getByTestId("progress")).toHaveText("2 / 10");
  await page.getByRole("button", { name: "前へ" }).click();
  await expect(page.getByTestId("gave-up")).toBeVisible();
});

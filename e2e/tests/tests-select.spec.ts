import { openVocabSettings } from "./helpers";
import { expect, test } from "@playwright/test";

// 見本（example/）には、漢字・英単語ともにテストが2つある（2026-2-1E = 前期期末、2026-2-2M = 後期中間）

test("漢字: テストにチェックを入れて選ぶ。中間と期末の両方も、1つだけも選べ、次に開いたときも覚えている", async ({
  page,
}) => {
  await page.goto("/#/kanji");
  const tests = page.getByTestId("kanji-tests");
  const midterm = tests.getByRole("checkbox", { name: /後期中間/ });
  const final = tests.getByRole("checkbox", { name: /前期期末/ });
  // はじめは両方（すべてのテスト）
  await expect(midterm).toBeChecked();
  await expect(final).toBeChecked();
  await expect(tests).toContainText("129 問");

  // 期末だけにする
  await midterm.uncheck();
  await expect(tests).toContainText("66 問");

  await page.goto("/#/list");
  await expect(page.getByTestId("test-badge")).toHaveText(
    "2026年 2年 前期期末",
  );
  await expect(page.getByText("66 問").first()).toBeVisible();
  await expect(page.getByText("第52回")).toHaveCount(0);

  await page.reload();
  await page.goto("/#/kanji");
  await expect(midterm).not.toBeChecked();
  await expect(final).toBeChecked();

  // 中間も足すと、両方が出る
  await midterm.check();
  await expect(tests).toContainText("129 問");
  await page.goto("/#/list");
  await expect(page.getByTestId("test-badge")).toHaveCount(0);
  await expect(page.getByTestId("list-test-head")).toHaveText([
    "2026年 2年 前期期末",
    "2026年 2年 後期中間",
  ]);
});

test("漢字: テストのチェックを全部外せる。全部外しているときは先に進めない", async ({
  page,
}) => {
  await page.goto("/#/kanji");
  const tests = page.getByTestId("kanji-tests");
  await tests.getByRole("checkbox", { name: /後期中間/ }).uncheck();
  await tests.getByRole("checkbox", { name: /前期期末/ }).uncheck();
  await expect(page.getByTestId("kanji-tests-none")).toBeVisible();
  await expect(tests).toContainText("0 問");
  for (const name of [/出題する/, /復習する/, /練習する/, "漢字一覧", "統計"]) {
    const link = page.getByRole("link", { name });
    await expect(link).toHaveAttribute("aria-disabled", "true");
    await expect(link).not.toHaveAttribute("href");
  }

  // 直接開いてもホームに戻る。次に開いたときも全部外れたまま
  await page.goto("/#/setup");
  await expect(page).toHaveURL(/#\/kanji$/);
  await page.reload();
  await expect(page.getByTestId("kanji-tests-none")).toBeVisible();

  // 1つ選べば進める
  await tests.getByRole("checkbox", { name: /前期期末/ }).check();
  await expect(page.getByTestId("kanji-tests-none")).toHaveCount(0);
  await page.getByRole("link", { name: /出題する/ }).click();
  await expect(page).toHaveURL(/#\/setup$/);
});

test("漢字: 前の形で保存した1つのテストの選択も読める", async ({ page }) => {
  await page.goto("/#/kanji");
  await page.evaluate(() =>
    localStorage.setItem("kanji-study:kanji-test", "2026-2-2M"),
  );
  await page.reload();
  const tests = page.getByTestId("kanji-tests");
  await expect(tests.getByRole("checkbox", { name: /後期中間/ })).toBeChecked();
  await expect(
    tests.getByRole("checkbox", { name: /前期期末/ }),
  ).not.toBeChecked();
  await expect(tests).toContainText("63 問");
});

test("英単語: テストの範囲で小テストを選んで出題し、テストごとの統計に出る", async ({
  page,
}) => {
  await page.goto("/#/en");
  await openVocabSettings(page);
  await page.getByTestId("vocab-range-mode").selectOption("test");
  // いちばん新しいテスト（後期中間）がすべて選ばれる
  const group = page
    .getByTestId("vocab-test-group")
    .filter({ hasText: "2026年 2年 後期中間" });
  const quizzes = group.getByTestId("vocab-quizzes");
  await expect(quizzes.getByRole("checkbox")).toHaveCount(2);
  await expect(page.getByTestId("range-words")).toContainText("20 語");

  await quizzes.getByLabel(/第2回（12月15日）/).uncheck();
  await expect(page.getByTestId("range-words")).toContainText("10 語");
  await quizzes.getByLabel(/第1回（12月8日）/).uncheck();
  await expect(page.getByRole("alert")).toContainText("小テストを1つ以上");
  await quizzes.getByLabel(/第1回（12月8日）/).check();

  await page.getByRole("radio", { name: /^すべて/ }).check();
  await page.getByRole("button", { name: /^カード。/ }).click();
  for (let i = 0; i < 10; i++) {
    await page.getByRole("button", { name: "めくる" }).first().click();
    await page.getByRole("button", { name: "覚えた →" }).click();
  }
  await expect(page.getByTestId("score")).toHaveText(/10\s*\/\s*10/);

  await page.goto("/#/en/stats");
  // 範囲はホームで選んだ小テスト（第1回だけ）
  await expect(page.getByTestId("stats-known")).toHaveText("10");
  await expect(page.getByTestId("group-row")).toHaveCount(1);
  await page.getByText(/^くわしく/).click();
  const table = page
    .getByTestId("vocab-test-stats")
    .filter({ hasText: "2026年 2年 後期中間" });
  await expect(
    table.getByRole("row", { name: /第1回（12月8日）/ }),
  ).toContainText("10 / 10");
  await expect(
    table.getByRole("row", { name: /第2回（12月15日）/ }),
  ).toContainText("0 / 10");
});

test("英単語の単語一覧: テストを選ぶと小テストの回ごと（日付つき）に分けて並べる", async ({
  page,
}) => {
  await page.goto("/#/en/list");
  await expect(page.getByTestId("list-group")).toHaveCount(0);
  await page.getByTestId("list-view").selectOption("2026-2-2M");
  const groups = page.getByTestId("list-group");
  await expect(groups).toHaveCount(2);
  await expect(groups.nth(0)).toContainText("第1回（12月8日）");
  await expect(groups.nth(0)).toContainText("1〜10（10 語）");
  await expect(groups.nth(1)).toContainText("第2回（12月15日）");
  await expect(page.getByTestId("list-count")).toContainText("20 語");
  await expect(page.getByTestId("word-list").nth(1)).toContainText("11");
});

test("漢字: 出題範囲の回を定期テストごとに区切り、テストの回をまとめて選べる", async ({
  page,
}) => {
  await page.goto("/#/setup");
  const groups = page.getByTestId("round-group");
  await expect(groups).toHaveCount(2);
  // 古いテストから
  await expect(groups.nth(0)).toContainText("2026年 2年 前期期末");
  await expect(groups.nth(1)).toContainText("2026年 2年 後期中間");
  await page.getByRole("checkbox", { name: "すべての回" }).uncheck();
  await groups
    .nth(1)
    .getByRole("checkbox", { name: "2026年 2年 後期中間" })
    .check();
  for (const r of [52, 53, 54])
    await expect(
      groups.nth(1).getByRole("button", { name: new RegExp(`第${r}回`) }),
    ).toHaveAttribute("aria-pressed", "true");
  await expect(
    groups.nth(0).getByRole("button", { name: /第49回/ }),
  ).toHaveAttribute("aria-pressed", "false");

  // 漢字一覧もテストの見出しで区切る
  await page.goto("/#/list");
  await expect(page.getByTestId("list-test-head")).toHaveText([
    "2026年 2年 前期期末",
    "2026年 2年 後期中間",
  ]);
});

test("英単語: 定期テストごとに区切った範囲から、テストをまたいで選べる", async ({
  page,
}) => {
  await page.goto("/#/en");
  await openVocabSettings(page);
  await page.getByTestId("vocab-range-mode").selectOption("test");
  const groups = page.getByTestId("vocab-test-group");
  await expect(groups).toHaveCount(2);
  await expect(page.getByTestId("range-words")).toContainText("20 語");
  // 前期期末（21〜25 と 26・28・30）も足す
  await groups
    .filter({ hasText: "2026年 2年 前期期末" })
    .getByRole("checkbox", { name: "2026年 2年 前期期末" })
    .check();
  await expect(page.getByTestId("range-words")).toContainText("28 語");

  // 単語一覧の「ホームで選んだ範囲」は、テストと小テストの回ごとに分ける
  await page.goto("/#/en/list");
  await expect(page.getByTestId("list-view")).toHaveValue("");
  await expect(page.getByTestId("list-group")).toHaveCount(4);
  await expect(page.getByTestId("list-count")).toContainText("28 語");

  // 番号で指定に戻せる
  await page.goto("/#/en");
  await openVocabSettings(page);
  await page.getByTestId("vocab-range-mode").selectOption("number");
  await expect(page.getByLabel("開始番号")).toBeVisible();
});

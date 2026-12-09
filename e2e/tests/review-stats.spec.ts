import { expect, test } from "@playwright/test";
import { answerOne } from "./helpers";

test("× で復習リストに入り、3回続けて ○ で外れる。統計にも反映される", async ({
  page,
}) => {
  await page.goto("/#/kanji");
  await answerOne(page, false);
  await expect(page.getByTestId("review-count")).toHaveText("1");
  await answerOne(page, true, "review");
  await expect(page.getByTestId("review-count")).toHaveText("1");
  await expect(page.getByTestId("review-remaining")).toHaveText(
    "外れるまで あと3回 0件 ／ あと2回 1件 ／ あと1回 0件",
  );
  await answerOne(page, true, "review");
  await expect(page.getByTestId("review-count")).toHaveText("1");
  await expect(page.getByTestId("review-remaining")).toHaveText(
    "外れるまで あと3回 0件 ／ あと2回 0件 ／ あと1回 1件",
  );
  await answerOne(page, true, "review");
  await expect(page.getByTestId("review-count")).toHaveText("0");

  await page.getByRole("link", { name: "統計" }).click();
  await expect(page.getByTestId("stats-answered")).toHaveText("4");
  await expect(page.getByTestId("stats-rate")).toHaveText("75%");
  // 3回続けて○で復習リストから外れたので「覚えた」
  await expect(page.getByTestId("stats-known")).toHaveText("1");
  await expect(page.getByTestId("stats-review")).toHaveText("0");
  // 2回以上解いて間違えたことがあるので苦手な漢字に出る
  await expect(page.getByTestId("weak-list").getByRole("listitem")).toHaveCount(
    1,
  );
  await page.getByRole("tab", { name: "苦手" }).click();
  await page.getByRole("button", { name: "全部選ぶ" }).click();
  await page.getByRole("button", { name: "選んだ 1 件で出題" }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 1");
});

test("途中の回があるときに復習を始めると、破棄してよいかを聞く", async ({
  page,
}) => {
  await answerOne(page, false); // 復習リストに1件
  await page.goto("/#/setup");
  await page.getByRole("button", { name: /第50回/ }).click();
  await page.getByRole("button", { name: /問で始める/ }).click();
  await page.getByRole("button", { name: "中断" }).click();
  await page.getByRole("button", { name: "あとで再開" }).click();

  await page.getByRole("link", { name: /復習する/ }).click();
  await page.getByRole("button", { name: /で復習を始める/ }).click();
  await expect(page.getByRole("dialog")).toContainText("途中の回があります");
  await page.getByRole("button", { name: "やめる" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("button", { name: /で復習を始める/ }).click();
  await page.getByRole("button", { name: "破棄して始める" }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 1");
});

test("統計の1つずつの一覧を状態・回で絞り込み、並べ替えられる", async ({
  page,
}) => {
  await answerOne(page, false, "setup", 49);
  await answerOne(page, true, "setup", 50);
  await page.getByRole("link", { name: "統計" }).click();
  await page.getByRole("tab", { name: "1つずつ" }).click();
  const rows = page.getByTestId("item-row");
  await expect(rows.first()).toContainText("49-1"); // 問題の順。まだ解いていない問題も並ぶ

  await page.getByLabel("状態で絞り込む").selectOption("復習中");
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText("49-");
  await page.getByLabel("状態で絞り込む").selectOption("覚えた");
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText("50-");
  await expect(page.getByTestId("filter-count")).toHaveText(/^1 \/ \d+ 件$/);
  await page.getByRole("button", { name: "絞り込みを外す" }).click();

  await page.getByLabel("並べ替え").selectOption("正答率の低い順");
  await expect(rows.nth(0)).toContainText("49-");
  await expect(rows.nth(1)).toContainText("50-");

  await page.getByLabel("回で絞り込む").selectOption("第50回");
  await expect(rows.first()).toContainText("50-");
  await expect(rows.filter({ hasText: "49-" })).toHaveCount(0);
});

test("統計のまとめ: 夜ごとと回ごと。回を押すとその回で出題する", async ({
  page,
}) => {
  await answerOne(page, false, "setup", 49);
  await page.getByRole("link", { name: "統計" }).click();
  await expect(page.getByTestId("stats-nights")).toContainText("今日");
  await expect(page.getByTestId("stats-nights")).toContainText("0/1");
  const row = page.getByTestId("group-row").filter({ hasText: "第49回" });
  await expect(row).toContainText(/0\/\d+/);
  await row.click();
  await expect(page.getByTestId("progress")).toHaveText(/^1 \/ \d+$/);
});

test("復習する範囲を回で指定できる", async ({ page }) => {
  await answerOne(page, false, "setup", 49);
  await answerOne(page, false, "setup", 50);
  await page.goto("/#/review");
  await expect(page.getByTestId("range-count")).toHaveText("2");
  await expect(page.getByRole("button", { name: /第51回/ })).toHaveCount(0); // 復習リストにある回だけ
  await page.getByRole("button", { name: /第49回/ }).click(); // 外す
  await expect(page.getByTestId("range-count")).toHaveText("1");
  await page.getByRole("radio", { name: /^すべて/ }).check();
  await page.getByRole("button", { name: "1 問で復習を始める" }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 1");
  await expect(page.getByText("第50回")).toBeVisible();
});

import { expect, test } from "@playwright/test";

test("トップページで漢字と英単語を選べる", async ({ page }) => {
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "書き取りの勉強" }),
  ).toBeVisible();
  await page.getByRole("link", { name: /漢字/ }).click();
  await expect(
    page.getByRole("heading", { name: "漢字", exact: true }),
  ).toBeVisible();
  await expect(page).toHaveURL(/#\/kanji$/);
  await page.goto("/");
  await page.getByRole("link", { name: /英単語/ }).click();
  await expect(page.getByRole("heading", { name: "英単語" })).toBeVisible();
});

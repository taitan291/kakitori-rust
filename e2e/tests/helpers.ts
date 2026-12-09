import { expect, type Page } from "@playwright/test";

/** canvas にペンで横線を1本引く（合成した Pointer Events。端末の種類によらず動く） */
export async function drawOn(page: Page, selector = "canvas") {
  await page
    .locator(selector)
    .first()
    .evaluate((c) => {
      const r = c.getBoundingClientRect();
      const ev = (type: string, x: number) =>
        c.dispatchEvent(
          new PointerEvent(type, {
            pointerId: 9,
            pointerType: "pen",
            clientX: r.left + r.width * x,
            clientY: r.top + r.height * 0.5,
            bubbles: true,
            cancelable: true,
          }),
        );
      ev("pointerdown", 0.2);
      for (let i = 1; i <= 6; i++) ev("pointermove", 0.2 + i * 0.1);
      ev("pointerup", 0.8);
    });
}

/** canvas に描かれた画素の数 */
export async function inkPixels(page: Page, selector = "canvas") {
  return page
    .locator(selector)
    .first()
    .evaluate((c: HTMLCanvasElement) => {
      const d = c.getContext("2d")!.getImageData(0, 0, c.width, c.height).data;
      let n = 0;
      for (let i = 3; i < d.length; i += 4) if (d[i]! > 0) n++;
      return n;
    });
}

/** 1問だけ（出題画面からなら指定の回だけを範囲にして）出題し、○か×で確定する */
export async function answerOne(
  page: Page,
  correct: boolean,
  from: "setup" | "review" = "setup",
  round = 49,
) {
  if (from === "setup") {
    await page.goto("/#/setup");
    await selectOnlyRound(page, round);
    await page.getByLabel("自由に決める").check();
    await page.getByLabel("問題数").fill("1");
    await page.getByRole("button", { name: "1 問で始める" }).click();
  } else {
    await page.goto("/#/review");
    await page.getByLabel("自由に決める").check();
    await page.getByLabel("問題数").fill("1");
    await page.getByRole("button", { name: "1 問で復習を始める" }).click();
  }
  await page.getByRole("button", { name: "採点へ進む" }).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "採点へ進む" })
    .click();
  await page
    .getByRole("button", { name: correct ? "正解（○）" : "不正解（×）" })
    .click();
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toBeVisible();
  await page.getByRole("button", { name: "ホーム", exact: true }).click();
}

/** 出題の設定で、指定の回だけを選ぶ（最初はすべての回が選ばれている） */
export async function selectOnlyRound(page: Page, round: number) {
  const button = page.getByRole("button", {
    name: new RegExp(`第${round}回`),
  });
  await expect(button).toBeVisible(); // 問題データの読み込みを待つ
  const all = page.getByLabel("すべての回");
  await all.check(); // 一部だけ選ばれていても、一度すべてにしてから
  await all.uncheck();
  await button.click();
  await expect(button).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("range-count")).not.toHaveText("0");
}

/** 英単語のホームで、たたんである「範囲」と「出す単語」を開く */
export async function openVocabSettings(page: Page) {
  for (const id of ["vocab-range-box", "vocab-target-box"]) {
    const box = page.getByTestId(id);
    await expect(box).toBeAttached();
    if (!(await box.evaluate((d: HTMLDetailsElement) => d.open)))
      await box.locator("summary").click();
    await expect(box).toHaveAttribute("open", "");
  }
}

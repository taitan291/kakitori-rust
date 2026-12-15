import { expect, test, type Page } from "@playwright/test";
import { drawOn, inkPixels, openVocabSettings } from "./helpers";

/** 英単語のホームで範囲と問題数（すべて）を決める */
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

test("途中の回がないときに出題・採点の画面を直接開くと、英単語のホームを出す", async ({
  page,
}) => {
  for (const r of ["study", "write", "sheet", "grade", "result"]) {
    await page.goto(`/#/en/${r}`);
    await expect(page).toHaveURL(/#\/en$/);
    await expect(page.locator(".vocab-home")).toBeVisible();
  }
});

test("英単語のホームは見本データ（30語）の範囲を出す", async ({ page }) => {
  await page.goto("/#/en");
  await openVocabSettings(page);
  await expect(page.getByText("全 30 語")).toBeVisible();
  await expect(page.getByTestId("range-words")).toContainText("25 語");
  await page.getByLabel("終了番号").fill("31");
  await expect(page.getByRole("alert")).toContainText("1〜30");
});

test("B 和訳（書く）: 横長の4本線の欄に書いて、自己採点して記録する", async ({
  page,
}) => {
  await setRange(page, 1, 2);
  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 2");

  const canvas = page.locator("canvas").first();
  const box = await canvas.boundingBox();
  expect(box!.width).toBeGreaterThan(box!.height * 2); // 横長
  const bg = await canvas.evaluate((c) => getComputedStyle(c).backgroundImage);
  expect(bg.match(/linear-gradient/g)?.length).toBe(4); // 4本線

  await drawOn(page);
  expect(await inkPixels(page)).toBeGreaterThan(0);
  await page.getByRole("button", { name: "次の問題" }).click();
  await drawOn(page);
  await page.getByRole("button", { name: "採点へ進む" }).click();

  await expect(page.getByRole("heading", { name: "自己採点" })).toBeVisible();
  await expect(page.getByTestId("correct-word")).toBeVisible();
  await page.getByRole("button", { name: "正解（○）" }).click();
  await page.getByRole("button", { name: "不正解（×）" }).click();
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toContainText("1");
  await expect(page.getByText("× の単語（1）")).toBeVisible();

  // 復習リストに入る
  await page.getByRole("button", { name: "ホーム", exact: true }).click();
  await expect(page.getByTestId("vocab-review-count")).toHaveText("1");

  // 統計に出る
  await page.getByRole("link", { name: "統計" }).click();
  await expect(page.getByTestId("stats-answered")).toHaveText("2");
  await page.getByText(/^くわしく/).click();
  await expect(
    page.getByRole("cell", { name: "B 和訳（書く）" }),
  ).toBeVisible();
});

test("テストを中断して、あとで再開できる", async ({ page }) => {
  await setRange(page, 3, 3);
  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  // 欄の大きさが決まってから書く
  await expect
    .poll(
      async () =>
        (await page.locator("canvas").first().boundingBox())?.width ?? 0,
    )
    .toBeGreaterThan(100);
  await drawOn(page);
  await page.getByRole("button", { name: "中断" }).click();
  await page.getByRole("button", { name: "あとで再開" }).click();
  // 保存が終わってホームに戻ってから読み込み直す
  await expect(page.getByText("途中のテスト（1 問）")).toBeVisible();
  await page.reload();
  await expect(page.getByText("途中のテスト（1 問）")).toBeVisible();
  await page.getByRole("button", { name: "続きから再開する" }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 1");
  await expect.poll(() => inkPixels(page)).toBeGreaterThan(0);
});

test("途中のテストがあるときに新しく始めると、漢字と同じダイアログで破棄してよいかを聞く", async ({
  page,
}) => {
  await setRange(page, 3, 3);
  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 1");
  await page.getByRole("button", { name: "中断" }).click();
  await page.getByRole("button", { name: "あとで再開" }).click();
  await expect(page.getByText("途中のテスト（1 問）")).toBeVisible();

  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("途中のテストがあります");
  await page.getByRole("button", { name: "やめる" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("途中のテスト（1 問）")).toBeVisible();

  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  await page.getByRole("button", { name: "破棄して始める" }).click();
  await expect(page).toHaveURL(/#\/en\/write$/);
  await expect(page.getByTestId("progress")).toHaveText("1 / 1");
});

test("漢字と英単語のホームに、トップと設定へのリンクがある", async ({
  page,
}) => {
  for (const hash of ["#/kanji", "#/en"]) {
    await page.goto(`/${hash}`);
    await expect(page.getByRole("link", { name: "設定" })).toBeVisible();
    await page.getByRole("link", { name: "トップ" }).click();
    await expect(page).toHaveURL(/#\/$/);
  }
});

test("小テスト形式: 範囲から A 3・B 3・C 4 の10問を作り、1問ずつの画面ではキーボードの答えを自動で採点する", async ({
  page,
}) => {
  await setRange(page, 1, 30);
  await page.getByRole("button", { name: /^小テスト（紙面）/ }).click();
  // 紙面から1問ずつの画面に切り替える
  await expect(page).toHaveURL(/#\/en\/sheet$/);
  await page.getByLabel("PDF").click();
  await page.getByRole("button", { name: /1問ずつの画面で解く/ }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 10");
  await expect(page.getByTestId("test-kind")).toHaveText("A 空欄");
  await expect(page.getByTestId("word-box").locator("li")).toHaveCount(5);

  // すべてキーボードで、わざと違う答えを打つ
  await page.getByRole("button", { name: "キーボード", exact: true }).click();
  for (let i = 1; i <= 10; i++) {
    await expect(page.getByTestId("progress")).toHaveText(`${i} / 10`);
    const kind = i <= 3 ? "A 空欄" : i <= 6 ? "B 和訳" : "C 意味";
    await expect(page.getByTestId("test-kind")).toHaveText(kind);
    if (i > 6) await expect(page.getByTestId("bold-word")).toBeVisible();
    await page.getByLabel(`${i}問目の答え`).fill(i > 6 ? "ちがう" : "zzz");
    await page.getByLabel(`${i}問目の答え`).press("Enter");
  }

  // A・B は自動で×、C は訳と違うので自分で採点する（7問目から）
  await expect(page.getByRole("heading", { name: "自己採点" })).toBeVisible();
  await expect(page.getByTestId("progress")).toHaveText("7 / 10");
  await expect(page.getByRole("button", { name: "1問目（×）" })).toBeVisible();
  await expect(page.getByText("自動では判定できなかった")).toBeVisible();
  for (let i = 0; i < 4; i++)
    await page.getByRole("button", { name: "正解（○）" }).click();
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toHaveText(/4\s*\/\s*10/);

  await page.getByRole("button", { name: "ホーム", exact: true }).click();
  await page.getByRole("link", { name: "統計" }).click();
  await page.getByText(/^くわしく/).click();
  for (const name of ["A 空欄（書く）", "B 和訳（書く）", "C 意味（書く）"])
    await expect(page.getByRole("cell", { name })).toBeVisible();
});

test("C 意味（書く）: 手書きの欄に4本線を引かない", async ({ page }) => {
  await setRange(page, 1, 1);
  await page.getByRole("button", { name: /^C 意味（書く）/ }).click();
  await expect(page.getByTestId("bold-word")).toHaveText("apple");
  const canvas = page.locator("canvas").first();
  await expect
    .poll(async () => (await canvas.boundingBox())?.width ?? 0)
    .toBeGreaterThan(100);
  const bg = await canvas.evaluate((c) => getComputedStyle(c).backgroundImage);
  expect(bg).not.toContain("linear-gradient");
});

test("ホームは小テスト・テスト（4択）・テスト（書く）・練習に分かれ、前のタイピング・穴埋めは出さない", async ({
  page,
}) => {
  await page.goto("/#/en");
  await openVocabSettings(page);
  const section = (name: RegExp) =>
    page
      .locator("section")
      .filter({ has: page.getByRole("heading", { name }) });
  // ボタンは「記号・形・答え方の札」。名前（読み上げ）は「（記号）形（答え方）。説明」
  const names = (name: RegExp) =>
    section(name)
      .getByRole("button")
      .evaluateAll((els) =>
        els.map((e) => e.getAttribute("aria-label")?.split("。")[0]),
      );
  expect(await names(/^小テスト/)).toEqual(["小テスト（紙面）"]);
  expect(await names(/^テスト（4択）/)).toEqual([
    "A 空欄（4択）",
    "B 和訳（4択）",
    "C 意味（4択）",
  ]);
  expect(await names(/^テスト（書く）/)).toEqual([
    "A 空欄（書く）",
    "B 和訳（書く）",
    "C 意味（書く）",
  ]);
  expect(await names(/^練習/)).toEqual([
    "カード",
    "英→日（4択）",
    "日→英（4択）",
  ]);
  // 答え方の札が見える
  await expect(section(/^テスト（4択）/).getByTestId("mode-how")).toHaveText([
    "4択",
    "4択",
    "4択",
  ]);
  await expect(section(/^テスト（書く）/).getByTestId("mode-how")).toHaveText([
    "書く",
    "書く",
    "書く",
  ]);
  await expect(section(/^練習/).getByTestId("mode-how")).toHaveText([
    "覚える",
    "4択",
    "4択",
  ]);
  await expect(page.getByRole("button", { name: /前の形|打つ/ })).toHaveCount(
    0,
  );
});

test("日→英（4択）とカード", async ({ page }) => {
  await setRange(page, 1, 1);
  await page.getByRole("button", { name: /^日→英（4択）/ }).click();
  await page.getByRole("button", { name: /apple/ }).click();
  await expect(page.getByTestId("feedback")).toHaveText("正解！");
  await page.getByRole("button", { name: "結果を見る" }).click();
  await page.getByRole("button", { name: "ホーム", exact: true }).click();

  await page.getByRole("button", { name: /^カード。/ }).click();
  await expect(page.getByTestId("flash-word")).toHaveText("apple");
  await page.getByRole("button", { name: "めくる" }).first().click();
  await page.getByRole("button", { name: "覚えた →" }).click();
  await expect(page.getByTestId("score")).toHaveText(/1\s*\/\s*1/);
});

test("単語一覧: 範囲の単語と、全体からの検索", async ({ page }) => {
  await setRange(page, 1, 5);
  await page.getByRole("link", { name: "単語一覧" }).click();
  await expect(page.getByTestId("list-count")).toHaveText("1〜5（5 語）");
  await page.getByLabel("文字で探す").fill("図書館");
  await expect(page.getByTestId("word-list")).toContainText("library");
});

test("テスト: 1問ずつ手書きとキーボードを切り替えられ、打った問題は自動で○×", async ({
  page,
}) => {
  await setRange(page, 1, 2);
  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 2");

  // 1問目はキーボードで正しく打つ（順番はランダムなので和訳から答えを決める）
  await page.getByRole("button", { name: "キーボード", exact: true }).click();
  const prompt = await page.locator("main, body").first().innerText();
  const answer = prompt.includes("りんご") ? "apple" : "book";
  await page.getByLabel("1問目の答え").fill(answer);
  await page.getByLabel("1問目の答え").press("Enter");

  // 2問目もキーボードで始まる。手書きに戻して書く
  await expect(page.getByTestId("progress")).toHaveText("2 / 2");
  await expect(page.getByLabel("2問目の答え")).toBeVisible();
  await page.getByRole("button", { name: "手書き", exact: true }).click();
  await expect
    .poll(
      async () =>
        (await page.locator("canvas").first().boundingBox())?.width ?? 0,
    )
    .toBeGreaterThan(100);
  await drawOn(page);
  await page.getByRole("button", { name: "採点へ進む" }).click();

  // 手書きの問題から採点する。キーボードの問題はもう○になっている
  await expect(page.getByRole("heading", { name: "自己採点" })).toBeVisible();
  await expect(page.getByTestId("progress")).toHaveText("2 / 2");
  await expect(page.getByRole("button", { name: "1問目（○）" })).toBeVisible();
  await page.getByRole("button", { name: "正解（○）" }).click();
  await page.getByRole("button", { name: "1問目（○）" }).click();
  await expect(page.getByTestId("typed-answer")).toHaveText(answer);
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toHaveText(/2\s*\/\s*2/);

  // 手書きかキーボードかに関係なく、問題の形（B）で記録される
  await page.getByRole("button", { name: "ホーム", exact: true }).click();
  await page.getByRole("link", { name: "統計" }).click();
  await page.getByText(/^くわしく/).click();
  await expect(
    page.getByRole("cell", { name: "B 和訳（書く）" }),
  ).toBeVisible();
  await expect(page.getByRole("cell", { name: /前の形/ })).toHaveCount(0);
});

/** 紙面の答えの場所に、ペンで線を引く（合成した Pointer Events） */
async function drawInBox(page: Page, index: number) {
  const box = page.getByTestId("answer-box").nth(index);
  await box.scrollIntoViewIfNeeded();
  const r = (await box.boundingBox())!;
  await page.getByLabel("紙面の手書き").evaluate(
    (c, r) => {
      const ev = (type: string, x: number) =>
        c.dispatchEvent(
          new PointerEvent(type, {
            pointerId: 7,
            pointerType: "pen",
            clientX: r.x + r.width * x,
            clientY: r.y + r.height * 0.5,
            bubbles: true,
            cancelable: true,
          }),
        );
      ev("pointerdown", 0.2);
      for (let i = 1; i <= 6; i++) ev("pointermove", 0.2 + i * 0.1);
      ev("pointerup", 0.8);
    },
    { x: r.x, y: r.y, width: r.width, height: r.height },
  );
}

test("紙の小テスト: 紙面を拡大して直接書き、PDF を出し、問題ごとに採点して記録する", async ({
  page,
}) => {
  await setRange(page, 1, 30);
  await page.getByRole("button", { name: /^小テスト（紙面）/ }).click();
  await expect(page).toHaveURL(/#\/en\/sheet$/);
  await expect(page.getByTestId("answer-box")).toHaveCount(10);
  await expect(page.getByTestId("sheet-page")).toContainText("COCET 小テスト");

  // 拡大・縮小
  await expect(page.getByTestId("zoom")).toHaveText("100%");
  const before = (await page.getByTestId("sheet-page").boundingBox())!.width;
  await page.getByRole("button", { name: "拡大" }).click();
  await expect(page.getByTestId("zoom")).toHaveText("125%");
  await expect
    .poll(
      async () => (await page.getByTestId("sheet-page").boundingBox())!.width,
    )
    .toBeGreaterThan(before * 1.2);

  // 問題の PDF
  await page.getByLabel("PDF").click();
  const [dl] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "問題をダウンロード" }).click(),
  ]);
  expect(dl.suggestedFilename()).toMatch(/^cocet-quiz-\d{8}-questions\.pdf$/);
  const head = await new Promise<string>((resolve, reject) => {
    void dl.createReadStream().then((st) => {
      let s = "";
      st.on("data", (c: Buffer) => (s += c.toString("latin1")));
      st.on("end", () => resolve(s.slice(0, 8)));
      st.on("error", reject);
    });
  });
  expect(head).toBe("%PDF-1.4");

  // 1問目以外に書く。採点へ進むと1問目が未記入と出る
  for (let i = 1; i < 10; i++) await drawInBox(page, i);
  await page.getByRole("button", { name: "採点へ進む" }).click();
  await expect(page.getByRole("dialog")).toContainText("1問目");
  await page.getByRole("button", { name: "戻って書く" }).click();
  await drawInBox(page, 0);

  // 中断して再開しても、書いたものは残る
  await page.getByRole("button", { name: "中断" }).click();
  await page.getByRole("button", { name: "あとで再開" }).click();
  await expect(page.getByText("途中のテスト（10 問）")).toBeVisible();
  await page.reload();
  await page.getByRole("button", { name: "続きから再開する" }).click();
  await expect(page).toHaveURL(/#\/en\/sheet$/);
  await expect
    .poll(() => inkPixels(page, '[aria-label="紙面の手書き"]'))
    .toBeGreaterThan(0);

  await page.getByRole("button", { name: "採点へ進む" }).click();
  await expect(page.getByRole("heading", { name: "自己採点" })).toBeVisible();
  await expect(page.getByTestId("sheet-crop")).toBeVisible();
  await page.getByRole("button", { name: /紙面全体/ }).click();
  await expect(page.getByTestId("sheet-whole")).toBeVisible();
  await page.getByRole("button", { name: "この問題だけ見る" }).click();
  for (let i = 0; i < 10; i++)
    await page
      .getByRole("button", { name: i < 7 ? "正解（○）" : "不正解（×）" })
      .click();
  await page.getByRole("button", { name: "採点を確定" }).click();
  await expect(page.getByTestId("score")).toHaveText(/7\s*\/\s*10/);
  await expect(page.getByText(/^小テスト（紙面）/)).toBeVisible();
});

test("紙の小テスト: 拡大・縮小はバーとボタンで、真ん中の場所が動かない。ピンチ・Ctrl＋ホイールでは変わらない", async ({
  page,
}) => {
  await setRange(page, 1, 30);
  await page.getByRole("button", { name: /^小テスト（紙面）/ }).click();
  await expect(page.getByTestId("answer-box")).toHaveCount(10);
  const sheetPage = page.getByTestId("sheet-page");
  const scroller = page.getByTestId("sheet-scroller");
  const zoom = page.getByTestId("zoom");
  await expect(zoom).toHaveText("100%");
  const before = (await sheetPage.boundingBox())!;
  const view = (await scroller.boundingBox())!;
  const cx = view.x + view.width / 2;
  const cy = view.y + view.height / 2;
  // 見えている所の真ん中にある紙面の場所（紙の幅を 1 とする割合）
  const at = (r: { x: number; y: number; width: number }) => ({
    x: (cx - r.x) / r.width,
    y: (cy - r.y) / r.width,
  });
  const anchor = at(before);

  // バーを右端へ（500%）、真ん中の場所はそのまま
  const slider = page.getByTestId("zoom-slider");
  await slider.fill("100");
  await expect(zoom).toHaveText("500%");
  await expect
    .poll(async () => (await sheetPage.boundingBox())!.width)
    .toBeCloseTo(before.width * 5, 0);
  const big = at((await sheetPage.boundingBox())!);
  expect(Math.abs(big.x - anchor.x)).toBeLessThan(0.01);
  expect(Math.abs(big.y - anchor.y)).toBeLessThan(0.01);
  await expect(page.getByRole("button", { name: "拡大" })).toBeDisabled();

  // −ボタンは 25% ずつ、「幅に合わせる」で 100% に戻る
  await page.getByRole("button", { name: "縮小" }).click();
  await expect(zoom).toHaveText("475%");
  await page.getByRole("button", { name: "幅に合わせる" }).click();
  await expect(zoom).toHaveText("100%");

  // Ctrl＋ホイール（トラックパッドのピンチ）では変わらず、ページも拡大されない
  await page.mouse.move(cx, cy);
  await page.keyboard.down("Control");
  await page.mouse.wheel(0, -300);
  await page.keyboard.up("Control");
  await page.waitForTimeout(200);
  await expect(zoom).toHaveText("100%");
  expect(
    await page.evaluate(() => window.visualViewport?.scale ?? 1),
  ).toBeCloseTo(1, 5);
});

test("紙の小テスト: 2本指は紙面を動かすだけで、拡大・縮小はしない", async ({
  page,
}) => {
  await setRange(page, 1, 30);
  await page.getByRole("button", { name: /^小テスト（紙面）/ }).click();
  await expect(page.getByTestId("answer-box")).toHaveCount(10);
  const scroller = page.getByTestId("sheet-scroller");
  const ink = page.getByLabel("紙面の手書き");
  await page.getByRole("button", { name: "拡大" }).click();
  await page.getByRole("button", { name: "拡大" }).click();
  await expect(page.getByTestId("zoom")).toHaveText("150%");
  const start = await scroller.evaluate((el) => ({
    x: el.scrollLeft,
    y: el.scrollTop,
  }));
  const view = (await scroller.boundingBox())!;
  const cx = view.x + view.width / 2;
  const cy = view.y + view.height / 2;

  const touch = (type: string, id: number, x: number, y: number) =>
    ink.evaluate(
      (c, a) =>
        c.dispatchEvent(
          new PointerEvent(a.type, {
            pointerId: a.id,
            pointerType: "touch",
            isPrimary: a.id === 1,
            clientX: a.x,
            clientY: a.y,
            bubbles: true,
            cancelable: true,
          }),
        ),
      { type, id, x, y },
    );
  // 2本の指を広げながら、左上へ 60px 動かす
  await touch("pointerdown", 1, cx - 40, cy);
  await touch("pointerdown", 2, cx + 40, cy);
  for (let i = 1; i <= 6; i++) {
    await touch("pointermove", 1, cx - 40 - i * 20, cy - i * 10);
    await touch("pointermove", 2, cx + 40, cy - i * 10);
  }
  await touch("pointerup", 2, cx + 40, cy - 60);
  await touch("pointerup", 1, cx - 160, cy - 60);

  await expect(page.getByTestId("zoom")).toHaveText("150%");
  const end = await scroller.evaluate((el) => ({
    x: el.scrollLeft,
    y: el.scrollTop,
  }));
  // 指の中心は左へ 60px・上へ 60px 動いたので、紙面は右下へスクロールする
  expect(end.x - start.x).toBeCloseTo(60, 0);
  expect(end.y - start.y).toBeCloseTo(60, 0);
  // 2本指では線を書かない
  expect(await inkPixels(page, '[aria-label="紙面の手書き"]')).toBe(0);
});

test("単語一覧: 発音記号と、英単語・例文の読み上げ", async ({ page }) => {
  // 読み上げは音が出ないよう、読んだ文と声の言語だけ記録する
  await page.addInitScript(() => {
    const spoken: { text: string; lang: string }[] = [];
    (window as unknown as { spoken: typeof spoken }).spoken = spoken;
    Object.defineProperty(window, "speechSynthesis", {
      value: {
        getVoices: () => [],
        addEventListener: () => {},
        cancel: () => {},
        speak: (u: SpeechSynthesisUtterance) =>
          spoken.push({ text: u.text, lang: u.lang }),
      },
    });
  });
  await setRange(page, 1, 5);
  await page.getByRole("link", { name: "単語一覧" }).click();
  const apple = page.getByTestId("word-list").locator("li").first();
  await expect(apple.getByTestId("ipa")).toHaveText("/ˈæpəl/");

  await apple.getByRole("button", { name: "英単語を読み上げる" }).click();
  await apple.getByRole("button", { name: "例文" }).click();
  await apple.getByRole("button", { name: "例文を読み上げる" }).click();
  expect(
    await page.evaluate(
      () => (window as unknown as { spoken: unknown }).spoken,
    ),
  ).toEqual([
    { text: "apple", lang: "en-US" },
    { text: "I eat an apple every morning.", lang: "en-US" },
  ]);

  // 英単語を隠すと発音記号も隠れるが、読み上げのボタンは残る
  await page.getByRole("button", { name: "英単語を隠す" }).click();
  await expect(apple.getByTestId("ipa")).toHaveCount(0);
  await expect(
    apple.getByRole("button", { name: "英単語を読み上げる" }),
  ).toBeVisible();
});

test("1問ずつ採点: キーボードの答えは答え合わせで自動で○×が付き、大文字小文字を区別する", async ({
  page,
}) => {
  await setRange(page, 1, 2);
  await page.getByLabel(/書いて答えるテストを1問ずつ採点する/).check();
  await page.getByRole("button", { name: /^B 和訳（書く）/ }).click();
  await expect(page.getByTestId("progress")).toHaveText("1 / 2");

  await page.getByRole("button", { name: "キーボード", exact: true }).click();
  const prompt = await page.locator("main, body").first().innerText();
  const answer = prompt.includes("りんご") ? "apple" : "book";
  // 大文字で始めると×
  await page.getByLabel("1問目の答え").fill(answer.toUpperCase());
  await page.getByLabel("1問目の答え").press("Enter");
  await expect(page.getByRole("heading", { name: "答え合わせ" })).toBeVisible();
  await expect(page.getByTestId("question-answer")).toContainText("問題");
  await expect(page.getByTestId("correct-word")).toHaveText(answer);
  await expect(page.getByRole("button", { name: "1問目（×）" })).toBeVisible();
  // Enter で次の問題へ（入力欄にカーソルが戻る）
  await page.keyboard.press("Enter");

  await expect(page.getByTestId("progress")).toHaveText("2 / 2");
  await expect(page.getByLabel("2問目の答え")).toBeFocused();
  await page.keyboard.type(answer === "apple" ? "book" : "apple");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "2問目（○）" })).toBeVisible();
  // 最後の問題は Enter で結果を見る
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("score")).toHaveText(/1\s*\/\s*2/);
});

test("C 意味（書く）: 例文の中の意味だけが正解。ほかの訳は×で、和訳のその場所を強調する", async ({
  page,
}) => {
  // 4 happy【形】幸せな，うれしい。和訳は「…会えてうれしかった」
  await setRange(page, 4, 4);
  await page.getByLabel(/書いて答えるテストを1問ずつ採点する/).check();
  await page.getByRole("button", { name: /^C 意味（書く）/ }).click();
  await page.getByRole("button", { name: "キーボード", exact: true }).click();
  await page.getByLabel("1問目の答え").fill("幸せ");
  await page.getByLabel("1問目の答え").press("Enter");
  await expect(page.getByRole("heading", { name: "答え合わせ" })).toBeVisible();
  await expect(page.getByTestId("correct-word")).toHaveText("うれしい");
  await expect(page.getByTestId("context-ja")).toHaveText("うれし");
  await expect(page.getByTestId("all-meanings")).toContainText("幸せな");
  await expect(page.getByRole("button", { name: "1問目（×）" })).toBeVisible();
});

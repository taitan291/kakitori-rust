import { readFile } from "node:fs/promises";
import { expect, test } from "@playwright/test";
import { answerOne } from "./helpers";

test.describe("データ管理", () => {
  test.skip(({ isMobile }) => isMobile, "ダウンロードはPCで確認");

  test("書き出し → クリア → 読み込み（統合、2回目は増えない）", async ({
    page,
  }) => {
    // 1問解いて記録を作る
    await answerOne(page, false);

    // 書き出していなくてもホームに警告は出ない
    await expect(page.getByText("まだJSONを書き出していません")).toHaveCount(0);

    await page.getByRole("link", { name: "設定" }).click();
    const [download] = await Promise.all([
      page.waitForEvent("download"),
      page.getByRole("button", { name: "漢字のJSONを書き出す" }).click(),
    ]);
    expect(download.suggestedFilename()).toMatch(
      /^kanji-backup-\d{4}-\d{2}-\d{2}\.json$/,
    );
    const file = await download.path();
    await expect(page.getByTestId("last-export")).toContainText("英単語 まだ");

    // 英単語は別のファイル（漢字の記録は入らない）
    const [vocabDownload] = await Promise.all([
      page.waitForEvent("download"),
      page.getByRole("button", { name: "英単語のJSONを書き出す" }).click(),
    ]);
    expect(vocabDownload.suggestedFilename()).toMatch(
      /^vocab-backup-\d{4}-\d{2}-\d{2}\.json$/,
    );
    const vocabJson = JSON.parse(
      await readFile(await vocabDownload.path(), "utf8"),
    );
    expect(vocabJson.kind).toBe("vocab");
    expect(vocabJson.attempts).toBeUndefined();
    expect(vocabJson.vocab.attempts).toEqual([]);

    // クリア: 「クリア」と入力するまで押せない
    await page.getByRole("button", { name: "統計データをクリア…" }).click();
    // 両方を消すときの「先に書き出す」は、漢字と英単語の2つのファイル
    const names: string[] = [];
    page.on("download", (d) => names.push(d.suggestedFilename()));
    await page.getByRole("button", { name: "先にJSONを書き出す" }).click();
    await expect(
      page.getByText("書き出しました", { exact: true }),
    ).toBeVisible();
    await expect
      .poll(() => names.map((n) => n.split("-")[0]).sort())
      .toEqual(["kanji", "vocab"]);
    const clearBtn = page.getByRole("button", { name: "クリアする" });
    await expect(clearBtn).toBeDisabled();
    await page.getByLabel("確認の入力").fill("クリア");
    await clearBtn.click();
    await expect(page.getByText("解答記録 漢字 0 件")).toBeVisible();

    // 読み込み
    await page.getByRole("button", { name: "JSONを読み込む（統合）" }).click();
    await page.getByLabel("バックアップファイル").setInputFiles(file);
    await expect(page.getByTestId("import-kanji")).toContainText(
      "漢字の解答記録: 追加 1 件",
    );
    await expect(page.getByTestId("import-vocab")).toHaveCount(0);
    await page.getByRole("button", { name: "統合する" }).click();
    await expect(page.getByText("解答記録 漢字 1 件")).toBeVisible();

    // 同じファイルをもう一度: 増えない
    await page.getByRole("button", { name: "JSONを読み込む（統合）" }).click();
    await page.getByLabel("バックアップファイル").setInputFiles(file);
    await expect(page.getByTestId("import-kanji")).toContainText("重複 1 件");
    await expect(page.getByRole("button", { name: "統合する" })).toBeDisabled();
    await page.getByRole("button", { name: "やめる" }).click();

    // 復習リストも統合後の記録から計算される
    await page.goto("/#/kanji");
    await expect(page.getByTestId("review-count")).toHaveText("1");
  });

  test("漢字・英単語・前の一緒のファイルをまとめて読み込める", async ({
    page,
  }) => {
    await page.goto("/#/settings");
    const json = (name: string, data: object) => ({
      name,
      mimeType: "application/json",
      buffer: Buffer.from(JSON.stringify(data)),
    });
    const base = {
      format: "kanji-study-backup",
      schemaVersion: 1,
      exportedAt: "2026-12-03T21:00:00+09:00",
    };
    const kanjiAttempt = {
      id: "k1",
      questionId: "49-1",
      sessionId: "ks1",
      mode: "normal",
      correct: true,
      answeredAt: "2026-12-03T20:00:00+09:00",
    };
    const kanjiSession = {
      id: "ks1",
      startedAt: "2026-12-03T20:00:00+09:00",
      mode: "normal",
      count: 1,
    };
    await page.getByRole("button", { name: "JSONを読み込む（統合）" }).click();
    await page.getByLabel("バックアップファイル").setInputFiles([
      json("kanji-backup.json", {
        ...base,
        kind: "kanji",
        sessions: [kanjiSession],
        attempts: [kanjiAttempt],
      }),
      json("vocab-backup.json", {
        ...base,
        kind: "vocab",
        vocab: { sessions: [], attempts: [] },
      }),
      // 前の一緒のファイル（同じ漢字の記録は重複として数える）
      json("old.json", {
        ...base,
        sessions: [kanjiSession],
        attempts: [kanjiAttempt],
        vocab: { sessions: [], attempts: [] },
      }),
    ]);
    await expect(page.getByTestId("import-files")).toContainText(
      "kanji-backup.json（漢字）",
    );
    await expect(page.getByTestId("import-files")).toContainText(
      "vocab-backup.json（英単語）",
    );
    await expect(page.getByTestId("import-files")).toContainText(
      "old.json（漢字と英単語）",
    );
    await expect(page.getByTestId("import-kanji")).toContainText(
      "追加 1 件 ／ 重複 1 件",
    );
    await expect(page.getByTestId("import-vocab")).toContainText("追加 0 件");
    await page.getByRole("button", { name: "統合する" }).click();
    await expect(page.getByText("解答記録 漢字 1 件")).toBeVisible();
  });

  test("違う形式のファイルは読み込まない", async ({ page }) => {
    await page.goto("/#/settings");
    await page.getByRole("button", { name: "JSONを読み込む（統合）" }).click();
    await page.getByLabel("バックアップファイル").setInputFiles({
      name: "x.json",
      mimeType: "application/json",
      buffer: Buffer.from(
        JSON.stringify({
          format: "kanji-study-backup",
          schemaVersion: 99,
          sessions: [],
          attempts: [],
        }),
      ),
    });
    await expect(page.getByRole("alert")).toContainText(
      "アプリを更新してください",
    );
  });
});

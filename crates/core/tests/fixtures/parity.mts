import { readFileSync, writeFileSync } from "node:fs";
const K = "/home/user/kakitori/src";
const w = await import(`${K}/domain/vocab/words.ts`);
const m = await import(`${K}/domain/vocab/meaning.ts`);
const p = await import(`${K}/domain/vocab/paper.ts`);
const sh = await import(`${K}/domain/vocab/sheet.ts`);
const r = await import(`${K}/domain/random.ts`);
const t = await import(`${K}/domain/tests.ts`);
const ren = await import(`${K}/handwriting/renderer.ts`);
const kl = await import(`${K}/domain/kanji/kanji-list.ts`);

const [vocabPath, out] = process.argv.slice(2);
const words = w.parseWords(JSON.parse(readFileSync(vocabPath, "utf8"))).words;
const perWord = words.map((x: any) => {
  const items = m.meaningItems(x.ja);
  const typedCases = [...items, ...items.map((i: string) => i + "する"), "ちがう答え", ""];
  return {
    n: x.n,
    hits: w.findHits(x.ex, x.form),
    blank: w.blankInfo(x),
    parts: w.sentenceParts(x),
    senses: m.senses(x.ja),
    variants: items.map((i: string) => m.itemVariants(i)),
    stems: items.map((i: string) => m.meaningStem(i)),
    cores: items.map((i: string) => m.coreJa(i)),
    ctx: m.contextMeanings(x),
    label: m.contextLabel(x, " / "),
    ctxHits: m.contextHits(x),
    grades: typedCases.map((c: string) => [c, m.gradeMeaning(x, c)]),
    pos: w.partOfSpeech(x.ja),
    split: w.splitMeaning(x.ja),
    norm: [w.normalizeTyped(` ${x.en}  ’s `), w.normalizeAnswer(x.form)],
    sheetAnswer: ["tchoose", "tmean"].map((k) => sh.sheetAnswerText(x, k)),
    auto: [p.autoGrade(x, "tfill", x.form), p.autoGrade(x, "tfill", x.form.toUpperCase()), p.autoGrade(x, "tmean", items[0] ?? "")],
  };
});
const rng = r.seededRng(42);
const range = words.slice(0, Math.min(25, words.length));
const exam = p.buildPaper("exam", r.shuffle(range, rng).filter((x: any) => w.blankInfo(x)), range, words, rng);
const single = p.buildPaper("tchoose", range.slice(0, 5), range, words, rng);
const choices = range.slice(0, 5).map((x: any) => w.makeChoices(x, "ej", range, words, rng).map((c: any) => c.n));
const byN = new Map(words.map((x: any) => [x.n, x]));
const sheet = sh.layoutSheet({ paper: exam, word: (n: number) => byN.get(n), subtitle: "No.1〜25" }, sh.approxMeasure);
const strokes = [
  [{ x: 0.1, y: 0.1 }, { x: 0.2, y: 0.15 }, { x: 0.3, y: 0.3 }, { x: 0.35, y: 0.5 }, { x: 0.36, y: 0.52 }, { x: 0.5, y: 0.6 }],
  [{ x: 0.5, y: 0.5 }],
  [{ x: 0.5, y: 0.5 }, { x: 0.6, y: 0.5 }],
  [{ x: 0.1, y: 0.1, p: 0.2 }, { x: 0.15, y: 0.12, p: 0.5 }, { x: 0.2, y: 0.2, p: 0.9 }, { x: 0.1, y: 0.25, p: 0.4 }, { x: 0.3, y: 0.3, p: 0.3 }],
  Array.from({ length: 40 }, (_, i) => ({ x: 0.1 + 0.02 * i, y: 0.5 + 0.1 * Math.sin(i / 3) })),
];
const outlines = strokes.flatMap((pts) => [true, false].map((c) => ren.penOutline({ type: "pen", width: 0.016, points: pts }, c)));
const wordLists = ["1-50, 61, 70〜80", "１－３", "5", "a", "3-1", "", "1,2,,3", "10~12、15"].map((s) => [s, t.parseWordList(s)]);
const testIds = ["2026-2-2E", "2026-12-x", "26-2-2E", "2026-2-.a", "2026-2-a/b", "2026-2-前期"].map((s) => [s, t.parseTestId(s)]);
const kata = kl.toKatakana("がっこうゔゖ");
const rngSeq = Array.from({ length: 5 }, () => r.seededRng(7)()).concat((() => { const g = r.seededRng(9); return [g(), g(), g()]; })());
writeFileSync(out, JSON.stringify({ perWord, exam, single, choices, sheet, outlines, wordLists, testIds, kata, rngSeq }));

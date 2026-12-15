//! 英単語の画面で共通の表示（訳・例文・問題文・正しい答え・自分の答え）

use crate::reactive::{Mm, Signal, memo};
use kakitori_core::draft::InputMethod;
use kakitori_core::vocab::meaning::{context_hits, context_label};
use kakitori_core::vocab::modes::{TestKind, mode_info};
use kakitori_core::vocab::paper::expected_answer;
use kakitori_core::vocab::words::{Word, normalize_answer, sentence_parts, split_meaning};

use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::handwriting::{Ink, ink_view};
use crate::state::quiz::{HwQuiz, vocab_quiz};
use crate::state::vocab::words;
use crate::view::{View, dyn_view, el, many, untrack};

/// 今の問題の単語・問題の形・語群（解答と採点の画面で共通）
#[derive(Clone, Copy)]
pub struct CurrentWord {
    pub word: Mm<Option<Word>>,
    pub kind: Mm<TestKind>,
    /// A の語群の単語
    pub choices: Mm<Vec<Word>>,
}

impl CurrentWord {
    pub fn new(quiz: HwQuiz, index: Mm<usize>) -> Self {
        CurrentWord {
            word: memo(move || {
                quiz.question_id(index.get())
                    .and_then(|id| words().get(&id))
            }),
            kind: memo(move || quiz.kind_at_tracked(index.get())),
            choices: memo(move || {
                quiz.choices.with(|c| {
                    c.get(index.get())
                        .map(|ns| ns.iter().filter_map(|n| words().get_n(*n)).collect())
                        .unwrap_or_default()
                })
            }),
        }
    }
}

/// 品詞つきの訳。【名】などを小さな札にして出す
pub fn meaning(ja: &str, class: &str) -> View {
    el("span")
        .class(class)
        .children(
            split_meaning(ja)
                .into_iter()
                .map(|p| match p.pos {
                    Some(pos) => el("span")
                        .class("mx-0.5 inline-block rounded border border-stone-400 px-1 align-[0.1em] text-[0.75em] leading-tight font-bold text-stone-600")
                        .text(&pos)
                        .into(),
                    None => View::from(p.text),
                })
                .collect(),
        )
        .into()
}

/// 例文の出し方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    /// 対象の語を強調
    #[default]
    Mark,
    /// 太字＋下線（小テストの C と同じ）
    Bold,
    /// 空欄
    Blank,
    /// そのまま
    Plain,
}

/// 例文の設定
pub struct Sentence<'a> {
    pub show: Show,
    /// 和訳も出す
    pub with_ja: bool,
    /// 和訳の中の、例文で使われている意味の場所を強調する
    pub mark_ja: bool,
    pub class: &'a str,
}

impl Default for Sentence<'_> {
    fn default() -> Self {
        Sentence {
            show: Show::Mark,
            with_ja: true,
            mark_ja: false,
            class: "",
        }
    }
}

/// 例文
pub fn sentence(word: &Word, o: Sentence) -> View {
    let Sentence {
        show,
        with_ja,
        mark_ja,
        class,
    } = o;
    let parts = sentence_parts(word);
    let ja: Vec<char> = word.exja.chars().collect();
    let hits = if mark_ja {
        context_hits(&word.ja, &word.exja)
    } else {
        vec![]
    };
    let mut ja_parts: Vec<(String, bool)> = Vec::new();
    let mut pos = 0;
    for h in hits {
        if h.start > pos {
            ja_parts.push((ja[pos..h.start].iter().collect(), false));
        }
        ja_parts.push((ja[h.start..h.start + h.length].iter().collect(), true));
        pos = h.start + h.length;
    }
    if pos < ja.len() {
        ja_parts.push((ja[pos..].iter().collect(), false));
    }
    el("div")
        .class(class)
        .child(
            el("p")
                .class("text-lg leading-relaxed break-words")
                .attr("lang", "en")
                .attr("data-testid", "sentence")
                .children(
                    parts
                        .into_iter()
                        .map(|p| {
                            if !p.target || show == Show::Plain {
                                return View::from(p.text);
                            }
                            match show {
                                Show::Mark => el("mark")
                                    .class("rounded bg-amber-200 px-0.5 font-bold text-stone-950")
                                    .text(&p.text)
                                    .into(),
                                Show::Bold => el("strong")
                                    .class("font-black underline decoration-2 underline-offset-4")
                                    .attr("data-testid", "bold-word")
                                    .text(&p.text)
                                    .into(),
                                _ => {
                                    let width =
                                        f64::max(2.4, p.text.encode_utf16().count() as f64 * 0.62);
                                    el("span")
                                        .class("mx-0.5 inline-block border-b-2 border-stone-800 align-baseline")
                                        .style("min-width", &format!("{width}em"))
                                        .attr("aria-label", "空欄")
                                        .text("\u{a0}")
                                        .into()
                                }
                            }
                        })
                        .collect(),
                ),
        )
        .child(with_ja.then(|| {
            el("p")
                .class("mt-1 text-sm leading-relaxed text-stone-600")
                .children(
                    ja_parts
                        .into_iter()
                        .map(|(t, mark)| {
                            if mark {
                                el("mark")
                                    .class("rounded bg-amber-200 px-0.5 font-bold text-stone-950")
                                    .attr("data-testid", "context-ja")
                                    .text(&t)
                                    .into()
                            } else {
                                View::from(t)
                            }
                        })
                        .collect(),
                )
        }))
        .into()
}

/// テストの問題文（仕様書 13.4。参考の小テストと同じ書き方）。
/// A: 英文の空欄＋語群、B: 英文の空欄＋和訳、C: 英文の太字の語。
pub fn test_prompt(word: &Word, kind: TestKind, choices: Vec<Word>, method: InputMethod) -> View {
    let verb = if method == InputMethod::Type {
        "入力"
    } else {
        "記入"
    };
    let instruction = match kind {
        TestKind::Tchoose => format!(
            "空所にあてはまる単語を語群から1つ選び、必要なら適切な形にかえて{verb}しましょう"
        ),
        TestKind::Tfill => format!("日本語に合うように、空所に単語を{verb}しましょう"),
        TestKind::Tmean => format!("太字の単語を日本語にして{verb}しましょう"),
    };
    el("div")
        .class("rounded-2xl bg-white p-4")
        .child(
            el("p")
                .class("text-sm text-stone-600")
                .child(
                    el("span")
                        .class("mr-1 inline-block rounded border border-stone-400 px-1.5 text-xs font-bold text-stone-700")
                        .attr("data-testid", "test-kind")
                        .text(&mode_info(kind.mode()).short),
                )
                .text(&instruction),
        )
        .child(sentence(
            word,
            Sentence {
                show: if kind == TestKind::Tmean {
                    Show::Bold
                } else {
                    Show::Blank
                },
                with_ja: kind == TestKind::Tfill,
                class: "mt-2 text-xl [&_p:first-child]:text-2xl",
                ..Default::default()
            },
        ))
        .child((kind == TestKind::Tchoose && !choices.is_empty()).then(|| {
            el("ul")
                .class("mt-3 flex flex-wrap justify-center gap-x-6 gap-y-1 rounded-lg border-2 border-dotted border-stone-500 px-4 py-2 text-lg font-bold")
                .attr("lang", "en")
                .attr("aria-label", "語群")
                .attr("data-testid", "word-box")
                .children(
                    choices
                        .into_iter()
                        .map(|c| el("li").text(&c.en).into())
                        .collect(),
                )
        }))
        .into()
}

/// 採点の一番上に出す問題と正しい答え（仕様書 13.4。2026-12-08 ユーザー要望「一番上に問題と答え」）。
/// 問題は例文（答えの語を強調）と和訳。答えは A・B が文中の形と原形・意味（A は語群も）、C は訳と英単語。
/// C は例文の中で使われている意味を大きく出し、和訳のその場所も強調する（2026-12-08 ユーザー要望）。
/// まとめて採点する画面と、1問ずつ採点する答え合わせで共通
pub fn correct_answer(word: &Word, kind: TestKind, choices: Vec<Word>) -> View {
    let answer = expected_answer(word, kind);
    let context = if kind == TestKind::Tmean {
        context_label(&word.ja, &word.exja, "，")
    } else {
        None
    };
    let body = match (kind, context) {
        (TestKind::Tmean, Some(ctx)) => many([
            el("p")
                .class("text-3xl font-bold")
                .attr("data-testid", "correct-word")
                .text(&ctx)
                .into(),
            el("p")
                .class("mt-1 text-xs text-stone-500")
                .text("この文での意味だけが正解です。ほかの訳は×")
                .into(),
            el("p")
                .class("mt-1 text-stone-600")
                .attr("data-testid", "all-meanings")
                .child(el("span").class("mr-2").attr("lang", "en").text(&word.en))
                .child(meaning(&word.ja, ""))
                .into(),
        ]),
        (TestKind::Tmean, None) => many([
            el("p")
                .class("text-3xl font-bold")
                .attr("data-testid", "correct-word")
                .child(meaning(&word.ja, ""))
                .into(),
            el("p")
                .class("mt-1 text-lg text-stone-600")
                .attr("lang", "en")
                .text(&word.en)
                .into(),
        ]),
        _ => {
            let base = (normalize_answer(&answer) != normalize_answer(&word.en)).then(|| {
                el("span")
                    .class("mr-3")
                    .attr("lang", "en")
                    .text(&format!("原形 {}", word.en))
            });
            many([
                el("p")
                    .class("text-5xl font-bold break-all")
                    .attr("lang", "en")
                    .attr("data-testid", "correct-word")
                    .text(&answer)
                    .into(),
                el("p")
                    .class("mt-1 text-stone-600")
                    .child(base)
                    .child(meaning(&word.ja, ""))
                    .into(),
                (kind == TestKind::Tchoose && !choices.is_empty())
                    .then(|| {
                        el("p")
                            .class("mt-1 text-sm text-stone-500")
                            .attr("lang", "en")
                            .text(&format!(
                                "語群: {}",
                                choices
                                    .iter()
                                    .map(|c| c.en.as_str())
                                    .collect::<Vec<_>>()
                                    .join(" / ")
                            ))
                    })
                    .into(),
            ])
        }
    };
    el("div")
        .class("rounded-2xl bg-white p-4")
        .attr("data-testid", "question-answer")
        .child(
            el("p")
                .class("text-xs text-stone-500")
                .child(
                    el("span")
                        .class("mr-1 inline-block rounded border border-stone-400 px-1.5 font-bold text-stone-700")
                        .text(&mode_info(kind.mode()).short),
                )
                .text("問題"),
        )
        .child(sentence(
            word,
            Sentence {
                mark_ja: kind == TestKind::Tmean,
                class: "mb-3 border-b border-stone-200 pb-3",
                ..Default::default()
            },
        ))
        .child(el("p").class("text-xs text-stone-500").text("正しい答え"))
        .child(body)
        .into()
}

/// 採点で見せる自分の答え（1問ずつの画面で答えた分。紙面は SheetCrop）。
/// キーボードなら打った答え、手書きなら横長の手書き。width は手書きの表示の幅
pub fn own_answer(index: usize, width: Signal<f64>) -> View {
    let quiz = vocab_quiz();
    let kind = memo(move || quiz.kind_at_tracked(index));
    let graded = memo(move || quiz.grade_at(index));
    let method = memo(move || {
        quiz.methods
            .with(|m| m.get(index).copied().unwrap_or(InputMethod::Ink))
    });
    dyn_view(move || {
        if method.get() == InputMethod::Type {
            untrack(|| {
                many([
                    el("p")
                        .class("text-xs text-stone-500")
                        .dyn_text(move || {
                            if graded.get().is_none() {
                                "自分の答え（キーボード。自動では判定できなかったので、○×を付けてください）"
                            } else {
                                "自分の答え（キーボード。自動で○×を付けました。違っていたら付け直せます）"
                            }
                            .to_string()
                        })
                        .into(),
                    el("p")
                        .class("min-h-16 w-full max-w-3xl rounded-xl border-2 border-stone-300 bg-white px-4 py-2 text-center text-4xl break-all")
                        .dyn_attr("lang", move || {
                            Some(if kind.get() == TestKind::Tmean { "ja" } else { "en" }.to_string())
                        })
                        .attr("data-testid", "typed-answer")
                        .dyn_text(move || {
                            let t = quiz.typed.with(|t| t.get(index).cloned().unwrap_or_default());
                            if t.is_empty() { "（未記入）".to_string() } else { t }
                        })
                        .into(),
                ])
            })
        } else {
            let guide = kind.get() != TestKind::Tmean;
            let width = width.clone();
            untrack(|| {
                many([
                    el("p")
                        .class("text-xs text-stone-500")
                        .text("自分の手書き")
                        .into(),
                    ink_view(Ink {
                        ops: Signal::derive(move || {
                            quiz.inks
                                .with(|v| v.get(index).cloned().unwrap_or_default())
                        }),
                        size: width,
                        label: None,
                        aspect: ENGLISH_ASPECT,
                        guide,
                        plain: false,
                    }),
                ])
            })
        }
    })
}

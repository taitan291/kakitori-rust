//! 英単語の画面で共通の表示（訳・例文・問題文・正しい答え・自分の答え）

use kakitori_core::draft::InputMethod;
use kakitori_core::vocab::meaning::{context_hits, context_label};
use kakitori_core::vocab::modes::{TestKind, mode_info};
use kakitori_core::vocab::paper::expected_answer;
use kakitori_core::vocab::words::{Word, normalize_answer, sentence_parts, split_meaning};
use leptos::prelude::*;

use crate::handwriting::InkView;
use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::state::quiz::{HwQuiz, vocab_quiz};
use crate::state::vocab::words;

/// 今の問題の単語・問題の形・語群（解答と採点の画面で共通）
#[derive(Clone, Copy)]
pub struct CurrentWord {
    pub word: Memo<Option<Word>>,
    pub kind: Memo<TestKind>,
    /// A の語群の単語
    pub choices: Memo<Vec<Word>>,
}

impl CurrentWord {
    pub fn new(quiz: HwQuiz, index: Memo<usize>) -> Self {
        CurrentWord {
            word: Memo::new(move |_| {
                quiz.question_id(index.get())
                    .and_then(|id| words().get(&id))
            }),
            kind: Memo::new(move |_| quiz.kind_at_tracked(index.get())),
            choices: Memo::new(move |_| {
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
#[component]
pub fn Meaning(
    #[prop(into)] ja: String,
    #[prop(default = "")] class: &'static str,
) -> impl IntoView {
    view! {
        <span class=class>
            {split_meaning(&ja)
                .into_iter()
                .map(|p| match p.pos {
                    Some(pos) => {
                        view! {
                            <span class="mx-0.5 inline-block rounded border border-stone-400 px-1 align-[0.1em] text-[0.75em] leading-tight font-bold text-stone-600">
                                {pos}
                            </span>
                        }
                            .into_any()
                    }
                    None => p.text.into_any(),
                })
                .collect_view()}
        </span>
    }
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

/// 例文。with_ja なら和訳も出す。mark_ja なら和訳の中の、例文で使われている意味の場所を強調する
#[component]
pub fn Sentence(
    word: Word,
    #[prop(optional)] show: Show,
    #[prop(default = true)] with_ja: bool,
    #[prop(optional)] mark_ja: bool,
    #[prop(into, optional)] class: String,
) -> impl IntoView {
    let parts = sentence_parts(&word);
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
    view! {
        <div class=class>
            <p class="text-lg leading-relaxed break-words" lang="en" data-testid="sentence">
                {parts
                    .into_iter()
                    .map(|p| {
                        if !p.target || show == Show::Plain {
                            return p.text.into_any();
                        }
                        match show {
                            Show::Mark => view! { <mark class="rounded bg-amber-200 px-0.5 font-bold text-stone-950">{p.text}</mark> }.into_any(),
                            Show::Bold => {
                                view! {
                                    <strong class="font-black underline decoration-2 underline-offset-4" data-testid="bold-word">
                                        {p.text}
                                    </strong>
                                }
                                    .into_any()
                            }
                            _ => {
                                let width = f64::max(2.4, p.text.encode_utf16().count() as f64 * 0.62);
                                view! {
                                    <span
                                        class="mx-0.5 inline-block border-b-2 border-stone-800 align-baseline"
                                        style:min-width=format!("{width}em")
                                        aria-label="空欄"
                                    >
                                        "\u{a0}"
                                    </span>
                                }
                                    .into_any()
                            }
                        }
                    })
                    .collect_view()}
            </p>
            {with_ja
                .then(|| {
                    view! {
                        <p class="mt-1 text-sm leading-relaxed text-stone-600">
                            {ja_parts
                                .into_iter()
                                .map(|(t, mark)| {
                                    if mark {
                                        view! {
                                            <mark class="rounded bg-amber-200 px-0.5 font-bold text-stone-950" data-testid="context-ja">
                                                {t}
                                            </mark>
                                        }
                                            .into_any()
                                    } else {
                                        t.into_any()
                                    }
                                })
                                .collect_view()}
                        </p>
                    }
                })}
        </div>
    }
}

/// テストの問題文（仕様書 13.4。参考の小テストと同じ書き方）。
/// A: 英文の空欄＋語群、B: 英文の空欄＋和訳、C: 英文の太字の語。
#[component]
pub fn TestPrompt(
    word: Word,
    kind: TestKind,
    choices: Vec<Word>,
    method: InputMethod,
) -> impl IntoView {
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
    view! {
        <div class="rounded-2xl bg-white p-4">
            <p class="text-sm text-stone-600">
                <span class="mr-1 inline-block rounded border border-stone-400 px-1.5 text-xs font-bold text-stone-700" data-testid="test-kind">
                    {mode_info(kind.mode()).short}
                </span>
                {instruction}
            </p>
            <Sentence
                word=word
                show=if kind == TestKind::Tmean { Show::Bold } else { Show::Blank }
                with_ja=kind == TestKind::Tfill
                class="mt-2 text-xl [&_p:first-child]:text-2xl"
            />
            {(kind == TestKind::Tchoose && !choices.is_empty())
                .then(|| {
                    view! {
                        <ul
                            class="mt-3 flex flex-wrap justify-center gap-x-6 gap-y-1 rounded-lg border-2 border-dotted border-stone-500 px-4 py-2 text-lg font-bold"
                            lang="en"
                            aria-label="語群"
                            data-testid="word-box"
                        >
                            {choices.into_iter().map(|c| view! { <li>{c.en}</li> }).collect_view()}
                        </ul>
                    }
                })}
        </div>
    }
}

/// 採点の一番上に出す問題と正しい答え（仕様書 13.4。2026-12-08 ユーザー要望「一番上に問題と答え」）。
/// 問題は例文（答えの語を強調）と和訳。答えは A・B が文中の形と原形・意味（A は語群も）、C は訳と英単語。
/// C は例文の中で使われている意味を大きく出し、和訳のその場所も強調する（2026-12-08 ユーザー要望）。
/// まとめて採点する画面と、1問ずつ採点する答え合わせで共通
#[component]
pub fn CorrectAnswer(
    word: Word,
    kind: TestKind,
    #[prop(optional)] choices: Vec<Word>,
) -> impl IntoView {
    let answer = expected_answer(&word, kind);
    let context = if kind == TestKind::Tmean {
        context_label(&word.ja, &word.exja, "，")
    } else {
        None
    };
    let body = match (kind, context) {
        (TestKind::Tmean, Some(ctx)) => view! {
            <p class="text-3xl font-bold" data-testid="correct-word">
                {ctx}
            </p>
            <p class="mt-1 text-xs text-stone-500">"この文での意味だけが正解です。ほかの訳は×"</p>
            <p class="mt-1 text-stone-600" data-testid="all-meanings">
                <span class="mr-2" lang="en">
                    {word.en.clone()}
                </span>
                <Meaning ja=word.ja.clone() />
            </p>
        }
        .into_any(),
        (TestKind::Tmean, None) => view! {
            <p class="text-3xl font-bold" data-testid="correct-word">
                <Meaning ja=word.ja.clone() />
            </p>
            <p class="mt-1 text-lg text-stone-600" lang="en">
                {word.en.clone()}
            </p>
        }
        .into_any(),
        _ => {
            let base = (normalize_answer(&answer) != normalize_answer(&word.en)).then(|| {
                view! {
                    <span class="mr-3" lang="en">
                        {format!("原形 {}", word.en)}
                    </span>
                }
            });
            view! {
                <p class="text-5xl font-bold break-all" lang="en" data-testid="correct-word">
                    {answer.clone()}
                </p>
                <p class="mt-1 text-stone-600">{base} <Meaning ja=word.ja.clone() /></p>
                {(kind == TestKind::Tchoose && !choices.is_empty())
                    .then(|| {
                        view! {
                            <p class="mt-1 text-sm text-stone-500" lang="en">
                                {format!("語群: {}", choices.iter().map(|c| c.en.as_str()).collect::<Vec<_>>().join(" / "))}
                            </p>
                        }
                    })}
            }
            .into_any()
        }
    };
    view! {
        <div class="rounded-2xl bg-white p-4" data-testid="question-answer">
            <p class="text-xs text-stone-500">
                <span class="mr-1 inline-block rounded border border-stone-400 px-1.5 font-bold text-stone-700">
                    {mode_info(kind.mode()).short}
                </span>
                "問題"
            </p>
            <Sentence word=word.clone() mark_ja=kind == TestKind::Tmean class="mb-3 border-b border-stone-200 pb-3" />
            <p class="text-xs text-stone-500">"正しい答え"</p>
            {body}
        </div>
    }
}

/// 採点で見せる自分の答え（1問ずつの画面で答えた分。紙面は SheetCrop）。
/// キーボードなら打った答え、手書きなら横長の手書き。width は手書きの表示の幅
#[component]
pub fn OwnAnswer(index: usize, #[prop(into)] width: Signal<f64>) -> impl IntoView {
    let quiz = vocab_quiz();
    let kind = Memo::new(move |_| quiz.kind_at_tracked(index));
    let graded = Memo::new(move |_| quiz.grade_at(index));
    let method = Memo::new(move |_| {
        quiz.methods
            .with(|m| m.get(index).copied().unwrap_or(InputMethod::Ink))
    });
    move || {
        if method.get() == InputMethod::Type {
            view! {
                <p class="text-xs text-stone-500">
                    {move || {
                        if graded.get().is_none() {
                            "自分の答え（キーボード。自動では判定できなかったので、○×を付けてください）"
                        } else {
                            "自分の答え（キーボード。自動で○×を付けました。違っていたら付け直せます）"
                        }
                    }}
                </p>
                <p
                    class="min-h-16 w-full max-w-3xl rounded-xl border-2 border-stone-300 bg-white px-4 py-2 text-center text-4xl break-all"
                    lang=move || if kind.get() == TestKind::Tmean { "ja" } else { "en" }
                    data-testid="typed-answer"
                >
                    {move || {
                        let t = quiz.typed.with(|t| t.get(index).cloned().unwrap_or_default());
                        if t.is_empty() { "（未記入）".to_string() } else { t }
                    }}
                </p>
            }
            .into_any()
        } else {
            view! {
                <p class="text-xs text-stone-500">"自分の手書き"</p>
                <InkView
                    ops=Signal::derive(move || quiz.inks.with(|v| v.get(index).cloned().unwrap_or_default()))
                    size=width
                    aspect=ENGLISH_ASPECT
                    guide=kind.get() != TestKind::Tmean
                />
            }
            .into_any()
        }
    }
}

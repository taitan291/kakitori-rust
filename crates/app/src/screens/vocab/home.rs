//! 英単語のホーム（仕様書 13.3）: 範囲、出題する単語、問題数、小テスト・テスト（4択）・テスト（書く）・練習のモードを選ぶ

use kakitori_core::format::js_round;
use kakitori_core::settings::VocabTarget;
use kakitori_core::test_index::{
    CocetTest, TestPicks, format_word_list, picks_label, quiz_label, set_test_pick, test_label,
    toggle_quiz_pick,
};
use kakitori_core::vocab::modes::{
    PRACTICE_MODES, QUIZ_MODES, TEST_MODES, TestMode, VocabMode, WRITE_MODES, mode_info,
    needs_sentence,
};
use kakitori_core::vocab::paper::{EXAM_LAYOUT, EXAM_SIZE};
use kakitori_core::vocab::records::{VocabRange, parse_range_input, sanitize_vocab_range};
use kakitori_core::vocab::stats::words_summary;
use kakitori_core::vocab::words::blank_info;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::sheet::{make_sheet, range_subtitle};
use super::start::{candidate_words, make_paper, pick_words};
use crate::components::quiz::CountPicker;
use crate::components::{CARD, Icon, IconName, PendingBanner, ScreenHeader, UpdateBanner, btn};
use crate::state::launcher::launcher;
use crate::state::quiz::vocab_quiz;
use crate::state::router::{Route, go};
use crate::state::settings::{settings, update_settings, update_vocab_settings, vocab_settings};
use crate::state::spawn;
use crate::state::vocab::{study, vocab_history, words};

/// 答え方の札の色
fn how_style(how: &str) -> &'static str {
    match how {
        "4択" => "bg-sky-100 text-sky-900",
        "書く" => "bg-amber-100 text-amber-900",
        "覚える" => "bg-emerald-100 text-emerald-900",
        _ => "bg-stone-200 text-stone-900",
    }
}

fn details_open(e: &leptos::ev::Event) -> Option<bool> {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
        .map(|d| d.open())
}

/// モードの記号（A・B・C かアイコン）
fn mode_mark(m: VocabMode, cls: &'static str) -> impl IntoView {
    let info = mode_info(m);
    view! {
        <span aria-hidden="true" class=format!("flex shrink-0 items-center justify-center rounded-full font-black {cls}")>
            {match info.mark {
                Some(mark) => mark.into_any(),
                None => {
                    let icon = match m {
                        VocabMode::Flash => IconName::Cards,
                        VocabMode::Exam => IconName::Paper,
                        _ => IconName::Translate,
                    };
                    view! { <Icon name=icon class="size-[60%]" /> }.into_any()
                }
            }}
        </span>
    }
}

#[component]
pub fn HomeScreen() -> impl IntoView {
    let w = words();
    let h = vocab_history();
    let vs = vocab_settings();
    let quiz = vocab_quiz();

    let initial = sanitize_vocab_range(
        vs.with_untracked(|s| s.range.clone()),
        w.max.get_untracked(),
    );
    let from_text = RwSignal::new(initial.from.to_string());
    let to_text = RwSignal::new(initial.to.to_string());
    let notice = RwSignal::new(String::new());

    let parsed =
        Memo::new(move |_| parse_range_input(&from_text.get(), &to_text.get(), w.max.get()));
    let range = Memo::new(move |_| parsed.get().unwrap_or_else(|_| initial.clone()));
    // 範囲を定期テスト（小テストの組み合わせ）で決めるとき（仕様書 9.6）。テストをまたいで選べる
    let picks = Memo::new(move |_| {
        if w.tests.with(Vec::is_empty) {
            None
        } else {
            vs.with(|s| s.picks.clone())
        }
    });
    let range_words = Memo::new(move |_| match picks.get() {
        Some(p) => w.in_picks(&p),
        None => {
            let r = range.get();
            w.in_range(r.from, r.to)
        }
    });
    let ok = Memo::new(move |_| {
        if picks.with(Option::is_some) {
            !range_words.with(Vec::is_empty)
        } else {
            parsed.with(Result::is_ok)
        }
    });
    // 記録に残す範囲（テストのときは、選んだ単語の最初から最後まで）
    let session_range = Memo::new(move |_| {
        if picks.with(Option::is_some) {
            range_words.with(|ws| {
                Some(VocabRange {
                    from: ws.first()?.n,
                    to: ws.last()?.n,
                })
            })
        } else {
            parsed.get().ok()
        }
    });
    let summary = Memo::new(move |_| {
        h.attempts
            .with(|a| range_words.with(|ws| words_summary(a, ws)))
    });

    // 範囲の決め方を変える。定期テストにしたときは、いちばん新しいテストをすべて選ぶ
    let choose_mode = move |mode: String| {
        let newest = w
            .tests
            .with_untracked(|t| t.first().map(|t| t.info.id.clone()));
        update_vocab_settings(|s| {
            s.picks = match newest {
                Some(id) if mode == "test" => Some(TestPicks(vec![(id, None)])),
                _ => None,
            }
        });
    };
    let is_quiz_on = move |t: &CocetTest, name: &str| {
        picks.with(|p| match p.as_ref().and_then(|p| p.get(&t.info.id)) {
            None => false,
            Some(None) => true,
            Some(Some(on)) => on.iter().any(|n| n == name),
        })
    };
    let toggle_quiz = move |t: &CocetTest, name: &str| {
        if let Some(p) = picks.get_untracked() {
            let next = toggle_quiz_pick(&p, t, name);
            update_vocab_settings(|s| s.picks = Some(next));
        }
    };
    // そのテストの小テストをまとめて選ぶ・外す
    let set_test = move |t: &CocetTest, on: bool| {
        if let Some(p) = picks.get_untracked() {
            let next = set_test_pick(&p, t, if on { Some(None) } else { None });
            update_vocab_settings(|s| s.picks = Some(next));
        }
    };

    let review_in_range = Memo::new(move |_| {
        h.review
            .with(|r| range_words.with(|ws| ws.iter().filter(|x| r.contains(&x.id())).count()))
    });
    let with_sentence = Memo::new(move |_| {
        range_words.with(|ws| ws.iter().filter(|x| blank_info(x).is_some()).count())
    });
    let target = Memo::new(move |_| vs.with(|s| s.target));
    let target_count = Memo::new(move |_| {
        if target.get() == VocabTarget::Review {
            review_in_range.get()
        } else {
            range_words.with(Vec::len)
        }
    });

    // 正しい範囲になったら保存する（次に開いたときに復元）
    Effect::new(move |_| {
        let Ok(r) = parsed.get() else { return };
        let saved = vs.with_untracked(|s| s.range.clone());
        if saved.as_ref().map(|s| (s.from, s.to)) != Some((r.from, r.to)) {
            update_vocab_settings(|s| s.range = Some(r));
        }
    });

    const SUMMARY_ROW: &str = "flex min-h-14 cursor-pointer list-none items-center gap-3";
    let range_open = RwSignal::new(false);
    let target_open = RwSignal::new(false);
    // 範囲が正しくないときは開いて、どこを直すか見せる
    Effect::new(move |_| {
        if !ok.get() {
            range_open.set(true);
        }
    });
    let range_text = move || {
        let label = match picks.get() {
            Some(p) => w.tests.with(|t| picks_label(t, &p)),
            None => match parsed.get() {
                Ok(r) => format!("{}〜{}", r.from, r.to),
                Err(_) => "—".into(),
            },
        };
        format!("{label}・{}語", range_words.with(Vec::len))
    };
    let target_text = move || {
        let count = vs.with(|s| s.count);
        let tc = target_count.get();
        format!(
            "{}・{}問",
            if target.get() == VocabTarget::Review {
                format!("復習リスト（{}語）", review_in_range.get())
            } else {
                "全部".into()
            },
            if count > 0 { count.min(tc) } else { tc }
        )
    };

    let start = move |mode: VocabMode| {
        notice.set(String::new());
        let Some(r) = session_range.get_untracked() else {
            return;
        };
        if !ok.get_untracked() {
            return;
        }
        let review = target.get_untracked() == VocabTarget::Review;
        let ws = range_words.get_untracked();
        let list = h
            .review
            .with_untracked(|rl| candidate_words(&ws, mode, review.then_some(rl)));
        if list.is_empty() {
            notice.set(
                if review {
                    "この範囲の復習リストに、このモードで出せる単語がありません。"
                } else if needs_sentence(mode) {
                    "この範囲には、文章を使う問題にできる例文がありません。範囲を変えてください。"
                } else {
                    "この範囲には単語がありません。"
                }
                .into(),
            );
            return;
        }
        let count = vs.with_untracked(|s| s.count);
        if let Some(tm) = TestMode::of(mode) {
            let paper = w
                .list
                .with_untracked(|all| make_paper(tm, &list, count, &ws, all));
            let subtitle = match picks.get_untracked() {
                Some(p) => w.tests.with_untracked(|t| picks_label(t, &p)),
                None => range_subtitle(&r),
            };
            spawn(async move {
                let sheet = if tm == TestMode::Exam {
                    Some(make_sheet(&paper, &subtitle).await)
                } else {
                    None
                };
                launcher().launch_vocab(paper, r, review, sheet);
            });
        } else {
            let picked = pick_words(&list, count);
            study().start(mode, picked, r, review);
            go(Route::EnStudy, false);
        }
    };

    let mode_tile = move |m: VocabMode| {
        let info = mode_info(m);
        view! {
            <button
                class="flex min-h-32 flex-col items-center justify-center gap-1.5 rounded-2xl border-2 border-stone-300 bg-white p-2 text-center disabled:opacity-40"
                disabled=move || !ok.get()
                aria-label=format!("{}。{}", info.title, info.description)
                title=info.description
                data-testid="mode-tile"
                on:click=move |_| start(m)
            >
                {mode_mark(m, "size-10 bg-stone-900 text-xl text-white")}
                <span class="text-base leading-tight font-bold sm:text-lg">{info.label}</span>
                <span data-testid="mode-how" class=format!("rounded-full px-2.5 py-0.5 text-sm font-bold {}", how_style(info.how))>
                    {info.how}
                </span>
            </button>
        }
    };

    view! {
        <div class="vocab-home mx-auto max-w-2xl space-y-5 p-4 pt-[max(1rem,env(safe-area-inset-top))] pb-16">
            <ScreenHeader title="英単語" back="#/" back_label="トップ" large=true settings=true />
            <UpdateBanner />
            {move || {
                quiz.pending
                    .with(|p| p.as_ref().map(|p| p.quiz().question_ids.len()))
                    .map(|n| {
                        view! {
                            <PendingBanner
                                text=format!("途中のテスト（{n} 問）があります。")
                                on_resume=move |_| {
                                    quiz.resume_pending();
                                    go(quiz.route(), false);
                                }
                                on_discard=move |_| spawn(async move { quiz.discard_pending().await })
                            />
                        }
                    })
            }}
            // 範囲と出す単語は1行の要約にたたみ、押すと開く（2026-12-08 ユーザー要望「使いにくい」。iPhone で2画面以上あったため）
            <section class=format!("{CARD} divide-y divide-stone-200 py-1")>
                <details
                    data-testid="vocab-range-box"
                    prop:open=move || range_open.get()
                    on:toggle=move |e| {
                        if let Some(o) = details_open(&e) {
                            range_open.set(o);
                        }
                    }
                >
                    <summary class=SUMMARY_ROW>
                        <span class="font-bold">"範囲"</span>
                        <span class="ml-auto min-w-0 truncate text-stone-600" data-testid="range-summary">
                            {range_text}
                        </span>
                        <Icon name=IconName::Next class="chev size-5 text-stone-400" />
                    </summary>
                    <div class="space-y-3 pb-3">
                        {move || {
                            (!w.tests.with(Vec::is_empty))
                                .then(|| {
                                    view! {
                                        <select
                                            class="min-h-12 w-full rounded-lg border border-stone-300 bg-white px-3 text-lg"
                                            aria-label="範囲の決め方"
                                            data-testid="vocab-range-mode"
                                            on:change=move |e| choose_mode(event_target_value(&e))
                                        >
                                            <option value="test" prop:selected=move || picks.with(Option::is_some)>
                                                "テストから選ぶ"
                                            </option>
                                            <option value="number" prop:selected=move || picks.with(Option::is_none)>
                                                "番号で指定"
                                            </option>
                                        </select>
                                    }
                                })
                        }}
                        {move || {
                            if picks.with(Option::is_some) {
                                view! {
                                    <div class="space-y-3" data-testid="vocab-tests">
                                        {move || {
                                            w.tests
                                                .get()
                                                .into_iter()
                                                .map(|t| {
                                                    let t = StoredValue::new(t);
                                                    let total = t.with_value(|t| t.quizzes.len());
                                                    let on_count = Memo::new(move |_| {
                                                        t.with_value(|t| t.quizzes.iter().filter(|q| is_quiz_on(t, &q.name)).count())
                                                    });
                                                    view! {
                                                        <div class="rounded-xl border border-stone-200 p-3" data-testid="vocab-test-group">
                                                            <label class="mb-2 flex min-h-11 w-fit items-center gap-2">
                                                                <input
                                                                    type="checkbox"
                                                                    class="size-5"
                                                                    prop:checked=move || on_count.get() == total
                                                                    prop:indeterminate=move || { on_count.get() > 0 && on_count.get() < total }
                                                                    on:change=move |e| t.with_value(|t| set_test(t, event_target_checked(&e)))
                                                                />
                                                                <span class="font-bold">{t.with_value(|t| test_label(&t.info))}</span>
                                                            </label>
                                                            <div class="flex flex-wrap gap-2" data-testid="vocab-quizzes">
                                                                {t
                                                                    .with_value(|t| t.quizzes.clone())
                                                                    .into_iter()
                                                                    .map(|q| {
                                                                        let name = StoredValue::new(q.name.clone());
                                                                        view! {
                                                                            <label class="flex min-h-11 items-center gap-2 rounded-lg border border-stone-300 px-3">
                                                                                <input
                                                                                    type="checkbox"
                                                                                    class="size-5"
                                                                                    prop:checked=move || t.with_value(|t| name.with_value(|n| is_quiz_on(t, n)))
                                                                                    on:change=move |_| t.with_value(|t| name.with_value(|n| toggle_quiz(t, n)))
                                                                                />
                                                                                <span>
                                                                                    {quiz_label(&q.name, q.date.as_deref())}
                                                                                    <span class="ml-1 text-sm text-stone-500">
                                                                                        {format_word_list(&q.words)}
                                                                                    </span>
                                                                                </span>
                                                                            </label>
                                                                        }
                                                                    })
                                                                    .collect_view()}
                                                            </div>
                                                        </div>
                                                    }
                                                })
                                                .collect_view()
                                        }}
                                    </div>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div class="flex flex-wrap items-end gap-3">
                                        <label class="flex flex-col text-sm text-stone-600">
                                            "開始"
                                            <input
                                                prop:value=move || from_text.get()
                                                on:input=move |e| from_text.set(event_target_value(&e))
                                                inputmode="numeric"
                                                autocomplete="off"
                                                aria-label="開始番号"
                                                aria-invalid=move || parsed.with(Result::is_err).to_string()
                                                class="min-h-12 w-28 rounded-lg border border-stone-300 px-3 text-xl text-stone-900"
                                            />
                                        </label>
                                        <span class="pb-3 text-xl">"〜"</span>
                                        <label class="flex flex-col text-sm text-stone-600">
                                            "終了"
                                            <input
                                                prop:value=move || to_text.get()
                                                on:input=move |e| to_text.set(event_target_value(&e))
                                                inputmode="numeric"
                                                autocomplete="off"
                                                aria-label="終了番号"
                                                aria-invalid=move || parsed.with(Result::is_err).to_string()
                                                class="min-h-12 w-28 rounded-lg border border-stone-300 px-3 text-xl text-stone-900"
                                            />
                                        </label>
                                        <span class="pb-3 text-sm text-stone-500">{move || format!("全 {} 語", w.max.get())}</span>
                                    </div>
                                }
                                    .into_any()
                            }
                        }}
                        {move || {
                            if ok.get() {
                                let s = summary.get();
                                view! {
                                    <p data-testid="range-words">
                                        <strong>{range_words.with(Vec::len)}</strong>
                                        " 語"
                                        {(s.words > 0)
                                            .then(|| {
                                                view! {
                                                    <span class="text-sm text-stone-600">
                                                        {format!(
                                                            "・これまでに {} 語に挑戦・正答率 {}%",
                                                            s.words,
                                                            js_round(s.tally.rate * 100.0),
                                                        )}
                                                    </span>
                                                }
                                            })}
                                    </p>
                                }
                                    .into_any()
                            } else {
                                let msg = if picks.with(Option::is_some) || parsed.with(Result::is_ok) {
                                    "小テストを1つ以上選んでください".to_string()
                                } else {
                                    parsed.get().err().unwrap_or_default()
                                };
                                view! {
                                    <p class="text-red-700" role="alert">
                                        {msg}
                                    </p>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                </details>
                <details
                    data-testid="vocab-target-box"
                    prop:open=move || target_open.get()
                    on:toggle=move |e| {
                        if let Some(o) = details_open(&e) {
                            target_open.set(o);
                        }
                    }
                >
                    <summary class=SUMMARY_ROW>
                        <span class="font-bold">"出す単語"</span>
                        <span class="ml-auto min-w-0 truncate text-stone-600" data-testid="target-summary">
                            {target_text}
                        </span>
                        <Icon name=IconName::Next class="chev size-5 text-stone-400" />
                    </summary>
                    <div class="space-y-3 pb-3">
                        <div class="flex flex-wrap gap-x-5 gap-y-1">
                            <label class="flex min-h-11 items-center gap-2">
                                <input
                                    type="radio"
                                    class="size-5"
                                    prop:checked=move || target.get() == VocabTarget::All
                                    on:change=move |_| update_vocab_settings(|s| s.target = VocabTarget::All)
                                />
                                "範囲のすべて"
                            </label>
                            <label class="flex min-h-11 items-center gap-2">
                                <input
                                    type="radio"
                                    class="size-5"
                                    prop:checked=move || target.get() == VocabTarget::Review
                                    on:change=move |_| update_vocab_settings(|s| s.target = VocabTarget::Review)
                                />
                                "範囲の復習リスト"
                                <span class="text-sm text-stone-500">
                                    "（" <span data-testid="vocab-review-count">{move || review_in_range.get()}</span> "語）"
                                </span>
                            </label>
                        </div>
                        <h3 class="font-bold">"問題数"</h3>
                        <CountPicker
                            value=Signal::derive(move || vs.with(|s| s.count))
                            max=target_count
                            on_change=move |n: usize| {
                                if n != vs.with_untracked(|s| s.count) {
                                    update_vocab_settings(|s| s.count = n);
                                }
                            }
                        />
                        <label class="flex min-h-11 items-center gap-3">
                            <input
                                type="checkbox"
                                class="size-5"
                                prop:checked=move || settings().with(|s| s.grade_each)
                                on:change=move |e| {
                                    let on = event_target_checked(&e);
                                    update_settings(|s| s.grade_each = on);
                                }
                            />
                            <span>
                                "書いて答えるテストを1問ずつ採点する"
                                <span class="block text-sm text-stone-500">"答えるたびにその場で答え合わせ。紙面の小テストは最後にまとめて採点"</span>
                            </span>
                        </label>
                        {move || {
                            (with_sentence.get() < range_words.with(Vec::len))
                                .then(|| {
                                    view! {
                                        <p class="text-sm text-stone-500">
                                            {format!(
                                                "小テスト・テストと、例文を使う練習は、例文に該当の語がある {} 語が対象です。",
                                                with_sentence.get(),
                                            )}
                                        </p>
                                    }
                                })
                        }}
                    </div>
                </details>
            </section>
            {move || {
                (!notice.with(String::is_empty))
                    .then(|| {
                        view! {
                            <p class="text-red-700" role="alert">
                                {notice.get()}
                            </p>
                        }
                    })
            }}
            // モードのボタン: 記号（A・B・C かアイコン）・形・答え方の札を分けて大きく出す（2026-12-03 ユーザー要望「ひと目でわかるように」）
            <section class="space-y-2" aria-labelledby="vocab-quiz-heading">
                <h2 id="vocab-quiz-heading" class="text-lg font-bold">
                    "小テスト"
                </h2>
                {QUIZ_MODES
                    .iter()
                    .map(|&m| {
                        let info = mode_info(m);
                        view! {
                            <button
                                class="flex w-full items-center gap-4 rounded-2xl border-2 border-stone-900 bg-stone-900 p-4 text-left text-white disabled:opacity-40"
                                disabled=move || !ok.get()
                                aria-label=format!("{}。{}", info.title, info.description)
                                title=info.description
                                data-testid="mode-tile"
                                on:click=move |_| start(m)
                            >
                                {mode_mark(m, "size-12 bg-white text-stone-900")}
                                <span class="min-w-0 flex-1">
                                    <span class="block text-xl font-bold">{info.label}</span>
                                    <span class="block text-sm text-stone-300">
                                        {format!(
                                            "{EXAM_SIZE} 問（A {}・B {}・C {}）",
                                            EXAM_LAYOUT[0],
                                            EXAM_LAYOUT[1],
                                            EXAM_LAYOUT[2],
                                        )}
                                    </span>
                                </span>
                                <span class="rounded-full bg-white px-2.5 py-0.5 text-sm font-bold text-stone-900">{info.how}</span>
                            </button>
                        }
                    })
                    .collect_view()}
            </section>
            <section class="space-y-2" aria-labelledby="vocab-test-heading">
                <h2 id="vocab-test-heading" class="text-lg font-bold">
                    "テスト（4択）"
                </h2>
                <div class="grid grid-cols-3 gap-2">{TEST_MODES.iter().map(|&m| mode_tile(m)).collect_view()}</div>
            </section>
            <section class="space-y-2" aria-labelledby="vocab-write-heading">
                <h2 id="vocab-write-heading" class="text-lg font-bold">
                    "テスト（書く）"
                </h2>
                <div class="grid grid-cols-3 gap-2">{WRITE_MODES.iter().map(|&m| mode_tile(m)).collect_view()}</div>
            </section>
            <section class="space-y-2" aria-labelledby="vocab-practice-heading">
                <h2 id="vocab-practice-heading" class="text-lg font-bold">
                    "練習"
                </h2>
                <div class="grid grid-cols-3 gap-2">{PRACTICE_MODES.iter().map(|&m| mode_tile(m)).collect_view()}</div>
            </section>
            <p class="text-sm text-stone-500" data-testid="mode-legend">
                "A 空欄＝英文の空欄に入る語、B 和訳＝和訳を見て空欄に入る語、C 意味＝太字の語の意味。4択はその場で答え合わせ、書くは手書きかキーボードで答えて最後に採点（1問ずつ採点にもできます）。"
            </p>
            // 一覧・統計は漢字のホームと同じ2列の大きいボタン
            <div class="grid grid-cols-2 gap-3">
                <a href="#/en/list" class=format!("{} min-h-14", btn::SECONDARY)>
                    "単語一覧"
                </a>
                <a href="#/en/stats" class=format!("{} min-h-14", btn::SECONDARY)>
                    "統計"
                </a>
            </div>
        </div>
    }
}

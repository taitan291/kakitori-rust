//! 英単語のホーム（仕様書 13.3）: 範囲、出題する単語、問題数、小テスト・テスト（4択）・テスト（書く）・練習のモードを選ぶ

use crate::reactive::{Callback, Rw, Signal, StoredValue, effect, memo};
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
use wasm_bindgen::JsCast;

use super::sheet::{make_sheet, range_subtitle};
use super::start::{candidate_words, make_paper, pick_words};
use crate::components::quiz::count_picker;
use crate::components::{
    CARD, Header, IconName, btn, icon, pending_banner, screen_header, update_banner,
};
use crate::state::launcher::launcher;
use crate::state::quiz::vocab_quiz;
use crate::state::router::{Route, go};
use crate::state::settings::{settings, update_settings, update_vocab_settings, vocab_settings};
use crate::state::spawn;
use crate::state::vocab::{study, vocab_history, words};
use crate::view::{
    View, dyn_view, el, event_target_checked, event_target_value, many, show_else, untrack,
};

/// 答え方の札の色
fn how_style(how: &str) -> &'static str {
    match how {
        "4択" => "bg-sky-100 text-sky-900",
        "書く" => "bg-amber-100 text-amber-900",
        "覚える" => "bg-emerald-100 text-emerald-900",
        _ => "bg-stone-200 text-stone-900",
    }
}

fn details_open(e: &web_sys::Event) -> Option<bool> {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
        .map(|d| d.open())
}

/// モードの記号（A・B・C かアイコン）
fn mode_mark(m: VocabMode, cls: &'static str) -> View {
    let info = mode_info(m);
    el("span")
        .attr("aria-hidden", "true")
        .class(&format!(
            "flex shrink-0 items-center justify-center rounded-full font-black {cls}"
        ))
        .child(match info.mark {
            Some(mark) => View::from(mark),
            None => {
                let name = match m {
                    VocabMode::Flash => IconName::Cards,
                    VocabMode::Exam => IconName::Paper,
                    _ => IconName::Translate,
                };
                icon(name, "size-[60%]").into()
            }
        })
        .into()
}

pub fn home_screen() -> View {
    let w = words();
    let h = vocab_history();
    let vs = vocab_settings();
    let quiz = vocab_quiz();

    let initial = sanitize_vocab_range(vs.with_untracked(|s| s.range), w.max.get_untracked());
    let from_text = Rw::new(initial.from.to_string());
    let to_text = Rw::new(initial.to.to_string());
    let notice = Rw::new(String::new());

    let parsed = memo(move || parse_range_input(&from_text.get(), &to_text.get(), w.max.get()));
    let range = memo(move || parsed.get().unwrap_or(initial));
    // 範囲を定期テスト（小テストの組み合わせ）で決めるとき（仕様書 9.6）。テストをまたいで選べる
    let picks = memo(move || {
        if w.tests.with(Vec::is_empty) {
            None
        } else {
            vs.with(|s| s.picks.clone())
        }
    });
    let range_words = memo(move || match picks.get() {
        Some(p) => w.in_picks(&p),
        None => {
            let r = range.get();
            w.in_range(r.from, r.to)
        }
    });
    let ok = memo(move || {
        if picks.with(Option::is_some) {
            !range_words.with(Vec::is_empty)
        } else {
            parsed.with(Result::is_ok)
        }
    });
    // 記録に残す範囲（テストのときは、選んだ単語の最初から最後まで）
    let session_range = memo(move || {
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
    let summary = memo(move || {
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

    let review_in_range = memo(move || {
        h.review
            .with(|r| range_words.with(|ws| ws.iter().filter(|x| r.contains(&x.id())).count()))
    });
    let with_sentence =
        memo(move || range_words.with(|ws| ws.iter().filter(|x| blank_info(x).is_some()).count()));
    let target = memo(move || vs.with(|s| s.target));
    let target_count = memo(move || {
        if target.get() == VocabTarget::Review {
            review_in_range.get()
        } else {
            range_words.with(Vec::len)
        }
    });

    // 正しい範囲になったら保存する（次に開いたときに復元）
    effect(move || {
        let Ok(r) = parsed.get() else { return };
        let saved = vs.with_untracked(|s| s.range);
        if saved.as_ref().map(|s| (s.from, s.to)) != Some((r.from, r.to)) {
            update_vocab_settings(|s| s.range = Some(r));
        }
    });

    const SUMMARY_ROW: &str = "flex min-h-14 cursor-pointer list-none items-center gap-3";
    let range_open = Rw::new(false);
    let target_open = Rw::new(false);
    // 範囲が正しくないときは開いて、どこを直すか見せる
    effect(move || {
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

    let mode_tile = move |m: VocabMode| -> View {
        let info = mode_info(m);
        el("button")
            .class("flex min-h-32 flex-col items-center justify-center gap-1.5 rounded-2xl border-2 border-stone-300 bg-white p-2 text-center disabled:opacity-40")
            .dyn_bool_attr("disabled", move || !ok.get())
            .attr("aria-label", &format!("{}。{}", info.title, info.description))
            .attr("title", info.description)
            .attr("data-testid", "mode-tile")
            .on("click", move |_| start(m))
            .child(mode_mark(m, "size-10 bg-stone-900 text-xl text-white"))
            .child(
                el("span")
                    .class("text-base leading-tight font-bold sm:text-lg")
                    .text(info.label),
            )
            .child(
                el("span")
                    .attr("data-testid", "mode-how")
                    .class(&format!(
                        "rounded-full px-2.5 py-0.5 text-sm font-bold {}",
                        how_style(info.how)
                    ))
                    .text(info.how),
            )
            .into()
    };

    let number_input = move |text: Rw<String>, label: &str| {
        el("input")
            .dyn_prop_str("value", move || text.get())
            .on("input", move |e| text.set(event_target_value(&e)))
            .attr("inputmode", "numeric")
            .attr("autocomplete", "off")
            .attr("aria-label", label)
            .dyn_attr("aria-invalid", move || {
                Some(parsed.with(Result::is_err).to_string())
            })
            .class("min-h-12 w-28 rounded-lg border border-stone-300 px-3 text-xl text-stone-900")
    };

    let tests_view = move || -> View {
        el("div")
            .class("space-y-3")
            .attr("data-testid", "vocab-tests")
            .dyn_view(move || {
                let ts = w.tests.get();
                untrack(|| {
                    many(ts.into_iter().map(|t| {
                        let t = StoredValue::new(t);
                        let total = t.with_value(|t| t.quizzes.len());
                        let on_count = memo(move || {
                            t.with_value(|t| {
                                t.quizzes
                                    .iter()
                                    .filter(|q| is_quiz_on(t, &q.name))
                                    .count()
                            })
                        });
                        el("div")
                            .class("rounded-xl border border-stone-200 p-3")
                            .attr("data-testid", "vocab-test-group")
                            .child(
                                el("label")
                                    .class("mb-2 flex min-h-11 w-fit items-center gap-2")
                                    .child(
                                        el("input")
                                            .attr("type", "checkbox")
                                            .class("size-5")
                                            .dyn_prop_bool("checked", move || on_count.get() == total)
                                            .dyn_prop_bool("indeterminate", move || {
                                                on_count.get() > 0 && on_count.get() < total
                                            })
                                            .on("change", move |e| {
                                                t.with_value(|t| set_test(t, event_target_checked(&e)))
                                            }),
                                    )
                                    .child(
                                        el("span")
                                            .class("font-bold")
                                            .text(&t.with_value(|t| test_label(&t.info))),
                                    ),
                            )
                            .child(
                                el("div")
                                    .class("flex flex-wrap gap-2")
                                    .attr("data-testid", "vocab-quizzes")
                                    .children(
                                        t.with_value(|t| t.quizzes.clone())
                                            .into_iter()
                                            .map(|q| {
                                                let name = StoredValue::new(q.name.clone());
                                                el("label")
                                                    .class("flex min-h-11 items-center gap-2 rounded-lg border border-stone-300 px-3")
                                                    .child(
                                                        el("input")
                                                            .attr("type", "checkbox")
                                                            .class("size-5")
                                                            .dyn_prop_bool("checked", move || {
                                                                t.with_value(|t| {
                                                                    name.with_value(|n| is_quiz_on(t, n))
                                                                })
                                                            })
                                                            .on("change", move |_| {
                                                                t.with_value(|t| {
                                                                    name.with_value(|n| toggle_quiz(t, n))
                                                                })
                                                            }),
                                                    )
                                                    .child(
                                                        el("span")
                                                            .text(&quiz_label(&q.name, q.date.as_deref()))
                                                            .child(
                                                                el("span")
                                                                    .class("ml-1 text-sm text-stone-500")
                                                                    .text(&format_word_list(&q.words)),
                                                            ),
                                                    )
                                                    .into()
                                            })
                                            .collect(),
                                    ),
                            )
                            .into()
                    }))
                })
            })
            .into()
    };

    let numbers_view = move || -> View {
        el("div")
            .class("flex flex-wrap items-end gap-3")
            .child(
                el("label")
                    .class("flex flex-col text-sm text-stone-600")
                    .text("開始")
                    .child(number_input(from_text, "開始番号")),
            )
            .child(el("span").class("pb-3 text-xl").text("〜"))
            .child(
                el("label")
                    .class("flex flex-col text-sm text-stone-600")
                    .text("終了")
                    .child(number_input(to_text, "終了番号")),
            )
            .child(
                el("span")
                    .class("pb-3 text-sm text-stone-500")
                    .dyn_text(move || format!("全 {} 語", w.max.get())),
            )
            .into()
    };

    let summary_row = move |title: &str, testid: &str, text: Box<dyn Fn() -> String>| {
        el("summary")
            .class(SUMMARY_ROW)
            .child(el("span").class("font-bold").text(title))
            .child(
                el("span")
                    .class("ml-auto min-w-0 truncate text-stone-600")
                    .attr("data-testid", testid)
                    .dyn_text(text),
            )
            .child(icon(IconName::Next, "chev size-5 text-stone-400"))
    };

    let range_box = el("details")
        .attr("data-testid", "vocab-range-box")
        .dyn_prop_bool("open", move || range_open.get())
        .on("toggle", move |e| {
            if let Some(o) = details_open(&e) {
                range_open.set(o);
            }
        })
        .child(summary_row("範囲", "range-summary", Box::new(range_text)))
        .child(
            el("div")
                .class("space-y-3 pb-3")
                .child(show_else(
                    move || !w.tests.with(Vec::is_empty),
                    move || {
                        el("select")
                            .class("min-h-12 w-full rounded-lg border border-stone-300 bg-white px-3 text-lg")
                            .attr("aria-label", "範囲の決め方")
                            .attr("data-testid", "vocab-range-mode")
                            .on("change", move |e| choose_mode(event_target_value(&e)))
                            .child(
                                el("option")
                                    .attr("value", "test")
                                    .dyn_prop_bool("selected", move || picks.with(Option::is_some))
                                    .text("テストから選ぶ"),
                            )
                            .child(
                                el("option")
                                    .attr("value", "number")
                                    .dyn_prop_bool("selected", move || picks.with(Option::is_none))
                                    .text("番号で指定"),
                            )
                            .into()
                    },
                    || View::None,
                ))
                .child(show_else(
                    move || picks.with(Option::is_some),
                    tests_view,
                    numbers_view,
                ))
                .child(dyn_view(move || {
                    if ok.get() {
                        let s = summary.get();
                        let n = range_words.with(Vec::len);
                        untrack(|| {
                            el("p")
                                .attr("data-testid", "range-words")
                                .child(el("strong").text(&n.to_string()))
                                .text(" 語")
                                .child((s.words > 0).then(|| {
                                    el("span").class("text-sm text-stone-600").text(&format!(
                                        "・これまでに {} 語に挑戦・正答率 {}%",
                                        s.words,
                                        js_round(s.tally.rate * 100.0),
                                    ))
                                }))
                                .into()
                        })
                    } else {
                        let msg = if picks.with(Option::is_some) || parsed.with(Result::is_ok) {
                            "小テストを1つ以上選んでください".to_string()
                        } else {
                            parsed.get().err().unwrap_or_default()
                        };
                        el("p")
                            .class("text-red-700")
                            .attr("role", "alert")
                            .text(&msg)
                            .into()
                    }
                })),
        );

    let radio = move |t: VocabTarget| {
        el("input")
            .attr("type", "radio")
            .class("size-5")
            .dyn_prop_bool("checked", move || target.get() == t)
            .on("change", move |_| update_vocab_settings(|s| s.target = t))
    };
    let target_box = el("details")
        .attr("data-testid", "vocab-target-box")
        .dyn_prop_bool("open", move || target_open.get())
        .on("toggle", move |e| {
            if let Some(o) = details_open(&e) {
                target_open.set(o);
            }
        })
        .child(summary_row("出す単語", "target-summary", Box::new(target_text)))
        .child(
            el("div")
                .class("space-y-3 pb-3")
                .child(
                    el("div")
                        .class("flex flex-wrap gap-x-5 gap-y-1")
                        .child(
                            el("label")
                                .class("flex min-h-11 items-center gap-2")
                                .child(radio(VocabTarget::All))
                                .text("範囲のすべて"),
                        )
                        .child(
                            el("label")
                                .class("flex min-h-11 items-center gap-2")
                                .child(radio(VocabTarget::Review))
                                .text("範囲の復習リスト")
                                .child(
                                    el("span")
                                        .class("text-sm text-stone-500")
                                        .text("（")
                                        .child(
                                            el("span")
                                                .attr("data-testid", "vocab-review-count")
                                                .dyn_text(move || review_in_range.get().to_string()),
                                        )
                                        .text("語）"),
                                ),
                        ),
                )
                .child(el("h3").class("font-bold").text("問題数"))
                .child(count_picker(
                    Signal::derive(move || vs.with(|s| s.count)),
                    target_count.into(),
                    Callback::new(move |n: usize| {
                        if n != vs.with_untracked(|s| s.count) {
                            update_vocab_settings(|s| s.count = n);
                        }
                    }),
                ))
                .child(
                    el("label")
                        .class("flex min-h-11 items-center gap-3")
                        .child(
                            el("input")
                                .attr("type", "checkbox")
                                .class("size-5")
                                .dyn_prop_bool("checked", move || settings().with(|s| s.grade_each))
                                .on("change", move |e| {
                                    let on = event_target_checked(&e);
                                    update_settings(|s| s.grade_each = on);
                                }),
                        )
                        .child(
                            el("span")
                                .text("書いて答えるテストを1問ずつ採点する")
                                .child(el("span").class("block text-sm text-stone-500").text(
                                    "答えるたびにその場で答え合わせ。紙面の小テストは最後にまとめて採点",
                                )),
                        ),
                )
                .child(dyn_view(move || {
                    let n = with_sentence.get();
                    if n >= range_words.with(Vec::len) {
                        return View::None;
                    }
                    el("p")
                        .class("text-sm text-stone-500")
                        .text(&format!(
                            "小テスト・テストと、例文を使う練習は、例文に該当の語がある {n} 語が対象です。"
                        ))
                        .into()
                })),
        );

    let section = |id: &str, title: &str, modes: &[VocabMode]| -> View {
        el("section")
            .class("space-y-2")
            .attr("aria-labelledby", id)
            .child(el("h2").id(id).class("text-lg font-bold").text(title))
            .child(
                el("div")
                    .class("grid grid-cols-3 gap-2")
                    .children(modes.iter().map(|&m| mode_tile(m)).collect()),
            )
            .into()
    };

    el("div")
        .class("vocab-home mx-auto max-w-2xl space-y-5 p-4 pt-[max(1rem,env(safe-area-inset-top))] pb-16")
        .child(screen_header(Header {
            title: "英単語".into(),
            back: Some("#/"),
            back_label: Some("トップ"),
            large: true,
            settings: true,
            ..Default::default()
        }))
        .child(update_banner())
        .child(dyn_view(move || {
            quiz.pending
                .with(|p| p.as_ref().map(|p| p.quiz().question_ids.len()))
                .map(|n| {
                    untrack(|| {
                        pending_banner(
                            format!("途中のテスト（{n} 問）があります。").into(),
                            (move |_| {
                                quiz.resume_pending();
                                go(untrack(|| quiz.route()), false);
                            })
                            .into(),
                            (move |_| spawn(async move { quiz.discard_pending().await })).into(),
                        )
                    })
                })
                .into()
        }))
        // 範囲と出す単語は1行の要約にたたみ、押すと開く（2026-12-08 ユーザー要望「使いにくい」。iPhone で2画面以上あったため）
        .child(
            el("section")
                .class(&format!("{CARD} divide-y divide-stone-200 py-1"))
                .child(range_box)
                .child(target_box),
        )
        .child(dyn_view(move || {
            if notice.with(String::is_empty) {
                return View::None;
            }
            el("p")
                .class("text-red-700")
                .attr("role", "alert")
                .text(&notice.get())
                .into()
        }))
        // モードのボタン: 記号（A・B・C かアイコン）・形・答え方の札を分けて大きく出す（2026-12-03 ユーザー要望「ひと目でわかるように」）
        .child(
            el("section")
                .class("space-y-2")
                .attr("aria-labelledby", "vocab-quiz-heading")
                .child(el("h2").id("vocab-quiz-heading").class("text-lg font-bold").text("小テスト"))
                .children(
                    QUIZ_MODES
                        .iter()
                        .map(|&m| {
                            let info = mode_info(m);
                            el("button")
                                .class("flex w-full items-center gap-4 rounded-2xl border-2 border-stone-900 bg-stone-900 p-4 text-left text-white disabled:opacity-40")
                                .dyn_bool_attr("disabled", move || !ok.get())
                                .attr("aria-label", &format!("{}。{}", info.title, info.description))
                                .attr("title", info.description)
                                .attr("data-testid", "mode-tile")
                                .on("click", move |_| start(m))
                                .child(mode_mark(m, "size-12 bg-white text-stone-900"))
                                .child(
                                    el("span")
                                        .class("min-w-0 flex-1")
                                        .child(el("span").class("block text-xl font-bold").text(info.label))
                                        .child(el("span").class("block text-sm text-stone-300").text(&format!(
                                            "{EXAM_SIZE} 問（A {}・B {}・C {}）",
                                            EXAM_LAYOUT[0], EXAM_LAYOUT[1], EXAM_LAYOUT[2],
                                        ))),
                                )
                                .child(
                                    el("span")
                                        .class("rounded-full bg-white px-2.5 py-0.5 text-sm font-bold text-stone-900")
                                        .text(info.how),
                                )
                                .into()
                        })
                        .collect(),
                ),
        )
        .child(section("vocab-test-heading", "テスト（4択）", &TEST_MODES))
        .child(section("vocab-write-heading", "テスト（書く）", &WRITE_MODES))
        .child(section("vocab-practice-heading", "練習", &PRACTICE_MODES))
        .child(el("p").class("text-sm text-stone-500").attr("data-testid", "mode-legend").text(
            "A 空欄＝英文の空欄に入る語、B 和訳＝和訳を見て空欄に入る語、C 意味＝太字の語の意味。4択はその場で答え合わせ、書くは手書きかキーボードで答えて最後に採点（1問ずつ採点にもできます）。",
        ))
        // 一覧・統計は漢字のホームと同じ2列の大きいボタン
        .child(
            el("div")
                .class("grid grid-cols-2 gap-3")
                .child(
                    el("a")
                        .attr("href", "#/en/list")
                        .class(&format!("{} min-h-14", btn::SECONDARY))
                        .text("単語一覧"),
                )
                .child(
                    el("a")
                        .attr("href", "#/en/stats")
                        .class(&format!("{} min-h-14", btn::SECONDARY))
                        .text("統計"),
                ),
        )
        .into()
}

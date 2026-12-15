//! 英単語のテストの自己採点（仕様書 13.4）: 正しい答え、自分の答え（手書きかキーボード）、例文と和訳。
//! A・B は例文の中の形が答え、C は日本語の訳が答え。枠は漢字と共通の GradingFrame。
//! 紙の小テスト（仕様書 13.4.1）は答えの場所を広げて紙面ごと見せる（はみ出した字も入れる）

use crate::reactive::{Rw, Signal, memo};
use kakitori_core::ink::{Rect, grading_rect};
use kakitori_core::vocab::sheet::sheet_answer_text;
use wasm_bindgen::JsCast;

use super::paper::{sheet_crop, sheet_paper};
use super::parts::{CurrentWord, correct_answer, own_answer};
use super::sheet::{SheetFileKind, download_pdf, sheet_pdf};
use crate::components::btn;
use crate::components::grading::{GradingFrame, grading_frame};
use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::handwriting::{Ink, ink_view};
use crate::screens::ui::{guard_route, use_box};
use crate::state::quiz::vocab_quiz;
use crate::state::router::Route;
use crate::state::spawn;
use crate::state::vocab::words;
use crate::view::{View, dyn_view, el, many, show, untrack};

pub fn grading_screen() -> View {
    let quiz = vocab_quiz();
    let index = memo(move || quiz.index());
    let CurrentWord {
        word,
        kind,
        choices: choice_words,
    } = CurrentWord::new(quiz, index);
    let sheet = memo(move || quiz.sheet.get());
    let crop_rect = memo(move || {
        let i = index.get();
        sheet.with(|s| {
            let s = s.as_ref()?;
            let r = Rect::from(*s.answers.get(i)?);
            Some(quiz.page_ink.with(|ink| grading_rect(&r, ink, s.height)))
        })
    });
    let whole = Rw::new(false);
    let pdf_busy = Rw::new(false);
    let menu_open = Rw::new(false);
    let pdf_error = Rw::new(String::new());
    let sheet_answers = memo(move || {
        let ids = quiz.quiz.with(|q| {
            q.as_ref()
                .map(|q| q.question_ids.clone())
                .unwrap_or_default()
        });
        ids.iter()
            .enumerate()
            .map(|(i, id)| {
                words()
                    .get(id)
                    .map(|w| sheet_answer_text(&w, quiz.kind_at_tracked(i)))
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
    });

    let download = move |with_ink: bool| {
        let Some(layout) = sheet.get_untracked() else {
            return;
        };
        if pdf_busy.get_untracked() {
            return;
        }
        pdf_busy.set(true);
        pdf_error.set(String::new());
        menu_open.set(false);
        let answers = sheet_answers.get_untracked();
        let ink = with_ink.then(|| quiz.page_ink.get_untracked());
        spawn(async move {
            match sheet_pdf(&layout, Some(&answers), ink.as_deref()).await {
                Ok(bytes) => download_pdf(
                    &bytes,
                    if with_ink {
                        SheetFileKind::WrittenAnswers
                    } else {
                        SheetFileKind::Answers
                    },
                ),
                Err(e) => pdf_error.set(format!("PDF を作れませんでした: {e}")),
            }
            pdf_busy.set(false);
        });
    };

    guard_route(quiz, Route::EnGrade);

    // 答えの欄（大きさを見て、手書き・紙面の幅を決める）
    let answer_box = move || -> View {
        let node = el("div").class("flex min-h-0 flex-1 flex-col items-center justify-center");
        let (bw, bh) = use_box(&node.0);
        let crop_width = Signal::derive(move || {
            crop_rect.with(|r| match r {
                Some(r) => bw
                    .get()
                    .min(900.0)
                    .min((bw.get() * 0.7).max(bh.get() * 0.85 / (r.h / r.w))),
                None => 0.0,
            })
        });
        let ink_width = Signal::derive(move || {
            bw.get()
                .min(bh.get() * 0.9 / ENGLISH_ASPECT)
                .min(900.0)
                .max(200.0)
        });
        let whole_width = Signal::derive(move || (bw.get() - 16.0).max(200.0));
        node.dyn_view(move || {
            let s = sheet.get();
            match (s, whole.get(), crop_rect.get()) {
                (Some(s), true, _) => {
                    let h = s.height;
                    let ww = whole_width.clone();
                    untrack(move || {
                        let a = Signal::derive(move || Some(sheet_answers.get()));
                        let (w1, w2) = (ww.clone(), ww.clone());
                        el("div")
                            .class("h-full w-full overflow-auto rounded-xl bg-stone-200 p-2")
                            .attr("data-testid", "sheet-whole")
                            .child(
                                el("div")
                                    .class("relative mx-auto bg-white shadow")
                                    .dyn_style("width", move || Some(format!("{}px", w1.get())))
                                    .dyn_style("height", move || {
                                        Some(format!("{}px", w2.get() * h))
                                    })
                                    .child(sheet_paper(s, Some(a)))
                                    .child(el("div").class("absolute inset-0").child(ink_view(
                                        Ink {
                                            ops: quiz.page_ink.into(),
                                            size: ww,
                                            label: None,
                                            aspect: h,
                                            guide: false,
                                            plain: true,
                                        },
                                    ))),
                            )
                            .into()
                    })
                }
                (Some(s), false, Some(r)) => {
                    let cw = crop_width.clone();
                    untrack(move || {
                        many([
                            el("p")
                                .class("text-xs text-stone-500")
                                .text("自分の手書き（紙面）")
                                .into(),
                            sheet_crop(s, r, quiz.page_ink.into(), cw),
                        ])
                    })
                }
                _ => {
                    let i = index.get();
                    let iw = ink_width.clone();
                    untrack(|| own_answer(i, iw))
                }
            }
        })
        .into()
    };

    let sheet_tools = move || -> View {
        el("div")
            .class("flex flex-wrap items-center gap-2")
            .child(
                el("button")
                    .class(btn::SMALL)
                    .on("click", move |_| whole.update(|w| *w = !*w))
                    .dyn_text(move || {
                        if whole.get() {
                            "この問題だけ見る"
                        } else {
                            "紙面全体（赤で解答）"
                        }
                        .to_string()
                    }),
            )
            .child(
                el("details")
                    .class("relative")
                    .dyn_prop_bool("open", move || menu_open.get())
                    .on("toggle", move |e| {
                        if let Some(d) = e
                            .target()
                            .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                        {
                            menu_open.set(d.open());
                        }
                    })
                    .child(
                        el("summary")
                            .class(&format!(
                                "{} cursor-pointer list-none [&::-webkit-details-marker]:hidden",
                                btn::SMALL
                            ))
                            .text("PDF"),
                    )
                    .child(
                        el("div")
                            .class("absolute bottom-full left-0 z-20 mb-1 grid w-56 gap-1 rounded-xl border border-stone-300 bg-white p-2 shadow-lg")
                            .child(
                                el("button")
                                    .class(btn::SMALL)
                                    .dyn_bool_attr("disabled", move || pdf_busy.get())
                                    .on("click", move |_| download(false))
                                    .text("解答のPDF"),
                            )
                            .child(
                                el("button")
                                    .class(btn::SMALL)
                                    .dyn_bool_attr("disabled", move || pdf_busy.get())
                                    .on("click", move |_| download(true))
                                    .text("書き込み＋解答のPDF"),
                            ),
                    ),
            )
            .child(dyn_view(move || {
                let e = pdf_error.get();
                if e.is_empty() {
                    return View::None;
                }
                el("span")
                    .class("text-sm text-red-700")
                    .attr("role", "alert")
                    .text(&e)
                    .into()
            }))
            .into()
    };

    dyn_view(move || {
        if !word.with(Option::is_some) {
            return View::None;
        }
        untrack(|| {
            let mut g = GradingFrame::new(quiz, Route::EnResult);
            g.class = "mx-auto max-w-5xl";
            grading_frame(g, move || {
                many([
                    dyn_view(move || {
                        word.get()
                            .map(|w| {
                                let (k, c) = (kind.get(), choice_words.get());
                                untrack(|| correct_answer(&w, k, c))
                            })
                            .into()
                    }),
                    answer_box(),
                    show(move || sheet.with(Option::is_some), sheet_tools),
                ])
            })
        })
    })
}

//! 英単語のテストの自己採点（仕様書 13.4）: 正しい答え、自分の答え（手書きかキーボード）、例文と和訳。
//! A・B は例文の中の形が答え、C は日本語の訳が答え。枠は漢字と共通の GradingFrame。
//! 紙の小テスト（仕様書 13.4.1）は答えの場所を広げて紙面ごと見せる（はみ出した字も入れる）

use kakitori_core::ink::{Rect, grading_rect};
use kakitori_core::vocab::sheet::sheet_answer_text;
use kakitori_core::vocab::words::Word;
use leptos::html;
use leptos::prelude::*;

use super::paper::{SheetCrop, SheetPaper};
use super::parts::{CorrectAnswer, OwnAnswer};
use super::sheet::{SheetFileKind, download_pdf, sheet_pdf};
use crate::components::btn;
use crate::components::grading::GradingFrame;
use crate::handwriting::InkView;
use crate::handwriting::renderer::ENGLISH_ASPECT;
use crate::screens::ui::{guard_route, use_box};
use crate::state::quiz::vocab_quiz;
use crate::state::router::Route;
use crate::state::spawn;
use crate::state::vocab::words;

#[component]
pub fn GradingScreen() -> impl IntoView {
    let quiz = vocab_quiz();
    let index = Memo::new(move |_| quiz.index());
    let word = Memo::new(move |_| {
        quiz.question_id(index.get())
            .and_then(|id| words().get(&id))
    });
    let kind = Memo::new(move |_| quiz.kind_at_tracked(index.get()));
    let choice_words = Memo::new(move |_| {
        quiz.choices.with(|c| {
            c.get(index.get())
                .map(|ns| {
                    ns.iter()
                        .filter_map(|n| words().get_n(*n))
                        .collect::<Vec<Word>>()
                })
                .unwrap_or_default()
        })
    });
    let node = NodeRef::<html::Div>::new();
    let (bw, bh) = use_box(node);
    let sheet = Memo::new(move |_| quiz.sheet.get());
    let crop_rect = Memo::new(move |_| {
        let i = index.get();
        sheet.with(|s| {
            let s = s.as_ref()?;
            let r = Rect::from(*s.answers.get(i)?);
            Some(quiz.page_ink.with(|ink| grading_rect(&r, ink, s.height)))
        })
    });
    let crop_width = Signal::derive(move || {
        crop_rect.with(|r| match r {
            Some(r) => bw
                .get()
                .min(900.0)
                .min((bw.get() * 0.7).max(bh.get() * 0.85 / (r.h / r.w))),
            None => 0.0,
        })
    });
    let whole = RwSignal::new(false);
    let pdf_busy = RwSignal::new(false);
    let menu_open = RwSignal::new(false);
    let pdf_error = RwSignal::new(String::new());
    let sheet_answers = Memo::new(move |_| {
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
    let ink_width = Signal::derive(move || {
        bw.get()
            .min(bh.get() * 0.9 / ENGLISH_ASPECT)
            .min(900.0)
            .max(200.0)
    });
    let whole_width = Signal::derive(move || (bw.get() - 16.0).max(200.0));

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

    move || {
        word.with(Option::is_some).then(|| {
            view! {
                <GradingFrame quiz=quiz confirmed_route=Route::EnResult class="mx-auto max-w-5xl">
                    {move || word.get().map(|w| view! { <CorrectAnswer word=w kind=kind.get() choices=choice_words.get() /> })}
                    <div class="flex min-h-0 flex-1 flex-col items-center justify-center" node_ref=node>
                        {move || {
                            let s = sheet.get();
                            match (s, whole.get(), crop_rect.get()) {
                                (Some(s), true, _) => {
                                    let h = s.height;
                                    let a = Signal::derive(move || Some(sheet_answers.get()));
                                    view! {
                                        <div class="h-full w-full overflow-auto rounded-xl bg-stone-200 p-2" data-testid="sheet-whole">
                                            <div
                                                class="relative mx-auto bg-white shadow"
                                                style:width=move || format!("{}px", whole_width.get())
                                                style:height=move || format!("{}px", whole_width.get() * h)
                                            >
                                                <SheetPaper layout=s answers=a />
                                                <div class="absolute inset-0">
                                                    <InkView ops=quiz.page_ink size=whole_width aspect=h plain=true />
                                                </div>
                                            </div>
                                        </div>
                                    }
                                        .into_any()
                                }
                                (Some(s), false, Some(r)) => {
                                    view! {
                                        <p class="text-xs text-stone-500">"自分の手書き（紙面）"</p>
                                        <SheetCrop layout=s rect=r ops=quiz.page_ink width=crop_width />
                                    }
                                        .into_any()
                                }
                                _ => {
                                    let i = index.get();
                                    view! { <OwnAnswer index=i width=ink_width /> }.into_any()
                                }
                            }
                        }}
                    </div>
                    <Show when=move || sheet.with(Option::is_some)>
                        <div class="flex flex-wrap items-center gap-2">
                            <button class=btn::SMALL on:click=move |_| whole.update(|w| *w = !*w)>
                                {move || if whole.get() { "この問題だけ見る" } else { "紙面全体（赤で解答）" }}
                            </button>
                            <details class="relative" prop:open=menu_open on:toggle=move |e| menu_open.set(event_target::<web_sys::HtmlDetailsElement>(&e).open())>
                                <summary class=format!("{} cursor-pointer list-none [&::-webkit-details-marker]:hidden", btn::SMALL)>"PDF"</summary>
                                <div class="absolute bottom-full left-0 z-20 mb-1 grid w-56 gap-1 rounded-xl border border-stone-300 bg-white p-2 shadow-lg">
                                    <button class=btn::SMALL disabled=pdf_busy on:click=move |_| download(false)>
                                        "解答のPDF"
                                    </button>
                                    <button class=btn::SMALL disabled=pdf_busy on:click=move |_| download(true)>
                                        "書き込み＋解答のPDF"
                                    </button>
                                </div>
                            </details>
                            {move || {
                                let e = pdf_error.get();
                                (!e.is_empty()).then(|| view! { <span class="text-sm text-red-700" role="alert">{e}</span> })
                            }}
                        </div>
                    </Show>
                </GradingFrame>
            }
        })
    }
}

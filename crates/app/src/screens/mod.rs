//! 画面（前の版の src/screens と App.svelte）
//!
//! Leptos をやめて web-sys で DOM を直接つくる形に移している途中（段 1: 試作）。
//! 今はトップと漢字のホームだけを移した。ほかの画面のファイル（common.rs・write.rs・split.rs・vocab/ と
//! kanji/ の home.rs 以外）は Leptos の版のままで、組み込んでいない。開くと「まだ移していません」と出す。

pub mod common;
pub mod kanji;
pub mod top;
pub mod ui;
pub mod write;

use crate::reactive::{Rw, StoredValue, effect, memo, untrack};

use crate::components::{btn, dialog, load_gate};
use crate::state::kanji::{history, questions};
use crate::state::launcher::launcher;
use crate::state::quiz::{kanji_quiz, vocab_quiz};
use crate::state::router::{self, Route, current};
use crate::state::vocab::{vocab_history, words};
use crate::state::{LoadStatus, spawn};
use crate::storage::repos::request_persist;
use crate::view::{View, comp, dyn_text, dyn_view, el, many};

pub fn app() -> View {
    let startup_error = Rw::new(String::new());
    let vocab_error = Rw::new(String::new());
    let vocab_started = StoredValue::new(false);

    spawn(async move {
        let (h, p, ()) = futures::join!(
            history().load(),
            kanji_quiz().check_pending(),
            questions().load()
        );
        if let Err(e) = h.and(p) {
            startup_error.set(e);
            return;
        }
        // 漢字の画面を開いていて未完了の回があれば、漢字のホームで「再開 / 破棄」を聞く（仕様書 4.4）
        let r = router::current_untracked();
        if kanji_quiz().pending.with_untracked(Option::is_some) && r != Route::Top && !r.is_vocab()
        {
            router::go(Route::Home, true);
        }
        spawn(request_persist());
        // 英単語の記録も読んでおく（JSONの書き出しに入れるため。データ本体は英単語の画面で読む）
        spawn(async {
            let _ = vocab_history().load().await;
        });
    });

    // 英単語のデータと記録は、英単語の画面を開いたときに読み込む
    effect(move || {
        if !current().is_vocab() || vocab_started.get_value() {
            return;
        }
        vocab_started.set_value(true);
        spawn(async move {
            let (h, p, ()) = futures::join!(
                vocab_history().load(),
                vocab_quiz().check_pending(),
                words().load()
            );
            if let Err(e) = h.and(p) {
                vocab_error.set(e);
                return;
            }
            // 途中の書き取りがあれば、英単語のホームで「再開 / 破棄」を聞く
            if vocab_quiz().pending.with_untracked(Option::is_some)
                && router::current_untracked() != Route::En
            {
                router::go(Route::En, true);
            }
        });
    });

    let q = questions();
    let kanji_ready = memo(move || q.status.get() == LoadStatus::Ready && history().loaded.get());
    let kanji_error = memo(move || {
        let e = startup_error.get();
        if !e.is_empty() {
            return e;
        }
        match q.status.get() {
            LoadStatus::Error(m) => m,
            _ => String::new(),
        }
    });
    let w = words();
    let vocab_ready =
        memo(move || w.status.get() == LoadStatus::Ready && vocab_history().loaded.get());
    let vocab_err = memo(move || {
        let e = vocab_error.get();
        if !e.is_empty() {
            return e;
        }
        match w.status.get() {
            LoadStatus::Error(m) => m,
            _ => String::new(),
        }
    });

    // 漢字のテストを1つも選んでいないときは、出題・復習・練習・一覧・統計を開かずにホームへ戻す
    effect(move || {
        let r = current();
        if kanji_ready.get()
            && q.none_selected.get()
            && matches!(
                r,
                Route::Setup | Route::Review | Route::Practice | Route::List | Route::Stats
            )
        {
            router::go(Route::Home, true);
        }
    });

    // 「途中の回があります」の確認は、出した画面の上だけで聞く。別の画面へ移ったら閉じる
    effect(move || {
        current();
        untrack(|| launcher().cancel());
    });

    let l = launcher();
    let noun = move || l.waiting.with(|w| w.map(|w| w.noun).unwrap_or("回"));
    many([
        dyn_view(move || {
            let r = current();
            if r == Route::Top {
                comp(top::top_screen)
            } else if r.is_vocab() {
                load_gate(
                    move || vocab_err.get(),
                    "英単語のデータを読み込めませんでした",
                    move || vocab_ready.get(),
                    move || not_ported(r),
                )
            } else {
                load_gate(
                    move || kanji_error.get(),
                    "漢字のデータを読み込めませんでした",
                    move || kanji_ready.get(),
                    move || kanji::screen(r),
                )
            }
        }),
        dialog(
            move || l.waiting.with(Option::is_some),
            move || format!("途中の{}があります", noun()),
            Some(std::rc::Rc::new(move || {
                dyn_text(move || {
                    let n = noun();
                    format!(
                        "採点が終わっていない{n}があります。破棄して新しく始めますか？（破棄した{n}は統計に記録されません）"
                    )
                })
            })),
            move || {
                many([
                    el("button")
                        .class(btn::SECONDARY)
                        .on("click", move |_| l.cancel())
                        .text("やめる")
                        .into(),
                    el("button")
                        .class(btn::DANGER)
                        .on("click", move |_| l.confirm())
                        .text("破棄して始める")
                        .into(),
                ])
            },
        ),
    ])
}

/// まだ移していない画面（段 1 の試作のあいだだけ）
pub fn not_ported(r: Route) -> View {
    el("main")
        .class("p-6")
        .attr("data-testid", "not-ported")
        .child(el("p").text(&format!("この画面（{}）はまだ移していません。", r.hash())))
        .child(
            el("a")
                .attr("href", "#/kanji")
                .class(btn::SECONDARY)
                .text("漢字のホームへ"),
        )
        .into()
}

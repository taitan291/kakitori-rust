//! 漢字のホーム

use crate::reactive::{Rw, memo};
use kakitori_core::backup::BackupKind;
use kakitori_core::format::format_remaining;
use kakitori_core::test_index::test_label;

use crate::components::{CARD, Header, btn, pending_banner, screen_header, update_banner};
use crate::dom::{is_ios, is_standalone, read_local, write_local};
use crate::screens::ui::{fmt_locale, link_href};
use crate::state::export::last_export_at;
use crate::state::kanji::{history, questions};
use crate::state::quiz::kanji_quiz;
use crate::state::router::go;
use crate::state::spawn;
use crate::view::{El, View, el, event_target_checked, untrack};

const INSTALL_HINT_KEY: &str = "kanji-study:install-hint-dismissed";

pub fn home_screen() -> View {
    let q = questions();
    let h = history();
    let quiz = kanji_quiz();
    let show_hint = Rw::new(
        is_ios() && !is_standalone() && read_local(INSTALL_HINT_KEY).as_deref() != Some("1"),
    );
    let last_export = last_export_at(BackupKind::Kanji);
    // 選んでいるテストの中の復習リストの件数
    let review_count = memo(move || {
        h.review.with(|r| {
            q.list
                .with(|l| l.iter().filter(|x| r.contains(&x.id)).count())
        })
    });
    let breakdown = memo(move || q.scope.with(|s| h.breakdown_in(s.as_ref())));
    let none = move || q.none_selected.get();
    let count_in = move |rounds: &[i64]| {
        q.all.with(|a| {
            a.iter()
                .filter(|x| rounds.contains(&(x.round as i64)))
                .count()
        })
    };

    // テストを1つも選んでいないときは、どこにも進めない（href を外して押せなくする）
    let link = move |href: &'static str, class: String| -> El {
        el("a")
            .dyn_attr("href", move || link_href(none(), href).map(str::to_string))
            .dyn_attr("role", move || none().then(|| "link".to_string()))
            .dyn_attr("aria-disabled", move || none().then(|| "true".to_string()))
            .class(&class)
    };

    el("div")
        .class("mx-auto max-w-2xl space-y-6 p-4 pt-[max(1rem,env(safe-area-inset-top))]")
        .child(screen_header(Header {
            title: "漢字".into(),
            back: Some("#/"),
            back_label: Some("トップ"),
            large: true,
            settings: true,
            ..Default::default()
        }))
        .child(update_banner())
        .show(
            move || show_hint.get(),
            move || {
                el("div")
                    .class("rounded-2xl border border-sky-300 bg-sky-50 p-4")
                    .attr("role", "note")
                    .child(
                        el("p")
                            .class("mb-2")
                            .text("Safari の共有ボタンから")
                            .child(el("strong").text("「ホーム画面に追加」"))
                            .text("して、そこから開いて使ってください。 ブラウザのまま使うと、7日間開かなかったときに記録が消えることがあります。"),
                    )
                    .child(
                        el("button")
                            .class(btn::SMALL)
                            .on("click", move |_| {
                                show_hint.set(false);
                                write_local(INSTALL_HINT_KEY, Some("1"));
                            })
                            .text("閉じる"),
                    )
                    .into()
            },
        )
        .dyn_view(move || {
            quiz.pending
                .with(|p| p.as_ref().map(|p| p.quiz().len()))
                .map(|n| {
                    pending_banner(
                        format!("途中の回（{n} 問）があります。").into(),
                        (move |_| {
                            quiz.resume_pending();
                            go(untrack(|| quiz.route()), false);
                        })
                        .into(),
                        (move |_| spawn(quiz.discard_pending())).into(),
                    )
                })
                .into()
        })
        .dyn_view(move || {
            let tests = q.tests.get();
            if tests.len() > 1 {
                el("div")
                    .class(&format!("{CARD} space-y-2"))
                    .attr("role", "group")
                    .attr("aria-labelledby", "kanji-tests-head")
                    .attr("data-testid", "kanji-tests")
                    .child(
                        el("p")
                            .id("kanji-tests-head")
                            .class("font-bold")
                            .text("範囲")
                            .child(
                                el("span")
                                    .class("ml-2 text-base font-normal text-stone-500")
                                    .dyn_text(move || format!("{} 問", q.list.with(Vec::len))),
                            ),
                    )
                    .child(
                        el("div").class("flex flex-col gap-1").children(
                            tests
                                .iter()
                                .map(|t| {
                                    let id = t.info.id.clone();
                                    let id2 = id.clone();
                                    let n = count_in(&t.rounds);
                                    el("label")
                                        .class("flex min-h-12 items-center gap-3 text-lg")
                                        .child(
                                            el("input")
                                                .attr("type", "checkbox")
                                                .class("h-6 w-6 shrink-0")
                                                .dyn_prop_bool("checked", move || q.is_selected(&id))
                                                .on("change", move |e| {
                                                    q.toggle_test(&id2, event_target_checked(&e))
                                                }),
                                        )
                                        .child(
                                            el("span").text(&test_label(&t.info)).child(
                                                el("span")
                                                    .class("ml-1 text-base text-stone-500")
                                                    .text(&format!("（{n} 問）")),
                                            ),
                                        )
                                        .into()
                                })
                                .collect(),
                        ),
                    )
                    .show(none, || {
                        el("p")
                            .class("rounded-lg bg-amber-50 p-3 text-amber-900")
                            .attr("role", "alert")
                            .attr("data-testid", "kanji-tests-none")
                            .text("テストを1つ以上選んでください。選ぶまで、出題・復習・練習・漢字一覧・統計には進めません。")
                            .into()
                    })
                    .show(
                        move || q.selected_tests.with(Option::is_some),
                        move || {
                            el("button")
                                .class(btn::SMALL)
                                .on("click", move |_| q.select_tests(None))
                                .text("すべてのテストを選ぶ")
                                .into()
                        },
                    )
                    .into()
            } else if let Some(t) = tests.first() {
                el("p")
                    .class("text-stone-600")
                    .attr("data-testid", "kanji-test-name")
                    .text(&format!("テスト: {}", test_label(&t.info)))
                    .into()
            } else {
                View::None
            }
        })
        .child(
            el("div")
                .dyn_class(move || {
                    if none() {
                        "grid gap-3 [&_a]:opacity-40 [&_a]:pointer-events-none"
                    } else {
                        "grid gap-3"
                    }
                    .to_string()
                })
                .child(link("#/setup", format!("{} min-h-16 text-xl", btn::PRIMARY)).text("出題する"))
                .child(
                    link("#/review", format!("{} min-h-16 text-xl", btn::SECONDARY))
                        .text("復習する")
                        .child(
                            el("span")
                                .class("ml-2 text-base text-stone-500")
                                .child(
                                    el("span")
                                        .attr("data-testid", "review-count")
                                        .dyn_text(move || review_count.get().to_string()),
                                )
                                .text("件"),
                        ),
                )
                .child(link("#/practice", format!("{} min-h-14", btn::SECONDARY)).text("練習する"))
                .child(
                    el("div")
                        .class("grid grid-cols-2 gap-3")
                        .child(link("#/list", format!("{} min-h-14", btn::SECONDARY)).text("漢字一覧"))
                        .child(link("#/stats", format!("{} min-h-14", btn::SECONDARY)).text("統計")),
                ),
        )
        .child(
            el("section")
                .class("space-y-1 text-sm text-stone-600")
                .dyn_view(move || {
                    let b = breakdown.get();
                    if review_count.get() == 0 {
                        el("p").text("復習リスト: ×が付いた問題が入ります").into()
                    } else if b.len() > 1 {
                        el("p")
                            .class("break-keep")
                            .text("復習リスト: ")
                            .child(
                                el("span")
                                    .attr("data-testid", "review-remaining")
                                    .text(&format!("外れるまで {}", format_remaining(&b))),
                            )
                            .into()
                    } else {
                        View::None
                    }
                })
                .child(
                    el("p").dyn_text(move || format!("これまでの解答: {} 問", h.attempts.with(Vec::len))),
                )
                .child(last_export.map(|ms| el("p").text(&format!("最後の書き出し: {}", fmt_locale(ms))))),
        )
        .into()
}

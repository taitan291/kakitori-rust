//! 漢字のホーム

use crate::reactive::memo;
use kakitori_core::backup::BackupKind;
use kakitori_core::format::format_remaining;
use kakitori_core::test_index::test_label;
use leptos::prelude::*;

use crate::components::{CARD, PendingBanner, ScreenHeader, UpdateBanner, btn};
use crate::dom::{is_ios, is_standalone, read_local, write_local};
use crate::screens::ui::{fmt_locale, link_href};
use crate::state::export::last_export_at;
use crate::state::kanji::{history, questions};
use crate::state::quiz::kanji_quiz;
use crate::state::router::go;
use crate::state::spawn;

const INSTALL_HINT_KEY: &str = "kanji-study:install-hint-dismissed";

#[component]
pub fn HomeScreen() -> impl IntoView {
    let q = questions();
    let h = history();
    let quiz = kanji_quiz();
    let show_hint = RwSignal::new(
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

    view! {
        <div class="mx-auto max-w-2xl space-y-6 p-4 pt-[max(1rem,env(safe-area-inset-top))]">
            <ScreenHeader title="漢字" back="#/" back_label="トップ" large=true settings=true />
            <UpdateBanner />
            <Show when=move || show_hint.get()>
                <div class="rounded-2xl border border-sky-300 bg-sky-50 p-4" role="note">
                    <p class="mb-2">
                        "Safari の共有ボタンから" <strong>"「ホーム画面に追加」"</strong>
                        "して、そこから開いて使ってください。 ブラウザのまま使うと、7日間開かなかったときに記録が消えることがあります。"
                    </p>
                    <button
                        class=btn::SMALL
                        on:click=move |_| {
                            show_hint.set(false);
                            write_local(INSTALL_HINT_KEY, Some("1"));
                        }
                    >
                        "閉じる"
                    </button>
                </div>
            </Show>
            {move || {
                quiz.pending
                    .with(|p| p.as_ref().map(|p| p.quiz().len()))
                    .map(|n| {
                        view! {
                            <PendingBanner
                                text=format!("途中の回（{n} 問）があります。")
                                on_resume=move |_| {
                                    quiz.resume_pending();
                                    go(untrack(|| quiz.route()), false);
                                }
                                on_discard=move |_| spawn(quiz.discard_pending())
                            />
                        }
                    })
            }}
            {move || {
                let tests = q.tests.get();
                if tests.len() > 1 {
                    view! {
                        <div class=format!("{CARD} space-y-2") role="group" aria-labelledby="kanji-tests-head" data-testid="kanji-tests">
                            <p id="kanji-tests-head" class="font-bold">
                                "範囲"
                                <span class="ml-2 text-base font-normal text-stone-500">{move || format!("{} 問", q.list.with(Vec::len))}</span>
                            </p>
                            <div class="flex flex-col gap-1">
                                {tests
                                    .iter()
                                    .map(|t| {
                                        let id = t.info.id.clone();
                                        let id2 = id.clone();
                                        let n = count_in(&t.rounds);
                                        view! {
                                            <label class="flex min-h-12 items-center gap-3 text-lg">
                                                <input
                                                    type="checkbox"
                                                    class="h-6 w-6 shrink-0"
                                                    prop:checked=move || q.is_selected(&id)
                                                    on:change=move |e| q.toggle_test(&id2, event_target_checked(&e))
                                                />
                                                <span>
                                                    {test_label(&t.info)}
                                                    <span class="ml-1 text-base text-stone-500">{format!("（{n} 問）")}</span>
                                                </span>
                                            </label>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                            <Show when=none>
                                <p class="rounded-lg bg-amber-50 p-3 text-amber-900" role="alert" data-testid="kanji-tests-none">
                                    "テストを1つ以上選んでください。選ぶまで、出題・復習・練習・漢字一覧・統計には進めません。"
                                </p>
                            </Show>
                            <Show when=move || q.selected_tests.with(Option::is_some)>
                                <button class=btn::SMALL on:click=move |_| q.select_tests(None)>
                                    "すべてのテストを選ぶ"
                                </button>
                            </Show>
                        </div>
                    }
                        .into_any()
                } else if let Some(t) = tests.first() {
                    view! {
                        <p class="text-stone-600" data-testid="kanji-test-name">
                            {format!("テスト: {}", test_label(&t.info))}
                        </p>
                    }
                        .into_any()
                } else {
                    ().into_any()
                }
            }}
            // テストを1つも選んでいないときは、どこにも進めない（href を外して押せなくする）
            <div class=move || if none() { "grid gap-3 [&_a]:opacity-40 [&_a]:pointer-events-none" } else { "grid gap-3" }>
                <a
                    href=move || link_href(none(), "#/setup")
                    role=move || none().then_some("link")
                    aria-disabled=move || none().then_some("true")
                    class=format!("{} min-h-16 text-xl", btn::PRIMARY)
                >
                    "出題する"
                </a>
                <a
                    href=move || link_href(none(), "#/review")
                    role=move || none().then_some("link")
                    aria-disabled=move || none().then_some("true")
                    class=format!("{} min-h-16 text-xl", btn::SECONDARY)
                >
                    "復習する"
                    <span class="ml-2 text-base text-stone-500">
                        <span data-testid="review-count">{move || review_count.get()}</span>
                        "件"
                    </span>
                </a>
                <a
                    href=move || link_href(none(), "#/practice")
                    role=move || none().then_some("link")
                    aria-disabled=move || none().then_some("true")
                    class=format!("{} min-h-14", btn::SECONDARY)
                >
                    "練習する"
                </a>
                <div class="grid grid-cols-2 gap-3">
                    <a
                        href=move || link_href(none(), "#/list")
                        role=move || none().then_some("link")
                        aria-disabled=move || none().then_some("true")
                        class=format!("{} min-h-14", btn::SECONDARY)
                    >
                        "漢字一覧"
                    </a>
                    <a
                        href=move || link_href(none(), "#/stats")
                        role=move || none().then_some("link")
                        aria-disabled=move || none().then_some("true")
                        class=format!("{} min-h-14", btn::SECONDARY)
                    >
                        "統計"
                    </a>
                </div>
            </div>
            <section class="space-y-1 text-sm text-stone-600">
                {move || {
                    let b = breakdown.get();
                    if review_count.get() == 0 {
                        view! { <p>"復習リスト: ×が付いた問題が入ります"</p> }.into_any()
                    } else if b.len() > 1 {
                        view! {
                            <p class="break-keep">
                                "復習リスト: " <span data-testid="review-remaining">{format!("外れるまで {}", format_remaining(&b))}</span>
                            </p>
                        }
                            .into_any()
                    } else {
                        ().into_any()
                    }
                }}
                <p>{move || format!("これまでの解答: {} 問", h.attempts.with(Vec::len))}</p>
                {last_export.map(|ms| view! { <p>{format!("最後の書き出し: {}", fmt_locale(ms))}</p> })}
            </section>
        </div>
    }
}

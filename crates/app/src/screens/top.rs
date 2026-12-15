//! トップ: 漢字か英単語かを選ぶ（仕様書 2章、13.1）

use crate::components::{Header, screen_header, update_banner};
use crate::view::{View, el};

pub fn top_screen() -> View {
    const TILE: &str = "flex min-h-40 flex-col items-center justify-center gap-2 rounded-3xl border-2 border-stone-900 bg-white p-6 shadow-[4px_4px_0_#1c1917] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none";
    el("div")
        .class("mx-auto max-w-2xl space-y-6 p-4 pt-[max(1rem,env(safe-area-inset-top))]")
        .child(screen_header(Header {
            title: "書き取りの勉強".into(),
            large: true,
            settings: true,
            ..Default::default()
        }))
        .child(update_banner())
        .child(
            el("nav")
                .class("grid gap-4 sm:grid-cols-2")
                .attr("aria-label", "勉強するもの")
                .child(
                    el("a")
                        .attr("href", "#/kanji")
                        .class(TILE)
                        .child(
                            el("span")
                                .class("font-serif text-6xl font-bold")
                                .attr("aria-hidden", "true")
                                .text("漢"),
                        )
                        .child(el("span").class("text-2xl font-bold").text("漢字"))
                        .child(
                            el("span")
                                .class("text-sm text-stone-500")
                                .text("国語の漢字の書き取り"),
                        ),
                )
                .child(
                    el("a")
                        .attr("href", "#/en")
                        .class(TILE)
                        .child(
                            el("span")
                                .class("text-6xl font-bold")
                                .attr("aria-hidden", "true")
                                .text("Aa"),
                        )
                        .child(el("span").class("text-2xl font-bold").text("英単語"))
                        .child(
                            el("span")
                                .class("text-sm text-stone-500")
                                .text("COCET英単語のテストと練習"),
                        ),
                ),
        )
        .into()
}

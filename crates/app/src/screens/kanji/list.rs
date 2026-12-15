//! 漢字一覧。問題データの漢字を回ごとに並べる。カードを押すと例文と意味が開く。
//! 「漢字を隠す」で、読みから漢字を思い出す確認にも使える（記録はしない）。
//! カードの並びは速さのため HTML の文字列で一度に作り、そのあとは変わったカードだけ DOM を直す（下の `CardDom`）。
//! 作る HTML は前の版（Leptos の view! で作っていたとき）と同じ形にしている。

use crate::reactive::{Rw, StoredValue, effect, memo};
use std::collections::{HashMap, HashSet};

use kakitori_core::kanji::list::{KanjiListFilter, filter_kanji_list, group_by_round};
use kakitori_core::kanji::questions::list_rounds;
use kakitori_core::kanji::split_furu;
use kakitori_core::random::{MathRandom, shuffle};
use kakitori_core::test_index::{group_rounds_by_test, test_label};
use kakitori_core::types::{Mode, Question};

use super::test_badge;
use crate::components::{Header, PRESSED, btn, screen_header};
use crate::state::kanji::{history, questions};
use crate::state::launcher::launcher;
use crate::view::{View, dyn_view, el, event_target_value, many, untrack};

pub fn list_screen() -> View {
    let q = questions();
    let h = history();
    let round = Rw::new(None::<u32>);
    let query = Rw::new(String::new());
    let hide_kanji = Rw::new(false);
    let show_all = Rw::new(false);
    let opened = Rw::new(HashSet::<String>::new());

    let rounds = memo(move || q.list.with(|l| list_rounds(l)));
    // 回の選択肢を定期テストごとに区切る（テストが1つだけなら区切らない）
    let round_groups = memo(move || rounds.with(|r| q.tests.with(|t| group_rounds_by_test(r, t))));
    // 回 → その回のテストの名前（テストが2つ以上あるときだけ、見出しに使う）
    let test_of_round = memo(move || {
        round_groups.with(|gs| {
            let mut m: HashMap<i64, String> = HashMap::new();
            if gs.len() > 1 {
                for g in gs {
                    let name = g
                        .test
                        .as_ref()
                        .map(|t| test_label(&t.info))
                        .unwrap_or_else(|| "その他の回".into());
                    for r in &g.rounds {
                        m.insert(*r, name.clone());
                    }
                }
            }
            m
        })
    });
    let shown = memo(move || {
        let f = KanjiListFilter {
            round: round.get(),
            query: query.get(),
        };
        q.list.with(|l| filter_kanji_list(l, &f))
    });
    let groups = memo(move || shown.with(|s| group_by_round(s)));
    let filtered = move || round.with(Option::is_some) || !query.with(|s| s.trim().is_empty());

    let toggle = move |id: &str| {
        opened.update(|o| {
            if !o.remove(id) {
                o.insert(id.to_string());
            }
        })
    };
    let toggle_all = move || {
        show_all.update(|v| *v = !*v);
        opened.update(HashSet::clear);
    };
    let start_shown = move || {
        let ids: Vec<String> = shown.with_untracked(|s| s.iter().map(|x| x.id.clone()).collect());
        if ids.is_empty() {
            return;
        }
        launcher().launch(shuffle(&ids, &mut MathRandom), Mode::Normal, None);
    };

    // カードの並び（回の見出しとカード）は、1つの HTML にまとめて一度に作る（部品を1つずつ作ると、600問で遅い端末だと
    // 約0.2秒かかるため）。作ったあとは、開く・閉じる・隠す・復習の表示を、変わったカードだけ直す
    let list_box = el("div").class("space-y-8 p-4");
    let list_el = list_box.0.clone();
    let cards = StoredValue::new_local(Vec::<CardDom>::new());
    let state_of = move |id: &str| CardState {
        // show_all のときは押したカードを閉じる、そうでなければ開く
        open: show_all.get_untracked() != opened.with_untracked(|o| o.contains(id)),
        hide: hide_kanji.get_untracked(),
        review: h.review.with_untracked(|r| r.contains(id)),
    };
    effect(move || {
        let el = &list_el;
        let gs = groups.get();
        let heads = test_of_round.get();
        let empty = q.list.with_untracked(Vec::is_empty);
        let mut html = String::new();
        let mut made = Vec::new();
        if gs.is_empty() {
            html += if empty {
                r#"<p class="text-stone-500">問題データがありません</p>"#
            } else {
                r#"<p class="text-stone-500">条件に合う漢字がありません</p>"#
            };
        }
        let mut prev: Option<&String> = None;
        for g in &gs {
            let head = heads.get(&(g.round as i64));
            if head.is_some() && head != prev {
                html += r#"<h2 class="border-b-2 border-stone-300 pb-1 text-xl font-bold" data-testid="list-test-head">"#;
                html += &esc(head.map(String::as_str).unwrap_or(""));
                html += "</h2>";
            }
            prev = head;
            html += &format!(
                r#"<section aria-labelledby="round-{r}"><h2 class="mb-3 flex items-baseline gap-2 text-lg font-bold" id="round-{r}">第{r}回<span class="text-sm font-normal text-stone-500">{n} 問</span></h2><ul class="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">"#,
                r = g.round,
                n = g.questions.len()
            );
            for x in &g.questions {
                let st = state_of(&x.id);
                card_html(&mut html, x, st);
                made.push((x.clone(), st));
            }
            html += "</ul></section>";
        }
        el.set_inner_html(&html);
        let lis = el.get_elements_by_tag_name("li");
        let list = made
            .into_iter()
            .enumerate()
            .filter_map(|(i, (q, state))| lis.item(i as u32).map(|li| CardDom { q, li, state }))
            .collect();
        cards.set_value(list);
    });
    // 開く・閉じる・隠す・復習の表示が変わったら、変わったカードだけ直す
    effect(move || {
        let all = show_all.get();
        let hide = hide_kanji.get();
        opened.with(|o| {
            h.review.with(|r| {
                cards.update_value(|cs| {
                    for c in cs.iter_mut() {
                        let st = CardState {
                            open: all != o.contains(&c.q.id),
                            hide,
                            review: r.contains(&c.q.id),
                        };
                        c.update(st);
                    }
                });
            })
        });
    });
    // カードを押したとき（ボタンの aria-controls が "detail-<問題ID>"）
    let on_click = move |e: web_sys::Event| {
        use wasm_bindgen::JsCast;
        let button = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|t| t.closest("button[aria-controls]").ok().flatten());
        if let Some(id) = button
            .and_then(|b| b.get_attribute("aria-controls"))
            .and_then(|a| a.strip_prefix("detail-").map(str::to_string))
        {
            toggle(&id);
        }
    };

    let round_option = move |r: i64| -> View {
        el("option")
            .attr("value", &r.to_string())
            .dyn_prop_bool("selected", move || round.get() == Some(r as u32))
            .text(&format!("第{r}回"))
            .into()
    };

    el("div")
        .class("mx-auto max-w-5xl pb-16")
        .child(
            el("div")
                .class("top-0 z-10 space-y-3 border-b border-stone-200 bg-stone-50/95 p-4 pt-[max(1rem,env(safe-area-inset-top))] backdrop-blur [@media(min-height:600px)]:sticky")
                .child(screen_header(Header {
                    title: "漢字一覧".into(),
                    back: Some("#/kanji"),
                    children: Some(many([
                        test_badge(),
                        el("span")
                            .class("text-sm text-stone-500")
                            .attr("data-testid", "list-count")
                            .dyn_text(move || {
                                let all = q.list.with(Vec::len);
                                if filtered() {
                                    format!("{} / {all} 問", shown.with(Vec::len))
                                } else {
                                    format!("{all} 問")
                                }
                            })
                            .into(),
                    ])),
                    actions: Some(
                        el("button")
                            .class(&format!("{} ml-auto", btn::SMALL))
                            .dyn_bool_attr("disabled", move || shown.with(Vec::is_empty))
                            .on("click", move |_| start_shown())
                            .dyn_text(move || format!("{} 問で出題する", shown.with(Vec::len)))
                            .into(),
                    ),
                    ..Default::default()
                }))
                .child(
                    el("div")
                        .class("flex flex-wrap items-center gap-2 text-sm")
                        .child(
                            el("select")
                                .class("min-h-11 rounded-lg border border-stone-300 bg-white px-2")
                                .attr("aria-label", "回で絞り込む")
                                .on("change", move |e| {
                                    round.set(event_target_value(&e).parse::<u32>().ok())
                                })
                                .child(
                                    el("option")
                                        .attr("value", "")
                                        .dyn_prop_bool("selected", move || round.with(Option::is_none))
                                        .text("すべての回"),
                                )
                                .dyn_view(move || {
                                    let gs = round_groups.get();
                                    if gs.len() > 1 {
                                        many(gs.into_iter().map(|g| {
                                            let label = g
                                                .test
                                                .as_ref()
                                                .map(|t| test_label(&t.info))
                                                .unwrap_or_else(|| "その他の回".into());
                                            el("optgroup")
                                                .attr("label", &label)
                                                .children(g.rounds.into_iter().map(round_option).collect())
                                                .into()
                                        }))
                                    } else {
                                        many(rounds.get().into_iter().map(round_option))
                                    }
                                }),
                        )
                        .child(
                            el("input")
                                .attr("type", "search")
                                .class("min-h-11 min-w-0 flex-1 basis-48 rounded-lg border border-stone-300 bg-white px-3 sm:max-w-xs")
                                .attr("placeholder", "漢字・読みなどで探す")
                                .attr("aria-label", "漢字・読み・例文・意味で探す")
                                .dyn_prop_str("value", move || query.get())
                                .on("input", move |e| query.set(event_target_value(&e))),
                        )
                        .child(dyn_view(move || {
                            if !filtered() {
                                return View::None;
                            }
                            untrack(|| {
                                el("button")
                                    .class("min-h-11 px-1 underline")
                                    .on("click", move |_| {
                                        round.set(None);
                                        query.set(String::new());
                                    })
                                    .text("絞り込みを外す")
                                    .into()
                            })
                        }))
                        .child(
                            el("button")
                                .dyn_class(move || {
                                    format!(
                                        "{} {}",
                                        btn::SMALL,
                                        if hide_kanji.get() { PRESSED } else { "" }
                                    )
                                })
                                .dyn_attr("aria-pressed", move || Some(hide_kanji.get().to_string()))
                                .on("click", move |_| hide_kanji.update(|v| *v = !*v))
                                .dyn_text(move || {
                                    if hide_kanji.get() { "漢字を見る" } else { "漢字を隠す" }.to_string()
                                }),
                        )
                        .child(
                            el("button")
                                .class(btn::SMALL)
                                .dyn_attr("aria-pressed", move || Some(show_all.get().to_string()))
                                .on("click", move |_| toggle_all())
                                .dyn_text(move || {
                                    if show_all.get() {
                                        "例文と意味を閉じる"
                                    } else {
                                        "例文と意味をすべて開く"
                                    }
                                    .to_string()
                                }),
                        ),
                ),
        )
        .child(list_box.on("click", on_click))
        .into()
}

/// カードの表示の状態
#[derive(Clone, Copy, PartialEq, Eq)]
struct CardState {
    /// 例文と意味を開いている
    open: bool,
    /// 「漢字を隠す」
    hide: bool,
    /// 復習リストにある
    review: bool,
}

impl CardState {
    fn li_class(self) -> String {
        format!(
            "{} rounded-2xl border bg-white {}",
            if self.open { "col-span-full" } else { "" },
            if self.review {
                "border-amber-300"
            } else {
                "border-stone-200"
            },
        )
    }

    /// 漢字の代わりに「？」を出す
    fn hidden(self) -> bool {
        self.hide && !self.open
    }
}

/// 作ったカード（li）と、今の表示の状態
struct CardDom {
    q: Question,
    li: web_sys::Element,
    state: CardState,
}

const REVIEW_BADGE: &str =
    r#"<span class="rounded bg-amber-100 px-1.5 py-0.5 text-amber-800">復習</span>"#;

impl CardDom {
    /// 状態が変わったところだけ DOM を直す（押したボタンはそのまま残るので、フォーカスも残る）
    fn update(&mut self, st: CardState) {
        let old = self.state;
        if st == old {
            return;
        }
        self.state = st;
        let li = &self.li;
        let button = li.first_element_child();
        let col = button.as_ref().and_then(|b| b.first_element_child());
        if st.li_class() != old.li_class() {
            li.set_class_name(&st.li_class());
        }
        if st.review != old.review
            && let Some(idspan) = col.as_ref().and_then(|c| c.first_element_child())
        {
            if st.review {
                let _ = idspan.insert_adjacent_html("beforeend", REVIEW_BADGE);
            } else if let Some(b) = idspan.last_element_child() {
                b.remove();
            }
        }
        if st.hidden() != old.hidden()
            && let Some(k) = col
                .as_ref()
                .and_then(|c| c.first_element_child())
                .and_then(|idspan| idspan.next_element_sibling())
        {
            let mut s = String::new();
            kanji_html(&mut s, &self.q.kanji, st);
            k.set_outer_html(&s);
        }
        if st.open != old.open {
            if let Some(b) = &button {
                let _ = b.set_attribute("aria-expanded", if st.open { "true" } else { "false" });
                if let Some(arrow) = b.last_element_child() {
                    arrow.set_text_content(Some(if st.open { "▲" } else { "▼" }));
                }
            }
            if st.open {
                let mut s = String::new();
                detail_html(&mut s, &self.q);
                let _ = li.insert_adjacent_html("beforeend", &s);
            } else if let Some(d) = button.as_ref().and_then(|b| b.next_element_sibling()) {
                d.remove();
            }
        }
    }
}

/// HTML に入れる文字を逃がす
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn kanji_html(s: &mut String, kanji: &str, st: CardState) {
    if st.hidden() {
        *s += r#"<span class="font-serif text-3xl leading-tight font-bold text-stone-300" data-testid="kanji-hidden" aria-label="漢字（隠しています）">？</span>"#;
    } else {
        *s += r#"<span class="font-serif text-3xl leading-tight font-bold break-all" data-testid="kanji">"#;
        *s += &esc(kanji);
        *s += "</span>";
    }
}

/// 例文と意味（開いたとき）。例文は FuruText と同じ形
fn detail_html(s: &mut String, x: &Question) {
    let p = split_furu(&x.furu, &x.yomi);
    *s += &format!(
        r#"<div class="space-y-2 border-t border-stone-100 px-3 pt-2 pb-3" id="detail-{}" data-testid="kanji-detail"><div><p class="text-xs text-stone-500">例文</p><p class="leading-relaxed break-words  text-lg" data-testid="furu">{}<strong class="font-black text-stone-950 underline decoration-amber-400 decoration-4 underline-offset-4">{}</strong>{}</p></div><div><p class="text-xs text-stone-500">意味</p><p data-testid="imi">{}</p></div></div>"#,
        esc(&x.id),
        esc(&p.before),
        esc(&p.bold),
        esc(&p.after),
        esc(&x.imi)
    );
}

/// カード1枚（前の版と同じ形）
fn card_html(s: &mut String, x: &Question, st: CardState) {
    let id = esc(&x.id);
    *s += &format!(
        r#"<li class="{}" data-testid="kanji-card"><button class="flex w-full items-start gap-3 p-3 text-left" aria-expanded="{}" aria-controls="detail-{id}"><span class="flex min-w-0 flex-1 flex-col gap-1"><span class="flex items-center gap-2 text-xs text-stone-500">{id}{}</span>"#,
        st.li_class(),
        st.open,
        if st.review { REVIEW_BADGE } else { "" },
    );
    kanji_html(s, &x.kanji, st);
    *s += &format!(
        r#"<span class="text-sm text-stone-600">{}</span></span><span class="text-stone-400" aria-hidden="true">{}</span></button>"#,
        esc(&x.yomi),
        if st.open { "▲" } else { "▼" }
    );
    if st.open {
        detail_html(s, x);
    }
    *s += "</li>";
}

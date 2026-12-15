//! 出題中の部品（漢字・英単語・練習で共通。前の版の QuizNav・QuizTop・ResultScore・ToolBar・CountPicker・layout/*）

use crate::reactive::{Callback, Rw, Signal, effect};
use kakitori_core::ink::Tool;
use kakitori_core::picker::ALL_QUESTIONS;

use super::{IconName, btn, icon};
use crate::view::{View, el, event_target_value, many};

/// 出題中のいちばん下の主のボタン
#[derive(Clone)]
pub struct MainButton {
    pub label: Signal<String>,
    /// 読み上げ名（見える文字と違うとき）
    pub aria: Signal<Option<&'static str>>,
    pub on_click: Callback<()>,
    pub disabled: Signal<bool>,
    /// 次へ進むボタン（右に › を付ける）
    pub arrow: Signal<bool>,
}

impl MainButton {
    pub fn new(label: impl Into<Signal<String>>, on_click: impl Into<Callback<()>>) -> Self {
        MainButton {
            label: label.into(),
            aria: Signal::stored(None),
            on_click: on_click.into(),
            disabled: Signal::stored(false),
            arrow: Signal::stored(false),
        }
    }
    pub fn disabled(mut self, d: impl Into<Signal<bool>>) -> Self {
        self.disabled = d.into();
        self
    }
    pub fn arrow(mut self, a: impl Into<Signal<bool>>) -> Self {
        self.arrow = a.into();
        self
    }
    pub fn aria(mut self, a: &'static str) -> Self {
        self.aria = Signal::stored(Some(a));
        self
    }
    /// 次へ進むボタン（arrow）のときだけ読み上げ名を付ける
    pub fn aria_if_arrow(mut self, a: &'static str) -> Self {
        let arrow = self.arrow.clone();
        self.aria = Signal::derive(move || arrow.get().then_some(a));
        self
    }
}

/// 出題中のいちばん下のボタンの設定
#[derive(Default)]
pub struct QuizNav {
    /// 前の問題へ。None なら出さない
    pub on_prev: Option<Callback<()>>,
    pub prev_disabled: Signal<bool>,
    /// 分からない。None なら出さない
    pub on_dont_know: Option<Callback<()>>,
    pub dont_know_disabled: Signal<bool>,
    pub main: Option<MainButton>,
}

/// 出題中のいちばん下のボタン（2026-12-08 ユーザー要望「統一感」）。
/// 左から ‹ 前・？ 分からない・主のボタン（次 › など）。ないものは出さず、残りで幅を分ける
pub fn quiz_nav(n: QuizNav) -> View {
    let QuizNav {
        on_prev,
        prev_disabled,
        on_dont_know,
        dont_know_disabled,
        main,
    } = n;
    let cols = [on_prev.is_some(), on_dont_know.is_some(), main.is_some()]
        .iter()
        .filter(|x| **x)
        .count();
    // スマホでも1行に収める
    const NAV: &str = "gap-1 px-1! text-base! whitespace-nowrap sm:text-lg!";
    let grid = match cols {
        3 => "grid gap-2 grid-cols-3",
        2 => "grid gap-2 grid-cols-2",
        _ => "grid gap-2",
    };
    el("div")
        .class(grid)
        .attr("data-testid", "quiz-nav")
        .child(on_prev.map(|f| {
            el("button")
                .class(&format!("{} {NAV}", btn::SECONDARY))
                .dyn_bool_attr("disabled", move || prev_disabled.get())
                .attr("aria-label", "前の問題")
                .on("click", move |_| f.run(()))
                .child(icon(IconName::Prev, "size-5"))
                .text("前")
        }))
        .child(on_dont_know.map(|f| {
            el("button")
                .class(&format!("{} {NAV}", btn::SECONDARY))
                .dyn_bool_attr("disabled", move || dont_know_disabled.get())
                .on("click", move |_| f.run(()))
                .attr("data-testid", "dont-know")
                .child(icon(IconName::DontKnow, "size-5"))
                .text("分からない")
        }))
        .child(main.map(|m| {
            let MainButton {
                label,
                aria,
                on_click,
                disabled,
                arrow,
            } = m;
            el("button")
                .class(&format!("{} {NAV}", btn::PRIMARY))
                .dyn_bool_attr("disabled", move || disabled.get())
                .dyn_attr("aria-label", move || aria.get().map(str::to_string))
                .on("click", move |_| on_click.run(()))
                .dyn_text(move || label.get())
                .show(
                    move || arrow.get(),
                    || icon(IconName::Next, "size-5").into(),
                )
        }))
        .into()
}

/// 出題中の上のバーの設定
#[derive(Default)]
pub struct QuizTop {
    pub on_quit: Callback<()>,
    /// ✕ の読み上げ名（中断・やめる など）。既定は「中断」
    pub quit_label: Option<&'static str>,
    /// いま何問目か（1から）
    pub current: Signal<usize>,
    pub total: Signal<usize>,
    /// 終わった問題の数（棒の長さ）。なければ current - 1
    pub done: Option<Signal<usize>>,
    /// 右に出す小さい文字（第49回 3番・A 空欄（4択） など）
    pub sub: Signal<String>,
    /// 2段目に出すもの（練習の範囲など）
    pub children: Option<View>,
}

/// 出題中の上のバー（2026-12-08 ユーザー要望「統一感」）。
/// 左から ✕（やめる）・「1 / 10」・進みぐあいの棒・何の問題か
pub fn quiz_top(p: QuizTop) -> View {
    let QuizTop {
        on_quit,
        quit_label,
        current,
        total,
        done,
        sub,
        children,
    } = p;
    let quit_label = quit_label.unwrap_or("中断");
    let (c1, t1) = (current.clone(), total.clone());
    let ratio = move || {
        let t = total.get();
        if t == 0 {
            return 0.0;
        }
        let d = done
            .as_ref()
            .map(|d| d.get() as f64)
            .unwrap_or(current.get() as f64 - 1.0);
        (d / t as f64).clamp(0.0, 1.0)
    };
    el("div")
        .class("space-y-1")
        .child(
            el("div")
                .class("flex items-center gap-3")
                .child(
                    el("button")
                        .class(&format!("{} shrink-0 px-0", btn::SMALL))
                        .attr("aria-label", quit_label)
                        .attr("title", quit_label)
                        .on("click", move |_| on_quit.run(()))
                        .child(icon(IconName::Close, "size-6")),
                )
                .child(
                    el("span")
                        .class("shrink-0 text-lg font-bold whitespace-nowrap")
                        .attr("data-testid", "progress")
                        .dyn_text(move || format!("{} / {}", c1.get(), t1.get())),
                )
                .child(
                    el("div")
                        .class("h-2 min-w-8 flex-1 overflow-hidden rounded-full bg-stone-200")
                        .attr("aria-hidden", "true")
                        .child(
                            el("div")
                                .class("h-full bg-stone-900 transition-[width]")
                                .dyn_style("width", move || Some(format!("{}%", ratio() * 100.0))),
                        ),
                )
                .dyn_view(move || {
                    let s = sub.get();
                    (!s.is_empty())
                        .then(|| {
                            el("span")
                                .class("max-w-[45%] shrink-0 truncate text-sm text-stone-500")
                                .attr("data-testid", "quiz-sub")
                                .text(&s)
                        })
                        .into()
                }),
        )
        .child(children)
        .into()
}

/// 結果画面の点数のカード（2026-12-08 ユーザー要望「統一感」）。
/// 上に何をしたか、真ん中に「正解 / 問題数」、下に ○ と × の数と正答率
pub fn result_score(title: Signal<String>, correct: Signal<usize>, total: Signal<usize>) -> View {
    let (c, t) = (correct.clone(), total.clone());
    let wrong = move || t.get().saturating_sub(c.get());
    let (c, t) = (correct.clone(), total.clone());
    let rate = move || {
        let t = t.get();
        if t == 0 {
            0
        } else {
            kakitori_core::format::js_round(c.get() as f64 / t as f64 * 100.0)
        }
    };
    let (w1, w2, r1, r2) = (wrong.clone(), wrong, rate.clone(), rate);
    let (c1, c2, c3) = (correct.clone(), correct.clone(), correct);
    el("div")
        .class("rounded-2xl border-2 border-stone-900 bg-white p-5 text-center")
        .child(
            el("p")
                .class("text-sm font-bold text-stone-500")
                .attr("data-testid", "result-title")
                .dyn_text(move || title.get()),
        )
        .child(
            el("p")
                .class("text-6xl font-black")
                .attr("data-testid", "score")
                .dyn_text(move || c1.get().to_string())
                .child(
                    el("span")
                        .class("ml-1 text-2xl text-stone-500")
                        .dyn_text(move || format!("/ {}", total.get())),
                ),
        )
        .child(
            el("p")
                .class("mt-1 flex justify-center gap-4 text-lg")
                .attr("data-testid", "result-marks")
                .dyn_attr("aria-label", move || {
                    Some(format!(
                        "正解 {}、不正解 {}、正答率 {}%",
                        c2.get(),
                        w1(),
                        r1()
                    ))
                })
                .child(
                    el("span")
                        .class("font-bold text-emerald-700")
                        .dyn_text(move || format!("○ {}", c3.get())),
                )
                .child(
                    el("span")
                        .class("font-bold text-red-700")
                        .dyn_text(move || format!("× {}", w2())),
                )
                .child(el("span").dyn_text(move || format!("{}%", r2()))),
        )
        .into()
}

/// 手書きの道具のバーの設定
pub struct ToolBar {
    pub tool: Signal<Tool>,
    pub can_undo: Signal<bool>,
    pub can_redo: Signal<bool>,
    pub on_tool: Callback<Tool>,
    pub on_undo: Callback<()>,
    pub on_redo: Callback<()>,
    pub on_clear: Callback<()>,
    /// 紙面を動かす「移動」の道具（紙の小テストだけ。仕様書 13.4.1）
    pub hand: Option<(Signal<bool>, Callback<()>)>,
}

/// 手書きの道具のバー。名前はどの幅でも同じ短い名前（2026-12-08 ユーザー要望「統一感」）。
/// 置き場所の幅が狭いとき（スマホ、横向きの右の列）はアイコンの下に出す
pub fn tool_bar(p: ToolBar) -> View {
    const BASE: &str = "inline-flex min-h-11 min-w-11 items-center gap-1.5 rounded-lg border px-3 text-base font-medium select-none disabled:opacity-40 @max-md:min-w-14 @max-md:flex-col @max-md:gap-0 @max-md:px-1.5 @max-md:py-1 @max-md:text-[11px] @max-md:leading-tight";
    const ON: &str = "border-stone-900 bg-stone-900 text-white";
    const OFF: &str = "border-stone-300 bg-white text-stone-800";
    let ToolBar {
        tool,
        can_undo,
        can_redo,
        on_tool,
        on_undo,
        on_redo,
        on_clear,
        hand,
    } = p;
    let hand_on = hand.as_ref().map(|(h, _)| h.clone());
    let is = move |t: Tool| tool.get() == t && !hand_on.as_ref().is_some_and(|h| h.get());
    let item = |b: crate::view::El, icon_name: IconName, label: &'static str| {
        b.child(icon(icon_name, "size-6"))
            .child(el("span").attr("aria-hidden", "true").text(label))
    };
    let tool_button = |t: Tool, aria: &'static str, icon_name: IconName, label: &'static str| {
        let (i1, i2, cb) = (is.clone(), is.clone(), on_tool.clone());
        item(
            el("button")
                .dyn_class(move || format!("{BASE} {}", if i1(t) { ON } else { OFF }))
                .dyn_attr("aria-pressed", move || Some(i2(t).to_string()))
                .attr("aria-label", aria)
                .on("click", move |_| cb.run(t)),
            icon_name,
            label,
        )
    };
    el("div")
        .class("@container")
        .child(
            el("div")
                .class("flex flex-wrap gap-2 @max-md:gap-1.5")
                .attr("role", "toolbar")
                .attr("aria-label", "道具")
                .child(tool_button(Tool::Pen, "ペン", IconName::Pen, "ペン"))
                .child(tool_button(
                    Tool::Eraser,
                    "消しゴム",
                    IconName::Eraser,
                    "消す",
                ))
                .child(hand.map(|(on, toggle)| {
                    let o2 = on.clone();
                    item(
                        el("button")
                            .dyn_class(move || {
                                format!("{BASE} {}", if on.get() { ON } else { OFF })
                            })
                            .dyn_attr("aria-pressed", move || Some(o2.get().to_string()))
                            .attr("aria-label", "移動")
                            .attr("title", "紙面を動かす（2本指でも動かせる）")
                            .on("click", move |_| toggle.run(())),
                        IconName::Hand,
                        "移動",
                    )
                }))
                .child(item(
                    el("button")
                        .class(&format!("{BASE} {OFF}"))
                        .dyn_bool_attr("disabled", move || !can_undo.get())
                        .attr("aria-label", "1つ戻す")
                        .attr("title", "1つ戻す（Ctrl/⌘+Z）")
                        .on("click", move |_| on_undo.run(())),
                    IconName::Undo,
                    "戻す",
                ))
                .child(item(
                    el("button")
                        .class(&format!("{BASE} {OFF}"))
                        .dyn_bool_attr("disabled", move || !can_redo.get())
                        .attr("aria-label", "やり直す")
                        .attr("title", "やり直す（Ctrl/⌘+Shift+Z）")
                        .on("click", move |_| on_redo.run(())),
                    IconName::Redo,
                    "やり直す",
                ))
                .child(item(
                    el("button")
                        .class(&format!("{BASE} {OFF}"))
                        .attr("aria-label", "全部消す")
                        .on("click", move |_| on_clear.run(())),
                    IconName::Clear,
                    "全消去",
                )),
        )
        .into()
}

/// 問題数（5 / 10 / 20 / 30 / すべて / 自由。仕様書 2章）。value の 0 は「すべて」
pub fn count_picker(value: Signal<usize>, max: Signal<usize>, on_change: Callback<usize>) -> View {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum M {
        P(usize),
        All,
        Custom,
    }
    const PRESETS: [usize; 4] = [5, 10, 20, 30];
    // 初期値だけを使う（以後はこの部品の中で持つ）
    let initial = value.get_untracked();
    let mode = Rw::new(if initial == ALL_QUESTIONS {
        M::All
    } else if PRESETS.contains(&initial) {
        M::P(initial)
    } else {
        M::Custom
    });
    let custom = Rw::new(if initial == ALL_QUESTIONS {
        10.0
    } else {
        initial as f64
    });
    effect(move || {
        let n = match mode.get() {
            M::All => ALL_QUESTIONS,
            M::Custom => {
                let c = custom.get();
                let c = if c.is_finite() && c != 0.0 { c } else { 1.0 };
                (c.floor() as i64).max(1) as usize
            }
            M::P(p) => p,
        };
        on_change.run(n);
    });
    let options: Vec<(M, String)> = PRESETS
        .iter()
        .map(|p| (M::P(*p), format!("{p}問")))
        .chain([
            (M::All, "すべて".to_string()),
            (M::Custom, "自由に決める".to_string()),
        ])
        .collect();
    let name = format!("count-{}", crate::dom::new_id());
    let m2 = max.clone();
    many([
        el("div")
            .class("flex flex-wrap items-center gap-x-4 gap-y-1")
            .children(
                options
                    .into_iter()
                    .map(|(v, label)| {
                        let max = max.clone();
                        el("label")
                            .class("flex min-h-11 items-center gap-2")
                            .child(
                                el("input")
                                    .attr("type", "radio")
                                    .attr("name", &name)
                                    .class("size-5")
                                    .dyn_prop_bool("checked", move || mode.get() == v)
                                    .on("change", move |_| mode.set(v)),
                            )
                            .text(&label)
                            .dyn_view(move || {
                                (v == M::All && max.get() > 0)
                                    .then(|| {
                                        el("span")
                                            .class("text-sm text-stone-500")
                                            .text(&format!("（{}問）", max.get()))
                                    })
                                    .into()
                            })
                            .into()
                    })
                    .collect(),
            )
            .show(
                move || mode.get() == M::Custom,
                move || {
                    el("label")
                        .class("flex items-center gap-2")
                        .child(
                            el("input")
                                .attr("type", "number")
                                .attr("min", "1")
                                .class(
                                    "min-h-11 w-24 rounded-lg border border-stone-300 px-2 text-lg",
                                )
                                .attr("aria-label", "問題数")
                                // 数と文字の変換は JS で行う（Rust の f64 の書式と読み取りを英単語のホームの wasm に入れないため）
                                .dyn_prop_str("value", move || {
                                    String::from(
                                        js_sys::Number::from(custom.get_untracked())
                                            .to_string_with_radix(10)
                                            .unwrap_or_default(),
                                    )
                                })
                                .on("input", move |e| {
                                    let n = js_sys::Number::from(wasm_bindgen::JsValue::from(
                                        event_target_value(&e),
                                    ))
                                    .value_of();
                                    custom.set(if n.is_nan() { 0.0 } else { n })
                                }),
                        )
                        .text("問")
                        .into()
                },
            )
            .into(),
        crate::view::dyn_view(move || {
            let (m, v) = (m2.get(), value.get());
            (m > 0 && v != ALL_QUESTIONS && v > m)
                .then(|| {
                    el("p")
                        .class("mt-2 text-sm text-amber-700")
                        .text(&format!("対象が {m} 問なので、{m} 問（全部）を出します。"))
                })
                .into()
        }),
    ])
}

/// 解答画面の並び（仕様書 3.4）。
/// 縦向き: 上から「見出し・道具・本文・キャンバス・移動ボタン」。本文は縦書きなので高さを決めておく。
/// 横向き: キャンバスを左に高さいっぱいで置き、右の列に見出し・道具・本文・移動ボタンをまとめる
pub fn answer_layout(header: View, tools: View, text: View, canvas: View, nav: View) -> View {
    el("div")
        .class("flex h-dvh flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-[max(0.75rem,env(safe-area-inset-bottom))] landscape:grid landscape:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] landscape:grid-rows-[auto_auto_1fr_auto]")
        .child(el("div").class("landscape:col-start-2 landscape:row-start-1").child(header))
        .child(el("div").class("landscape:col-start-2 landscape:row-start-2").child(tools))
        .child(
            el("div")
                .class("min-h-0 portrait:h-[28%] portrait:shrink-0 landscape:col-start-2 landscape:row-start-3")
                .child(text),
        )
        .child(
            el("div")
                .class("min-h-0 portrait:flex-1 landscape:col-start-1 landscape:row-span-4 landscape:row-start-1")
                .child(canvas),
        )
        .child(el("div").class("landscape:col-start-2 landscape:row-start-4").child(nav))
        .into()
}

/// 採点画面の並び（仕様書 3.4、4.1）。基本は「意味・漢字と手書き・本文」の3列。
/// スマホ縦向きだけ、上の段に「意味（左）・本文（右）」、下の段に「漢字と手書き（横並び）」
pub fn grading_layout(meaning: View, answer: View, text: View) -> View {
    el("div")
        .class("grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] grid-rows-[minmax(0,1fr)] gap-3 max-md:portrait:grid-cols-2 max-md:portrait:grid-rows-[minmax(0,1fr)_auto]")
        .child(
            el("section")
                .class("min-h-0 max-md:portrait:col-start-1 max-md:portrait:row-start-1")
                .child(meaning),
        )
        .child(
            el("section")
                .class("flex flex-col items-center justify-center gap-2 max-md:portrait:col-span-2 max-md:portrait:row-start-2 max-md:portrait:flex-row")
                .child(answer),
        )
        .child(
            el("section")
                .class("min-h-0 max-md:portrait:col-start-2 max-md:portrait:row-start-1")
                .child(text),
        )
        .into()
}

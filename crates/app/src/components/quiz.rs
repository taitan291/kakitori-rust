//! 出題中の部品（漢字・英単語・練習で共通。前の版の QuizNav・QuizTop・ResultScore・ToolBar・CountPicker・layout/*）

use crate::reactive::effect;
use kakitori_core::ink::Tool;
use kakitori_core::picker::ALL_QUESTIONS;
use leptos::prelude::*;

use super::{Icon, IconName, btn};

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
        let arrow = self.arrow;
        self.aria = Signal::derive(move || arrow.get().then_some(a));
        self
    }
}

/// 出題中のいちばん下のボタン（2026-12-08 ユーザー要望「統一感」）。
/// 左から ‹ 前・？ 分からない・主のボタン（次 › など）。ないものは出さず、残りで幅を分ける
#[component]
pub fn QuizNav(
    /// 前の問題へ。None なら出さない
    #[prop(optional, into)]
    on_prev: Option<Callback<()>>,
    #[prop(optional, into)] prev_disabled: Signal<bool>,
    /// 分からない。None なら出さない
    #[prop(optional, into)]
    on_dont_know: Option<Callback<()>>,
    #[prop(optional, into)] dont_know_disabled: Signal<bool>,
    #[prop(optional)] main: Option<MainButton>,
) -> impl IntoView {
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
    view! {
        <div class=grid data-testid="quiz-nav">
            {on_prev
                .map(|f| {
                    view! {
                        <button
                            class=format!("{} {NAV}", btn::SECONDARY)
                            disabled=move || prev_disabled.get()
                            aria-label="前の問題"
                            on:click=move |_| f.run(())
                        >
                            <Icon name=IconName::Prev class="size-5" />
                            "前"
                        </button>
                    }
                })}
            {on_dont_know
                .map(|f| {
                    view! {
                        <button
                            class=format!("{} {NAV}", btn::SECONDARY)
                            disabled=move || dont_know_disabled.get()
                            on:click=move |_| f.run(())
                            data-testid="dont-know"
                        >
                            <Icon name=IconName::DontKnow class="size-5" />
                            "分からない"
                        </button>
                    }
                })}
            {main
                .map(|m| {
                    let MainButton { label, aria, on_click, disabled, arrow } = m;
                    view! {
                        <button
                            class=format!("{} {NAV}", btn::PRIMARY)
                            disabled=move || disabled.get()
                            aria-label=move || aria.get()
                            on:click=move |_| on_click.run(())
                        >
                            {move || label.get()}
                            {move || arrow.get().then(|| view! { <Icon name=IconName::Next class="size-5" /> })}
                        </button>
                    }
                })}
        </div>
    }
}

/// 出題中の上のバー（2026-12-08 ユーザー要望「統一感」）。
/// 左から ✕（やめる）・「1 / 10」・進みぐあいの棒・何の問題か
#[component]
pub fn QuizTop(
    #[prop(into)] on_quit: Callback<()>,
    /// ✕ の読み上げ名（中断・やめる など）
    #[prop(default = "中断")]
    quit_label: &'static str,
    /// いま何問目か（1から）
    #[prop(into)]
    current: Signal<usize>,
    #[prop(into)] total: Signal<usize>,
    /// 終わった問題の数（棒の長さ）。なければ current - 1
    #[prop(optional, into)]
    done: Option<Signal<usize>>,
    /// 右に出す小さい文字（第49回 3番・A 空欄（4択） など）
    #[prop(optional, into)]
    sub: Signal<String>,
    /// 2段目に出すもの（練習の範囲など）
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let ratio = move || {
        let t = total.get();
        if t == 0 {
            return 0.0;
        }
        let d = done
            .map(|d| d.get() as f64)
            .unwrap_or(current.get() as f64 - 1.0);
        (d / t as f64).clamp(0.0, 1.0)
    };
    view! {
        <div class="space-y-1">
            <div class="flex items-center gap-3">
                <button
                    class=format!("{} shrink-0 px-0", btn::SMALL)
                    aria-label=quit_label
                    title=quit_label
                    on:click=move |_| on_quit.run(())
                >
                    <Icon name=IconName::Close />
                </button>
                <span class="shrink-0 text-lg font-bold whitespace-nowrap" data-testid="progress">
                    {move || format!("{} / {}", current.get(), total.get())}
                </span>
                <div class="h-2 min-w-8 flex-1 overflow-hidden rounded-full bg-stone-200" aria-hidden="true">
                    <div class="h-full bg-stone-900 transition-[width]" style:width=move || format!("{}%", ratio() * 100.0)></div>
                </div>
                {move || {
                    let s = sub.get();
                    (!s.is_empty())
                        .then(|| {
                            view! {
                                <span class="max-w-[45%] shrink-0 truncate text-sm text-stone-500" data-testid="quiz-sub">
                                    {s}
                                </span>
                            }
                        })
                }}
            </div>
            {children.map(|c| c())}
        </div>
    }
}

/// 結果画面の点数のカード（2026-12-08 ユーザー要望「統一感」）。
/// 上に何をしたか、真ん中に「正解 / 問題数」、下に ○ と × の数と正答率
#[component]
pub fn ResultScore(
    #[prop(into)] title: Signal<String>,
    #[prop(into)] correct: Signal<usize>,
    #[prop(into)] total: Signal<usize>,
) -> impl IntoView {
    let wrong = move || total.get().saturating_sub(correct.get());
    let rate = move || {
        let t = total.get();
        if t == 0 {
            0
        } else {
            kakitori_core::format::js_round(correct.get() as f64 / t as f64 * 100.0)
        }
    };
    view! {
        <div class="rounded-2xl border-2 border-stone-900 bg-white p-5 text-center">
            <p class="text-sm font-bold text-stone-500" data-testid="result-title">
                {move || title.get()}
            </p>
            <p class="text-6xl font-black" data-testid="score">
                {move || correct.get()}
                <span class="ml-1 text-2xl text-stone-500">{move || format!("/ {}", total.get())}</span>
            </p>
            <p
                class="mt-1 flex justify-center gap-4 text-lg"
                data-testid="result-marks"
                aria-label=move || format!("正解 {}、不正解 {}、正答率 {}%", correct.get(), wrong(), rate())
            >
                <span class="font-bold text-emerald-700">{move || format!("○ {}", correct.get())}</span>
                <span class="font-bold text-red-700">{move || format!("× {}", wrong())}</span>
                <span>{move || format!("{}%", rate())}</span>
            </p>
        </div>
    }
}

/// 手書きの道具のバー。名前はどの幅でも同じ短い名前（2026-12-08 ユーザー要望「統一感」）。
/// 置き場所の幅が狭いとき（スマホ、横向きの右の列）はアイコンの下に出す
#[component]
pub fn ToolBar(
    #[prop(into)] tool: Signal<Tool>,
    #[prop(into)] can_undo: Signal<bool>,
    #[prop(into)] can_redo: Signal<bool>,
    #[prop(into)] on_tool: Callback<Tool>,
    #[prop(into)] on_undo: Callback<()>,
    #[prop(into)] on_redo: Callback<()>,
    #[prop(into)] on_clear: Callback<()>,
    /// 紙面を動かす「移動」の道具（紙の小テストだけ。仕様書 13.4.1）
    #[prop(optional, into)]
    hand: Option<(Signal<bool>, Callback<()>)>,
) -> impl IntoView {
    const BASE: &str = "inline-flex min-h-11 min-w-11 items-center gap-1.5 rounded-lg border px-3 text-base font-medium select-none disabled:opacity-40 @max-md:min-w-14 @max-md:flex-col @max-md:gap-0 @max-md:px-1.5 @max-md:py-1 @max-md:text-[11px] @max-md:leading-tight";
    const ON: &str = "border-stone-900 bg-stone-900 text-white";
    const OFF: &str = "border-stone-300 bg-white text-stone-800";
    let hand_on = move || hand.map(|(h, _)| h.get()).unwrap_or(false);
    let item = |icon: IconName, label: &'static str| {
        view! {
            <Icon name=icon class="size-6" />
            <span aria-hidden="true">{label}</span>
        }
    };
    let is = move |t: Tool| tool.get() == t && !hand_on();
    view! {
        <div class="@container">
            <div class="flex flex-wrap gap-2 @max-md:gap-1.5" role="toolbar" aria-label="道具">
                <button
                    class=move || format!("{BASE} {}", if is(Tool::Pen) { ON } else { OFF })
                    aria-pressed=move || is(Tool::Pen).to_string()
                    aria-label="ペン"
                    on:click=move |_| on_tool.run(Tool::Pen)
                >
                    {item(IconName::Pen, "ペン")}
                </button>
                <button
                    class=move || format!("{BASE} {}", if is(Tool::Eraser) { ON } else { OFF })
                    aria-pressed=move || is(Tool::Eraser).to_string()
                    aria-label="消しゴム"
                    on:click=move |_| on_tool.run(Tool::Eraser)
                >
                    {item(IconName::Eraser, "消す")}
                </button>
                {hand
                    .map(|(on, toggle)| {
                        view! {
                            <button
                                class=move || format!("{BASE} {}", if on.get() { ON } else { OFF })
                                aria-pressed=move || on.get().to_string()
                                aria-label="移動"
                                title="紙面を動かす（2本指でも動かせる）"
                                on:click=move |_| toggle.run(())
                            >
                                {item(IconName::Hand, "移動")}
                            </button>
                        }
                    })}
                <button
                    class=format!("{BASE} {OFF}")
                    disabled=move || !can_undo.get()
                    aria-label="1つ戻す"
                    title="1つ戻す（Ctrl/⌘+Z）"
                    on:click=move |_| on_undo.run(())
                >
                    {item(IconName::Undo, "戻す")}
                </button>
                <button
                    class=format!("{BASE} {OFF}")
                    disabled=move || !can_redo.get()
                    aria-label="やり直す"
                    title="やり直す（Ctrl/⌘+Shift+Z）"
                    on:click=move |_| on_redo.run(())
                >
                    {item(IconName::Redo, "やり直す")}
                </button>
                <button class=format!("{BASE} {OFF}") aria-label="全部消す" on:click=move |_| on_clear.run(())>
                    {item(IconName::Clear, "全消去")}
                </button>
            </div>
        </div>
    }
}

/// 問題数（5 / 10 / 20 / 30 / すべて / 自由。仕様書 2章）。value の 0 は「すべて」
#[component]
pub fn CountPicker(
    #[prop(into)] value: Signal<usize>,
    #[prop(into)] max: Signal<usize>,
    #[prop(into)] on_change: Callback<usize>,
) -> impl IntoView {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum M {
        P(usize),
        All,
        Custom,
    }
    const PRESETS: [usize; 4] = [5, 10, 20, 30];
    // 初期値だけを使う（以後はこの部品の中で持つ）
    let initial = value.get_untracked();
    let mode = RwSignal::new(if initial == ALL_QUESTIONS {
        M::All
    } else if PRESETS.contains(&initial) {
        M::P(initial)
    } else {
        M::Custom
    });
    let custom = RwSignal::new(if initial == ALL_QUESTIONS {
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
    view! {
        <div class="flex flex-wrap items-center gap-x-4 gap-y-1">
            {options
                .into_iter()
                .map(|(v, label)| {
                    let name = name.clone();
                    view! {
                        <label class="flex min-h-11 items-center gap-2">
                            <input
                                type="radio"
                                name=name
                                class="size-5"
                                prop:checked=move || mode.get() == v
                                on:change=move |_| mode.set(v)
                            />
                            {label}
                            {move || {
                                (v == M::All && max.get() > 0)
                                    .then(|| view! { <span class="text-sm text-stone-500">{format!("（{}問）", max.get())}</span> })
                            }}
                        </label>
                    }
                })
                .collect_view()}
            <Show when=move || mode.get() == M::Custom>
                <label class="flex items-center gap-2">
                    <input
                        type="number"
                        min="1"
                        class="min-h-11 w-24 rounded-lg border border-stone-300 px-2 text-lg"
                        aria-label="問題数"
                        prop:value=move || custom.get_untracked().to_string()
                        on:input=move |e| custom.set(event_target_value(&e).parse().unwrap_or(0.0))
                    />
                    "問"
                </label>
            </Show>
        </div>
        {move || {
            let (m, v) = (max.get(), value.get());
            (m > 0 && v != ALL_QUESTIONS && v > m)
                .then(|| {
                    view! { <p class="mt-2 text-sm text-amber-700">{format!("対象が {m} 問なので、{m} 問（全部）を出します。")}</p> }
                })
        }}
    }
}

/// 解答画面の並び（仕様書 3.4）。
/// 縦向き: 上から「見出し・道具・本文・キャンバス・移動ボタン」。本文は縦書きなので高さを決めておく。
/// 横向き: キャンバスを左に高さいっぱいで置き、右の列に見出し・道具・本文・移動ボタンをまとめる
#[component]
pub fn AnswerLayout(
    header: AnyView,
    tools: AnyView,
    text: AnyView,
    canvas: AnyView,
    nav: AnyView,
) -> impl IntoView {
    view! {
        <div class="flex h-dvh flex-col gap-3 p-3 pt-[max(0.75rem,env(safe-area-inset-top))] pb-[max(0.75rem,env(safe-area-inset-bottom))] landscape:grid landscape:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] landscape:grid-rows-[auto_auto_1fr_auto]">
            <div class="landscape:col-start-2 landscape:row-start-1">{header}</div>
            <div class="landscape:col-start-2 landscape:row-start-2">{tools}</div>
            <div class="min-h-0 portrait:h-[28%] portrait:shrink-0 landscape:col-start-2 landscape:row-start-3">{text}</div>
            <div class="min-h-0 portrait:flex-1 landscape:col-start-1 landscape:row-span-4 landscape:row-start-1">{canvas}</div>
            <div class="landscape:col-start-2 landscape:row-start-4">{nav}</div>
        </div>
    }
}

/// 採点画面の並び（仕様書 3.4、4.1）。基本は「意味・漢字と手書き・本文」の3列。
/// スマホ縦向きだけ、上の段に「意味（左）・本文（右）」、下の段に「漢字と手書き（横並び）」
#[component]
pub fn GradingLayout(meaning: AnyView, answer: AnyView, text: AnyView) -> impl IntoView {
    view! {
        <div class="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] grid-rows-[minmax(0,1fr)] gap-3 max-md:portrait:grid-cols-2 max-md:portrait:grid-rows-[minmax(0,1fr)_auto]">
            <section class="min-h-0 max-md:portrait:col-start-1 max-md:portrait:row-start-1">{meaning}</section>
            <section class="flex flex-col items-center justify-center gap-2 max-md:portrait:col-span-2 max-md:portrait:row-start-2 max-md:portrait:flex-row">
                {answer}
            </section>
            <section class="min-h-0 max-md:portrait:col-start-2 max-md:portrait:row-start-1">{text}</section>
        </div>
    }
}

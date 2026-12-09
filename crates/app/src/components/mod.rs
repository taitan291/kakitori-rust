//! 漢字・英単語で共通の部品（前の版の src/components）

pub mod grading;
pub mod quiz;
pub mod stats;

use leptos::prelude::*;

use crate::state::pwa::pwa;
use crate::state::speech::{can_speak, speak};

/// ボタンの見た目（指で押しやすい 44px 以上。仕様書 3.4）
pub mod btn {
    pub const PRIMARY: &str = "inline-flex min-h-12 items-center justify-center rounded-xl bg-stone-900 px-5 text-lg font-bold text-white disabled:opacity-40";
    pub const SECONDARY: &str = "inline-flex min-h-12 items-center justify-center rounded-xl border border-stone-300 bg-white px-5 text-lg text-stone-800 disabled:opacity-40";
    pub const DANGER: &str = "inline-flex min-h-12 items-center justify-center rounded-xl bg-red-700 px-5 text-lg font-bold text-white disabled:opacity-40";
    pub const SMALL: &str = "inline-flex min-h-11 min-w-11 items-center justify-center rounded-lg border border-stone-300 bg-white px-3 text-base disabled:opacity-40";
}

/// 白いカードの枠（ホームの案内・設定の区切り・統計の数字など。漢字・英単語で共通）
pub const CARD: &str = "rounded-2xl border border-stone-200 bg-white p-4";

/// 見出しの「‹ 戻る」のリンク（左にアイコン。漢字・英単語・設定で共通）
pub const BACK_LINK: &str =
    "inline-flex min-h-11 items-center rounded-lg border border-stone-300 bg-white pr-3 pl-1 text-base text-stone-700";

/// 切り替えのボタン（btn::SMALL）が押されているとき（一覧の「隠す」など）
pub const PRESSED: &str = "border-stone-900 bg-stone-900 text-white";

/// Material Symbols（Rounded, weight 400）の SVG を同梱して使う。外部への通信なしでオフラインでも出る
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    Pen,
    Eraser,
    Undo,
    Redo,
    Clear,
    Hand,
    ZoomIn,
    ZoomOut,
    FitWidth,
    Pdf,
    Cards,
    Translate,
    Paper,
    Speak,
    Close,
    Prev,
    Next,
    DontKnow,
    Settings,
}

impl IconName {
    fn svg(self) -> &'static str {
        match self {
            IconName::Pen => include_str!("../../icons/stylus.svg"),
            IconName::Eraser => include_str!("../../icons/ink_eraser.svg"),
            IconName::Undo => include_str!("../../icons/undo.svg"),
            IconName::Redo => include_str!("../../icons/redo.svg"),
            IconName::Clear => include_str!("../../icons/delete_sweep.svg"),
            IconName::Hand => include_str!("../../icons/pan_tool.svg"),
            IconName::ZoomIn => include_str!("../../icons/zoom_in.svg"),
            IconName::ZoomOut => include_str!("../../icons/zoom_out.svg"),
            IconName::FitWidth => include_str!("../../icons/fit_width.svg"),
            IconName::Pdf => include_str!("../../icons/picture_as_pdf.svg"),
            IconName::Cards => include_str!("../../icons/style.svg"),
            IconName::Translate => include_str!("../../icons/translate.svg"),
            IconName::Paper => include_str!("../../icons/description.svg"),
            IconName::Speak => include_str!("../../icons/volume_up.svg"),
            IconName::Close => include_str!("../../icons/close.svg"),
            IconName::Prev => include_str!("../../icons/chevron_left.svg"),
            IconName::Next => include_str!("../../icons/chevron_right.svg"),
            IconName::DontKnow => include_str!("../../icons/question_mark.svg"),
            IconName::Settings => include_str!("../../icons/settings.svg"),
        }
    }
}

/// アイコン。大きさは class で決め、色は文字色に合わせる
#[component]
pub fn Icon(name: IconName, #[prop(default = "size-6")] class: &'static str) -> impl IntoView {
    view! { <span class=format!("inline-flex shrink-0 {class} [&>svg]:size-full") inner_html=name.svg()></span> }
}

/// 確認のダイアログ
#[component]
pub fn Dialog(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] title: Signal<String>,
    #[prop(optional)] children: Option<ChildrenFn>,
    #[prop(into)] actions: ViewFn,
) -> impl IntoView {
    let children = StoredValue::new(children);
    let actions = StoredValue::new(actions);
    view! {
        <Show when=move || open.get()>
            <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" role="presentation">
                <div
                    class="w-full max-w-md rounded-2xl bg-white p-5 shadow-xl"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="dialog-title"
                >
                    <h2 id="dialog-title" class="mb-3 text-lg font-bold">
                        {move || title.get()}
                    </h2>
                    {children.with_value(|c| c.as_ref().map(|c| view! { <div class="mb-4 text-stone-700">{c()}</div> }))}
                    <div class="flex flex-wrap justify-end gap-2">{move || actions.with_value(|a| a.run())}</div>
                </div>
            </div>
        </Show>
    }
}

/// データを読み込むまでの表示と、読み込めなかったときの表示（漢字・英単語で共通）
#[component]
pub fn LoadGate(
    /// 読み込めなかったときの説明（空なら問題なし）
    #[prop(into)]
    error: Signal<String>,
    /// 例: "英単語のデータを読み込めませんでした"
    error_title: &'static str,
    #[prop(into)] ready: Signal<bool>,
    children: ChildrenFn,
) -> impl IntoView {
    let children = StoredValue::new(children);
    move || {
        let e = error.get();
        if !e.is_empty() {
            view! {
                <main class="p-6">
                    <p class="text-red-700" role="alert">
                        {format!("{error_title}: {e}")}
                    </p>
                    <button class=format!("{} mt-4", btn::SECONDARY) on:click=|_| crate::dom::reload()>
                        "再読み込み"
                    </button>
                </main>
            }
            .into_any()
        } else if !ready.get() {
            view! { <main class="flex min-h-full items-center justify-center p-6 text-stone-500">"読み込み中…"</main> }
                .into_any()
        } else {
            children.with_value(|c| c()).into_any()
        }
    }
}

/// 採点前の回があるときの「再開 / 破棄」（漢字・英単語のホーム。仕様書 4.4、13.4）
#[component]
pub fn PendingBanner(
    /// 例: "途中の回（10 問）があります。"
    #[prop(into)]
    text: Signal<String>,
    #[prop(into)] on_resume: Callback<()>,
    #[prop(into)] on_discard: Callback<()>,
) -> impl IntoView {
    view! {
        <div class="rounded-2xl border border-sky-300 bg-sky-50 p-4" role="status">
            <p class="mb-2">{move || text.get()}</p>
            <div class="flex gap-2">
                <button class=btn::PRIMARY on:click=move |_| on_resume.run(())>
                    "続きから再開する"
                </button>
                <button class=btn::SECONDARY on:click=move |_| on_discard.run(())>
                    "破棄する"
                </button>
            </div>
        </div>
    }
}

/// 画面の見出し（漢字・英単語・設定で共通）。左に戻る先と題、右に設定へのリンク。
/// children は題の横に出すもの（テストの印・件数など）、actions は右に出す操作
#[component]
pub fn ScreenHeader(
    #[prop(into)] title: Signal<String>,
    /// 戻る先（#/kanji など）。なければ出さない
    #[prop(optional)]
    back: Option<&'static str>,
    #[prop(default = "戻る")] back_label: &'static str,
    /// ホーム・トップの大きい題にする
    #[prop(optional)]
    large: bool,
    /// 右に「設定」へのリンクを出す
    #[prop(optional)]
    settings: bool,
    #[prop(optional)] children: Option<Children>,
    #[prop(optional)] actions: Option<Children>,
) -> impl IntoView {
    view! {
        <header class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
            <div class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2">
                {back
                    .map(|b| {
                        view! {
                            <a href=b class=BACK_LINK>
                                <Icon name=IconName::Prev class="size-5" />
                                {back_label}
                            </a>
                        }
                    })}
                <h1 class=if large { "font-bold text-2xl" } else { "font-bold text-xl" }>{move || title.get()}</h1>
                {children.map(|c| c())}
            </div>
            {actions.map(|c| c())}
            {settings
                .then(|| {
                    view! {
                        <a
                            href="#/settings"
                            class="inline-flex size-11 items-center justify-center rounded-lg text-stone-600"
                            aria-label="設定"
                            title="設定"
                        >
                            <Icon name=IconName::Settings class="size-7" />
                        </a>
                    }
                })}
        </header>
    }
}

/// 「〜問で始める」などのボタンを、画面の下に固定して出す。
/// スマホでは横いっぱい、広い画面では右寄せ。主のボタンを最後に置く
#[component]
pub fn StartBar(children: Children) -> impl IntoView {
    view! {
        <div class="sticky bottom-0 z-10 -mx-4 border-t border-stone-200 bg-stone-50/95 px-4 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] backdrop-blur-sm">
            <div class="mx-auto flex flex-col-reverse gap-2 *:max-sm:w-full sm:flex-row sm:justify-end">
                {children()}
            </div>
        </div>
    }
}

/// 統計の数字のカード（漢字・英単語の統計で共通）
#[component]
pub fn StatCard(
    label: &'static str,
    /// 大きく出す値。children を渡したときは使わない
    #[prop(optional, into)]
    value: Option<Signal<String>>,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(default = "")] class: &'static str,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class=format!("{CARD} {class}")>
            <p class="text-sm text-stone-500">{label}</p>
            {match children {
                Some(c) => c().into_any(),
                None => {
                    view! {
                        <p class="text-2xl font-bold" data-testid=testid>
                            {move || value.map(|v| v.get()).unwrap_or_default()}
                        </p>
                    }
                        .into_any()
                }
            }}
        </div>
    }
}

/// 画面の中の切り替え（統計の「まとめ / 苦手 / 1つずつ」など。漢字・英単語で共通）
#[component]
pub fn TabBar<K>(tabs: Vec<(K, &'static str)>, #[prop(into)] value: Signal<K>, #[prop(into)] on_change: Callback<K>) -> impl IntoView
where
    K: Copy + PartialEq + Send + Sync + 'static,
{
    view! {
        <div class="flex flex-wrap gap-2" role="tablist">
            {tabs
                .into_iter()
                .map(|(k, label)| {
                    view! {
                        <button
                            role="tab"
                            aria-selected=move || (value.get() == k).to_string()
                            class=move || {
                                if value.get() == k {
                                    "min-h-11 rounded-lg border px-4 border-stone-900 bg-stone-900 text-white"
                                } else {
                                    "min-h-11 rounded-lg border px-4 border-stone-300 bg-white"
                                }
                            }
                            on:click=move |_| on_change.run(k)
                        >
                            {label}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// 新しい版があるときの案内（トップ・漢字と英単語のホーム）
#[component]
pub fn UpdateBanner() -> impl IntoView {
    let p = pwa();
    view! {
        <Show when=move || p.need_refresh.get()>
            <div class="flex flex-wrap items-center gap-3 rounded-2xl border border-emerald-300 bg-emerald-50 p-4" role="status">
                <p>"新しい版があります。"</p>
                <button class=btn::SECONDARY on:click=move |_| p.apply_update()>
                    "更新する"
                </button>
            </div>
        </Show>
    }
}

/// 英語を読み上げるボタン（🔊）。読み上げに対応していない端末では出さない
#[component]
pub fn SpeakButton(
    #[prop(into)] text: Signal<String>,
    #[prop(into)] label: Signal<String>,
    #[prop(default = "")] class: &'static str,
) -> impl IntoView {
    can_speak().then(|| {
        view! {
            <button
                type="button"
                class=format!(
                    "inline-flex size-11 shrink-0 items-center justify-center rounded-full text-stone-600 hover:bg-stone-200 active:bg-stone-300 {class}",
                )
                aria-label=move || label.get()
                title=move || label.get()
                data-testid="speak"
                on:click=move |_| speak(&text.get_untracked())
            >
                <Icon name=IconName::Speak class="size-6" />
            </button>
        }
    })
}

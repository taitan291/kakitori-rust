//! 漢字・英単語で共通の部品（前の版の src/components）

pub mod grading;
pub mod quiz;
pub mod stats;

use crate::reactive::{Callback, Signal};
use crate::state::pwa::pwa;
use crate::state::speech::{can_speak, speak};
use crate::view::{El, View, dyn_view, el, show, untrack};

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
pub const BACK_LINK: &str = "inline-flex min-h-11 items-center rounded-lg border border-stone-300 bg-white pr-3 pl-1 text-base text-stone-700";

/// 切り替えのボタン（btn::SMALL）が押されているとき（一覧の「隠す」など）
pub const PRESSED: &str = "border-stone-900 bg-stone-900 text-white";

/// Material Symbols（Rounded, weight 400）の SVG を同梱して使う。外部への通信なしでオフラインでも出る
/// アイコンの SVG。名前ごとの定数にしておき、使う画面の wasm にだけ入るようにする
/// （1つの match にまとめると、どこかで1つ使うだけで全部が最初に読む wasm に入る。screens/split.rs）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconName(&'static str);

#[allow(non_upper_case_globals)]
impl IconName {
    pub const Pen: IconName = IconName(include_str!("../../icons/stylus.svg"));
    pub const Eraser: IconName = IconName(include_str!("../../icons/ink_eraser.svg"));
    pub const Undo: IconName = IconName(include_str!("../../icons/undo.svg"));
    pub const Redo: IconName = IconName(include_str!("../../icons/redo.svg"));
    pub const Clear: IconName = IconName(include_str!("../../icons/delete_sweep.svg"));
    pub const Hand: IconName = IconName(include_str!("../../icons/pan_tool.svg"));
    pub const ZoomIn: IconName = IconName(include_str!("../../icons/zoom_in.svg"));
    pub const ZoomOut: IconName = IconName(include_str!("../../icons/zoom_out.svg"));
    pub const FitWidth: IconName = IconName(include_str!("../../icons/fit_width.svg"));
    pub const Pdf: IconName = IconName(include_str!("../../icons/picture_as_pdf.svg"));
    pub const Cards: IconName = IconName(include_str!("../../icons/style.svg"));
    pub const Translate: IconName = IconName(include_str!("../../icons/translate.svg"));
    pub const Paper: IconName = IconName(include_str!("../../icons/description.svg"));
    pub const Speak: IconName = IconName(include_str!("../../icons/volume_up.svg"));
    pub const Close: IconName = IconName(include_str!("../../icons/close.svg"));
    pub const Prev: IconName = IconName(include_str!("../../icons/chevron_left.svg"));
    pub const Next: IconName = IconName(include_str!("../../icons/chevron_right.svg"));
    pub const DontKnow: IconName = IconName(include_str!("../../icons/question_mark.svg"));
    pub const Settings: IconName = IconName(include_str!("../../icons/settings.svg"));

    pub fn svg(self) -> &'static str {
        self.0
    }
}

/// アイコン。大きさは class で決め、色は文字色に合わせる
pub fn icon(name: IconName, class: &str) -> El {
    el("span")
        .class(&format!("inline-flex shrink-0 {class} [&>svg]:size-full"))
        .inner_html(name.svg())
}

/// 確認のダイアログ
pub fn dialog(
    open: impl Fn() -> bool + 'static,
    title: impl Fn() -> String + 'static,
    children: Option<std::rc::Rc<dyn Fn() -> View>>,
    actions: impl Fn() -> View + 'static,
) -> View {
    let title = std::rc::Rc::new(title);
    let actions = std::rc::Rc::new(actions);
    show(open, move || {
        let title = title.clone();
        let actions = actions.clone();
        el("div")
            .class("fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4")
            .attr("role", "presentation")
            .child(
                el("div")
                    .class("w-full max-w-md rounded-2xl bg-white p-5 shadow-xl")
                    .attr("role", "dialog")
                    .attr("aria-modal", "true")
                    .attr("aria-labelledby", "dialog-title")
                    .child(
                        el("h2")
                            .id("dialog-title")
                            .class("mb-3 text-lg font-bold")
                            .dyn_text(move || title()),
                    )
                    .child(
                        children
                            .as_ref()
                            .map(|c| el("div").class("mb-4 text-stone-700").child(c())),
                    )
                    .child(
                        el("div")
                            .class("flex flex-wrap justify-end gap-2")
                            .dyn_view(move || actions()),
                    ),
            )
            .into()
    })
}

/// データを読み込むまでの表示と、読み込めなかったときの表示（漢字・英単語で共通）
pub fn load_gate(
    // 読み込めなかったときの説明（空なら問題なし）
    error: impl Fn() -> String + 'static,
    // 例: "英単語のデータを読み込めませんでした"
    error_title: &'static str,
    ready: impl Fn() -> bool + 'static,
    children: impl Fn() -> View + 'static,
) -> View {
    dyn_view(move || {
        let e = error();
        if !e.is_empty() {
            el("main")
                .class("p-6")
                .child(
                    el("p")
                        .class("text-red-700")
                        .attr("role", "alert")
                        .text(&format!("{error_title}: {e}")),
                )
                .child(
                    el("button")
                        .class(&format!("{} mt-4", btn::SECONDARY))
                        .on("click", |_| crate::dom::reload())
                        .text("再読み込み"),
                )
                .into()
        } else if !ready() {
            el("main")
                .class("flex min-h-full items-center justify-center p-6 text-stone-500")
                .text("読み込み中…")
                .into()
        } else {
            untrack(&children)
        }
    })
}

/// 採点前の回があるときの「再開 / 破棄」（漢字・英単語のホーム。仕様書 4.4、13.4）
pub fn pending_banner(
    text: Signal<String>,
    on_resume: Callback<()>,
    on_discard: Callback<()>,
) -> View {
    el("div")
        .class("rounded-2xl border border-sky-300 bg-sky-50 p-4")
        .attr("role", "status")
        .child(el("p").class("mb-2").dyn_text(move || text.get()))
        .child(
            el("div")
                .class("flex gap-2")
                .child(
                    el("button")
                        .class(btn::PRIMARY)
                        .on("click", move |_| on_resume.run(()))
                        .text("続きから再開する"),
                )
                .child(
                    el("button")
                        .class(btn::SECONDARY)
                        .on("click", move |_| on_discard.run(()))
                        .text("破棄する"),
                ),
        )
        .into()
}

/// 画面の見出し（漢字・英単語・設定で共通）。左に戻る先と題、右に設定へのリンク。
/// children は題の横に出すもの（テストの印・件数など）、actions は右に出す操作
#[derive(Default)]
pub struct Header {
    pub title: Signal<String>,
    /// 戻る先（#/kanji など）。なければ出さない
    pub back: Option<&'static str>,
    /// 戻るリンクの文字（なければ「戻る」）
    pub back_label: Option<&'static str>,
    /// ホーム・トップの大きい題にする
    pub large: bool,
    /// 右に「設定」へのリンクを出す
    pub settings: bool,
    pub children: Option<View>,
    pub actions: Option<View>,
}

pub fn screen_header(h: Header) -> View {
    let title = h.title;
    el("header")
        .class("flex flex-wrap items-center justify-between gap-x-3 gap-y-2")
        .child(
            el("div")
                .class("flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2")
                .child(h.back.map(|b| {
                    el("a")
                        .attr("href", b)
                        .class(BACK_LINK)
                        .child(icon(IconName::Prev, "size-5"))
                        .text(h.back_label.unwrap_or("戻る"))
                }))
                .child(
                    el("h1")
                        .class(if h.large {
                            "font-bold text-2xl"
                        } else {
                            "font-bold text-xl"
                        })
                        .dyn_text(move || title.get()),
                )
                .child(h.children),
        )
        .child(h.actions)
        .child(h.settings.then(|| {
            el("a")
                .attr("href", "#/settings")
                .class("inline-flex size-11 items-center justify-center rounded-lg text-stone-600")
                .attr("aria-label", "設定")
                .attr("title", "設定")
                .child(icon(IconName::Settings, "size-7"))
        }))
        .into()
}

/// 「〜問で始める」などのボタンを、画面の下に固定して出す。
/// スマホでは横いっぱい、広い画面では右寄せ。主のボタンを最後に置く
pub fn start_bar(children: View) -> View {
    el("div")
        .class("sticky bottom-0 z-10 -mx-4 border-t border-stone-200 bg-stone-50/95 px-4 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] backdrop-blur-sm")
        .child(
            el("div")
                .class("mx-auto flex flex-col-reverse gap-2 *:max-sm:w-full sm:flex-row sm:justify-end")
                .child(children),
        )
        .into()
}

/// 画面の中の切り替え（統計の「まとめ / 苦手 / 1つずつ」など。漢字・英単語で共通）
pub fn tab_bar<K: Copy + PartialEq + 'static>(
    tabs: Vec<(K, &'static str)>,
    value: Signal<K>,
    on_change: Callback<K>,
) -> View {
    el("div")
        .class("flex flex-wrap gap-2")
        .attr("role", "tablist")
        .children(
            tabs.into_iter()
                .map(|(k, label)| {
                    let (v1, v2, cb) = (value.clone(), value.clone(), on_change.clone());
                    el("button")
                        .attr("role", "tab")
                        .dyn_attr("aria-selected", move || Some((v1.get() == k).to_string()))
                        .dyn_class(move || {
                            if v2.get() == k {
                                "min-h-11 rounded-lg border px-4 border-stone-900 bg-stone-900 text-white"
                            } else {
                                "min-h-11 rounded-lg border px-4 border-stone-300 bg-white"
                            }
                            .to_string()
                        })
                        .on("click", move |_| cb.run(k))
                        .text(label)
                        .into()
                })
                .collect(),
        )
        .into()
}

/// 新しい版があるときの案内（トップ・漢字と英単語のホーム）
pub fn update_banner() -> View {
    let p = pwa();
    show(
        move || p.need_refresh.get(),
        move || {
            el("div")
                .class("flex flex-wrap items-center gap-3 rounded-2xl border border-emerald-300 bg-emerald-50 p-4")
                .attr("role", "status")
                .child(el("p").text("新しい版があります。"))
                .child(
                    el("button")
                        .class(btn::SECONDARY)
                        .on("click", move |_| p.apply_update())
                        .text("更新する"),
                )
                .into()
        },
    )
}

/// 英語を読み上げるボタン（🔊）。読み上げに対応していない端末では出さない
pub fn speak_button(text: Signal<String>, label: Signal<String>, class: &str) -> View {
    crate::state::speech::init();
    if !can_speak() {
        return View::None;
    }
    let l2 = label.clone();
    el("button")
        .attr("type", "button")
        .class(&format!(
            "inline-flex size-11 shrink-0 items-center justify-center rounded-full text-stone-600 hover:bg-stone-200 active:bg-stone-300 {class}",
        ))
        .dyn_attr("aria-label", move || Some(label.get()))
        .dyn_attr("title", move || Some(l2.get()))
        .attr("data-testid", "speak")
        .on("click", move |_| speak(&text.get_untracked()))
        .child(icon(IconName::Speak, "size-6"))
        .into()
}

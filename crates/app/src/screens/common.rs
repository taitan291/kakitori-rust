//! 漢字・英単語で共通の画面（トップ・設定・試し書き・JSONの読み込み・クリア）

use kakitori_core::backup::{
    BackupData, BackupKind, MergePlan, ParseBackupError, backup_contents, collect_backups,
    parse_backup, plan_merge,
};
use kakitori_core::ink::{ERASER_WIDTH, Op, PenWidth, Tool, clear_all, redo_step, undo_step};
use kakitori_core::types::{Attempt, Session};
use kakitori_core::vocab::records::{VocabAttempt, VocabSession};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::ui::fmt_locale;
use crate::components::quiz::ToolBar;
use crate::components::{BACK_LINK, CARD, Dialog, Icon, IconName, ScreenHeader, UpdateBanner, btn};
use crate::handwriting::HandwritingCanvas;
use crate::handwriting::renderer::{render_ops, setup_canvas};
use crate::state::export::{ExportResult, export_backup, last_export_at};
use crate::state::kanji::history;
use crate::state::quiz::{kanji_quiz, vocab_quiz};
use crate::state::settings::{settings, update_settings};
use crate::state::spawn;
use crate::state::vocab::vocab_history;

/// トップ: 漢字か英単語かを選ぶ（仕様書 2章、13.1）
#[component]
pub fn TopScreen() -> impl IntoView {
    const TILE: &str = "flex min-h-40 flex-col items-center justify-center gap-2 rounded-3xl border-2 border-stone-900 bg-white p-6 shadow-[4px_4px_0_#1c1917] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none";
    view! {
        <div class="mx-auto max-w-2xl space-y-6 p-4 pt-[max(1rem,env(safe-area-inset-top))]">
            <ScreenHeader title="書き取りの勉強" large=true settings=true />
            <UpdateBanner />
            <nav class="grid gap-4 sm:grid-cols-2" aria-label="勉強するもの">
                <a href="#/kanji" class=TILE>
                    <span class="font-serif text-6xl font-bold" aria-hidden="true">
                        "漢"
                    </span>
                    <span class="text-2xl font-bold">"漢字"</span>
                    <span class="text-sm text-stone-500">"国語の漢字の書き取り"</span>
                </a>
                <a href="#/en" class=TILE>
                    <span class="text-6xl font-bold" aria-hidden="true">
                        "Aa"
                    </span>
                    <span class="text-2xl font-bold">"英単語"</span>
                    <span class="text-sm text-stone-500">"COCET英単語のテストと練習"</span>
                </a>
            </nav>
        </div>
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PersistState {
    Persisted,
    NotPersisted,
    Unsupported,
}

async fn persist_state() -> PersistState {
    let nav = crate::dom::window().navigator();
    let Ok(s) = js_sys::Reflect::get(&nav, &"storage".into()) else {
        return PersistState::Unsupported;
    };
    if s.is_undefined() || !js_sys::Reflect::has(&s, &"persist".into()).unwrap_or(false) {
        return PersistState::Unsupported;
    }
    let s: web_sys::StorageManager = s.unchecked_into();
    let check = async {
        if JsFuture::from(s.persisted().ok()?).await.ok()?.as_bool()? {
            return Some(true);
        }
        JsFuture::from(s.persist().ok()?).await.ok()?.as_bool()
    };
    match check.await {
        Some(true) => PersistState::Persisted,
        _ => PersistState::NotPersisted,
    }
}

/// 設定・データ管理
#[component]
pub fn SettingsScreen() -> impl IntoView {
    let message = RwSignal::new(String::new());
    let import_open = RwSignal::new(false);
    let clear_open = RwSignal::new(false);
    let persist = RwSignal::new(None::<PersistState>);
    let last_kanji = RwSignal::new(last_export_at(BackupKind::Kanji));
    let last_vocab = RwSignal::new(last_export_at(BackupKind::Vocab));
    spawn(async move {
        let _ = vocab_history().load().await;
    });
    spawn(async move { persist.set(Some(persist_state().await)) });

    let do_export = move |kind: BackupKind| {
        spawn(async move {
            let r = export_backup(&[kind]).await;
            let label = if kind == BackupKind::Kanji {
                "漢字"
            } else {
                "英単語"
            };
            message.set(if r == ExportResult::Cancelled {
                String::new()
            } else {
                format!("{label}の記録を書き出しました。")
            });
            last_kanji.set(last_export_at(BackupKind::Kanji));
            last_vocab.set(last_export_at(BackupKind::Vocab));
        });
    };
    let when = |d: Option<f64>| d.map(fmt_locale).unwrap_or_else(|| "まだ".into());
    let s = settings();

    view! {
        <div class="mx-auto max-w-2xl space-y-6 p-4 pb-16">
            <ScreenHeader title="設定・データ管理" back="#/" />
            {move || {
                let m = message.get();
                (!m.is_empty()).then(|| view! { <p class="rounded-xl bg-emerald-50 p-3 text-emerald-800" role="status">{m}</p> })
            }}
            <section class=format!("{CARD} space-y-4")>
                <h2 class="font-bold">"手書き"</h2>
                <label class="flex min-h-11 items-start gap-3">
                    <input
                        type="checkbox"
                        class="mt-1 size-5 shrink-0"
                        prop:checked=move || s.with(|s| s.pen_only)
                        on:change=move |e| {
                            let v = event_target_checked(&e);
                            update_settings(|s| s.pen_only = v)
                        }
                    />
                    <span>
                        "ペン入力のみ（Apple Pencil）"
                        <span class="block text-sm text-stone-500">"手のひらや指が画面に触れても線が出ません"</span>
                    </span>
                </label>
                <fieldset class="flex flex-wrap items-center gap-4">
                    <legend class="mb-1">"ペンの太さ"</legend>
                    {PenWidth::ALL
                        .iter()
                        .map(|&w| {
                            let label = match w {
                                PenWidth::Thin => "細い",
                                PenWidth::Normal => "ふつう",
                                PenWidth::Thick => "太い",
                            };
                            view! {
                                <label class="flex min-h-11 items-center gap-2">
                                    <input
                                        type="radio"
                                        name="pen-width"
                                        class="size-5"
                                        prop:checked=move || s.with(|s| s.pen_width == w)
                                        on:change=move |_| update_settings(|s| s.pen_width = w)
                                    />
                                    {label}
                                </label>
                            }
                        })
                        .collect_view()}
                </fieldset>
                <a href="#/trial" class="text-stone-600 underline">
                    "試し書きする"
                </a>
            </section>

            <section class=format!("{CARD} space-y-2")>
                <h2 class="font-bold">"採点"</h2>
                <label class="flex min-h-11 items-start gap-3">
                    <input
                        type="checkbox"
                        class="mt-1 size-5 shrink-0"
                        prop:checked=move || s.with(|s| s.grade_each)
                        on:change=move |e| {
                            let v = event_target_checked(&e);
                            update_settings(|s| s.grade_each = v)
                        }
                    />
                    <span>
                        "1問ずつ採点する"
                        <span class="block text-sm text-stone-500">"漢字の出題と、英単語の書いて答えるテストで使います"</span>
                    </span>
                </label>
                <p class="text-sm text-stone-500">
                    "オンのときは、1問書くごとに「答え合わせ」で正しい答えを見て○×を付けます。オフのときは、全部書いてからまとめて採点します。紙面の小テストは、いつもまとめて採点です。途中の回には効かず、次の回から変わります。"
                </p>
            </section>

            <section class=format!("{CARD} space-y-3")>
                <h2 class="font-bold">"データ"</h2>
                <p class="text-sm text-stone-600">
                    {move || {
                        format!(
                            "解答記録 漢字 {} 件・英単語 {} 件",
                            history().attempts.with(Vec::len),
                            vocab_history().attempts.with(Vec::len),
                        )
                    }}
                </p>
                <p class="text-sm text-stone-600" data-testid="last-export">
                    {move || format!("最後の書き出し: 漢字 {} ／ 英単語 {}", when(last_kanji.get()), when(last_vocab.get()))}
                </p>
                <div class="flex flex-wrap gap-2">
                    <button class=btn::SECONDARY on:click=move |_| do_export(BackupKind::Kanji)>
                        "漢字のJSONを書き出す"
                    </button>
                    <button class=btn::SECONDARY on:click=move |_| do_export(BackupKind::Vocab)>
                        "英単語のJSONを書き出す"
                    </button>
                    <button class=btn::SECONDARY on:click=move |_| import_open.set(true)>
                        "JSONを読み込む（統合）"
                    </button>
                </div>
                <p class="text-sm text-stone-600">
                    "漢字と英単語は別々のファイルになります。読み込むときは、何個かまとめて選べます。前の、漢字と英単語が一緒のファイルも読めます。"
                </p>
                <p class="text-sm text-stone-600" data-testid="persist">
                    {move || {
                        format!(
                            "データの保護: {}",
                            match persist.get() {
                                None => "確認中…",
                                Some(PersistState::Persisted) => "オン（ブラウザが記録を勝手に消すことはありません）",
                                Some(PersistState::NotPersisted) => {
                                    "オフ。ホーム画面に追加して開くと、記録が消えにくくなります"
                                }
                                Some(PersistState::Unsupported) => "このブラウザでは確認できません",
                            },
                        )
                    }}
                </p>
            </section>

            <section class="space-y-3 rounded-2xl border border-red-200 bg-white p-4">
                <p class="text-sm text-stone-600">"解答記録・復習リスト・途中の回を消します。設定と問題データは残ります。"</p>
                <button class=btn::DANGER on:click=move |_| clear_open.set(true)>
                    "統計データをクリア…"
                </button>
            </section>

            <section class="text-sm">
                <a href="/logout" rel="external" class="text-stone-500 underline">
                    "ログアウト"
                </a>
            </section>
        </div>
        <ImportDialog open=import_open on_close=move |_| import_open.set(false) on_done=move |m| message.set(m) />
        <ClearDialog open=clear_open on_close=move |_| clear_open.set(false) on_done=move |m| message.set(m) />
    }
}

/// 読み込んだファイルの名前と中身
#[derive(Debug, Clone, PartialEq)]
struct PickedFile {
    name: String,
    label: &'static str,
}

fn parse_error_message(e: &ParseBackupError) -> &'static str {
    match e {
        ParseBackupError::NotJson => "JSONファイルとして読めませんでした。",
        ParseBackupError::Format => "このアプリのバックアップファイルではありません。",
        ParseBackupError::Newer => {
            "新しい版のアプリで書き出されたファイルです。アプリを更新してください（再読み込み）。"
        }
        ParseBackupError::Invalid(_) => "ファイルの中身が壊れています。",
    }
}

fn content_label(d: &BackupData) -> &'static str {
    match backup_contents(d) {
        (true, true) => "漢字と英単語",
        (_, true) => "英単語",
        _ => "漢字",
    }
}

/// JSONの読み込み（統合）。追加される件数と重複件数を見せてから反映する（仕様書 7.4）。
/// 漢字のファイル・英単語のファイル・前の一緒のファイルのどれでも読め、いくつか選んでまとめて読める
#[component]
fn ImportDialog(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<String>,
) -> impl IntoView {
    let files = RwSignal::new(Vec::<PickedFile>::new());
    let plan = RwSignal::new(None::<MergePlan<Session, Attempt>>);
    let vocab_plan = RwSignal::new(None::<MergePlan<VocabSession, VocabAttempt>>);
    let error = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let input_ref = NodeRef::<leptos::html::Input>::new();

    let reset = move || {
        files.set(Vec::new());
        plan.set(None);
        vocab_plan.set(None);
        error.set(String::new());
        if let Some(i) = input_ref.get_untracked() {
            i.set_value("");
        }
        on_close.run(());
    };

    let on_file = move |e: web_sys::Event| {
        let Some(input) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let picked: Vec<web_sys::File> = input
            .files()
            .map(|fl| (0..fl.length()).filter_map(|i| fl.get(i)).collect())
            .unwrap_or_default();
        files.set(Vec::new());
        plan.set(None);
        vocab_plan.set(None);
        error.set(String::new());
        if picked.is_empty() {
            return;
        }
        spawn(async move {
            let many = picked.len() > 1;
            let mut parsed = Vec::new();
            let mut list = Vec::new();
            for f in &picked {
                let text = JsFuture::from(f.text())
                    .await
                    .ok()
                    .and_then(|v| v.as_string())
                    .unwrap_or_default();
                match parse_backup(&text) {
                    Ok(d) => {
                        list.push(PickedFile {
                            name: f.name(),
                            label: content_label(&d),
                        });
                        parsed.push(d);
                    }
                    Err(e) => {
                        let m = parse_error_message(&e);
                        error.set(if many {
                            format!("{}: {m}", f.name())
                        } else {
                            m.to_string()
                        });
                        return;
                    }
                }
            }
            files.set(list);
            let all = collect_backups(&parsed);
            let has: Vec<(bool, bool)> = parsed.iter().map(backup_contents).collect();
            if has.iter().any(|c| c.0) {
                let h = history();
                plan.set(Some(h.sessions.with_untracked(|s| {
                    h.attempts.with_untracked(|a| {
                        plan_merge(s, a, &all.kanji_sessions, &all.kanji_attempts)
                    })
                })));
            }
            if has.iter().any(|c| c.1) {
                let vh = vocab_history();
                let _ = vh.load().await;
                vocab_plan.set(Some(vh.sessions.with_untracked(|s| {
                    vh.attempts.with_untracked(|a| {
                        plan_merge(s, a, &all.vocab.sessions, &all.vocab.attempts)
                    })
                })));
            }
        });
    };

    let add_count = move || {
        plan.with(|p| {
            p.as_ref()
                .map_or(0, |p| p.new_attempts.len() + p.new_sessions.len())
        }) + vocab_plan.with(|p| {
            p.as_ref()
                .map_or(0, |p| p.new_attempts.len() + p.new_sessions.len())
        })
    };

    let apply = move || {
        let (p, vp) = (plan.get_untracked(), vocab_plan.get_untracked());
        if p.is_none() && vp.is_none() {
            return;
        }
        busy.set(true);
        spawn(async move {
            let mut parts = Vec::new();
            let r: Result<(), String> = async {
                if let Some(p) = &p {
                    history().merge(p).await?;
                    parts.push(format!("漢字 {} 件", p.new_attempts.len()));
                }
                if let Some(p) = &vp {
                    vocab_history().merge(p).await?;
                    parts.push(format!("英単語 {} 件", p.new_attempts.len()));
                }
                Ok(())
            }
            .await;
            match r {
                Ok(()) => {
                    on_done.run(format!("{}の解答記録を追加しました。", parts.join("、")));
                    reset();
                }
                Err(e) => error.set(format!("保存できませんでした: {e}")),
            }
            busy.set(false);
        });
    };

    view! {
        <Dialog
            open=open
            title="JSONを読み込む（統合）".to_string()
            actions=move || {
                view! {
                    <button class=btn::SECONDARY on:click=move |_| reset()>
                        "やめる"
                    </button>
                    <button
                        class=btn::PRIMARY
                        disabled=move || {
                            (plan.with(Option::is_none) && vocab_plan.with(Option::is_none)) || busy.get() || add_count() == 0
                        }
                        on:click=move |_| apply()
                    >
                        "統合する"
                    </button>
                }
            }
        >
            <p class="mb-3 text-sm">
                "今の記録に足し合わせます。上書きはしません。同じファイルを2回読み込んでも増えません。漢字と英単語のファイルは、まとめて選べます。"
            </p>
            <input
                node_ref=input_ref
                type="file"
                multiple
                accept="application/json,.json"
                on:change=on_file
                aria-label="バックアップファイル"
                class="block w-full text-sm"
            />
            {move || {
                let e = error.get();
                (!e.is_empty()).then(|| view! { <p class="mt-3 text-red-700" role="alert">{e}</p> })
            }}
            {move || {
                (plan.with(Option::is_some) || vocab_plan.with(Option::is_some))
                    .then(|| {
                        view! {
                            <div class="mt-3 space-y-1 rounded-xl bg-stone-50 p-3" data-testid="import-plan">
                                <ul class="text-sm text-stone-600" data-testid="import-files">
                                    {files
                                        .get()
                                        .into_iter()
                                        .map(|f| view! { <li>{format!("{}（{}）", f.name, f.label)}</li> })
                                        .collect_view()}
                                </ul>
                                {plan
                                    .get()
                                    .map(|p| {
                                        view! {
                                            <p data-testid="import-kanji">
                                                "漢字の解答記録: 追加 " <strong>{p.new_attempts.len()}</strong>
                                                {format!(" 件 ／ 重複 {} 件", p.duplicated_attempts)}
                                                <span class="text-sm text-stone-500">
                                                    {format!(
                                                        "（回の記録: 追加 {} 件 ／ 重複 {} 件）",
                                                        p.new_sessions.len(),
                                                        p.duplicated_sessions,
                                                    )}
                                                </span>
                                            </p>
                                        }
                                    })}
                                {vocab_plan
                                    .get()
                                    .map(|p| {
                                        view! {
                                            <p data-testid="import-vocab">
                                                "英単語の解答記録: 追加 " <strong>{p.new_attempts.len()}</strong>
                                                {format!(" 件 ／ 重複 {} 件", p.duplicated_attempts)}
                                                <span class="text-sm text-stone-500">
                                                    {format!(
                                                        "（回の記録: 追加 {} 件 ／ 重複 {} 件）",
                                                        p.new_sessions.len(),
                                                        p.duplicated_sessions,
                                                    )}
                                                </span>
                                            </p>
                                        }
                                    })}
                            </div>
                        }
                    })
            }}
        </Dialog>
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClearTarget {
    Both,
    Kanji,
    Vocab,
}

impl ClearTarget {
    fn label(self) -> &'static str {
        match self {
            ClearTarget::Both => "漢字と英単語の両方",
            ClearTarget::Kanji => "漢字だけ",
            ClearTarget::Vocab => "英単語だけ",
        }
    }
}

/// 統計データをクリア（仕様書 7.7）: 書き出しの案内 →「クリア」と入力 → 削除
#[component]
fn ClearDialog(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<String>,
) -> impl IntoView {
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let exported = RwSignal::new(false);
    let target = RwSignal::new(ClearTarget::Both);

    let close = move || {
        typed.set(String::new());
        exported.set(false);
        target.set(ClearTarget::Both);
        on_close.run(());
    };
    let do_export = move || {
        let kinds = match target.get_untracked() {
            ClearTarget::Both => vec![BackupKind::Kanji, BackupKind::Vocab],
            ClearTarget::Kanji => vec![BackupKind::Kanji],
            ClearTarget::Vocab => vec![BackupKind::Vocab],
        };
        spawn(async move {
            exported.set(export_backup(&kinds).await != ExportResult::Cancelled);
        });
    };
    let clear = move || {
        if typed.get_untracked() != "クリア" {
            return;
        }
        busy.set(true);
        let t = target.get_untracked();
        spawn(async move {
            let mut ok = true;
            if t != ClearTarget::Vocab {
                ok &= history().clear().await.is_ok();
                kanji_quiz().discard().await;
            }
            if t != ClearTarget::Kanji {
                ok &= vocab_history().clear().await.is_ok();
                vocab_quiz().discard().await;
            }
            busy.set(false);
            if ok {
                on_done.run(format!("統計データ（{}）をクリアしました。", t.label()));
                close();
            }
        });
    };

    view! {
        <Dialog
            open=open
            title="統計データをクリア".to_string()
            actions=move || {
                view! {
                    <button class=btn::SECONDARY on:click=move |_| close()>
                        "やめる"
                    </button>
                    <button
                        class=btn::DANGER
                        disabled=move || typed.with(|t| t != "クリア") || busy.get()
                        on:click=move |_| clear()
                    >
                        "クリアする"
                    </button>
                }
            }
        >
            <p class="mb-2">"解答記録、回の記録、復習リスト、途中の回の手書きを消します。設定と問題データは残ります。"</p>
            <fieldset class="mb-3 flex flex-wrap gap-x-4">
                <legend class="mb-1 text-sm">"消すもの"</legend>
                {[ClearTarget::Both, ClearTarget::Kanji, ClearTarget::Vocab]
                    .into_iter()
                    .map(|k| {
                        view! {
                            <label class="flex min-h-11 items-center gap-2">
                                <input
                                    type="radio"
                                    name="clear-target"
                                    class="size-5"
                                    prop:checked=move || target.get() == k
                                    on:change=move |_| {
                                        target.set(k);
                                        exported.set(false);
                                    }
                                />
                                {k.label()}
                            </label>
                        }
                    })
                    .collect_view()}
            </fieldset>
            <p class="mb-3 font-bold text-red-700">"元には戻せません（書き出したJSONを読み込めば戻せます）。"</p>
            <div class="mb-3 flex items-center gap-3">
                <button class=btn::SECONDARY on:click=move |_| do_export()>
                    "先にJSONを書き出す"
                </button>
                {move || exported.get().then(|| view! { <span class="text-emerald-700">"書き出しました"</span> })}
            </div>
            <label class="block">
                "確認のため「クリア」と入力してください"
                <input
                    class="mt-1 min-h-11 w-full rounded-lg border border-stone-300 px-3 text-lg"
                    aria-label="確認の入力"
                    prop:value=move || typed.get()
                    on:input=move |e| typed.set(event_target_value(&e))
                />
            </label>
        </Dialog>
    }
}

/// 試し書き（フェーズ3の確認用）
#[component]
pub fn TrialScreen() -> impl IntoView {
    let ops = RwSignal::new(Vec::<Op>::new());
    let redo = RwSignal::new(Vec::<Op>::new());
    let tool = RwSignal::new(Tool::Pen);
    let pen_only = RwSignal::new(false);
    let last_ms = RwSignal::new(0.0_f64);
    let apply = move |f: &dyn Fn(&mut Vec<Op>, &mut Vec<Op>)| {
        let (mut o, mut r) = (ops.get_untracked(), redo.get_untracked());
        f(&mut o, &mut r);
        ops.set(o);
        redo.set(r);
    };
    let measure = move || {
        let Ok(c) = crate::dom::document().create_element("canvas") else {
            return;
        };
        let c: web_sys::HtmlCanvasElement = c.unchecked_into();
        let perf = crate::dom::window().performance();
        let t0 = perf.as_ref().map_or(0.0, |p| p.now());
        if let Some(ctx) = setup_canvas(&c, 600.0, crate::dom::device_pixel_ratio(), 1.0) {
            ops.with_untracked(|o| render_ops(&ctx, o));
        }
        let t1 = perf.as_ref().map_or(0.0, |p| p.now());
        last_ms.set(((t1 - t0) * 10.0).round() / 10.0);
    };
    view! {
        <div class="flex h-dvh flex-col gap-2 p-3">
            <div class="flex flex-wrap items-center gap-3">
                <a href="#/settings" class=BACK_LINK>
                    <Icon name=IconName::Prev class="size-5" />
                    "戻る"
                </a>
                <h1 class="text-lg font-bold">"試し書き"</h1>
                <label class="flex items-center gap-1 text-sm">
                    <input type="checkbox" prop:checked=move || pen_only.get() on:change=move |e| pen_only.set(event_target_checked(&e)) />
                    " ペン入力のみ"
                </label>
                <button class="text-sm underline" on:click=move |_| measure()>
                    "描き直しの時間を測る"
                </button>
                {move || {
                    let ms = last_ms.get();
                    (ms > 0.0)
                        .then(|| {
                            view! { <span class="text-sm text-stone-500">{format!("{ms} ms（{} 操作）", ops.with(Vec::len))}</span> }
                        })
                }}
            </div>
            <ToolBar
                tool=tool
                can_undo=Signal::derive(move || ops.with(|o| !o.is_empty()))
                can_redo=Signal::derive(move || redo.with(|r| !r.is_empty()))
                on_tool=move |t| tool.set(t)
                on_undo=move |_| apply(&|o, r| undo_step(o, r))
                on_redo=move |_| apply(&|o, r| redo_step(o, r))
                on_clear=move |_| {
                    ops.update(|o| *o = clear_all(o));
                    redo.set(Vec::new());
                }
            />
            <div class="min-h-0 flex-1">
                <HandwritingCanvas
                    ops=ops
                    tool=tool
                    width=Signal::derive(move || if tool.get() == Tool::Pen { PenWidth::Normal.value() } else { ERASER_WIDTH })
                    pen_only=pen_only
                    on_change=move |o| {
                        ops.set(o);
                        redo.set(Vec::new());
                    }
                />
            </div>
        </div>
    }
}

//! 漢字・英単語で共通の画面（設定・試し書き・JSONの読み込み・クリア）。トップは top.rs

use std::rc::Rc;

use crate::reactive::{Callback, Rw, Signal};
use kakitori_core::backup::{
    BackupData, BackupKind, MergePlan, ParseBackupError, backup_contents, collect_backups,
    parse_backup, plan_merge,
};
use kakitori_core::ink::{ERASER_WIDTH, Op, PenWidth, Tool, clear_all, redo_step, undo_step};
use kakitori_core::types::{Attempt, Session};
use kakitori_core::vocab::records::{VocabAttempt, VocabSession};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::ui::fmt_locale;
use crate::components::quiz::{ToolBar, tool_bar};
use crate::components::{BACK_LINK, CARD, Header, IconName, btn, dialog, icon, screen_header};
use crate::handwriting::renderer::{render_ops, setup_canvas};
use crate::handwriting::{Canvas, handwriting_canvas};
use crate::state::export::{ExportResult, export_backup, last_export_at};
use crate::state::kanji::history;
use crate::state::quiz::{kanji_quiz, vocab_quiz};
use crate::state::settings::{settings, update_settings};
use crate::state::spawn;
use crate::state::vocab::vocab_history;
use crate::view::{View, dyn_view, el, event_target_checked, event_target_value, many};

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
pub fn settings_screen() -> View {
    let message = Rw::new(String::new());
    let import_open = Rw::new(false);
    let clear_open = Rw::new(false);
    let persist = Rw::new(None::<PersistState>);
    let last_kanji = Rw::new(last_export_at(BackupKind::Kanji));
    let last_vocab = Rw::new(last_export_at(BackupKind::Vocab));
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

    let section_check = |checked: fn(&kakitori_core::settings::Settings) -> bool,
                         set: fn(&mut kakitori_core::settings::Settings, bool),
                         title: &str,
                         note: &str| {
        el("label")
            .class("flex min-h-11 items-start gap-3")
            .child(
                el("input")
                    .attr("type", "checkbox")
                    .class("mt-1 size-5 shrink-0")
                    .dyn_prop_bool("checked", move || s.with(checked))
                    .on("change", move |e| {
                        let v = event_target_checked(&e);
                        update_settings(|s| set(s, v))
                    }),
            )
            .child(
                el("span")
                    .text(title)
                    .child(el("span").class("block text-sm text-stone-500").text(note)),
            )
    };

    many([
        el("div")
            .class("mx-auto max-w-2xl space-y-6 p-4 pb-16")
            .child(screen_header(Header {
                title: "設定・データ管理".into(),
                back: Some("#/"),
                ..Default::default()
            }))
            .dyn_view(move || {
                let m = message.get();
                (!m.is_empty())
                    .then(|| {
                        el("p")
                            .class("rounded-xl bg-emerald-50 p-3 text-emerald-800")
                            .attr("role", "status")
                            .text(&m)
                    })
                    .into()
            })
            .child(
                el("section")
                    .class(&format!("{CARD} space-y-4"))
                    .child(el("h2").class("font-bold").text("手書き"))
                    .child(section_check(
                        |s| s.pen_only,
                        |s, v| s.pen_only = v,
                        "ペン入力のみ（Apple Pencil）",
                        "手のひらや指が画面に触れても線が出ません",
                    ))
                    .child(
                        el("fieldset")
                            .class("flex flex-wrap items-center gap-4")
                            .child(el("legend").class("mb-1").text("ペンの太さ"))
                            .children(
                                PenWidth::ALL
                                    .iter()
                                    .map(|&w| {
                                        let label = match w {
                                            PenWidth::Thin => "細い",
                                            PenWidth::Normal => "ふつう",
                                            PenWidth::Thick => "太い",
                                        };
                                        el("label")
                                            .class("flex min-h-11 items-center gap-2")
                                            .child(
                                                el("input")
                                                    .attr("type", "radio")
                                                    .attr("name", "pen-width")
                                                    .class("size-5")
                                                    .dyn_prop_bool("checked", move || s.with(|s| s.pen_width == w))
                                                    .on("change", move |_| update_settings(|s| s.pen_width = w)),
                                            )
                                            .text(label)
                                            .into()
                                    })
                                    .collect(),
                            ),
                    )
                    .child(
                        el("a")
                            .attr("href", "#/trial")
                            .class("text-stone-600 underline")
                            .text("試し書きする"),
                    ),
            )
            .child(
                el("section")
                    .class(&format!("{CARD} space-y-2"))
                    .child(el("h2").class("font-bold").text("採点"))
                    .child(section_check(
                        |s| s.grade_each,
                        |s, v| s.grade_each = v,
                        "1問ずつ採点する",
                        "漢字の出題と、英単語の書いて答えるテストで使います",
                    ))
                    .child(el("p").class("text-sm text-stone-500").text(
                        "オンのときは、1問書くごとに「答え合わせ」で正しい答えを見て○×を付けます。オフのときは、全部書いてからまとめて採点します。紙面の小テストは、いつもまとめて採点です。途中の回には効かず、次の回から変わります。",
                    )),
            )
            .child(
                el("section")
                    .class(&format!("{CARD} space-y-3"))
                    .child(el("h2").class("font-bold").text("データ"))
                    .child(el("p").class("text-sm text-stone-600").dyn_text(move || {
                        format!(
                            "解答記録 漢字 {} 件・英単語 {} 件",
                            history().attempts.with(Vec::len),
                            vocab_history().attempts.with(Vec::len),
                        )
                    }))
                    .child(
                        el("p")
                            .class("text-sm text-stone-600")
                            .attr("data-testid", "last-export")
                            .dyn_text(move || {
                                format!(
                                    "最後の書き出し: 漢字 {} ／ 英単語 {}",
                                    when(last_kanji.get()),
                                    when(last_vocab.get())
                                )
                            }),
                    )
                    .child(
                        el("div")
                            .class("flex flex-wrap gap-2")
                            .child(
                                el("button")
                                    .class(btn::SECONDARY)
                                    .on("click", move |_| do_export(BackupKind::Kanji))
                                    .text("漢字のJSONを書き出す"),
                            )
                            .child(
                                el("button")
                                    .class(btn::SECONDARY)
                                    .on("click", move |_| do_export(BackupKind::Vocab))
                                    .text("英単語のJSONを書き出す"),
                            )
                            .child(
                                el("button")
                                    .class(btn::SECONDARY)
                                    .on("click", move |_| import_open.set(true))
                                    .text("JSONを読み込む（統合）"),
                            ),
                    )
                    .child(el("p").class("text-sm text-stone-600").text(
                        "漢字と英単語は別々のファイルになります。読み込むときは、何個かまとめて選べます。前の、漢字と英単語が一緒のファイルも読めます。",
                    ))
                    .child(
                        el("p")
                            .class("text-sm text-stone-600")
                            .attr("data-testid", "persist")
                            .dyn_text(move || {
                                format!(
                                    "データの保護: {}",
                                    match persist.get() {
                                        None => "確認中…",
                                        Some(PersistState::Persisted) => {
                                            "オン（ブラウザが記録を勝手に消すことはありません）"
                                        }
                                        Some(PersistState::NotPersisted) => {
                                            "オフ。ホーム画面に追加して開くと、記録が消えにくくなります"
                                        }
                                        Some(PersistState::Unsupported) => "このブラウザでは確認できません",
                                    },
                                )
                            }),
                    ),
            )
            .child(
                el("section")
                    .class("space-y-3 rounded-2xl border border-red-200 bg-white p-4")
                    .child(
                        el("p")
                            .class("text-sm text-stone-600")
                            .text("解答記録・復習リスト・途中の回を消します。設定と問題データは残ります。"),
                    )
                    .child(
                        el("button")
                            .class(btn::DANGER)
                            .on("click", move |_| clear_open.set(true))
                            .text("統計データをクリア…"),
                    ),
            )
            .child(
                el("section").class("text-sm").child(
                    el("a")
                        .attr("href", "/logout")
                        .attr("rel", "external")
                        .class("text-stone-500 underline")
                        .text("ログアウト"),
                ),
            )
            .into(),
        import_dialog(
            import_open.into(),
            Callback::new(move |_| import_open.set(false)),
            Callback::new(move |m| message.set(m)),
        ),
        clear_dialog(
            clear_open.into(),
            Callback::new(move |_| clear_open.set(false)),
            Callback::new(move |m| message.set(m)),
        ),
    ])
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
fn import_dialog(open: Signal<bool>, on_close: Callback<()>, on_done: Callback<String>) -> View {
    let files = Rw::new(Vec::<PickedFile>::new());
    let plan = Rw::new(None::<MergePlan<Session, Attempt>>);
    let vocab_plan = Rw::new(None::<MergePlan<VocabSession, VocabAttempt>>);
    let error = Rw::new(String::new());
    let busy = Rw::new(false);
    // ファイルの欄は開くたびに作り直すので、閉じるときに空にする必要はない
    let reset = Rc::new(move || {
        files.set(Vec::new());
        plan.set(None);
        vocab_plan.set(None);
        error.set(String::new());
        on_close.run(());
    });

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

    let reset2 = reset.clone();
    let apply = Rc::new(move || {
        let reset = reset2.clone();
        let on_done = on_done.clone();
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
    });

    let plan_line = |testid: &'static str,
                     what: &'static str,
                     new_attempts: usize,
                     dup_attempts: usize,
                     new_sessions: usize,
                     dup_sessions: usize| {
        el("p")
            .attr("data-testid", testid)
            .text(&format!("{what}の解答記録: 追加 "))
            .child(el("strong").text(&new_attempts.to_string()))
            .text(&format!(" 件 ／ 重複 {dup_attempts} 件"))
            .child(el("span").class("text-sm text-stone-500").text(&format!(
                "（回の記録: 追加 {new_sessions} 件 ／ 重複 {dup_sessions} 件）",
            )))
    };

    dialog(
        move || open.get(),
        || "JSONを読み込む（統合）".to_string(),
        Some(Rc::new(move || {
            many([
                el("p")
                    .class("mb-3 text-sm")
                    .text("今の記録に足し合わせます。上書きはしません。同じファイルを2回読み込んでも増えません。漢字と英単語のファイルは、まとめて選べます。")
                    .into(),
                el("input")
                    .attr("type", "file")
                    .attr("multiple", "")
                    .attr("accept", "application/json,.json")
                    .on("change", on_file)
                    .attr("aria-label", "バックアップファイル")
                    .class("block w-full text-sm")
                    .into(),
                dyn_view(move || {
                    let e = error.get();
                    (!e.is_empty())
                        .then(|| el("p").class("mt-3 text-red-700").attr("role", "alert").text(&e))
                        .into()
                }),
                dyn_view(move || {
                    (plan.with(Option::is_some) || vocab_plan.with(Option::is_some))
                        .then(|| {
                            el("div")
                                .class("mt-3 space-y-1 rounded-xl bg-stone-50 p-3")
                                .attr("data-testid", "import-plan")
                                .child(
                                    el("ul")
                                        .class("text-sm text-stone-600")
                                        .attr("data-testid", "import-files")
                                        .children(
                                            files
                                                .get()
                                                .into_iter()
                                                .map(|f| el("li").text(&format!("{}（{}）", f.name, f.label)).into())
                                                .collect(),
                                        ),
                                )
                                .child(plan.get().map(|p| {
                                    plan_line(
                                        "import-kanji",
                                        "漢字",
                                        p.new_attempts.len(),
                                        p.duplicated_attempts,
                                        p.new_sessions.len(),
                                        p.duplicated_sessions,
                                    )
                                }))
                                .child(vocab_plan.get().map(|p| {
                                    plan_line(
                                        "import-vocab",
                                        "英単語",
                                        p.new_attempts.len(),
                                        p.duplicated_attempts,
                                        p.new_sessions.len(),
                                        p.duplicated_sessions,
                                    )
                                }))
                        })
                        .into()
                }),
            ])
        })),
        move || {
            let (reset, apply) = (reset.clone(), apply.clone());
            many([
                el("button")
                    .class(btn::SECONDARY)
                    .on("click", move |_| reset())
                    .text("やめる")
                    .into(),
                el("button")
                    .class(btn::PRIMARY)
                    .dyn_bool_attr("disabled", move || {
                        (plan.with(Option::is_none) && vocab_plan.with(Option::is_none))
                            || busy.get()
                            || add_count() == 0
                    })
                    .on("click", move |_| apply())
                    .text("統合する")
                    .into(),
            ])
        },
    )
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
fn clear_dialog(open: Signal<bool>, on_close: Callback<()>, on_done: Callback<String>) -> View {
    let typed = Rw::new(String::new());
    let busy = Rw::new(false);
    let exported = Rw::new(false);
    let target = Rw::new(ClearTarget::Both);

    let close = Rc::new(move || {
        typed.set(String::new());
        exported.set(false);
        target.set(ClearTarget::Both);
        on_close.run(());
    });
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
    let close2 = close.clone();
    let clear = Rc::new(move || {
        let (close, on_done) = (close2.clone(), on_done.clone());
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
    });

    dialog(
        move || open.get(),
        || "統計データをクリア".to_string(),
        Some(Rc::new(move || {
            many([
                el("p")
                    .class("mb-2")
                    .text("解答記録、回の記録、復習リスト、途中の回の手書きを消します。設定と問題データは残ります。")
                    .into(),
                el("fieldset")
                    .class("mb-3 flex flex-wrap gap-x-4")
                    .child(el("legend").class("mb-1 text-sm").text("消すもの"))
                    .children(
                        [ClearTarget::Both, ClearTarget::Kanji, ClearTarget::Vocab]
                            .into_iter()
                            .map(|k| {
                                el("label")
                                    .class("flex min-h-11 items-center gap-2")
                                    .child(
                                        el("input")
                                            .attr("type", "radio")
                                            .attr("name", "clear-target")
                                            .class("size-5")
                                            .dyn_prop_bool("checked", move || target.get() == k)
                                            .on("change", move |_| {
                                                target.set(k);
                                                exported.set(false);
                                            }),
                                    )
                                    .text(k.label())
                                    .into()
                            })
                            .collect(),
                    )
                    .into(),
                el("p")
                    .class("mb-3 font-bold text-red-700")
                    .text("元には戻せません（書き出したJSONを読み込めば戻せます）。")
                    .into(),
                el("div")
                    .class("mb-3 flex items-center gap-3")
                    .child(
                        el("button")
                            .class(btn::SECONDARY)
                            .on("click", move |_| do_export())
                            .text("先にJSONを書き出す"),
                    )
                    .show(
                        move || exported.get(),
                        || el("span").class("text-emerald-700").text("書き出しました").into(),
                    )
                    .into(),
                el("label")
                    .class("block")
                    .text("確認のため「クリア」と入力してください")
                    .child(
                        el("input")
                            .class("mt-1 min-h-11 w-full rounded-lg border border-stone-300 px-3 text-lg")
                            .attr("aria-label", "確認の入力")
                            .dyn_prop_str("value", move || typed.get())
                            .on("input", move |e| typed.set(event_target_value(&e))),
                    )
                    .into(),
            ])
        })),
        move || {
            let (close, clear) = (close.clone(), clear.clone());
            many([
                el("button")
                    .class(btn::SECONDARY)
                    .on("click", move |_| close())
                    .text("やめる")
                    .into(),
                el("button")
                    .class(btn::DANGER)
                    .dyn_bool_attr("disabled", move || {
                        typed.with(|t| t != "クリア") || busy.get()
                    })
                    .on("click", move |_| clear())
                    .text("クリアする")
                    .into(),
            ])
        },
    )
}

/// 試し書き（フェーズ3の確認用）
pub fn trial_screen() -> View {
    let ops = Rw::new(Vec::<Op>::new());
    let redo = Rw::new(Vec::<Op>::new());
    let tool = Rw::new(Tool::Pen);
    let pen_only = Rw::new(false);
    let last_ms = Rw::new(0.0_f64);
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
    el("div")
        .class("flex h-dvh flex-col gap-2 p-3")
        .child(
            el("div")
                .class("flex flex-wrap items-center gap-3")
                .child(
                    el("a")
                        .attr("href", "#/settings")
                        .class(BACK_LINK)
                        .child(icon(IconName::Prev, "size-5"))
                        .text("戻る"),
                )
                .child(el("h1").class("text-lg font-bold").text("試し書き"))
                .child(
                    el("label")
                        .class("flex items-center gap-1 text-sm")
                        .child(
                            el("input")
                                .attr("type", "checkbox")
                                .dyn_prop_bool("checked", move || pen_only.get())
                                .on("change", move |e| pen_only.set(event_target_checked(&e))),
                        )
                        .text(" ペン入力のみ"),
                )
                .child(
                    el("button")
                        .class("text-sm underline")
                        .on("click", move |_| measure())
                        .text("描き直しの時間を測る"),
                )
                .dyn_view(move || {
                    let ms = last_ms.get();
                    (ms > 0.0)
                        .then(|| {
                            el("span")
                                .class("text-sm text-stone-500")
                                .text(&format!("{ms} ms（{} 操作）", ops.with(Vec::len)))
                        })
                        .into()
                }),
        )
        .child(tool_bar(ToolBar {
            tool: tool.into(),
            can_undo: Signal::derive(move || ops.with(|o| !o.is_empty())),
            can_redo: Signal::derive(move || redo.with(|r| !r.is_empty())),
            on_tool: Callback::new(move |t| tool.set(t)),
            on_undo: Callback::new(move |_| apply(&|o, r| undo_step(o, r))),
            on_redo: Callback::new(move |_| apply(&|o, r| redo_step(o, r))),
            on_clear: Callback::new(move |_| {
                ops.update(|o| *o = clear_all(o));
                redo.set(Vec::new());
            }),
            hand: None,
        }))
        .child(
            el("div")
                .class("min-h-0 flex-1")
                .child(handwriting_canvas(Canvas {
                    ops: ops.into(),
                    tool: tool.into(),
                    width: Signal::derive(move || {
                        if tool.get() == Tool::Pen {
                            PenWidth::Normal.value()
                        } else {
                            ERASER_WIDTH
                        }
                    }),
                    pen_only: pen_only.into(),
                    on_change: Callback::new(move |o| {
                        ops.set(o);
                        redo.set(Vec::new());
                    }),
                    label: None,
                    aspect: 1.0,
                    guide: false,
                    align_top: false,
                })),
        )
        .into()
}

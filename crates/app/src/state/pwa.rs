//! Service Worker の登録と「更新があります」（設計計画書 4.2）。
//! 新しい版は、出題中ではないときに利用者が押して反映する（前の版の registerType: "prompt" と同じ）

use crate::reactive::Rw;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{ServiceWorkerContainer, ServiceWorkerRegistration};

use crate::dom::{set_interval, window};
use crate::global;

#[derive(Clone, Copy)]
pub struct Pwa {
    pub need_refresh: Rw<bool>,
    reg: StoredValue<Option<ServiceWorkerRegistration>, LocalStorage>,
}

global!(
    pub fn pwa() -> Pwa {
        Pwa {
            need_refresh: Rw::new(false),
            reg: StoredValue::new_local(None),
        }
    }
);

fn container() -> Option<ServiceWorkerContainer> {
    let nav = window().navigator();
    if !js_sys::Reflect::has(&nav, &"serviceWorker".into()).unwrap_or(false) {
        return None;
    }
    Some(nav.service_worker())
}

impl Pwa {
    /// Service Worker を登録する（開発中のビルドでは登録しない）
    pub fn register(self) {
        if cfg!(debug_assertions) {
            return;
        }
        let Some(c) = container() else { return };
        super::spawn(async move {
            let Ok(reg) = JsFuture::from(c.register("/sw.js")).await else {
                return;
            };
            // 登録できないブラウザ（Service Worker を止めているときなど）は undefined が返る
            let Ok(reg) = reg.dyn_into::<ServiceWorkerRegistration>() else {
                return;
            };
            self.reg.set_value(Some(reg.clone()));
            let has_controller = || container().and_then(|c| c.controller()).is_some();
            // 待っている新しい版がもうある
            if reg.waiting().is_some() && has_controller() {
                self.need_refresh.set(true);
            }
            let r2 = reg.clone();
            let on_update = Closure::<dyn FnMut()>::new(move || {
                let Some(sw) = r2.installing() else { return };
                let sw2 = sw.clone();
                let on_state = Closure::<dyn FnMut()>::new(move || {
                    if sw2.state() == web_sys::ServiceWorkerState::Installed && has_controller() {
                        self.need_refresh.set(true);
                    }
                });
                sw.set_onstatechange(Some(on_state.as_ref().unchecked_ref()));
                on_state.forget();
            });
            reg.set_onupdatefound(Some(on_update.as_ref().unchecked_ref()));
            on_update.forget();
            // 開いたままでも1時間ごとに新しい版を確かめる
            let r3 = reg.clone();
            set_interval(60 * 60 * 1000, move || {
                let _ = r3.update();
            });
        });
    }

    /// 新しい版を反映して再読み込みする（出題中は呼ばない）
    pub fn apply_update(self) {
        let Some(c) = container() else { return };
        let reload = Closure::<dyn FnMut()>::new(|| crate::dom::reload());
        c.set_oncontrollerchange(Some(reload.as_ref().unchecked_ref()));
        reload.forget();
        let waiting = self
            .reg
            .with_value(|r| r.as_ref().and_then(|r| r.waiting()));
        match waiting {
            Some(sw) => {
                let msg = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&msg, &"type".into(), &"SKIP_WAITING".into());
                let _ = sw.post_message(&msg);
            }
            None => crate::dom::reload(),
        }
    }
}

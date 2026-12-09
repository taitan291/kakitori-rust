//! HarfBuzz の hb-subset（npm の harfbuzzjs が配る wasm）で、フォントを使う文字だけに減らす。
//! 前の版の subset-font と同じ wasm を同じ手順で呼ぶので、出来るフォントも同じになる。
//! wasm は外から何も読まない（imports がない）ので、Rust の wasm の実行器（wasmi）でそのまま動く。

use std::collections::BTreeSet;

use wasmi::{Engine, Instance, Linker, Memory, Module, Store, WasmParams, WasmResults};

use crate::Fail;

const HB_MEMORY_MODE_WRITABLE: i32 = 2;
const HB_SUBSET_SETS_LAYOUT_FEATURE_TAG: i32 = 6;

pub struct HbSubset {
    store: Store<()>,
    instance: Instance,
    memory: Memory,
}

impl HbSubset {
    pub fn load(wasm: &[u8]) -> Result<Self, Fail> {
        let engine = Engine::default();
        let module = Module::new(&engine, wasm)
            .map_err(|e| format!("hb-subset の wasm を読めません: {e}"))?;
        let mut store = Store::new(&engine, ());
        let linker = Linker::<()>::new(&engine);
        let instance = linker
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| format!("hb-subset を始められません: {e}"))?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or("hb-subset に memory がありません")?;
        let mut hb = HbSubset {
            store,
            instance,
            memory,
        };
        hb.call::<(), ()>("_initialize", ())?;
        Ok(hb)
    }

    fn call<P: WasmParams, R: WasmResults>(&mut self, name: &str, args: P) -> Result<R, Fail> {
        let f = self
            .instance
            .get_typed_func::<P, R>(&self.store, name)
            .map_err(|e| format!("hb-subset の {name}: {e}"))?;
        Ok(f.call(&mut self.store, args)
            .map_err(|e| format!("hb-subset の {name}: {e}"))?)
    }

    /// TrueType のフォント（ttf）を、codes の文字だけにする。字の並べ方の機能はすべて残す（--layout-features=*）
    pub fn subset(&mut self, ttf: &[u8], codes: &BTreeSet<u32>) -> Result<Vec<u8>, Fail> {
        let input: i32 = self.call("hb_subset_input_create_or_fail", ())?;
        if input == 0 {
            return Err("hb_subset_input_create_or_fail に失敗しました".into());
        }
        let len = i32::try_from(ttf.len())?;
        let buf: i32 = self.call("malloc", (len,))?;
        self.memory
            .write(&mut self.store, buf as usize, ttf)
            .map_err(|e| format!("hb-subset にフォントを渡せません: {e}"))?;
        let blob: i32 = self.call("hb_blob_create", (buf, len, HB_MEMORY_MODE_WRITABLE, 0, 0))?;
        let face: i32 = self.call("hb_face_create", (blob, 0))?;
        self.call::<(i32,), ()>("hb_blob_destroy", (blob,))?;

        let features: i32 = self.call(
            "hb_subset_input_set",
            (input, HB_SUBSET_SETS_LAYOUT_FEATURE_TAG),
        )?;
        self.call::<(i32,), ()>("hb_set_clear", (features,))?;
        self.call::<(i32,), ()>("hb_set_invert", (features,))?;
        let unicodes: i32 = self.call("hb_subset_input_unicode_set", (input,))?;
        for &c in codes {
            self.call::<(i32, i32), ()>("hb_set_add", (unicodes, c as i32))?;
        }
        let subset: i32 = self.call("hb_subset_or_fail", (face, input))?;
        self.call::<(i32,), ()>("hb_subset_input_destroy", (input,))?;
        if subset == 0 {
            self.call::<(i32,), ()>("hb_face_destroy", (face,))?;
            self.call::<(i32,), ()>("free", (buf,))?;
            return Err(
                "hb_subset_or_fail に失敗しました（フォントが壊れているかもしれません）".into(),
            );
        }
        let result: i32 = self.call("hb_face_reference_blob", (subset,))?;
        let offset: i32 = self.call("hb_blob_get_data", (result, 0))?;
        let size: i32 = self.call("hb_blob_get_length", (result,))?;
        let mut out = vec![0u8; size.max(0) as usize];
        self.memory
            .read(&self.store, offset as usize, &mut out)
            .map_err(|e| format!("hb-subset の結果を読めません: {e}"))?;
        self.call::<(i32,), ()>("hb_blob_destroy", (result,))?;
        self.call::<(i32,), ()>("hb_face_destroy", (subset,))?;
        self.call::<(i32,), ()>("hb_face_destroy", (face,))?;
        self.call::<(i32,), ()>("free", (buf,))?;
        if out.is_empty() {
            return Err("減らしたフォントが空です".into());
        }
        Ok(out)
    }
}

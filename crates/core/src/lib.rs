//! kakitori の画面に依存しない部分。
//!
//! 元の TypeScript 版（taitan291/kakitori の `src/domain`・`src/handwriting/strokes.ts`・`src/storage` の検査）を
//! そのまま移したもの。保存の形（IndexedDB・localStorage・書き出しの JSON）は前の版と同じにして、
//! 記録をそのまま引き継げるようにしている。仕様の正は docs/spec.md。

pub mod backup;
pub mod config;
pub mod data_layout;
pub mod draft;
pub mod format;
pub mod freehand;
pub mod ink;
pub mod json;
pub mod kanji;
pub mod pdf;
pub mod picker;
pub mod platform;
pub mod progress;
pub mod quiz;
pub mod random;
pub mod review;
pub mod settings;
pub mod sort;
pub mod tally;
pub mod test_index;
pub mod text;
pub mod time;
pub mod types;
pub mod vocab;

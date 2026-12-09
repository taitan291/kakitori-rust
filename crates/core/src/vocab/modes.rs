//! 英単語の出題のしかた（仕様書 13.3）

use serde::{Deserialize, Deserializer, Serialize, Serializer};

macro_rules! str_enum {
    ($name:ident { $($v:ident => $s:literal),* $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($v),* }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),*];
            pub fn as_str(self) -> &'static str { match self { $($name::$v => $s),* } }
            pub fn parse(s: &str) -> Option<$name> { match s { $($s => Some($name::$v),)* _ => None } }
        }
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.as_str()) }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                $name::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("知らない値: {s}")))
            }
        }
    };
}

str_enum!(VocabMode {
    Exam => "exam",
    Tchoose => "tchoose",
    Tfill => "tfill",
    Tmean => "tmean",
    Fmc => "fmc",
    Fmcja => "fmcja",
    Smc => "smc",
    Flash => "flash",
    Ej => "ej",
    Je => "je",
    Write => "write",
    Type => "type",
    Fill => "fill",
});

str_enum!(TestKind {
    Tchoose => "tchoose",
    Tfill => "tfill",
    Tmean => "tmean",
});

impl TestKind {
    pub fn mode(self) -> VocabMode {
        match self {
            TestKind::Tchoose => VocabMode::Tchoose,
            TestKind::Tfill => VocabMode::Tfill,
            TestKind::Tmean => VocabMode::Tmean,
        }
    }
}

/// 手書きかキーボードで答え、最後にまとめて採点するモード（小テスト形式と、A・B・C を書く練習）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TestMode {
    Exam,
    Kind(TestKind),
}

impl TestMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TestMode::Exam => "exam",
            TestMode::Kind(k) => k.as_str(),
        }
    }
    pub fn parse(s: &str) -> Option<TestMode> {
        if s == "exam" {
            Some(TestMode::Exam)
        } else {
            TestKind::parse(s).map(TestMode::Kind)
        }
    }
    pub fn mode(self) -> VocabMode {
        match self {
            TestMode::Exam => VocabMode::Exam,
            TestMode::Kind(k) => k.mode(),
        }
    }
    pub fn of(m: VocabMode) -> Option<TestMode> {
        TestMode::parse(m.as_str())
    }
}

impl Serialize for TestMode {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for TestMode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        TestMode::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("知らない値: {s}")))
    }
}

pub fn is_test_mode(m: VocabMode) -> bool {
    TestMode::of(m).is_some()
}

/// ホームの分類。Quiz = 小テスト、Test = テスト（4択）、Write = テスト（書く）、Practice = 練習
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeCategory {
    Quiz,
    Test,
    Write,
    Practice,
    Legacy,
}

/// モードの名前（2026-12-03 ユーザー要望。「（記号）形（答え方）」）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeInfo {
    pub id: VocabMode,
    pub category: ModeCategory,
    /// 「（記号）形（答え方）」。見出し・結果・統計に出す
    pub title: String,
    /// 記号＋形（例: A 空欄）。問題ごとの札に出す
    pub short: String,
    /// 小テストの A・B・C の記号
    pub mark: Option<&'static str>,
    /// 形（空欄・和訳・意味・英→日・日→英・カード・小テスト）
    pub label: &'static str,
    /// 答え方（4択・書く・覚える・紙面・打つ）
    pub how: &'static str,
    pub description: &'static str,
}

fn info(
    id: VocabMode,
    category: ModeCategory,
    mark: Option<&'static str>,
    label: &'static str,
    how: &'static str,
    description: &'static str,
    title: Option<&str>,
) -> ModeInfo {
    let short = match mark {
        Some(m) => format!("{m} {label}"),
        None => label.to_string(),
    };
    let title = title
        .map(String::from)
        .unwrap_or_else(|| format!("{short}（{how}）"));
    ModeInfo {
        id,
        category,
        title,
        short,
        mark,
        label,
        how,
        description,
    }
}

pub fn mode_info(m: VocabMode) -> ModeInfo {
    use ModeCategory::*;
    use VocabMode as M;
    match m {
        M::Exam => info(
            m,
            Quiz,
            None,
            "小テスト",
            "紙面",
            "A 3問・B 3問・C 4問の10問を範囲から作り、いつもの小テストと同じ紙面に書く",
            None,
        ),
        M::Tchoose => info(
            m,
            Write,
            Some("A"),
            "空欄",
            "書く",
            "英文の空欄に入る英単語を語群から選び、文に合う形にして書く",
            None,
        ),
        M::Tfill => info(
            m,
            Write,
            Some("B"),
            "和訳",
            "書く",
            "英文と和訳を見て、空欄に入る英単語を書く",
            None,
        ),
        M::Tmean => info(
            m,
            Write,
            Some("C"),
            "意味",
            "書く",
            "英文の太字の英単語の意味を日本語で書く",
            None,
        ),
        M::Fmc => info(
            m,
            Test,
            Some("A"),
            "空欄",
            "4択",
            "英文の空欄に入る英単語を4つから選ぶ",
            None,
        ),
        M::Fmcja => info(
            m,
            Test,
            Some("B"),
            "和訳",
            "4択",
            "英文と和訳を見て、空欄に入る英単語を4つから選ぶ",
            None,
        ),
        M::Smc => info(
            m,
            Test,
            Some("C"),
            "意味",
            "4択",
            "英文の太字の英単語の意味を4つから選ぶ",
            None,
        ),
        M::Flash => info(
            m,
            Practice,
            None,
            "カード",
            "覚える",
            "表の英単語を見て意味を思い出し、裏の意味と例文で確かめる",
            Some("カード"),
        ),
        M::Ej => info(
            m,
            Practice,
            None,
            "英→日",
            "4択",
            "英単語を見て、意味を4つから選ぶ",
            None,
        ),
        M::Je => info(
            m,
            Practice,
            None,
            "日→英",
            "4択",
            "意味を見て、英単語を4つから選ぶ",
            None,
        ),
        M::Write => info(
            m,
            Legacy,
            None,
            "書き取り",
            "書く",
            "意味と例文を見て、英単語を書く",
            Some("書き取り（前の形）"),
        ),
        M::Type => info(
            m,
            Legacy,
            None,
            "タイピング",
            "打つ",
            "意味を見て、英単語を打つ",
            Some("タイピング（前の形）"),
        ),
        M::Fill => info(
            m,
            Legacy,
            None,
            "穴埋め",
            "打つ",
            "例文を見て、空欄に入る英単語を打つ",
            Some("穴埋め（前の形）"),
        ),
    }
}

/// ホームに出すモード（分類ごと、決まった順）
pub const QUIZ_MODES: [VocabMode; 1] = [VocabMode::Exam];
pub const TEST_MODES: [VocabMode; 3] = [VocabMode::Fmc, VocabMode::Fmcja, VocabMode::Smc];
pub const WRITE_MODES: [VocabMode; 3] = [VocabMode::Tchoose, VocabMode::Tfill, VocabMode::Tmean];
pub const PRACTICE_MODES: [VocabMode; 3] = [VocabMode::Flash, VocabMode::Ej, VocabMode::Je];

/// 例文の中に対象の語がないと出せないモード
pub fn needs_sentence(m: VocabMode) -> bool {
    matches!(
        m,
        VocabMode::Fill | VocabMode::Fmc | VocabMode::Fmcja | VocabMode::Smc
    ) || is_test_mode(m)
}

/// 4択の選択肢の向き
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceDir {
    /// 英→日（訳を選ぶ）
    Ej,
    /// 日→英（英単語を選ぶ）
    Je,
}

pub fn choice_direction(m: VocabMode) -> Option<ChoiceDir> {
    match m {
        VocabMode::Ej | VocabMode::Smc => Some(ChoiceDir::Ej),
        VocabMode::Je | VocabMode::Fmc | VocabMode::Fmcja => Some(ChoiceDir::Je),
        _ => None,
    }
}

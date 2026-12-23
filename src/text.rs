//! 界面文字的语言。
//!
//! 两种文字写在用到的地方，不另放翻译文件：`tr("复制", "Copy")`。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Chinese,
    English,
}

pub use current::{language, set_language};

/// 按现在的语言选一种。
pub fn tr<T>(chinese: T, english: T) -> T {
    match language() {
        Language::Chinese => chinese,
        Language::English => english,
    }
}

#[cfg(not(test))]
mod current {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    use super::Language;

    static CHINESE: AtomicBool = AtomicBool::new(false);

    pub fn set_language(language: Language) {
        CHINESE.store(language == Language::Chinese, Relaxed);
    }

    pub fn language() -> Language {
        if CHINESE.load(Relaxed) {
            Language::Chinese
        } else {
            Language::English
        }
    }
}

/// 测试是并行跑的，各用各的语言，默认中文。
#[cfg(test)]
mod current {
    use std::cell::Cell;

    use super::Language;

    thread_local! {
        static CURRENT: Cell<Language> = const { Cell::new(Language::Chinese) };
    }

    pub fn set_language(language: Language) {
        CURRENT.set(language);
    }

    pub fn language() -> Language {
        CURRENT.get()
    }
}

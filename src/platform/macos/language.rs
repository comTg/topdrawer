use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSBundle, NSProcessInfo, NSString, NSUserDefaults, ns_string};

use crate::{platform::LanguageSetting, text::Language};

/// 在「系统设置 → 语言与地区」里给单个应用指定语言，存的也是应用名下的这一项。
const KEY: &str = "AppleLanguages";

pub struct MacLanguage {
    defaults: Retained<NSUserDefaults>,
    /// 存在谁的名下。
    owner: Retained<NSString>,
}

impl MacLanguage {
    pub fn new() -> Self {
        // `cargo run` 出来的没有 Bundle ID，系统改用进程名。
        let owner = NSBundle::mainBundle()
            .bundleIdentifier()
            .unwrap_or_else(|| NSProcessInfo::processInfo().processName());
        Self {
            defaults: NSUserDefaults::standardUserDefaults(),
            owner,
        }
    }
}

impl LanguageSetting for MacLanguage {
    fn chosen(&self) -> Option<Language> {
        // 只看应用自己名下的，直接按名字取会一路找到系统的语言顺序。
        let own = self.defaults.persistentDomainForName(&self.owner)?;
        let languages = own.objectForKey(&NSString::from_str(KEY))?;
        Some(best_match(&strings(languages.downcast_ref::<NSArray>()?)))
    }

    fn preferred(&self) -> Language {
        // 依次是启动参数、应用名下的、系统的语言顺序。
        match self.defaults.arrayForKey(&NSString::from_str(KEY)) {
            Some(languages) => best_match(&strings(&languages)),
            None => Language::English,
        }
    }

    fn choose(&self, language: Option<Language>) {
        let key = NSString::from_str(KEY);
        let Some(language) = language else {
            return self.defaults.removeObjectForKey(&key);
        };
        let languages = NSArray::from_slice(&[name(language)]);
        // SAFETY: 字符串数组是 `NSUserDefaults` 能存的类型。
        unsafe { self.defaults.setObject_forKey(Some(&languages), &key) };
    }
}

/// 要和 scripts/bundle.sh 里声明的一致。
fn name(language: Language) -> &'static NSString {
    match language {
        Language::Chinese => ns_string!("zh-Hans"),
        Language::English => ns_string!("en"),
    }
}

fn strings(array: &NSArray) -> Retained<NSArray<NSString>> {
    let strings: Vec<_> = array
        .iter()
        .filter_map(|item| item.downcast::<NSString>().ok())
        .collect();
    NSArray::from_retained_slice(&strings)
}

/// 用系统的规则，按用户的语言顺序在支持的两种里挑。都对不上时系统取第一个。
fn best_match(preferences: &NSArray<NSString>) -> Language {
    let supported = NSArray::from_slice(&[name(Language::English), name(Language::Chinese)]);
    let chosen =
        NSBundle::preferredLocalizationsFromArray_forPreferences(&supported, Some(preferences));
    match chosen.firstObject() {
        Some(chosen) if *chosen == *name(Language::Chinese) => Language::Chinese,
        _ => Language::English,
    }
}

#[cfg(test)]
mod tests {
    use objc2::AnyThread;

    use super::*;

    fn list(names: &[&str]) -> Retained<NSArray<NSString>> {
        let names: Vec<_> = names.iter().map(|name| NSString::from_str(name)).collect();
        NSArray::from_retained_slice(&names)
    }

    #[test]
    fn the_first_supported_language_wins() {
        for (preferences, expected) in [
            (&["zh-Hans-CN"][..], Language::Chinese),
            (&["en-US", "zh-Hans-CN"], Language::English),
            // 不支持日文，往下找。
            (&["ja-JP", "zh-Hans-CN"], Language::Chinese),
            (&["ja-JP"], Language::English),
        ] {
            assert_eq!(best_match(&list(preferences)), expected, "{preferences:?}");
        }
    }

    /// 名字写成路径，就存到那个文件里，不碰用户的设置目录。
    #[test]
    fn the_choice_is_stored_where_system_settings_looks() {
        let dir = tempfile::tempdir().unwrap();
        let owner = NSString::from_str(dir.path().join("settings").to_str().unwrap());
        let defaults = NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&owner));
        let setting = MacLanguage {
            defaults: defaults.unwrap(),
            owner,
        };
        let system = setting.preferred();
        assert_eq!(setting.chosen(), None);
        for language in [Language::Chinese, Language::English] {
            setting.choose(Some(language));
            assert_eq!(setting.chosen(), Some(language));
            assert_eq!(setting.preferred(), language);
        }
        // 系统设置写的带地区。
        let written = list(&["zh-Hans-CN", "en-CN"]);
        // SAFETY: 字符串数组是 `NSUserDefaults` 能存的类型。
        unsafe {
            setting
                .defaults
                .setObject_forKey(Some(&written), &NSString::from_str(KEY));
        }
        assert_eq!(setting.chosen(), Some(Language::Chinese));

        setting.choose(None);
        assert_eq!(setting.chosen(), None);
        assert_eq!(setting.preferred(), system);
    }
}

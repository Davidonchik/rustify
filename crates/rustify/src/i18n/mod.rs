//! UI language: system detection, persistence and a small JSON catalog.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// Every language but English: its files, its tag, its own name, what groups its thousands and how
/// it writes a date. The picker shows them in this order.
macro_rules! languages {
    ($($id:ident $file:literal $tag:literal $name:literal $group:literal $date:literal;)*) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum Language {
            #[default]
            English,
            $($id,)*
        }

        const COUNT: usize = 1 + [$($file),*].len();

        impl Language {
            pub const ALL: [Self; COUNT] = [Self::English, $(Self::$id,)*];

            fn info(self) -> Info {
                let (file, tag, name, group, date) = match self {
                    Self::English => ("en", "en-US", "English", ',', ""),
                    $(Self::$id => ($file, $tag, $name, $group, $date),)*
                };
                Info { file, tag, name, group, date }
            }

            fn texts(self) -> Option<[&'static str; 2]> {
                match self {
                    Self::English => None,
                    $(Self::$id => Some([
                        include_str!(concat!($file, "_a.json")),
                        include_str!(concat!($file, "_b.json")),
                    ]),)*
                }
            }
        }
    };
}
struct Info {
    file: &'static str,
    tag: &'static str,
    name: &'static str,
    group: char,
    date: &'static str,
}
languages! {
    Indonesian "id" "id-ID" "Bahasa Indonesia" '.' "d/m/y";
    Malay "ms" "ms-MY" "Bahasa Melayu" ',' "d/m/y";
    Czech "cs" "cs-CZ" "Čeština" '\u{a0}' "d. m. y";
    Danish "da" "da-DK" "Dansk" '.' "d.m.y";
    German "de" "de-DE" "Deutsch" '.' "d.m.y";
    Estonian "et" "et-EE" "Eesti" '\u{a0}' "d.m.y";
    Spanish "es" "es-ES" "Español" '.' "d/m/y";
    Filipino "fil" "fil-PH" "Filipino" ',' "m/d/y";
    French "fr" "fr-FR" "Français" '\u{a0}' "d/m/y";
    Croatian "hr" "hr-HR" "Hrvatski" '.' "d.m.y";
    Italian "it" "it-IT" "Italiano" '.' "d/m/y";
    Latvian "lv" "lv-LV" "Latviešu" '\u{a0}' "d.m.y";
    Lithuanian "lt" "lt-LT" "Lietuvių" '\u{a0}' "y-m-d";
    Hungarian "hu" "hu-HU" "Magyar" '\u{a0}' "y. m. d.";
    Dutch "nl" "nl-NL" "Nederlands" '.' "d-m-y";
    Norwegian "nb" "nb-NO" "Norsk" '\u{a0}' "d.m.y";
    Polish "pl" "pl-PL" "Polski" '\u{a0}' "d.m.y";
    Brazilian "pt_br" "pt-BR" "Português (Brasil)" '.' "d/m/y";
    Portuguese "pt_pt" "pt-PT" "Português (Portugal)" '\u{a0}' "d/m/y";
    Romanian "ro" "ro-RO" "Română" '.' "d.m.y";
    Slovak "sk" "sk-SK" "Slovenčina" '\u{a0}' "d. m. y";
    Serbian "sr" "sr-RS" "Srpski" '.' "d.m.y";
    Finnish "fi" "fi-FI" "Suomi" '\u{a0}' "d.m.y";
    Swedish "sv" "sv-SE" "Svenska" '\u{a0}' "y-m-d";
    Vietnamese "vi" "vi-VN" "Tiếng Việt" '.' "d/m/y";
    Turkish "tr" "tr-TR" "Türkçe" '.' "d.m.y";
    Greek "el" "el-GR" "Ελληνικά" '.' "d/m/y";
    Bulgarian "bg" "bg-BG" "Български" '\u{a0}' "d.m.y";
    Russian "ru" "ru-RU" "Русский" '\u{a0}' "d.m.y";
    Ukrainian "uk" "uk-UA" "Українська" '\u{a0}' "d.m.y";
    Hebrew "he" "he-IL" "עברית" ',' "d.m.y";
    Arabic "ar" "ar-SA" "العربية" ',' "d/m/y";
    Hindi "hi" "hi-IN" "हिन्दी" ',' "d/m/y";
    Thai "th" "th-TH" "ไทย" ',' "d/m/y";
    Japanese "ja" "ja-JP" "日本語" ',' "y/m/d";
    Chinese "zh_cn" "zh-CN" "简体中文" ',' "y/m/d";
    Taiwanese "zh_tw" "zh-TW" "繁體中文" ',' "y/m/d";
    Korean "ko" "ko-KR" "한국어" ',' "y. m. d.";
}

impl Language {
    /// Name shown in the language picker, always in that language.
    pub fn native_name(self) -> &'static str {
        self.info().name
    }

    /// Between the whole part of a number and its fraction.
    pub fn decimal(self) -> char {
        if self.info().group == ',' { '.' } else { ',' }
    }

    /// The locale that decides between the Chinese, Japanese and Korean forms of a character.
    pub fn glyphs(self) -> &'static str {
        match self {
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::Taiwanese => "zh-TW",
            _ => "en-US",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    pub fn from_locale(locale: &str) -> Self {
        let locale = locale.trim().to_ascii_lowercase();
        let mut parts = locale.split(['_', '-', '.', '@']);
        let code = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        let any = |of: &[&str]| rest.iter().any(|p| of.contains(p));
        let code = match code {
            "zh" if any(&["hant", "tw", "hk", "mo"]) && !any(&["hans"]) => "zh_tw",
            "zh" => "zh_cn",
            // Without a country it is the one with the most speakers, as on Windows and macOS.
            "pt" if any(&["pt", "ao", "mz", "cv", "gw", "st", "tl", "mo", "ch", "lu"]) => "pt_pt",
            "pt" => "pt_br",
            "be" | "kk" => "ru",
            "ca" | "gl" => "es",
            "in" => "id",
            "no" | "nn" => "nb",
            "iw" => "he",
            "tl" => "fil",
            "bs" => "hr",
            code => code,
        };
        Self::ALL.into_iter().find(|l| l.info().file == code).unwrap_or_default()
    }

    /// Best-effort system UI locale on a first launch.
    pub fn detect() -> Self {
        if cfg!(test) {
            return Self::English;
        }
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
                fn LCIDToLocaleName(id: u32, name: *mut u16, len: i32, flags: u32) -> i32;
            }
            let mut name = [0u16; 85];
            let len = unsafe {
                LCIDToLocaleName(GetUserDefaultUILanguage().into(), name.as_mut_ptr(), name.len() as i32, 0)
            };
            // The length counts the zero at the end.
            return Self::from_locale(&String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize]));
        }
        #[cfg(not(windows))]
        {
            let env = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
                .iter()
                .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
                .unwrap_or_default();
            let locale = if env.is_empty() || env == "C" || env == "POSIX" {
                // `AppleLocale` is the region, which sets the format of dates and numbers.
                #[cfg(target_os = "macos")]
                {
                    std::process::Command::new("defaults")
                        .args(["read", "-g", "AppleLanguages"])
                        .output()
                        .map(|o| first_language(&String::from_utf8_lossy(&o.stdout)).to_owned())
                        .unwrap_or_default()
                }
                #[cfg(not(target_os = "macos"))]
                String::new()
            } else {
                env
            };
            Self::from_locale(&locale)
        }
    }
}

/// The first entry of a list as `defaults` prints it, one quoted language on each line.
#[cfg(any(target_os = "macos", test))]
fn first_language(list: &str) -> &str {
    list.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').find(|s| !s.is_empty()).unwrap_or("")
}

type Catalog = HashMap<String, String>;

fn catalog(lang: Language) -> Option<&'static Catalog> {
    static CATALOGS: [OnceLock<Catalog>; COUNT] = [const { OnceLock::new() }; COUNT];
    let [a, b] = lang.texts()?;
    Some(CATALOGS[lang.index()].get_or_init(|| {
        let mut map: Catalog = serde_json::from_str(a).expect("language catalog a");
        let more: Catalog = serde_json::from_str(b).expect("language catalog b");
        map.extend(more);
        map
    }))
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Language {
    Language::from_index(CURRENT.load(Ordering::Relaxed) as usize)
}

pub fn set(language: Language) {
    CURRENT.store(language.index() as u8, Ordering::Relaxed);
    let tag = language.info().tag;
    let short = tag.split('-').next().unwrap_or(tag);
    let more = if language == Language::English { "" } else { ",en;q=0.8" };
    rustify_core::client::set_accept_language(Some(format!("{tag},{short};q=0.9{more}")));
}

pub fn lookup(language: Language, key: &str) -> Option<&'static str> {
    catalog(language)?.get(key).map(String::as_str)
}

/// Every key with its text in this language.
#[cfg(all(test, feature = "lab"))]
pub fn texts(language: Language) -> Vec<(&'static str, &'static str)> {
    let keys = catalog(Language::Russian).into_iter().flatten().map(|(key, _)| key.as_str());
    keys.map(|key| (key, lookup(language, key).unwrap_or_else(|| key.split('|').next().unwrap_or(key)))).collect()
}

/// Keys that render as `text` in the current language. Used by in-app search
/// so both the shown translation and the original English label match.
pub fn keys_for(text: &str) -> Vec<&'static str> {
    let mut keys = Vec::new();
    if let Some(map) = catalog(current()) {
        for (key, value) in map {
            if value.as_str() == text {
                keys.push(key.as_str());
            }
        }
    }
    keys
}

/// Translates a static UI key in the current language. What follows a `|` tells apart uses of one
/// English text that other languages word differently, and is not shown.
pub fn tr<'a>(key: &'a str) -> &'a str {
    match lookup(current(), key) {
        Some(s) => s,
        None => key.split('|').next().unwrap_or(key),
    }
}

/// Which form of a noun goes with `n`: for one, for a few, or for many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plural {
    One,
    Few,
    Many,
}
pub fn plural(language: Language, n: u64) -> Plural {
    use Language::*;
    let (ten, hundred) = (n % 10, n % 100);
    let teen = (11..=19).contains(&hundred);
    let (one, few) = match language {
        Russian | Ukrainian | Croatian | Serbian => (ten == 1 && !teen, (2..=4).contains(&ten) && !teen),
        Polish => (n == 1, (2..=4).contains(&ten) && !teen),
        Czech | Slovak => (n == 1, (2..=4).contains(&n)),
        Lithuanian | Latvian => (ten == 1 && !teen, ten > 1 && !teen),
        Romanian => (n == 1, n == 0 || (1..=19).contains(&hundred)),
        Arabic => (n == 1, n == 2 || (3..=10).contains(&hundred)),
        French | Brazilian | Hindi => (n <= 1, false),
        _ => (n == 1, false),
    };
    if one {
        Plural::One
    } else if few {
        Plural::Few
    } else {
        Plural::Many
    }
}
/// A number with its noun, from the templates `one` and `many`, where `{count}` is the number. The
/// form for a few is in the catalogs under `many` with `|few` behind it.
pub fn tn(one: &str, many: &str, n: u64) -> String {
    let count = format_count(n);
    let args = [("count", count.as_str())];
    match plural(current(), n) {
        Plural::One => tf(one, &args),
        Plural::Few => tf(&format!("{many}|few"), &args),
        Plural::Many => tf(many, &args),
    }
}

/// Translates a template key containing `{name}` placeholders and fills them.
pub fn tf(pattern: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(pattern).to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// Translates a generic label that `rustify_core` produces in English in place
/// of Spotify metadata. Any other text is a real name and stays untouched.
pub fn label(text: &str) -> &str {
    match text {
        "Album" | "Artist" | "Audiobook" | "Author" | "Chapter" | "Collection" | "Compilation"
        | "EP" | "Episode" | "Genre" | "Item" | "Listen now" | "Other" | "Playlist" | "Podcast"
        | "Profile" | "Show" | "Single" | "Track" | "Unavailable" | "Unknown"
        | "Unknown artist" | "You" => tr(text),
        _ => text,
    }
}

/// Translates the generic part of a card subtitle: `Album`, `Track · Artist`, `2024 · Single`
/// or `12 followers`. Release rows use a bullet instead of the middle dot.
pub fn subtitle(text: &str) -> String {
    if let Some(n) = text.strip_suffix(" followers").and_then(|n| n.parse().ok()) {
        return tn("{count} follower", "{count} followers", n);
    }
    let (sep, parts) = if let Some(parts) = text.split_once(" \u{2022} ") {
        (" \u{2022} ", Some(parts))
    } else if let Some(parts) = text.split_once(" \u{00B7} ") {
        (" \u{00B7} ", Some(parts))
    } else {
        ("", None)
    };
    match parts {
        Some((year, kind)) if year.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{year}{sep}{}", label(kind))
        }
        Some((kind, detail)) => format!("{}{sep}{detail}", label(kind)),
        None => label(text).to_owned(),
    }
}

/// Groups thousands the way the current language does.
pub fn format_count(n: u64) -> String {
    count_in(current(), n)
}
fn count_in(language: Language, n: u64) -> String {
    use Language::*;
    let text = rustify_core::catalog::format_count(n);
    match language {
        // These leave four-digit numbers ungrouped.
        Spanish | Polish | Portuguese | Italian | Bulgarian | Estonian | Latvian if n < 10_000 => n.to_string(),
        // Thousands, and from there on in pairs: 12,34,567.
        Hindi if n >= 100_000 => {
            let (mut high, mut out) = (n / 1000, format!(",{:03}", n % 1000));
            while high >= 100 {
                out = format!(",{:02}{out}", high % 100);
                high /= 100;
            }
            format!("{high}{out}")
        }
        _ => text.replace(',', language.info().group.encode_utf8(&mut [0; 4])),
    }
}

/// A date in the numbers of the current language, with its year if there is one.
pub fn format_date(year: Option<&str>, month: usize, day: usize) -> String {
    date_in(current(), year, month, day)
}
fn date_in(language: Language, year: Option<&str>, month: usize, day: usize) -> String {
    let order = match language {
        Language::English => "y-m-d",
        language => language.info().date,
    };
    let between = ['.', '/', '-', ' '];
    let order = match (year, order.strip_prefix('y'), order.strip_suffix('y')) {
        (None, Some(rest), _) => rest.trim_start_matches(between),
        (None, _, Some(rest)) => rest.trim_end_matches(between),
        _ => order,
    };
    let (day, month) = (format!("{day:02}"), format!("{month:02}"));
    order.replace('d', &day).replace('m', &month).replace('y', year.unwrap_or_default())
}

pub fn format_duration_long(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (h, m) = ((minutes / 60).to_string(), (minutes % 60).to_string());
    if minutes >= 60 {
        tf("{h} hr {m} min", &[("h", &h), ("m", &m)])
    } else {
        tf("{m} min", &[("m", &m)])
    }
}

fn stored_language() -> Option<Language> {
    let path = rustify_core::user_data::data_dir().join("interface.json");
    let bytes = std::fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    serde_json::from_value(value.get("language")?.clone()).ok()
}

/// Called once when the app starts, before the login screen is drawn.
pub fn init_for_launch() -> Language {
    let language = stored_language().unwrap_or_else(Language::detect);
    set(language);
    language
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_map_to_supported_languages() {
        assert_eq!(Language::from_locale("ru_RU.UTF-8"), Language::Russian);
        assert_eq!(Language::from_locale("pl-PL"), Language::Polish);
        assert_eq!(Language::from_locale("de_DE"), Language::German);
        assert_eq!(Language::from_locale("es_ES"), Language::Spanish);
        assert_eq!(Language::from_locale("id_ID"), Language::Indonesian);
        assert_eq!(Language::from_locale("in_ID"), Language::Indonesian);
        assert_eq!(Language::from_locale("fr_FR"), Language::French);
        assert_eq!(Language::from_locale("en_US"), Language::English);
        assert_eq!(Language::from_locale("ka_GE"), Language::English);
        assert_eq!(Language::from_locale(""), Language::English);
        for (locale, language) in [
            ("ja_JP.UTF-8", Language::Japanese),
            ("pt_BR", Language::Brazilian),
            ("pt", Language::Brazilian),
            ("pt-PT", Language::Portuguese),
            ("zh_CN.UTF-8", Language::Chinese),
            ("zh-Hans-HK", Language::Chinese),
            ("zh-Hant-TW", Language::Taiwanese),
            ("zh_HK", Language::Taiwanese),
            ("nn_NO", Language::Norwegian),
            ("sr_RS@latin", Language::Serbian),
            ("fil-PH", Language::Filipino),
            ("uk_UA", Language::Ukrainian),
        ] {
            assert_eq!(Language::from_locale(locale), language, "{locale}");
        }
        for language in Language::ALL {
            assert_eq!(Language::from_locale(language.info().tag), language);
        }
    }

    /// What `interface.json` of older versions has.
    #[test]
    fn a_saved_language_is_still_known() {
        let old = ["english", "russian", "polish", "german", "spanish", "indonesian", "french"];
        use Language::*;
        for (name, language) in old.into_iter().zip([English, Russian, Polish, German, Spanish, Indonesian, French]) {
            assert_eq!(serde_json::from_value::<Language>(name.into()).unwrap(), language);
        }
    }

    #[test]
    fn dates_and_numbers_follow_the_language() {
        let of = |l, n| (date_in(l, Some("2026"), 2, 9), date_in(l, None, 2, 9), count_in(l, n));
        let is = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(of(Language::Russian, 1234), is("09.02.2026", "09.02", "1\u{a0}234"));
        assert_eq!(of(Language::French, 1234), is("09/02/2026", "09/02", "1\u{a0}234"));
        assert_eq!(of(Language::Polish, 1234), is("09.02.2026", "09.02", "1234"));
        assert_eq!(of(Language::Czech, 1234), is("09. 02. 2026", "09. 02", "1\u{a0}234"));
        assert_eq!(of(Language::Hungarian, 12345), is("2026. 02. 09.", "02. 09.", "12\u{a0}345"));
        assert_eq!(of(Language::Japanese, 1234567), is("2026/02/09", "02/09", "1,234,567"));
        assert_eq!(of(Language::Hindi, 1234567), is("09/02/2026", "09/02", "12,34,567"));
        assert_eq!(of(Language::Hindi, 12345), is("09/02/2026", "09/02", "12,345"));
        assert_eq!(of(Language::Hindi, 100_000).2, "1,00,000");
    }

    #[test]
    fn the_first_language_of_macos_counts() {
        let first = |list| Language::from_locale(first_language(list));
        assert_eq!(first("(\n    \"en-PL\",\n    \"pl-PL\"\n)\n"), Language::English);
        assert_eq!(first("(\n    \"ru-RU\",\n    en\n)\n"), Language::Russian);
        assert_eq!(first("(\n    fr\n)\n"), Language::French);
        assert_eq!(first(""), Language::English);
    }

    #[test]
    fn native_names_and_indices_round_trip() {
        assert_eq!(Language::Russian.native_name(), "Русский");
        assert_eq!(Language::Polish.native_name(), "Polski");
        for (i, language) in Language::ALL.into_iter().enumerate() {
            assert_eq!(language.index(), i);
            assert_eq!(Language::from_index(i), language);
        }
    }

    #[test]
    fn nouns_follow_their_number() {
        use Plural::*;
        let ru = [1, 2, 5, 11, 12, 21, 22, 111, 112].map(|n| plural(Language::Russian, n));
        assert_eq!(ru, [One, Few, Many, Many, Many, One, Few, Many, Many]);
        let pl = [1, 2, 5, 12, 21, 22].map(|n| plural(Language::Polish, n));
        assert_eq!(pl, [One, Few, Many, Many, Many, Few]);
        assert_eq!([0, 1, 2].map(|n| plural(Language::English, n)), [Many, One, Many]);
        assert_eq!([0, 1, 2].map(|n| plural(Language::Brazilian, n)), [One, One, Many]);
        assert_eq!([1, 2, 4, 5, 22].map(|n| plural(Language::Czech, n)), [One, Few, Few, Many, Many]);
        assert_eq!([0, 1, 19, 20, 101, 120].map(|n| plural(Language::Romanian, n)), [Few, One, Few, Many, Few, Many]);
        assert_eq!([1, 9, 10, 11, 21, 25].map(|n| plural(Language::Lithuanian, n)), [One, Few, Many, Many, One, Few]);
        assert_eq!([1, 2, 10, 11, 102, 103].map(|n| plural(Language::Arabic, n)), [One, Few, Few, Many, Many, Few]);
        assert_eq!(lookup(Language::Russian, "{count} followers|few"), Some("{count} подписчика"));
    }

    /// A file saved in the wrong encoding has question marks where its letters were.
    #[test]
    fn no_letter_became_a_question_mark() {
        for language in Language::ALL {
            for (key, text) in catalog(language).into_iter().flatten() {
                let letters: Vec<char> = text.chars().collect();
                let lost = letters.windows(2).any(|w| w[0] == '?' && (w[1] == '?' || w[1].is_alphabetic()));
                assert!(!lost, "{language:?} {key:?}: {text:?}");
            }
        }
    }

    #[test]
    fn every_language_has_translations() {
        let base = catalog(Language::Russian).expect("catalog");
        for language in Language::ALL {
            if language == Language::English {
                continue;
            }
            let map = catalog(language).expect("catalog");
            assert!(map.len() > 100, "{language:?} catalog too small");
            assert!(!map.values().any(|v| v.contains('|')), "{language:?} shows a note of a key");
            assert_eq!(map.len(), base.len(), "{language:?} key count");
            for key in base.keys() {
                let value = map
                    .get(key)
                    .unwrap_or_else(|| panic!("{language:?} missing {key:?}"));
                assert!(!value.trim().is_empty(), "{language:?} empty {key:?}");
                let placeholders = |s: &str| {
                    let mut found: Vec<String> = s
                        .split('{')
                        .skip(1)
                        .filter_map(|p| p.split('}').next().map(str::to_owned))
                        .collect();
                    found.sort();
                    found
                };
                assert_eq!(
                    placeholders(key),
                    placeholders(value),
                    "{language:?} placeholders for {key:?}"
                );
            }
        }
    }

    #[test]
    fn generic_labels_are_translated_but_names_are_not() {
        for language in Language::ALL.into_iter().skip(1) {
            for key in [
                "Album",
                "Artist",
                "Audiobook",
                "Author",
                "Chapter",
                "Collection",
                "Compilation",
                "EP",
                "Episode",
                "Genre",
                "Item",
                "Listen now",
                "Other",
                "Playlist",
                "Podcast",
                "Profile",
                "Show",
                "Single",
                "Track",
                "Unavailable",
                "Unknown",
                "Unknown artist",
                "You",
            ] {
                assert!(lookup(language, key).is_some(), "{language:?} {key:?}");
            }
        }
        // Tests run in English, so this checks the shape is preserved.
        for text in ["Track · Rock", "2024 · Single", "Single • One, Two", "Episode • Show", "Rock", "Profile · bob", ""] {
            assert_eq!(subtitle(text), text);
        }
        assert_eq!(format_duration_long(3_720_000), "1 hr 2 min");
        assert_eq!(format_duration_long(120_000), "2 min");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[test]
    fn translates_core_labels_and_templates() {
        assert_eq!(lookup(Language::Russian, "Settings"), Some("Настройки"));
        assert_eq!(lookup(Language::Polish, "Language"), Some("Język"));
        assert_eq!(lookup(Language::German, "Settings"), Some("Einstellungen"));
        assert_eq!(lookup(Language::Spanish, "Settings"), Some("Ajustes"));
        assert_eq!(lookup(Language::Indonesian, "Settings"), Some("Pengaturan"));
        assert_eq!(lookup(Language::Indonesian, "Now Playing"), Some("Sedang Diputar"));
        assert_eq!(lookup(Language::French, "Settings"), Some("Réglages"));
        let map = catalog(Language::Russian).expect("catalog");
        assert_eq!(
            map["Welcome to Rustify"],
            lookup(Language::Russian, "Welcome to Rustify").unwrap()
        );
    }
}

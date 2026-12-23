//! Dört dilli metinler: İngilizce (varsayılan), Türkçe, Azerice, Rusça.
//!
//! Metinler kullanıldıkları yerde `t("Türkçe", "English")` diye yazılır; Azerice
//! ve Rusça karşılıkları İngilizcesine bakılarak `lang.rs` tablosundan bulunur.

use crate::lang::TABLE;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    En,
    Tr,
    Az,
    Ru,
}

impl Lang {
    /// (ayar dosyasındaki kod, dilin kendi adı)
    pub const ALL: [(Lang, &'static str, &'static str); 4] = [
        (Lang::En, "en", "English"),
        (Lang::Tr, "tr", "Türkçe"),
        (Lang::Az, "az", "Azərbaycanca"),
        (Lang::Ru, "ru", "Русский"),
    ];

    /// Seçim yapılmadıysa İngilizce.
    pub fn from_code(code: &str) -> Lang {
        Self::ALL.iter().find(|l| l.1 == code).map_or(Lang::En, |l| l.0)
    }

    pub fn code(self) -> &'static str {
        Self::ALL[self as usize].1
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn lang() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize].0
}

pub fn set_lang(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn t(tr: &'static str, en: &'static str) -> &'static str {
    pick(lang(), tr, en)
}

fn pick(lang: Lang, tr: &'static str, en: &'static str) -> &'static str {
    static MAP: OnceLock<HashMap<&str, (&str, &str)>> = OnceLock::new();
    let found = || MAP.get_or_init(|| TABLE.iter().map(|&(en, az, ru)| (en, (az, ru))).collect()).get(en);
    match lang {
        Lang::En => en,
        Lang::Tr => tr,
        Lang::Az => found().map_or(en, |f| f.0),
        Lang::Ru => found().map_or(en, |f| f.1),
    }
}

/// `{}` yerlerini sırayla doldurur.
pub fn fill(pattern: &str, args: &[&dyn Display]) -> String {
    let mut parts = pattern.split("{}");
    let mut out = parts.next().unwrap_or("").to_owned();
    for (i, part) in parts.enumerate() {
        if let Some(arg) = args.get(i) {
            out.push_str(&arg.to_string());
        }
        out.push_str(part);
    }
    out
}

/// `t` gibi, ama `{}` yerlerine değer koyar.
#[macro_export]
macro_rules! tf {
    ($tr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::fill($crate::i18n::t($tr, $en), &[$(&$arg as &dyn std::fmt::Display),*])
    };
}

/// 71309 -> "71.3k", "71,3 B", "71,3 min", "71,3 тыс."
pub fn short_number(n: u64) -> String {
    short_number_in(lang(), n)
}

fn short_number_in(lang: Lang, n: u64) -> String {
    let (value, thousands) = match n {
        0..=999 => return n.to_string(),
        1_000..=999_999 => (n as f64 / 1e3, true),
        _ => (n as f64 / 1e6, false),
    };
    let unit = match (lang, thousands) {
        (Lang::En, true) => "k",
        (Lang::En, false) => "M",
        (Lang::Tr, true) => " B",
        (Lang::Tr, false) => " Mn",
        (Lang::Az, true) => " min",
        (Lang::Az, false) => " mln",
        (Lang::Ru, true) => " тыс.",
        (Lang::Ru, false) => " млн",
    };
    let text = if value < 100.0 { format!("{value:.1}") } else { format!("{value:.0}") };
    let text = text.strip_suffix(".0").map(str::to_owned).unwrap_or(text);
    decimal(lang, text) + unit
}

/// İngilizce dışındaki diller ondalık virgül kullanır.
fn decimal(lang: Lang, text: String) -> String {
    if lang == Lang::En {
        text
    } else {
        text.replace('.', ",")
    }
}

/// 1644553 -> "1,644,553", "1.644.553", "1 644 553"
pub fn long_number(n: u64) -> String {
    long_number_in(lang(), n)
}

fn long_number_in(lang: Lang, n: u64) -> String {
    let separator = match lang {
        Lang::En => ',',
        Lang::Tr | Lang::Az => '.',
        Lang::Ru => '\u{a0}',
    };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// 0.45 -> "45%", Türkçede "%45"
pub fn percent(part: f32) -> String {
    match lang() {
        Lang::Tr => format!("%{:.0}", part * 100.0),
        _ => format!("{:.0}%", part * 100.0),
    }
}

pub fn bytes(n: u64) -> String {
    let lang = lang();
    let (mb, gb) = if lang == Lang::Ru { ("МБ", "ГБ") } else { ("MB", "GB") };
    let value = n as f64 / 1_048_576.0;
    let (text, unit) = if value >= 1024.0 {
        (format!("{:.1}", value / 1024.0), gb)
    } else if value >= 10.0 {
        (format!("{value:.0}"), mb)
    } else {
        (format!("{:.1}", value.max(0.1)), mb)
    };
    format!("{} {unit}", decimal(lang, text))
}

fn today() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}

/// Bu tarihten bugüne geçen gün sayısı.
pub fn days_since(iso: &str) -> Option<i64> {
    Some((today() - parse_iso_days(iso)?).max(0))
}

/// GitHub tarihini ("2026-12-23T10:00:00Z") bugüne göre anlatır.
pub fn ago(iso: &str) -> String {
    days_since(iso).map(|d| ago_in(lang(), d)).unwrap_or_default()
}

fn ago_in(lang: Lang, days: i64) -> String {
    let word = |en: &str, tr: &str, az: &str, ru: &str| {
        match lang {
            Lang::En => en,
            Lang::Tr => tr,
            Lang::Az => az,
            Lang::Ru => ru,
        }
        .to_owned()
    };
    match days {
        0 => word("today", "bugün", "bugün", "сегодня"),
        1 => word("yesterday", "dün", "dünən", "вчера"),
        2..=30 => {
            let ru = russian_plural(days, "день", "дня", "дней");
            let unit = word("days ago", "gün önce", "gün əvvəl", &format!("{ru} назад"));
            format!("{days} {unit}")
        }
        31..=59 => word("1 month ago", "1 ay önce", "1 ay əvvəl", "месяц назад"),
        60..=364 => {
            let n = days / 30;
            let ru = russian_plural(n, "месяц", "месяца", "месяцев");
            let unit = word("months ago", "ay önce", "ay əvvəl", &format!("{ru} назад"));
            format!("{n} {unit}")
        }
        365..=729 => word("1 year ago", "1 yıl önce", "1 il əvvəl", "год назад"),
        _ => {
            let n = days / 365;
            let ru = russian_plural(n, "год", "года", "лет");
            let unit = word("years ago", "yıl önce", "il əvvəl", &format!("{ru} назад"));
            format!("{n} {unit}")
        }
    }
}

/// 1 день, 3 дня, 5 дней, 11 дней, 21 день
fn russian_plural<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    }
}

fn parse_iso_days(iso: &str) -> Option<i64> {
    let mut parts = iso.get(..10)?.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    Some(days_from_civil(y, m, d))
}

/// 1970-01-01'den bu yana geçen gün (Howard Hinnant'ın takvim algoritması).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Bugünden `days` gün öncesi, GitHub aramasının istediği biçimde.
pub fn iso_days_ago(days: i64) -> String {
    let z = today() - days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(parse_iso_days("2026-12-23T10:00:00Z"), Some(20_810));
        let today = iso_days_ago(0);
        assert_eq!(parse_iso_days(&today), parse_iso_days(&iso_days_ago(40)).map(|d| d + 40));
    }

    #[test]
    fn numbers() {
        assert_eq!(short_number_in(Lang::En, 950), "950");
        assert_eq!(short_number_in(Lang::En, 71_309), "71.3k");
        assert_eq!(short_number_in(Lang::Tr, 71_309), "71,3 B");
        assert_eq!(short_number_in(Lang::Az, 62_000), "62 min");
        assert_eq!(short_number_in(Lang::Ru, 137_152), "137 тыс.");
        assert_eq!(long_number_in(Lang::En, 1_644_553), "1,644,553");
        assert_eq!(long_number_in(Lang::Tr, 1_644_553), "1.644.553");
    }

    #[test]
    fn dates() {
        assert_eq!(ago_in(Lang::En, 5), "5 days ago");
        assert_eq!(ago_in(Lang::Az, 5), "5 gün əvvəl");
        for (days, want) in
            [(2, "2 дня назад"), (11, "11 дней назад"), (21, "21 день назад"), (40, "месяц назад")]
        {
            assert_eq!(ago_in(Lang::Ru, days), want);
        }
        assert_eq!(ago_in(Lang::Ru, 100), "3 месяца назад");
        assert_eq!(ago_in(Lang::Ru, 365 * 6), "6 лет назад");
    }

    #[test]
    fn english_until_chosen() {
        assert_eq!(Lang::from_code(""), Lang::En);
        assert_eq!(Lang::from_code("de"), Lang::En);
        for (lang, code, _) in Lang::ALL {
            assert_eq!(Lang::from_code(code), lang);
            assert_eq!(lang.code(), code);
        }
    }

    #[test]
    fn filling() {
        assert_eq!(fill("{} / {}  {}", &[&1, &"iki", &3.5]), "1 / iki  3.5");
        assert_eq!(fill("boş", &[]), "boş");
    }

    /// Kaynak koddaki `t("…", "…")` çağrılarını toplar: (Türkçe, İngilizce).
    fn texts_in_source() -> Vec<(String, String)> {
        fn literal(s: &str) -> Option<(String, &str)> {
            let s = s.trim_start().strip_prefix('"')?;
            let mut out = String::new();
            let mut chars = s.char_indices();
            while let Some((i, c)) = chars.next() {
                match c {
                    '"' => return Some((out, &s[i + 1..])),
                    '\\' => out.push(match chars.next()?.1 {
                        'n' => '\n',
                        c => c,
                    }),
                    c => out.push(c),
                }
            }
            None
        }
        let mut found = Vec::new();
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            // Bu dosya ve tablonun kendisi örnek içerir.
            if path.ends_with("i18n.rs") || path.ends_with("lang.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for call in ["t(", "tf!(", "say(", "topic("] {
                for (at, _) in source.match_indices(call) {
                    let before = source[..at].chars().next_back().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' {
                        continue;
                    }
                    let mut rest = &source[at + call.len()..];
                    if call == "topic(" {
                        let Some((_, r)) = literal(rest) else { continue };
                        rest = r.trim_start().trim_start_matches(',');
                    }
                    let Some((tr, r)) = literal(rest) else { continue };
                    let Some((en, _)) = r.trim_start().strip_prefix(',').and_then(literal) else { continue };
                    found.push((tr, en));
                }
            }
        }
        for s in crate::shelves::SHELVES {
            found.push((s.tr.into(), s.en.into()));
        }
        for g in crate::shelves::GROUPS.iter().filter(|g| !g.en.is_empty()) {
            found.push((g.tr.into(), g.en.into()));
        }
        found
    }

    #[test]
    fn every_text_is_translated() {
        let texts = texts_in_source();
        assert!(texts.len() > 150, "yalnızca {} metin bulundu", texts.len());
        let holes = |s: &str| s.matches("{}").count();
        let mut missing = Vec::new();
        for (tr, en) in &texts {
            assert_eq!(holes(tr), holes(en), "{en}");
            match TABLE.iter().find(|row| row.0 == en) {
                None => missing.push(en.clone()),
                Some((_, az, ru)) => {
                    assert!(!az.is_empty() && !ru.is_empty(), "{en}");
                    assert_eq!((holes(az), holes(ru)), (holes(en), holes(en)), "{en}");
                }
            }
        }
        assert!(missing.is_empty(), "lang.rs dosyasında eksik: {missing:#?}");
        // Artık kullanılmayan satır kalmasın.
        for (en, ..) in TABLE {
            assert!(texts.iter().any(|t| t.1 == *en), "kullanılmıyor: {en}");
        }
    }
}

//! Offline title checks, independent of member settings, subtitles and topic reviews.
pub use crate::domain::Screened;
use icu_normalizer::DecomposingNormalizer;
use std::sync::OnceLock;

pub const MESSAGE: &str = "标题禁止出现 K-pop 人名，请改用内容或情境描述";
// Bind a replaceable preview to the checked renderer generation and alias data.
pub const PREVIEW_RULES: &str = concat!(
    "bound-candidate-three-formats-layered-reactions-slow-release\n",
    include_str!("../references/kpop.csv")
);

// A separate review scope keeps older pair-only uploaders fail-closed.
pub fn video_only_rules() -> String {
    format!("pinned-video-only-v1\n{PREVIEW_RULES}")
}

// NFKD covers full-width Latin text, decomposed accents and Hangul jamo.
// Short or ambiguous Latin stage names require word boundaries (V vs Vlog).
// Join separated pieces within a Latin run as well, e.g. a line-broken name.
const MAX_WORD: usize = 12;
fn normalized(text: &str) -> (String, String) {
    let mut compact = String::new();
    let mut words = String::from(" ");
    let mut run = String::new();
    let mut starts = Vec::new();
    let mut new_word = true;
    for c in DecomposingNormalizer::new_nfkd()
        .normalize_iter(text.chars())
        .flat_map(char::to_lowercase)
        .chain([' '])
    {
        if c.is_alphanumeric() {
            compact.push(c);
        }
        if c.is_ascii_alphanumeric() {
            if new_word {
                starts.push(run.len());
                new_word = false;
            }
            run.push(c);
        } else if !matches!(c, '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{feff}') {
            if !new_word {
                starts.retain(|&start| run.len() - start <= MAX_WORD);
                for &start in &starts {
                    words.push_str(&run[start..]);
                    words.push(' ');
                }
                new_word = true;
            }
            if c.is_alphanumeric() {
                starts.clear();
                run.clear();
            }
        }
    }
    (compact, words)
}

#[derive(Default)]
struct Names {
    compact: Vec<Vec<u8>>,
    words: Vec<Vec<u8>>,
}
fn patterns() -> &'static Names {
    static LIST: OnceLock<Names> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut list = Names::default();
        for row in include_str!("../references/kpop.csv").lines().skip(1) {
            let (mode, names) = row.split_once(',').expect("K-pop 别名行缺少匹配方式");
            assert!(matches!(mode, "compact" | "word"));
            for name in names.split(',') {
                let (full, token) = normalized(name);
                let word = mode == "word";
                if word {
                    assert!(full.is_ascii() && full.len() <= MAX_WORD && token.trim() == full);
                }
                let needle = if word { token } else { full };
                assert!(!needle.trim().is_empty());
                let target = if word {
                    &mut list.words
                } else {
                    &mut list.compact
                };
                target.push(needle.into_bytes());
            }
        }
        assert!(!list.compact.is_empty() && !list.words.is_empty());
        list
    })
}

pub fn screen(title: &str) -> Screened<'_> {
    let (compact, words) =
        crate::domain::names::ascii_word(title.as_bytes()).unwrap_or_else(|| {
            let (a, b) = normalized(title);
            (a.into_bytes(), b.into_bytes())
        });
    let list = patterns();
    Screened {
        text: title,
        blank: title.trim().is_empty(),
        compact,
        words,
        compact_aliases: &list.compact,
        word_aliases: &list.words,
    }
}

pub fn argument(title: &str) -> Option<String> {
    crate::domain::headline::argument(&screen(title))
}

pub fn forbidden(title: &str) -> bool {
    screen(title).forbidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_include_multiline_and_compatibility_forms() {
        for title in [
            "张元英仿妆",
            "張·員\n瑛",
            "像谁？张\u{200b}元 英",
            "Jang Won-Young",
            "장원영",
            "ＲＯＳÉ的歌",
            "Rose\u{301}",
            "跟ＩＵ学",
            "跟Ｉ·Ｕ学",
            "Li\nsa跳舞",
            "R.O.S.É",
            "像JENNIE",
            "金泰亨",
            "Jung Kook",
        ] {
            assert!(forbidden(title), "{title}");
        }
        for title in [
            "化了个新妆，猜猜主题",
            "这首 K-pop 真好听",
            "Vlog",
            "LIVE",
            "Rosewood",
            "Vlog in Seoul",
            "Elisa",
            "今日份晚安",
        ] {
            assert!(!forbidden(title), "{title}");
        }
    }
}

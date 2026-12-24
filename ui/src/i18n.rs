//! The app's text in the user's language. Keys are the English source text,
//! so a missing translation still shows English; `%{0}`, `%{1}`… are filled
//! in the order the call site passes them.

use nsh_core::platform::Locale;

/// The text of an English source key in the current language (reactive).
pub fn tr(key: &str) -> String {
    fill(&template(key), &[])
}

/// The text of a key only known at run time (a `Failure` from the backend).
pub fn tr_args(key: &str, args: &[String]) -> String {
    fill(&template(key), args)
}

fn template(key: &str) -> String {
    let text = nsh_core::i18n::translate(key, None, &[]);
    if is_missing(&text, key) {
        key.to_owned()
    } else {
        text
    }
}

/// Whether `text` is the `<locale>.<key>` a missing translation shows as.
fn is_missing(text: &str, key: &str) -> bool {
    let Some(prefix_len) = text.len().checked_sub(key.len() + 1) else {
        return false;
    };
    if !text.ends_with(key) || text.as_bytes()[prefix_len] != b'.' {
        return false;
    }
    let prefix = &text[..prefix_len];
    !prefix.is_empty()
        && prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Fills `%{0}`, `%{1}`… from `args`; extra params are ignored.
pub fn fill(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut next = 0usize;
    let mut i = 0usize;
    while i < template.len() {
        let rest = &template[i..];
        if let Some(inner) = rest.strip_prefix("%{")
            && let Some(close) = inner.find('}')
            && let Ok(index) = inner[..close].parse::<usize>()
        {
            if let Some(arg) = args.get(index) {
                out.push_str(arg);
            }
            i += 2 + close + 1;
            continue;
        }
        if rest.starts_with("{}") {
            if let Some(arg) = args.get(next) {
                out.push_str(arg);
            }
            next += 1;
            i += 2;
            continue;
        }
        let ch = rest.chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/* --------------------------------------------------------------- languages */

pub struct Language {
    pub tag: &'static str,
    pub name: &'static str,
}

/// Every language the app ships, by the name each speaks for itself.
pub const LANGUAGES: [Language; 2] = [
    Language {
        tag: "en",
        name: "English",
    },
    Language {
        tag: "zh-CN",
        name: "简体中文",
    },
];

pub fn available_languages() -> Vec<&'static Language> {
    let present = nsh_core::i18n::available_locales();
    LANGUAGES
        .iter()
        .filter(|language| present.iter().any(|tag| tag == language.tag))
        .collect()
}

/// The language name to show for a tag (`zh-CN` → 简体中文, `en-US` → English).
pub fn language_name(tag: &str) -> String {
    if let Some(exact) = LANGUAGES.iter().find(|language| language.tag == tag) {
        return exact.name.to_owned();
    }
    let base = tag.split('-').next().unwrap_or(tag);
    if let Some(found) = LANGUAGES.iter().find(|language| language.tag == base) {
        return found.name.to_owned();
    }
    tag.to_owned()
}

/// `None` follows the system's language again.
pub fn apply_locale(tag: Option<&str>) {
    nsh_core::i18n::set_locale(tag.and_then(Locale::parse));
}

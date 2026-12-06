//! Interface language: English (default) or Brazilian Portuguese.
//!
//! Strings live next to the code that uses them, in both languages:
//! `tr!("Save", "Salvar")` returns a `&'static str`, and
//! `trf!("{n} parts", "{n} peças")` works like `format!` (inline arguments
//! from the surrounding scope are captured by both templates).

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    PtBr,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::PtBr];

    /// Value stored in the config file.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-BR",
        }
    }

    /// Name shown in the language picker (always in its own language).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::PtBr => "Português (Brasil)",
        }
    }

    pub fn from_code(code: &str) -> Lang {
        match code.to_ascii_lowercase().as_str() {
            "pt" | "pt-br" | "pt_br" => Lang::PtBr,
            _ => Lang::En,
        }
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn get() -> Lang {
    if LANG.load(Ordering::Relaxed) == Lang::PtBr as u8 {
        Lang::PtBr
    } else {
        Lang::En
    }
}

/// True when the interface is in Portuguese.
#[inline]
pub fn pt() -> bool {
    LANG.load(Ordering::Relaxed) == Lang::PtBr as u8
}

/// Picks the string for the current language.
#[macro_export]
macro_rules! tr {
    ($en:expr, $pt:expr $(,)?) => {
        if $crate::i18n::pt() {
            $pt
        } else {
            $en
        }
    };
}

/// `format!` with one template per language.
#[macro_export]
macro_rules! trf {
    ($en:literal, $pt:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::pt() {
            format!($pt $(, $arg)*)
        } else {
            format!($en $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    // Other tests run in parallel and expect English, so this one never
    // switches the global language; it only checks the parsing and the
    // English branch of the macros.
    #[test]
    fn parses_codes_and_defaults_to_english() {
        let n = 3;
        assert_eq!(get(), Lang::En);
        assert_eq!(crate::tr!("Save", "Salvar"), "Save");
        assert_eq!(crate::trf!("{n} parts", "{n} peças"), "3 parts");
        assert_eq!(Lang::from_code("pt-BR"), Lang::PtBr);
        assert_eq!(Lang::from_code("pt_BR"), Lang::PtBr);
        assert_eq!(Lang::from_code("en"), Lang::En);
        assert_eq!(Lang::from_code("xx"), Lang::En);
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), l);
        }
    }
}

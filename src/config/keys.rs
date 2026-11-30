use std::fmt;
use std::str::FromStr;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyConfig {
    pub scroll_down: Vec<KeyBinding>,
    pub scroll_up: Vec<KeyBinding>,
    pub half_page_down: Vec<KeyBinding>,
    pub half_page_up: Vec<KeyBinding>,
    pub page_down: Vec<KeyBinding>,
    pub page_up: Vec<KeyBinding>,
    pub top: Vec<KeyBinding>,
    pub bottom: Vec<KeyBinding>,
    pub next_sheet: Vec<KeyBinding>,
    pub previous_sheet: Vec<KeyBinding>,
    pub zoom_in: Vec<KeyBinding>,
    pub zoom_out: Vec<KeyBinding>,
    pub zoom_reset: Vec<KeyBinding>,
    pub quit: Vec<KeyBinding>,
}

impl Default for KeyConfig {
    fn default() -> Self {
        let keys = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.parse().expect("default key bindings are valid"))
                .collect()
        };
        Self {
            scroll_down: keys(&["j", "down"]),
            scroll_up: keys(&["k", "up"]),
            half_page_down: keys(&["ctrl-d"]),
            half_page_up: keys(&["ctrl-u"]),
            page_down: keys(&["space", "pagedown", "ctrl-f"]),
            page_up: keys(&["pageup", "ctrl-b"]),
            top: keys(&["g", "home"]),
            bottom: keys(&["G", "end"]),
            next_sheet: keys(&["n", "]"]),
            previous_sheet: keys(&["p", "["]),
            zoom_in: keys(&["+", "="]),
            zoom_out: keys(&["-"]),
            zoom_reset: keys(&["0"]),
            quit: keys(&["q", "esc", "ctrl-c"]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct KeyBinding {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl FromStr for KeyBinding {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut modifiers = KeyModifiers::NONE;
        let mut name = text;
        'prefixes: loop {
            for (prefix, modifier) in [
                ("ctrl-", KeyModifiers::CONTROL),
                ("alt-", KeyModifiers::ALT),
                ("shift-", KeyModifiers::SHIFT),
            ] {
                let has_prefix = name
                    .get(..prefix.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(prefix));
                if has_prefix && name.len() > prefix.len() {
                    modifiers |= modifier;
                    name = &name[prefix.len()..];
                    continue 'prefixes;
                }
            }
            break;
        }

        let mut chars = name.chars();
        let code = match (chars.next(), chars.next()) {
            (Some(char), None) => KeyCode::Char(char),
            _ => match name.to_ascii_lowercase().as_str() {
                "space" => KeyCode::Char(' '),
                "enter" => KeyCode::Enter,
                "tab" => KeyCode::Tab,
                "esc" => KeyCode::Esc,
                "backspace" => KeyCode::Backspace,
                "up" => KeyCode::Up,
                "down" => KeyCode::Down,
                "left" => KeyCode::Left,
                "right" => KeyCode::Right,
                "home" => KeyCode::Home,
                "end" => KeyCode::End,
                "pageup" => KeyCode::PageUp,
                "pagedown" => KeyCode::PageDown,
                lower => match lower.strip_prefix('f').map(str::parse) {
                    Some(Ok(number @ 1..=12)) => KeyCode::F(number),
                    _ => return Err(format!("unknown key `{text}`")),
                },
            },
        };
        Ok(Self::from(KeyEvent::new(code, modifiers)))
    }
}

impl TryFrom<String> for KeyBinding {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl From<KeyEvent> for KeyBinding {
    fn from(key_event: KeyEvent) -> Self {
        let KeyEvent {
            mut code,
            mut modifiers,
            ..
        } = key_event;
        if let KeyCode::Char(char) = code
            && modifiers.contains(KeyModifiers::SHIFT)
        {
            code = KeyCode::Char(char.to_ascii_uppercase());
            modifiers.remove(KeyModifiers::SHIFT);
        }
        Self { code, modifiers }
    }
}

impl fmt::Display for KeyBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.modifiers.is_empty() {
            write!(f, "{}", self.code)
        } else {
            write!(f, "{}+{}", self.modifiers, self.code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(code: KeyCode, modifiers: KeyModifiers) -> KeyBinding {
        KeyBinding { code, modifiers }
    }

    fn parse(text: &str) -> KeyBinding {
        text.parse().expect("the key is valid")
    }

    #[test]
    fn parses_single_characters_case_sensitively() {
        assert_eq!(parse("j"), binding(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(parse("G"), binding(KeyCode::Char('G'), KeyModifiers::NONE));
        assert_ne!(parse("g"), parse("G"));
        assert_eq!(parse("-"), binding(KeyCode::Char('-'), KeyModifiers::NONE));
    }

    #[test]
    fn parses_modifiers() {
        assert_eq!(
            parse("ctrl-d"),
            binding(KeyCode::Char('d'), KeyModifiers::CONTROL)
        );
        assert_eq!(
            parse("Ctrl-Alt-x"),
            binding(
                KeyCode::Char('x'),
                KeyModifiers::CONTROL | KeyModifiers::ALT
            )
        );
        assert_eq!(
            parse("ctrl--"),
            binding(KeyCode::Char('-'), KeyModifiers::CONTROL)
        );
        assert_eq!(parse("shift-up"), binding(KeyCode::Up, KeyModifiers::SHIFT));
    }

    #[test]
    fn parses_named_keys_case_insensitively() {
        assert_eq!(
            parse("space"),
            binding(KeyCode::Char(' '), KeyModifiers::NONE)
        );
        assert_eq!(
            parse("PageDown"),
            binding(KeyCode::PageDown, KeyModifiers::NONE)
        );
        assert_eq!(parse("ESC"), binding(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(parse("f12"), binding(KeyCode::F(12), KeyModifiers::NONE));
    }

    #[test]
    fn shift_with_a_character_is_the_upper_case_character() {
        assert_eq!(parse("shift-g"), parse("G"));
        assert_eq!(parse("shift-G"), parse("G"));
    }

    #[test]
    fn rejects_unknown_keys() {
        for text in ["", "ctrl-", "pgdn", "f13", "f0", "super-x", "jj"] {
            let error = text.parse::<KeyBinding>().expect_err(text);
            assert!(error.contains(text), "{error}");
        }
    }

    #[test]
    fn normalizes_key_events() {
        let shifted = KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT);
        assert_eq!(KeyBinding::from(shifted), parse("G"));
        assert_eq!(KeyBinding::from(shifted), parse("shift-g"));
        let lower_shifted = KeyEvent::new(KeyCode::Char('g'), KeyModifiers::SHIFT);
        assert_eq!(KeyBinding::from(lower_shifted), parse("G"));
        let control = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL);
        assert_eq!(KeyBinding::from(control), parse("ctrl-d"));
        let shift_tab = KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT);
        assert_eq!(KeyBinding::from(shift_tab), parse("shift-tab"));
    }

    #[test]
    fn defaults_parse() {
        let keys = KeyConfig::default();
        assert_eq!(keys.bottom, [parse("G"), parse("end")]);
        assert_eq!(keys.page_down.len(), 3);
    }
}

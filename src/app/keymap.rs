use std::collections::HashMap;

use color_eyre::eyre::{Result, bail};
use ratatui::crossterm::event::{KeyEvent, MouseButton, MouseEvent, MouseEventKind};

use crate::config::{KeyBinding, KeyConfig, ViewerConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ScrollLines(i32),
    ScrollHalfPages(i32),
    ScrollPages(i32),
    Top,
    Bottom,
    NextSheet,
    PreviousSheet,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Quit,
    CopyAt { row: u16 },
}

pub struct Keymap {
    actions: HashMap<KeyBinding, Action>,
    wheel_step: i32,
}

impl Keymap {
    pub fn new(keys: &KeyConfig, viewer: &ViewerConfig) -> Result<Self> {
        let scroll_step = i32::from(viewer.scroll_step);
        #[rustfmt::skip]
        let table: [(&str, &Vec<KeyBinding>, Action); 14] = [
            ("scroll_down",    &keys.scroll_down,    Action::ScrollLines(scroll_step)),
            ("scroll_up",      &keys.scroll_up,      Action::ScrollLines(-scroll_step)),
            ("half_page_down", &keys.half_page_down, Action::ScrollHalfPages(1)),
            ("half_page_up",   &keys.half_page_up,   Action::ScrollHalfPages(-1)),
            ("page_down",      &keys.page_down,      Action::ScrollPages(1)),
            ("page_up",        &keys.page_up,        Action::ScrollPages(-1)),
            ("top",            &keys.top,            Action::Top),
            ("bottom",         &keys.bottom,         Action::Bottom),
            ("next_sheet",     &keys.next_sheet,     Action::NextSheet),
            ("previous_sheet", &keys.previous_sheet, Action::PreviousSheet),
            ("zoom_in",        &keys.zoom_in,        Action::ZoomIn),
            ("zoom_out",       &keys.zoom_out,       Action::ZoomOut),
            ("zoom_reset",     &keys.zoom_reset,     Action::ZoomReset),
            ("quit",           &keys.quit,           Action::Quit),
        ];
        let mut bound = HashMap::new();
        for (name, bindings, action) in table {
            for &binding in bindings {
                let (first, _) = *bound.entry(binding).or_insert((name, action));
                if first != name {
                    bail!("[keys]: `{binding}` is bound to both `{first}` and `{name}`");
                }
            }
        }
        Ok(Self {
            actions: bound
                .into_iter()
                .map(|(binding, (_, action))| (binding, action))
                .collect(),
            wheel_step: i32::from(viewer.wheel_step),
        })
    }

    pub fn key_action(&self, key_event: KeyEvent) -> Option<Action> {
        self.actions.get(&KeyBinding::from(key_event)).copied()
    }

    pub fn mouse_action(&self, mouse_event: MouseEvent) -> Option<Action> {
        match mouse_event.kind {
            MouseEventKind::ScrollDown => Some(Action::ScrollLines(self.wheel_step)),
            MouseEventKind::ScrollUp => Some(Action::ScrollLines(-self.wheel_step)),
            MouseEventKind::Down(MouseButton::Left) => Some(Action::CopyAt {
                row: mouse_event.row,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn mouse(kind: MouseEventKind) -> MouseEvent {
        MouseEvent {
            kind,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn bindings(names: &[&str]) -> Vec<KeyBinding> {
        names
            .iter()
            .map(|name| name.parse().expect("the key is valid"))
            .collect()
    }

    #[test]
    fn default_keys() {
        let keymap = Keymap::new(&KeyConfig::default(), &ViewerConfig::default())
            .expect("the defaults do not conflict");
        let none = KeyModifiers::NONE;
        assert_eq!(
            keymap.key_action(key(KeyCode::Char('j'), none)),
            Some(Action::ScrollLines(1))
        );
        assert_eq!(
            keymap.key_action(key(KeyCode::Up, none)),
            Some(Action::ScrollLines(-1))
        );
        assert_eq!(
            keymap.key_action(key(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            Some(Action::ScrollHalfPages(1))
        );
        assert_eq!(
            keymap.key_action(key(KeyCode::Char('G'), KeyModifiers::SHIFT)),
            Some(Action::Bottom)
        );
        assert_eq!(
            keymap.key_action(key(KeyCode::Char(' '), none)),
            Some(Action::ScrollPages(1))
        );
        assert_eq!(
            keymap.key_action(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Action::Quit)
        );
        assert_eq!(keymap.key_action(key(KeyCode::Char('x'), none)), None);
    }

    #[test]
    fn listing_an_action_replaces_its_default_keys() {
        let keys = KeyConfig {
            scroll_down: bindings(&["ctrl-n", "j"]),
            ..KeyConfig::default()
        };
        let viewer = ViewerConfig {
            scroll_step: 2,
            ..ViewerConfig::default()
        };
        let keymap = Keymap::new(&keys, &viewer).expect("the keys do not conflict");
        assert_eq!(
            keymap.key_action(key(KeyCode::Char('n'), KeyModifiers::CONTROL)),
            Some(Action::ScrollLines(2))
        );
        assert_eq!(
            keymap.key_action(key(KeyCode::Down, KeyModifiers::NONE)),
            None
        );
    }

    #[test]
    fn a_key_bound_to_two_actions_is_an_error() {
        let keys = KeyConfig {
            quit: bindings(&["q", "g"]),
            ..KeyConfig::default()
        };
        let error = Keymap::new(&keys, &ViewerConfig::default())
            .err()
            .expect("`g` is bound twice");
        let message = error.to_string();
        assert!(message.contains("`g`"), "{message}");
        assert!(message.contains("`top`"), "{message}");
        assert!(message.contains("`quit`"), "{message}");
    }

    #[test]
    fn repeating_a_key_within_one_action_is_allowed() {
        let keys = KeyConfig {
            quit: bindings(&["q", "q"]),
            ..KeyConfig::default()
        };
        assert!(Keymap::new(&keys, &ViewerConfig::default()).is_ok());
    }

    #[test]
    fn the_wheel_scrolls_by_the_wheel_step() {
        let keymap = Keymap::new(&KeyConfig::default(), &ViewerConfig::default())
            .expect("the defaults do not conflict");
        assert_eq!(
            keymap.mouse_action(mouse(MouseEventKind::ScrollDown)),
            Some(Action::ScrollLines(3))
        );
        assert_eq!(
            keymap.mouse_action(mouse(MouseEventKind::ScrollUp)),
            Some(Action::ScrollLines(-3))
        );
        assert_eq!(keymap.mouse_action(mouse(MouseEventKind::Moved)), None);
    }

    #[test]
    fn a_left_click_copies_at_its_row() {
        let keymap = Keymap::new(&KeyConfig::default(), &ViewerConfig::default())
            .expect("the defaults do not conflict");
        let click = MouseEvent {
            row: 7,
            ..mouse(MouseEventKind::Down(MouseButton::Left))
        };
        assert_eq!(keymap.mouse_action(click), Some(Action::CopyAt { row: 7 }));
        for kind in [
            MouseEventKind::Down(MouseButton::Right),
            MouseEventKind::Down(MouseButton::Middle),
            MouseEventKind::Up(MouseButton::Left),
            MouseEventKind::Drag(MouseButton::Left),
        ] {
            assert_eq!(keymap.mouse_action(mouse(kind)), None);
        }
    }
}

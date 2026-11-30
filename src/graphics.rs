use color_eyre::eyre::{Result, WrapErr};
use ratatui_image::picker::{Picker, ProtocolType};
use terminal_colorsaurus::{QueryOptions, ThemeMode};

use crate::config::{Appearance, ProtocolChoice};

pub fn picker(choice: ProtocolChoice) -> Result<Picker> {
    let forced = match choice {
        ProtocolChoice::Auto => None,
        ProtocolChoice::Kitty => Some(ProtocolType::Kitty),
        ProtocolChoice::Sixel => Some(ProtocolType::Sixel),
        ProtocolChoice::Iterm2 => Some(ProtocolType::Iterm2),
        ProtocolChoice::Halfblocks => Some(ProtocolType::Halfblocks),
    };
    let queried = Picker::from_query_stdio();
    let mut picker = match choice {
        ProtocolChoice::Halfblocks => queried.unwrap_or_else(|_| Picker::halfblocks()),
        _ => queried.wrap_err("cannot query the terminal for its graphics capabilities")?,
    };
    if let Some(protocol) = forced {
        picker.set_protocol_type(protocol);
    }
    Ok(picker)
}

pub fn appearance() -> Appearance {
    match terminal_colorsaurus::theme_mode(QueryOptions::default()) {
        Ok(ThemeMode::Light) => Appearance::Light,
        Ok(ThemeMode::Dark) | Err(_) => Appearance::Dark,
    }
}

mod keys;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use color_eyre::eyre::{Result, WrapErr};
use serde::Deserialize;

use crate::document::{Format, Zoom};

pub use keys::{KeyBinding, KeyConfig};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub viewer: ViewerConfig,
    pub keys: KeyConfig,
    pub typst: TypstConfig,
    pub pdf: PdfConfig,
}

impl Config {
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        let path = match explicit {
            Some(path) => path.to_path_buf(),
            None => {
                let base = env::var_os("XDG_CONFIG_HOME")
                    .filter(|base| !base.is_empty())
                    .map(PathBuf::from)
                    .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".config")));
                let Some(base) = base else {
                    return Ok(Self::default());
                };
                base.join("mirudoc").join("config.toml")
            }
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if explicit.is_none() && err.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(err) => {
                return Err(err).wrap_err_with(|| format!("cannot read {}", path.display()));
            }
        };
        toml::from_str(&text)
            .wrap_err_with(|| format!("invalid configuration in {}", path.display()))
    }

    pub fn sheet_gap(&self, format: Format) -> u16 {
        match format {
            Format::Typst => self.typst.sheet_gap,
            Format::Pdf => self.pdf.sheet_gap,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ViewerConfig {
    pub zoom_default: Zoom,
    pub zoom_min: Zoom,
    pub zoom_max: Zoom,
    pub zoom_step: u16,
    pub scroll_step: u16,
    pub wheel_step: u16,
    pub protocol: ProtocolChoice,
    pub watch: bool,
    pub mouse: bool,
    pub status_line: bool,
    pub cache_sheets: usize,
    pub prefetch_sheets: usize,
}

impl Default for ViewerConfig {
    fn default() -> Self {
        Self {
            zoom_default: Zoom(100),
            zoom_min: Zoom(10),
            zoom_max: Zoom(400),
            zoom_step: 10,
            scroll_step: 1,
            wheel_step: 3,
            protocol: ProtocolChoice::Auto,
            watch: true,
            mouse: true,
            status_line: true,
            cache_sheets: 32,
            prefetch_sheets: 2,
        }
    }
}

impl ViewerConfig {
    pub fn zoom_within(&self, zoom: Zoom, ceiling: Option<Zoom>) -> Zoom {
        let max = ceiling.map_or(self.zoom_max, |ceiling| ceiling.min(self.zoom_max));
        zoom.max(self.zoom_min).min(max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtocolChoice {
    #[default]
    Auto,
    Kitty,
    Sixel,
    Iterm2,
    Halfblocks,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypstConfig {
    pub root: Option<PathBuf>,
    pub font_paths: Vec<PathBuf>,
    pub system_fonts: bool,
    pub inputs: BTreeMap<String, String>,
    pub sheet_gap: u16,
}

impl Default for TypstConfig {
    fn default() -> Self {
        Self {
            root: None,
            font_paths: Vec::new(),
            system_fonts: true,
            inputs: BTreeMap::new(),
            sheet_gap: 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PdfConfig {
    pub background: Rgb,
    pub sheet_gap: u16,
}

impl Default for PdfConfig {
    fn default() -> Self {
        Self {
            background: Rgb([0xff, 0xff, 0xff]),
            sheet_gap: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgb(pub [u8; 3]);

impl TryFrom<String> for Rgb {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let invalid = || format!("invalid color `{text}`, expected `#rrggbb`");
        let hex = text
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(invalid)?;
        let channel = |start: usize| {
            u8::from_str_radix(&hex[start..start + 2], 16).expect("checked to be two hex digits")
        };
        Ok(Self([channel(0), channel(2), channel(4)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, toml::de::Error> {
        toml::from_str(text)
    }

    #[test]
    fn zoom_within_applies_the_limits() {
        let viewer = ViewerConfig::default();
        assert_eq!(viewer.zoom_within(Zoom(5), None), Zoom(10));
        assert_eq!(viewer.zoom_within(Zoom(250), None), Zoom(250));
        assert_eq!(viewer.zoom_within(Zoom(500), None), Zoom(400));
    }

    #[test]
    fn zoom_within_applies_the_format_ceiling() {
        let viewer = ViewerConfig::default();
        assert_eq!(viewer.zoom_within(Zoom(250), Some(Zoom(100))), Zoom(100));
        assert_eq!(viewer.zoom_within(Zoom(50), Some(Zoom(100))), Zoom(50));
        let narrow = ViewerConfig {
            zoom_max: Zoom(80),
            ..ViewerConfig::default()
        };
        assert_eq!(narrow.zoom_within(Zoom(90), Some(Zoom(100))), Zoom(80));
        let high_min = ViewerConfig {
            zoom_min: Zoom(150),
            ..ViewerConfig::default()
        };
        assert_eq!(high_min.zoom_within(Zoom(10), Some(Zoom(100))), Zoom(100));
    }

    #[test]
    fn an_empty_file_yields_the_defaults() {
        let config = parse("").expect("an empty file is valid");
        assert_eq!(config.viewer.zoom_default, Zoom(100));
        assert_eq!(config.viewer.cache_sheets, 32);
        assert!(config.typst.system_fonts);
        assert_eq!(config.pdf.background, Rgb([255, 255, 255]));
    }

    #[test]
    fn load_reads_an_explicit_file() {
        let path = env::temp_dir().join(format!("mirudoc-config-{}.toml", std::process::id()));
        fs::write(&path, "[viewer]\nwheel_step = 5\n").expect("the temp dir is writable");
        let config = Config::load(Some(&path));
        fs::remove_file(&path).expect("the file was just written");
        assert_eq!(config.expect("the file is valid").viewer.wheel_step, 5);
    }

    #[test]
    fn load_requires_an_explicit_file_to_exist() {
        let error = Config::load(Some(Path::new("/no/such/mirudoc.toml")))
            .expect_err("the file does not exist");
        assert!(error.to_string().contains("/no/such/mirudoc.toml"));
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let config =
            parse("[viewer]\nzoom_step = 25\n\n[pdf]\nsheet_gap = 3\n").expect("the file is valid");
        assert_eq!(config.viewer.zoom_step, 25);
        assert_eq!(config.viewer.scroll_step, 1);
        assert_eq!(config.sheet_gap(Format::Pdf), 3);
        assert_eq!(config.sheet_gap(Format::Typst), 1);
    }

    #[test]
    fn unknown_keys_are_errors_naming_the_key() {
        let error = parse("[viewer]\nzoom_speed = 2\n").expect_err("the key is unknown");
        assert!(error.to_string().contains("zoom_speed"), "{error}");
        let error = parse("[colors]\n").expect_err("the section is unknown");
        assert!(error.to_string().contains("colors"), "{error}");
    }

    #[test]
    fn rgb_parses_hex_colors() {
        assert_eq!(
            Rgb::try_from("#1a2B3c".to_owned()),
            Ok(Rgb([0x1a, 0x2b, 0x3c]))
        );
        assert!(Rgb::try_from("1a2b3c".to_owned()).is_err());
        assert!(Rgb::try_from("#1a2b3".to_owned()).is_err());
        assert!(Rgb::try_from("#+a+b+c".to_owned()).is_err());
        assert!(Rgb::try_from("#gggggg".to_owned()).is_err());
    }
}

use std::path::{Path, PathBuf};
use std::{fs, io};

use color_eyre::eyre::{Result, WrapErr, eyre};
use serde::Deserialize;

use crate::config::Rgb;

pub struct Theme {
    pub template: Template,
    pub palette: Palette,
    pub files: Vec<PathBuf>,
}

pub struct Template {
    pub source: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub background: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub heading: Rgb,
    pub link: Rgb,
    pub border: Rgb,
    pub code_background: Rgb,
    pub code_text: Rgb,
    pub syntax: SyntaxColors,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyntaxColors {
    pub comment: Rgb,
    pub keyword: Rgb,
    pub string: Rgb,
    pub number: Rgb,
    pub function: Rgb,
    #[serde(rename = "type")]
    pub type_: Rgb,
}

impl Theme {
    pub fn load(name: &str, template: Option<&Path>, directory: Option<&Path>) -> Result<Self> {
        let themes = directory.map(|directory| directory.join("themes"));
        let palette = Palette::load(name, themes.as_deref())?;
        let source = match template {
            Some(path) => fs::read_to_string(path)
                .wrap_err_with(|| format!("cannot read the template {}", path.display()))?,
            None => include_str!("../../../assets/markdown/template.typ").to_owned(),
        };
        let files = themes
            .map(|themes| themes.join(format!("{name}.toml")))
            .into_iter()
            .chain(template.map(Path::to_path_buf))
            .collect();
        Ok(Self {
            template: Template { source },
            palette,
            files,
        })
    }
}

impl Palette {
    pub fn load(name: &str, themes: Option<&Path>) -> Result<Self> {
        if let Some(themes) = themes {
            let path = themes.join(format!("{name}.toml"));
            match fs::read_to_string(&path) {
                Ok(text) => {
                    return toml::from_str(&text)
                        .wrap_err_with(|| format!("invalid theme in {}", path.display()));
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(err).wrap_err_with(|| format!("cannot read {}", path.display()));
                }
            }
        }
        Self::bundled(name).ok_or_else(|| {
            eyre!(
                "unknown theme `{name}`; available: {}",
                available(themes).join(", ")
            )
        })
    }

    pub fn bundled(name: &str) -> Option<Self> {
        catalog()
            .into_iter()
            .find(|(bundled, _)| *bundled == name)
            .map(|(_, source)| toml::from_str(source).expect("the bundled themes are valid"))
    }

    pub fn to_typst(&self) -> String {
        format!(
            "(background: rgb(\"{}\"), text: rgb(\"{}\"), muted: rgb(\"{}\"), \
             heading: rgb(\"{}\"), link: rgb(\"{}\"), border: rgb(\"{}\"), \
             code-background: rgb(\"{}\"), code-text: rgb(\"{}\"))",
            self.background,
            self.text,
            self.muted,
            self.heading,
            self.link,
            self.border,
            self.code_background,
            self.code_text,
        )
    }

    pub fn syntax_theme(&self) -> String {
        let syntax = &self.syntax;
        let rule = |name: &str, scope: &str, color: Rgb| {
            format!(
                "<dict><key>name</key><string>{name}</string>\
                 <key>scope</key><string>{scope}</string>\
                 <key>settings</key><dict><key>foreground</key><string>{color}</string></dict></dict>"
            )
        };
        let rules = [
            rule(
                "Comment",
                "comment, punctuation.definition.comment",
                syntax.comment,
            ),
            rule(
                "Keyword",
                "keyword, storage, keyword.operator.word",
                syntax.keyword,
            ),
            rule("String", "string, constant.character", syntax.string),
            rule(
                "Number",
                "constant.numeric, constant.language, constant.other",
                syntax.number,
            ),
            rule(
                "Function",
                "entity.name.function, support.function, meta.function-call",
                syntax.function,
            ),
            rule(
                "Type",
                "entity.name.type, entity.name.class, support.type, support.class",
                syntax.type_,
            ),
        ]
        .concat();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\
             <plist version=\"1.0\"><dict><key>name</key><string>mirudoc</string>\
             <key>settings</key><array>\
             <dict><key>settings</key><dict>\
             <key>background</key><string>{}</string>\
             <key>foreground</key><string>{}</string>\
             </dict></dict>{rules}</array></dict></plist>",
            self.code_background, self.code_text,
        )
    }
}

fn catalog() -> [(&'static str, &'static str); 8] {
    [
        (
            "github-light",
            include_str!("../../../assets/themes/github-light.toml"),
        ),
        (
            "github-dark",
            include_str!("../../../assets/themes/github-dark.toml"),
        ),
        (
            "catppuccin-latte",
            include_str!("../../../assets/themes/catppuccin-latte.toml"),
        ),
        (
            "catppuccin-mocha",
            include_str!("../../../assets/themes/catppuccin-mocha.toml"),
        ),
        (
            "solarized-light",
            include_str!("../../../assets/themes/solarized-light.toml"),
        ),
        (
            "solarized-dark",
            include_str!("../../../assets/themes/solarized-dark.toml"),
        ),
        ("nord", include_str!("../../../assets/themes/nord.toml")),
        (
            "gruvbox-dark",
            include_str!("../../../assets/themes/gruvbox-dark.toml"),
        ),
    ]
}

fn available(themes: Option<&Path>) -> Vec<String> {
    let custom = themes
        .and_then(|themes| fs::read_dir(themes).ok())
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.extension()? != "toml" {
                return None;
            }
            Some(path.file_stem()?.to_str()?.to_owned())
        });
    let mut names: Vec<String> = catalog()
        .into_iter()
        .map(|(name, _)| name.to_owned())
        .chain(custom)
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_palette_loads() {
        let names = catalog().map(|(name, _)| name);
        assert_eq!(
            names,
            [
                "github-light",
                "github-dark",
                "catppuccin-latte",
                "catppuccin-mocha",
                "solarized-light",
                "solarized-dark",
                "nord",
                "gruvbox-dark",
            ]
        );
        for name in names {
            assert!(Palette::bundled(name).is_some(), "{name}");
        }
        assert!(Palette::bundled("no-such-theme").is_none());
    }

    #[test]
    fn palette_load_reports_invalid_custom_files_and_lists_names() {
        let themes = std::env::temp_dir().join(format!("mirudoc-palettes-{}", std::process::id()));
        fs::create_dir_all(&themes).expect("the temp dir is writable");
        fs::write(themes.join("broken.toml"), "background = 1\n").expect("writable");
        fs::write(themes.join("notes.txt"), "").expect("writable");
        let broken = Palette::load("broken", Some(&themes)).err();
        let bundled = Palette::load("nord", Some(&themes));
        let names = available(Some(&themes));
        fs::remove_dir_all(&themes).expect("the temp dir was just created");
        let message = format!("{:?}", broken.expect("the file is invalid"));
        assert!(message.contains("broken.toml"), "{message}");
        assert_eq!(
            bundled.expect("nord is bundled").background.to_string(),
            "#2e3440"
        );
        assert_eq!(names.len(), 9);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(names.contains(&"broken".to_owned()));
        assert!(!names.contains(&"notes".to_owned()));
        assert_eq!(available(None).len(), 8);
        let unknown = Palette::load("missing", None).expect_err("the theme does not exist");
        assert!(
            unknown
                .to_string()
                .contains("available: catppuccin-latte, ")
        );
    }

    #[test]
    fn palettes_reject_unknown_and_missing_keys() {
        let source = include_str!("../../../assets/themes/github-light.toml");
        let unknown = format!("extra = \"#000000\"\n{source}");
        let error = toml::from_str::<Palette>(&unknown).expect_err("the key is unknown");
        assert!(error.to_string().contains("extra"), "{error}");
        let missing = source.replace("link = \"#0969da\"\n", "");
        let error = toml::from_str::<Palette>(&missing).expect_err("the key is missing");
        assert!(error.to_string().contains("link"), "{error}");
        let missing_syntax = source.replace("type = \"#953800\"\n", "");
        assert!(toml::from_str::<Palette>(&missing_syntax).is_err());
    }

    #[test]
    fn palettes_render_as_typst_and_tmtheme() {
        let palette = Palette::bundled("github-light").expect("the theme is bundled");
        let typst = palette.to_typst();
        assert!(typst.starts_with("(background: rgb(\"#ffffff\"), "));
        assert!(typst.contains("code-background: rgb(\"#f6f8fa\")"));
        assert!(!typst.contains("#cf222e"));
        let theme = palette.syntax_theme();
        assert!(theme.contains("<string>#cf222e</string>"));
        assert!(theme.contains("<key>background</key><string>#f6f8fa</string>"));
    }

    #[test]
    fn load_uses_custom_files_before_the_bundled_ones() {
        let directory = std::env::temp_dir().join(format!("mirudoc-themes-{}", std::process::id()));
        fs::create_dir_all(directory.join("themes")).expect("the temp dir is writable");
        let custom = include_str!("../../../assets/themes/nord.toml");
        fs::write(directory.join("themes/github-light.toml"), custom).expect("writable");
        fs::write(directory.join("themes/mine.toml"), custom).expect("writable");
        fs::write(directory.join("custom.typ"), "#let template(body) = body").expect("writable");
        let theme = Theme::load(
            "github-light",
            Some(&directory.join("custom.typ")),
            Some(&directory),
        );
        let unknown = Theme::load("other", None, Some(&directory)).err();
        fs::remove_dir_all(&directory).expect("the temp dir was just created");
        let theme = theme.expect("the custom theme is valid");
        assert_eq!(theme.palette.background.to_string(), "#2e3440");
        assert_eq!(theme.template.source, "#let template(body) = body");
        let message = unknown.expect("the theme does not exist").to_string();
        assert!(
            message.contains("mine") && message.contains("nord"),
            "{message}"
        );
    }

    #[test]
    fn load_lists_the_files_that_shape_the_look() {
        let directory =
            std::env::temp_dir().join(format!("mirudoc-theme-files-{}", std::process::id()));
        fs::create_dir_all(&directory).expect("the temp dir is writable");
        let template = directory.join("custom.typ");
        fs::write(&template, "#let template(body) = body").expect("writable");
        let both = Theme::load("nord", Some(&template), Some(&directory));
        let directory_only = Theme::load("nord", None, Some(&directory));
        let template_only = Theme::load("nord", Some(&template), None);
        let neither = Theme::load("nord", None, None);
        fs::remove_dir_all(&directory).expect("the temp dir was just created");
        let palette = directory.join("themes/nord.toml");
        assert_eq!(
            both.expect("the theme is bundled").files,
            [palette.clone(), template.clone()]
        );
        assert_eq!(
            directory_only.expect("the theme is bundled").files,
            [palette]
        );
        assert_eq!(
            template_only.expect("the theme is bundled").files,
            [template]
        );
        assert!(neither.expect("the theme is bundled").files.is_empty());
    }
}

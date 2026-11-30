mod images;
mod math;
mod sheets;
mod theme;
mod translate;

use std::fs;
use std::path::{Path, PathBuf};

use ::typst::foundations::Bytes;
use ::typst::layout::Abs;
use ::typst::utils::Scalar;
use color_eyre::eyre::{OptionExt, Result, WrapErr};
use image::{Rgba, RgbaImage, imageops};
use typst_layout::Page;
use typst_render::RenderOptions;

use crate::config::{self, Appearance, MarkdownConfig, TypstConfig};
use crate::document::markdown::images::Images;
use crate::document::markdown::math::Formulas;
use crate::document::markdown::theme::Theme;
use crate::document::markdown::translate::{Syntax, string, translate};
use crate::document::{Canvas, Document, Failure, Fingerprint, Loaded, PixelSize, Sheet};
use crate::typeset::{Attachment, Manuscript, Typesetter};

pub struct MarkdownDocument {
    path: PathBuf,
    config: MarkdownConfig,
    theme: Theme,
    typesetter: Typesetter,
    formulas: Formulas,
    content: Option<(String, Images)>,
    arranged: Option<(Layout, Vec<Page>, Vec<Sheet>)>,
    changed: bool,
}

impl MarkdownDocument {
    pub fn open(
        path: &Path,
        config: &MarkdownConfig,
        typst: &TypstConfig,
        appearance: impl FnOnce() -> Appearance,
    ) -> Result<Self> {
        let path = path
            .canonicalize()
            .wrap_err_with(|| format!("cannot open {}", path.display()))?;
        let directory = path
            .parent()
            .ok_or_eyre("the file has no parent directory")?;
        let theme = Theme::load(
            config.theme_name(appearance),
            config.template.as_deref(),
            config::directory().as_deref(),
        )?;
        let typesetter = Typesetter::for_manuscript(directory, typst)?;
        Ok(Self {
            path,
            config: config.clone(),
            theme,
            typesetter,
            formulas: Formulas::new(),
            content: None,
            arranged: None,
            changed: false,
        })
    }
}

impl Document for MarkdownDocument {
    fn refresh(&mut self) -> Result<Loaded, Failure> {
        let markdown = fs::read_to_string(&self.path).map_err(|err| Failure {
            message: format!("{}: {err}", self.path.display()),
        })?;
        let directory = self
            .path
            .parent()
            .expect("a canonical file path has a parent directory");
        let mut images = Images::new(directory);
        let syntax = Syntax {
            tables: self.config.tables,
            footnotes: self.config.footnotes,
            strikethrough: self.config.strikethrough,
            task_lists: self.config.task_lists,
            math: self.config.math,
        };
        let translation = translate(&markdown, syntax, &mut |destination| {
            images.attach(destination)
        });
        let body = self
            .formulas
            .definitions(&translation.formulas, &mut self.typesetter)
            + &translation.typst;
        self.content = Some((body, images));
        self.changed = true;
        Ok(Loaded { warnings: 0 })
    }

    fn arrange(&mut self, canvas: Canvas) -> Result<&[Sheet], Failure> {
        let layout = Layout::new(canvas, &self.config);
        let Some((body, images)) = &self.content else {
            return Ok(&[]);
        };
        let current = !self.changed
            && self
                .arranged
                .as_ref()
                .is_some_and(|(arranged, _, _)| *arranged == layout);
        if !current {
            self.typesetter.set_manuscript(manuscript(
                body,
                images,
                &self.theme,
                &self.config,
                &layout,
            ));
            let typeset = self
                .typesetter
                .compile()
                .map_err(|message| Failure { message })?;
            let height = Abs::pt(f64::from(layout.sheet_height_px) / layout.density);
            let pages = sheets::split(&typeset.document, height);
            let sheets = pages
                .iter()
                .map(|page| {
                    let height = (page.frame.height().to_pt() * layout.density)
                        .round()
                        .max(1.0);
                    let size = PixelSize {
                        width: layout.width_px,
                        height: height as u32,
                    };
                    Sheet {
                        size,
                        fingerprint: Fingerprint::of(&(sheets::appearance(page), size)),
                    }
                })
                .collect();
            self.arranged = Some((layout, pages, sheets));
            self.changed = false;
        }
        Ok(self
            .arranged
            .as_ref()
            .map(|(_, _, sheets)| &sheets[..])
            .unwrap_or_default())
    }

    fn paint(&self, sheet: usize) -> RgbaImage {
        let (layout, pages, sheets) = self
            .arranged
            .as_ref()
            .expect("sheets exist only after a successful arrangement");
        let size = sheets[sheet].size;
        let options = RenderOptions {
            pixel_per_pt: Scalar::new(layout.density),
            render_bleed: false,
        };
        let pixmap = typst_render::render(&pages[sheet], &options);
        let rendered =
            RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.take_demultiplied())
                .expect("a pixmap holds width * height RGBA pixels");
        let [red, green, blue] = self.theme.palette.background.0;
        let mut image =
            RgbaImage::from_pixel(size.width, size.height, Rgba([red, green, blue, u8::MAX]));
        imageops::replace(&mut image, &rendered, 0, 0);
        image
    }

    fn watched(&mut self) -> Vec<PathBuf> {
        let images = self
            .content
            .as_ref()
            .map(|(_, images)| images.files())
            .unwrap_or_default();
        [self.path.clone()]
            .into_iter()
            .chain(images.iter().cloned())
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Layout {
    width_px: u32,
    sheet_height_px: u32,
    density: f64,
    page_width: f64,
    margin_x: f64,
}

impl Layout {
    fn new(canvas: Canvas, config: &MarkdownConfig) -> Self {
        let cell_width = u32::from(canvas.cell.width);
        let width_px = (canvas.width_px / cell_width).max(1) * cell_width;
        let density =
            f64::from(canvas.cell.height) / config.row_height.0 * f64::from(canvas.zoom.0) / 100.0;
        let page_width = f64::from(width_px) / density;
        let margin_x = config
            .margin
            .0
            .max((page_width - config.max_width.0) / 2.0)
            .min((page_width - config.font_size.0) / 2.0)
            .max(0.0);
        Self {
            width_px,
            sheet_height_px: u32::from(config.sheet_rows.max(1)) * u32::from(canvas.cell.height),
            density,
            page_width,
            margin_x,
        }
    }
}

fn manuscript(
    body: &str,
    images: &Images,
    theme: &Theme,
    config: &MarkdownConfig,
    layout: &Layout,
) -> Manuscript {
    let array = |values: &[String]| -> String {
        values
            .iter()
            .map(|value| format!("{}, ", string(value)))
            .collect()
    };
    let numbering = config
        .heading_numbering
        .as_deref()
        .map_or_else(|| "none".to_owned(), string);
    let text = format!(
        "#import \"prelude.typ\": *\n\
         #import \"template.typ\": template\n\
         #set page(width: {}pt, height: auto, margin: (x: {}pt, y: {}pt))\n\
         #show: template.with(palette: {}, settings: (font: ({}), font-size: {}pt, \
         lang: {}, code-font: ({}), heading-numbering: {numbering}, \
         syntax-theme: \"syntax.tmTheme\"))\n\
         {body}",
        layout.page_width,
        layout.margin_x,
        config.margin.0,
        theme.palette.to_typst(),
        array(&config.font),
        config.font_size.0,
        string(&config.lang),
        array(&config.code_font),
    );
    let text_attachment = |name: &str, source: String| Attachment {
        name: name.to_owned(),
        data: Bytes::from_string(source),
    };
    let attachments = [
        text_attachment("template.typ", theme.template.source.clone()),
        text_attachment(
            "prelude.typ",
            include_str!("../../../assets/markdown/prelude.typ").to_owned(),
        ),
        text_attachment("syntax.tmTheme", theme.palette.syntax_theme()),
    ]
    .into_iter()
    .chain(images.attachments().iter().cloned())
    .collect();
    Manuscript { text, attachments }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Length;
    use crate::document::{CellSize, Zoom};

    fn canvas(width_px: u32, zoom: u16) -> Canvas {
        Canvas {
            width_px,
            cell: CellSize {
                width: 10,
                height: 20,
            },
            zoom: Zoom(zoom),
        }
    }

    fn config() -> MarkdownConfig {
        MarkdownConfig {
            row_height: Length(10.0),
            margin: Length(20.0),
            max_width: Length(400.0),
            font_size: Length(10.0),
            sheet_rows: 5,
            ..MarkdownConfig::default()
        }
    }

    #[test]
    fn layout_rounds_the_width_down_to_whole_cells() {
        let layout = Layout::new(canvas(805, 100), &config());
        assert_eq!(layout.width_px, 800);
        assert_eq!(layout.sheet_height_px, 100);
        assert_eq!(Layout::new(canvas(5, 100), &config()).width_px, 10);
    }

    #[test]
    fn layout_density_follows_the_zoom() {
        let layout = Layout::new(canvas(800, 100), &config());
        assert_eq!(layout.density, 2.0);
        assert_eq!(layout.page_width, 400.0);
        let zoomed = Layout::new(canvas(800, 200), &config());
        assert_eq!(zoomed.density, 4.0);
        assert_eq!(zoomed.page_width, 200.0);
    }

    #[test]
    fn layout_centers_text_wider_than_the_maximum() {
        let layout = Layout::new(canvas(1600, 100), &config());
        assert_eq!(layout.page_width, 800.0);
        assert_eq!(layout.margin_x, 200.0);
        let narrow = Layout::new(canvas(600, 100), &config());
        assert_eq!(narrow.margin_x, 20.0);
    }

    #[test]
    fn layout_keeps_room_for_text_on_narrow_canvases() {
        let layout = Layout::new(canvas(60, 100), &config());
        assert_eq!(layout.page_width, 30.0);
        assert_eq!(layout.margin_x, 10.0);
        let tiny = Layout::new(canvas(10, 100), &config());
        assert_eq!(tiny.margin_x, 0.0);
    }
}

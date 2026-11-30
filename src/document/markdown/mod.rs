mod images;
mod math;
mod sheets;
mod theme;
mod translate;

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use ::typst::foundations::Bytes;
use ::typst::layout::Abs;
use ::typst::utils::Scalar;
use color_eyre::eyre::{OptionExt, Result, WrapErr};
use image::{Rgba, RgbaImage, imageops};
use typst_layout::Page;
use typst_render::RenderOptions;

use crate::config::{Appearance, MarkdownConfig, TypstConfig};
use crate::document::markdown::images::Images;
use crate::document::markdown::math::Formulas;
use crate::document::markdown::theme::Theme;
use crate::document::markdown::translate::{Syntax, string, translate};
use crate::document::{
    Canvas, Document, Failure, Fingerprint, Loaded, PixelSize, Sheet, SheetPoint,
};
use crate::typeset::{Attachment, Manuscript, Typesetter};

pub struct MarkdownDocument {
    path: PathBuf,
    config: MarkdownConfig,
    appearance: Appearance,
    directory: Option<PathBuf>,
    theme: Theme,
    typesetter: Typesetter,
    formulas: Formulas,
    source: Option<String>,
    body: String,
    blocks: Vec<Range<usize>>,
    images: Images,
    layout: Option<Layout>,
    pages: Vec<Page>,
    sheets: Vec<Sheet>,
    marks: Vec<f64>,
    changed: bool,
}

impl MarkdownDocument {
    pub fn open(
        path: &Path,
        config: &MarkdownConfig,
        typst: &TypstConfig,
        appearance: Appearance,
        directory: Option<&Path>,
    ) -> Result<Self> {
        let path = path
            .canonicalize()
            .wrap_err_with(|| format!("cannot open {}", path.display()))?;
        let parent = path
            .parent()
            .ok_or_eyre("the file has no parent directory")?;
        let theme = Theme::load(
            config.theme_name(appearance),
            config.template.as_deref(),
            directory,
        )?;
        let typesetter = Typesetter::for_manuscript(parent, typst)?;
        let images = Images::new(parent);
        Ok(Self {
            path,
            config: config.clone(),
            appearance,
            directory: directory.map(Path::to_path_buf),
            theme,
            typesetter,
            formulas: Formulas::new(),
            source: None,
            body: String::new(),
            blocks: Vec::new(),
            images,
            layout: None,
            pages: Vec::new(),
            sheets: Vec::new(),
            marks: Vec::new(),
            changed: false,
        })
    }
}

impl Document for MarkdownDocument {
    fn refresh(&mut self) -> Result<Loaded, Failure> {
        let theme = Theme::load(
            self.config.theme_name(self.appearance),
            self.config.template.as_deref(),
            self.directory.as_deref(),
        )
        .map_err(|err| Failure {
            message: format!("{err:#}"),
        })?;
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
        self.body = self
            .formulas
            .definitions(&translation.formulas, &mut self.typesetter)
            + &translation.typst;
        self.blocks = translation.blocks;
        self.images = images;
        self.source = Some(markdown);
        self.theme = theme;
        self.changed = true;
        Ok(Loaded { warnings: 0 })
    }

    fn arrange(&mut self, canvas: Canvas) -> Result<&[Sheet], Failure> {
        let layout = Layout::new(canvas, &self.config);
        if self.source.is_none() {
            return Ok(&[]);
        }
        if self.changed || self.layout != Some(layout) {
            self.typesetter.set_manuscript(manuscript(
                &self.body,
                &self.images,
                &self.theme,
                &self.config,
                &layout,
            ));
            let typeset = self
                .typesetter
                .compile()
                .map_err(|message| Failure { message })?;
            let height = Abs::pt(f64::from(layout.sheet_height_px) / layout.density);
            self.pages = sheets::split(&typeset.document, height);
            self.sheets = self
                .pages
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
            self.marks = sheets::marks(&typeset.document);
            self.layout = Some(layout);
            self.changed = false;
        }
        Ok(&self.sheets)
    }

    fn paint(&self, sheet: usize) -> RgbaImage {
        let layout = self
            .layout
            .as_ref()
            .expect("sheets exist only after a successful arrangement");
        let size = self.sheets[sheet].size;
        let options = RenderOptions {
            pixel_per_pt: Scalar::new(layout.density),
            render_bleed: false,
        };
        let pixmap = typst_render::render(&self.pages[sheet], &options);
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
        [self.path.clone()]
            .into_iter()
            .chain(self.images.files().iter().cloned())
            .chain(self.theme.files.iter().cloned())
            .collect()
    }

    fn excerpt(&self, at: SheetPoint) -> Option<String> {
        let source = self.source.as_ref()?;
        let page = self.pages.get(at.sheet)?;
        if !(0.0..1.0).contains(&at.fraction) {
            return None;
        }
        let height = self.pages[..at.sheet]
            .iter()
            .map(|page| page.frame.height().to_pt())
            .sum::<f64>()
            + at.fraction * page.frame.height().to_pt();
        let (index, _) = self
            .marks
            .iter()
            .enumerate()
            .filter(|&(_, &mark)| mark <= height)
            .max_by(|(_, upper), (_, lower)| upper.total_cmp(lower))?;
        let range = self.blocks.get(index)?.clone();
        Some(source.get(range)?.trim_end_matches(['\n', '\r']).to_owned())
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

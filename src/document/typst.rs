use std::path::{Path, PathBuf};

use ::typst::utils::{Scalar, hash128};
use color_eyre::eyre::Result;
use image::RgbaImage;
use typst_layout::PagedDocument;
use typst_render::RenderOptions;

use crate::config::TypstConfig;
use crate::document::{Canvas, Document, Failure, Fingerprint, Loaded, Sheet};
use crate::typeset::Typesetter;

pub struct TypstDocument {
    typesetter: Typesetter,
    typeset: Option<PagedDocument>,
    sheets: Vec<Sheet>,
}

impl TypstDocument {
    pub fn open(path: &Path, config: &TypstConfig) -> Result<Self> {
        Ok(Self {
            typesetter: Typesetter::for_file(path, config)?,
            typeset: None,
            sheets: Vec::new(),
        })
    }
}

impl Document for TypstDocument {
    fn refresh(&mut self) -> Result<Loaded, Failure> {
        let typeset = self
            .typesetter
            .compile()
            .map_err(|message| Failure { message })?;
        self.typeset = Some(typeset.document);
        Ok(Loaded {
            warnings: typeset.warnings,
        })
    }

    fn arrange(&mut self, canvas: Canvas) -> Result<&[Sheet], Failure> {
        let pages = self
            .typeset
            .as_ref()
            .map(PagedDocument::pages)
            .unwrap_or_default();
        self.sheets = pages
            .iter()
            .map(|page| {
                let page_size = page.frame.size();
                let size = canvas.fit_page(page_size.x.to_pt(), page_size.y.to_pt());
                Sheet {
                    size,
                    fingerprint: Fingerprint::of(&(hash128(page), size)),
                }
            })
            .collect();
        Ok(&self.sheets)
    }

    fn paint(&self, sheet: usize) -> RgbaImage {
        let page = &self
            .typeset
            .as_ref()
            .expect("sheets exist only after a successful compilation")
            .pages()[sheet];
        let width_px = f64::from(self.sheets[sheet].size.width);
        let options = RenderOptions {
            pixel_per_pt: Scalar::new(width_px / page.frame.width().to_pt()),
            render_bleed: false,
        };
        let pixmap = typst_render::render(page, &options);
        RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.take_demultiplied())
            .expect("a pixmap holds width * height RGBA pixels")
    }

    fn watched(&mut self) -> Vec<PathBuf> {
        self.typesetter.dependencies()
    }
}

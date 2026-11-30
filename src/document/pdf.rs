use std::fs::{self, File};
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::AlphaColor;
use hayro::{RenderCache, RenderSettings};
use image::RgbaImage;

use crate::config::{PdfConfig, Rgb};
use crate::document::{Canvas, Document, Failure, Fingerprint, Loaded, Sheet};

pub struct PdfDocument {
    path: PathBuf,
    background: Rgb,
    pdf: Option<Pdf>,
    content: u128,
    sheets: Vec<Sheet>,
}

impl PdfDocument {
    pub fn open(path: &Path, config: &PdfConfig) -> Result<Self> {
        File::open(path).wrap_err_with(|| format!("cannot open {}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            background: config.background,
            pdf: None,
            content: 0,
            sheets: Vec::new(),
        })
    }
}

impl Document for PdfDocument {
    fn refresh(&mut self) -> Result<Loaded, Failure> {
        let failure = |reason: String| Failure {
            message: format!("{}: {reason}", self.path.display()),
        };
        let data = fs::read(&self.path).map_err(|err| failure(err.to_string()))?;
        let content = ::typst::utils::hash128(&data);
        let pdf = Pdf::new(data).map_err(|err| {
            failure(match err {
                LoadPdfError::Decryption(err) => format!("cannot decrypt ({err:?})"),
                LoadPdfError::Invalid => "not a valid PDF file".to_owned(),
            })
        })?;
        self.pdf = Some(pdf);
        self.content = content;
        Ok(Loaded { warnings: 0 })
    }

    fn arrange(&mut self, canvas: Canvas) -> Result<&[Sheet], Failure> {
        let pages = self
            .pdf
            .as_ref()
            .map(|pdf| &pdf.pages()[..])
            .unwrap_or_default();
        self.sheets = pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                let (width_pt, height_pt) = page.render_dimensions();
                let size = canvas.fit_page(f64::from(width_pt), f64::from(height_pt));
                Sheet {
                    size,
                    fingerprint: Fingerprint::of(&(self.content, self.background, index, size)),
                }
            })
            .collect();
        Ok(&self.sheets)
    }

    fn paint(&self, sheet: usize) -> RgbaImage {
        let page = &self
            .pdf
            .as_ref()
            .expect("sheets exist only after a successful parse")
            .pages()[sheet];
        let size = self.sheets[sheet].size;
        let (width_pt, height_pt) = page.render_dimensions();
        let [red, green, blue] = self.background.0;
        let settings = RenderSettings {
            x_scale: size.width as f32 / width_pt,
            y_scale: size.height as f32 / height_pt,
            width: u16::try_from(size.width).ok(),
            height: u16::try_from(size.height).ok(),
            bg_color: AlphaColor::from_rgb8(red, green, blue),
        };
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &settings,
        );
        RgbaImage::from_raw(
            u32::from(pixmap.width()),
            u32::from(pixmap.height()),
            pixmap.data_as_u8_slice().to_vec(),
        )
        .expect("a pixmap holds width * height RGBA pixels")
    }

    fn watched(&mut self) -> Vec<PathBuf> {
        vec![self.path.clone()]
    }
}

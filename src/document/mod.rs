pub mod markdown;
pub mod pdf;
pub mod typst;

use std::hash::Hash;
use std::path::{Path, PathBuf};

use color_eyre::eyre::Result;
use image::RgbaImage;
use serde::Deserialize;

use crate::config::{self, Appearance, Config};
use crate::document::markdown::MarkdownDocument;
use crate::document::pdf::PdfDocument;
use crate::document::typst::TypstDocument;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
pub struct Zoom(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSize {
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub u128);

impl Fingerprint {
    pub fn of(appearance: &impl Hash) -> Self {
        Self(::typst::utils::hash128(appearance))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas {
    pub width_px: u32,
    pub cell: CellSize,
    pub zoom: Zoom,
}

impl Canvas {
    pub fn fit_page(&self, width_pt: f64, height_pt: f64) -> PixelSize {
        let cell_width = f64::from(self.cell.width);
        let target = f64::from(self.width_px) * f64::from(self.zoom.0) / 100.0;
        let width = (target / cell_width).floor().max(1.0) * cell_width;
        let height = (width * height_pt / width_pt).round().max(1.0);
        PixelSize {
            width: width as u32,
            height: height as u32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sheet {
    pub size: PixelSize,
    pub fingerprint: Fingerprint,
}

impl Sheet {
    pub fn rows(&self, cell: CellSize) -> u16 {
        let rows = self.size.height.div_ceil(u32::from(cell.height));
        u16::try_from(rows).unwrap_or(u16::MAX)
    }

    pub fn columns(&self, cell: CellSize) -> u16 {
        let columns = self.size.width.div_ceil(u32::from(cell.width));
        u16::try_from(columns).unwrap_or(u16::MAX)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetPoint {
    pub sheet: usize,
    pub fraction: f64,
}

#[derive(Debug)]
pub struct Loaded {
    pub warnings: usize,
}

#[derive(Debug)]
pub struct Failure {
    pub message: String,
}

pub trait Document: Send {
    fn refresh(&mut self) -> Result<Loaded, Failure>;
    fn arrange(&mut self, canvas: Canvas) -> Result<&[Sheet], Failure>;
    fn paint(&self, sheet: usize) -> RgbaImage;
    fn watched(&mut self) -> Vec<PathBuf>;
    fn excerpt(&self, at: SheetPoint) -> Option<String> {
        let _ = at;
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    #[value(name = "md")]
    Markdown,
    #[value(name = "typ")]
    Typst,
    Pdf,
}

impl Format {
    pub fn detect(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "md" | "markdown" => Some(Self::Markdown),
            "typ" => Some(Self::Typst),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    pub fn zoom_ceiling(self) -> Option<Zoom> {
        match self {
            Self::Markdown => None,
            Self::Typst | Self::Pdf => Some(Zoom(100)),
        }
    }
}

pub fn open(
    format: Format,
    path: &Path,
    config: &Config,
    appearance: Appearance,
) -> Result<Box<dyn Document>> {
    Ok(match format {
        Format::Markdown => Box::new(MarkdownDocument::open(
            path,
            &config.markdown,
            &config.typst,
            appearance,
            config::directory().as_deref(),
        )?),
        Format::Typst => Box::new(TypstDocument::open(path, &config.typst)?),
        Format::Pdf => Box::new(PdfDocument::open(path, &config.pdf)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn fit_page_scales_to_the_zoomed_canvas_width() {
        let size = canvas(800, 100).fit_page(100.0, 200.0);
        assert_eq!(
            size,
            PixelSize {
                width: 800,
                height: 1600
            }
        );
        let size = canvas(800, 50).fit_page(100.0, 200.0);
        assert_eq!(
            size,
            PixelSize {
                width: 400,
                height: 800
            }
        );
    }

    #[test]
    fn fit_page_rounds_down_to_whole_cells() {
        let size = canvas(805, 100).fit_page(100.0, 100.0);
        assert_eq!(size.width, 800);
        assert_eq!(size.height, 800);
        let size = canvas(800, 33).fit_page(100.0, 100.0);
        assert_eq!(size.width, 260);
    }

    #[test]
    fn fit_page_is_at_least_one_cell_wide() {
        let size = canvas(30, 10).fit_page(100.0, 300.0);
        assert_eq!(
            size,
            PixelSize {
                width: 10,
                height: 30
            }
        );
    }

    #[test]
    fn sheet_rows_and_columns_round_up() {
        let cell = CellSize {
            width: 10,
            height: 20,
        };
        let sheet = |width, height| Sheet {
            size: PixelSize { width, height },
            fingerprint: Fingerprint(0),
        };
        assert_eq!(sheet(100, 200).rows(cell), 10);
        assert_eq!(sheet(100, 201).rows(cell), 11);
        assert_eq!(sheet(101, 200).columns(cell), 11);
        assert_eq!(sheet(100, 1).rows(cell), 1);
    }

    #[test]
    fn detect_reads_the_extension_case_insensitively() {
        assert_eq!(Format::detect(Path::new("a.typ")), Some(Format::Typst));
        assert_eq!(Format::detect(Path::new("dir/A.PDF")), Some(Format::Pdf));
        assert_eq!(Format::detect(Path::new("a.md")), Some(Format::Markdown));
        assert_eq!(
            Format::detect(Path::new("A.Markdown")),
            Some(Format::Markdown)
        );
        assert_eq!(Format::detect(Path::new("README")), None);
    }
}

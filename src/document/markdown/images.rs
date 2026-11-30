use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hayro::hayro_syntax::Pdf;
use percent_encoding::percent_decode_str;
use typst::foundations::Bytes;
use typst::visualize::{
    ExchangeFormat, ImageFormat, RasterFormat, RasterImage, SvgImage, VectorFormat,
};

use crate::typeset::Attachment;

pub struct Images {
    directory: PathBuf,
    names: HashMap<String, Option<String>>,
    attachments: Vec<Attachment>,
    files: Vec<PathBuf>,
}

impl Images {
    pub fn new(directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
            names: HashMap::new(),
            attachments: Vec::new(),
            files: Vec::new(),
        }
    }

    pub fn attach(&mut self, destination: &str) -> Option<String> {
        if let Some(name) = self.names.get(destination) {
            return name.clone();
        }
        let scheme = destination
            .split_once(':')
            .map(|(scheme, _)| scheme)
            .filter(|scheme| {
                scheme.len() > 1
                    && scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            });
        let local = match scheme {
            Some(scheme) if scheme.eq_ignore_ascii_case("file") => destination
                .get(scheme.len() + 1..)
                .map(|rest| rest.strip_prefix("//").unwrap_or(rest)),
            Some(_) => None,
            None => Some(destination).filter(|destination| !destination.is_empty()),
        };
        let path = local.map(|local| {
            self.directory
                .join(percent_decode_str(local).decode_utf8_lossy().as_ref())
        });
        let name = path.and_then(|path| {
            if !self.files.contains(&path) {
                self.files.push(path.clone());
            }
            let data = Bytes::new(fs::read(&path).ok()?);
            let extension = match ImageFormat::detect(&data)? {
                ImageFormat::Raster(format) => {
                    RasterImage::plain(data.clone(), format).ok()?;
                    match format {
                        RasterFormat::Exchange(ExchangeFormat::Png) => "png",
                        RasterFormat::Exchange(ExchangeFormat::Jpg) => "jpg",
                        RasterFormat::Exchange(ExchangeFormat::Gif) => "gif",
                        RasterFormat::Exchange(ExchangeFormat::Webp) => "webp",
                        RasterFormat::Pixel(_) => return None,
                    }
                }
                ImageFormat::Vector(VectorFormat::Svg) => {
                    SvgImage::new(data.clone()).ok()?;
                    "svg"
                }
                ImageFormat::Vector(VectorFormat::Pdf) => {
                    let pdf = Pdf::new(Arc::new(data.clone())).ok()?;
                    if pdf.pages().is_empty() {
                        return None;
                    }
                    "pdf"
                }
            };
            let name = format!("images/{}.{extension}", self.attachments.len());
            self.attachments.push(Attachment {
                name: name.clone(),
                data,
            });
            Some(name)
        });
        self.names.insert(destination.to_owned(), name.clone());
        name
    }

    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }

    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_decodes_percent_encoded_local_paths() {
        let directory = std::env::temp_dir().join(format!("mirudoc-images-{}", std::process::id()));
        fs::create_dir_all(&directory).expect("the temp dir is writable");
        let pixel = include_bytes!("../../../tests/fixtures/pixel.png");
        fs::write(directory.join("my image.png"), pixel).expect("writable");
        let mut images = Images::new(&directory);
        let relative = images.attach("my%20image.png");
        let absolute = images.attach(&format!("file://{}/my%20image.png", directory.display()));
        let missing = images.attach("no%20such.png");
        let remote = images.attach("https://example.com/my%20image.png");
        fs::remove_dir_all(&directory).expect("the temp dir was just created");
        assert_eq!(relative.as_deref(), Some("images/0.png"));
        assert_eq!(absolute.as_deref(), Some("images/1.png"));
        assert_eq!(
            images.attach("my%20image.png").as_deref(),
            Some("images/0.png")
        );
        assert_eq!(missing, None);
        assert_eq!(remote, None);
        assert_eq!(images.attachments().len(), 2);
        assert_eq!(
            images.files(),
            [
                directory.join("my image.png"),
                directory.join("no such.png")
            ]
        );
    }
}

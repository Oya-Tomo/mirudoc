use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use color_eyre::eyre::{OptionExt, Result, WrapErr, eyre};
use typst::diag::{FileResult, Warned};
use typst::foundations::{Bytes, Datetime, Dict, Duration, Value};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_kit::datetime::Time;
use typst_kit::downloader::SystemDownloader;
use typst_kit::files::{FileStore, FsRoot, SystemFiles};
use typst_kit::fonts::{self, FontStore};
use typst_kit::packages::SystemPackages;
use typst_layout::PagedDocument;

use crate::config::TypstConfig;

pub struct Typesetter {
    library: LazyHash<Library>,
    fonts: LazyLock<FontStore, Box<dyn FnOnce() -> FontStore + Send>>,
    files: FileStore<SystemFiles>,
    main: FileId,
    now: Time,
}

pub struct Typeset {
    pub document: PagedDocument,
    pub warnings: usize,
}

impl Typesetter {
    pub fn for_file(main: &Path, config: &TypstConfig) -> Result<Self> {
        let main = main
            .canonicalize()
            .wrap_err_with(|| format!("cannot open {}", main.display()))?;
        let root = match &config.root {
            Some(root) => root
                .canonicalize()
                .wrap_err_with(|| format!("cannot open the Typst root {}", root.display()))?,
            None => main
                .parent()
                .ok_or_eyre("the file has no parent directory")?
                .to_path_buf(),
        };
        let vpath = VirtualPath::virtualize(&root, &main).map_err(|err| {
            eyre!(
                "{} is not inside the Typst root {}: {err}",
                main.display(),
                root.display()
            )
        })?;

        let inputs: Dict = config
            .inputs
            .iter()
            .map(|(key, value)| (key.as_str().into(), Value::Str(value.as_str().into())))
            .collect();
        let font_paths = config.font_paths.clone();
        let system_fonts = config.system_fonts;
        let scan_fonts: Box<dyn FnOnce() -> FontStore + Send> = Box::new(move || {
            let mut store = FontStore::new();
            for path in &font_paths {
                store.extend(fonts::scan(path));
            }
            if system_fonts {
                store.extend(fonts::system());
            }
            store.extend(fonts::embedded());
            store
        });
        let user_agent = concat!("mirudoc/", env!("CARGO_PKG_VERSION"));
        let packages = SystemPackages::new(SystemDownloader::new(user_agent));

        Ok(Self {
            library: LazyHash::new(Library::builder().with_inputs(inputs).build()),
            fonts: LazyLock::new(scan_fonts),
            files: FileStore::new(SystemFiles::new(FsRoot::new(root), packages)),
            main: RootedPath::new(VirtualRoot::Project, vpath).intern(),
            now: Time::system(),
        })
    }

    pub fn compile(&mut self) -> Result<Typeset, String> {
        self.files.reset();
        self.now.reset();
        let Warned { output, warnings } = typst::compile::<PagedDocument>(&*self);
        typst::comemo::evict(10);

        let errors = match output {
            Ok(document) => {
                return Ok(Typeset {
                    document,
                    warnings: warnings.len(),
                });
            }
            Err(errors) => errors,
        };
        let diagnostic = errors
            .first()
            .expect("a failed compilation reports at least one error");
        let location = diagnostic.span.id().and_then(|id| {
            let range = self.range(diagnostic.span)?;
            let source = self.source(id).ok()?;
            let (line, column) = source.lines().byte_to_line_column(range.start)?;
            Some(format!(
                "{}:{}:{}: ",
                id.vpath().get_without_slash(),
                line + 1,
                column + 1
            ))
        });
        Err(format!(
            "{}{}",
            location.unwrap_or_default(),
            diagnostic.message
        ))
    }

    pub fn dependencies(&mut self) -> Vec<PathBuf> {
        let (loader, ids) = self.files.dependencies();
        ids.filter_map(|id| loader.resolve(id).ok()).collect()
    }
}

impl World for Typesetter {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.now.today(offset)
    }
}

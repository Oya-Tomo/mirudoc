use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::{mem, str};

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
    sources: HashMap<FileId, Source>,
    attachments: HashMap<FileId, Bytes>,
}

pub struct Typeset {
    pub document: PagedDocument,
    pub warnings: usize,
}

pub struct Manuscript {
    pub text: String,
    pub attachments: Vec<Attachment>,
}

#[derive(Clone)]
pub struct Attachment {
    pub name: String,
    pub data: Bytes,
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
        let typesetter = Self::for_manuscript(&root, config)?;
        Ok(Self {
            main: RootedPath::new(VirtualRoot::Project, vpath).intern(),
            sources: HashMap::new(),
            ..typesetter
        })
    }

    pub fn for_manuscript(directory: &Path, config: &TypstConfig) -> Result<Self> {
        let root = directory
            .canonicalize()
            .wrap_err_with(|| format!("cannot open {}", directory.display()))?;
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
        let main = RootedPath::new(
            VirtualRoot::Project,
            VirtualPath::new(".mirudoc/main.typ").expect("the manuscript path is a valid path"),
        )
        .intern();

        Ok(Self {
            library: LazyHash::new(Library::builder().with_inputs(inputs).build()),
            fonts: LazyLock::new(scan_fonts),
            files: FileStore::new(SystemFiles::new(FsRoot::new(root), packages)),
            main,
            now: Time::system(),
            sources: HashMap::from([(main, Source::new(main, String::new()))]),
            attachments: HashMap::new(),
        })
    }

    pub fn set_manuscript(&mut self, manuscript: Manuscript) {
        let mut stale = mem::take(&mut self.sources);
        let mut source = |id: FileId, text: &str| match stale.remove(&id) {
            Some(mut source) => {
                source.replace(text);
                source
            }
            None => Source::new(id, text.to_owned()),
        };
        let mut sources = HashMap::from([(self.main, source(self.main, &manuscript.text))]);
        let mut attachments = HashMap::new();
        for attachment in manuscript.attachments {
            let vpath = VirtualPath::new(format!(".mirudoc/{}", attachment.name))
                .expect("attachment names are relative paths");
            let typ = vpath.extension() == Some("typ");
            let id = RootedPath::new(VirtualRoot::Project, vpath).intern();
            if let Some(text) = typ.then(|| str::from_utf8(&attachment.data).ok()).flatten() {
                sources.insert(id, source(id, text));
            }
            attachments.insert(id, attachment.data);
        }
        self.sources = sources;
        self.attachments = attachments;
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
        match self.sources.get(&id) {
            Some(source) => Ok(source.clone()),
            None => self.files.source(id),
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(data) = self.attachments.get(&id) {
            return Ok(data.clone());
        }
        match self.sources.get(&id) {
            Some(source) => Ok(Bytes::from_string(source.clone())),
            None => self.files.file(id),
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.now.today(offset)
    }
}

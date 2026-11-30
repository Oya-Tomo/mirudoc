mod cache;
mod watch;

use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use image::RgbaImage;
use ratatui_image::errors::Errors;
use ratatui_image::picker::Picker;
use ratatui_image::sliced::SlicedProtocol;

use crate::config::ViewerConfig;
use crate::document::{Canvas, Document, Failure, Fingerprint, Loaded, Sheet, SheetPoint};

pub use cache::SheetCache;

pub enum Command {
    Refresh,
    Arrange(Canvas),
    Show(Window),
    Excerpt(SheetPoint),
    Replace(Box<dyn Document>),
}

pub enum Update {
    Arranged(Vec<Sheet>),
    Painted,
    Health(Health),
    Excerpt(String),
    ConfigChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health {
    Loading,
    Ready { warnings: usize },
    Broken(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Window {
    pub visible: Range<usize>,
    pub margin: usize,
}

impl Window {
    pub fn sheets(&self, len: usize) -> Range<usize> {
        let start = self.visible.start.saturating_sub(self.margin).min(len);
        let end = self.visible.end.saturating_add(self.margin).min(len);
        start..end
    }
}

pub type Notify = Arc<dyn Fn(Update) + Send + Sync>;

pub fn spawn(
    document: Box<dyn Document>,
    picker: Picker,
    cache: Arc<SheetCache>,
    config: &ViewerConfig,
    config_file: Option<PathBuf>,
    notify: Notify,
) -> Sender<Command> {
    let (commands, receiver) = mpsc::channel();
    let watched = config.watch.then(|| {
        let (sender, lists) = mpsc::channel();
        let refresh = commands.clone();
        watch::spawn(
            lists,
            move || refresh.send(Command::Refresh).is_ok(),
            Arc::clone(&notify),
        );
        sender
    });
    if let Some(path) = config_file.filter(|_| config.watch) {
        let (sender, lists) = mpsc::channel();
        sender
            .send(vec![path.clone()])
            .expect("the receiver is still in scope");
        let changed = Arc::clone(&notify);
        watch::spawn(
            lists,
            move || {
                changed(Update::ConfigChanged);
                sender.send(vec![path.clone()]).is_ok()
            },
            Arc::clone(&notify),
        );
    }
    let renderer = Renderer {
        document,
        picker,
        cache,
        notify,
        watched,
        canvas: None,
        sheets: Vec::new(),
        window: Window::default(),
        unpaintable: HashSet::new(),
        loaded: Ok(Loaded { warnings: 0 }),
        arranged: Ok(()),
    };
    thread::spawn(move || renderer.run(receiver));
    commands
        .send(Command::Refresh)
        .expect("the render thread owns the receiver");
    commands
}

struct Renderer {
    document: Box<dyn Document>,
    picker: Picker,
    cache: Arc<SheetCache>,
    notify: Notify,
    watched: Option<Sender<Vec<PathBuf>>>,
    canvas: Option<Canvas>,
    sheets: Vec<Sheet>,
    window: Window,
    unpaintable: HashSet<Fingerprint>,
    loaded: Result<Loaded, Failure>,
    arranged: Result<(), Failure>,
}

impl Renderer {
    fn run(mut self, commands: Receiver<Command>) {
        let mut busy = false;
        loop {
            let first = if busy {
                None
            } else {
                let Ok(command) = commands.recv() else {
                    return;
                };
                Some(command)
            };
            let batch = Batch::collect(first.into_iter().chain(commands.try_iter()));
            self.apply(batch);
            busy = self.paint_next();
        }
    }

    fn apply(&mut self, batch: Batch) {
        if let Some(text) = batch.excerpt.and_then(|at| self.document.excerpt(at)) {
            (self.notify)(Update::Excerpt(text));
        }
        let replaced = batch.document.is_some();
        if let Some(document) = batch.document {
            self.document = document;
            self.unpaintable.clear();
            self.loaded = Ok(Loaded { warnings: 0 });
            self.arranged = Ok(());
        }
        let canvas_changed = batch
            .canvas
            .is_some_and(|canvas| self.canvas != Some(canvas));
        self.canvas = batch.canvas.or(self.canvas);
        let refresh = batch.refresh || replaced;
        if refresh || canvas_changed {
            (self.notify)(Update::Health(Health::Loading));
            if refresh {
                self.refresh();
            }
            self.arrange();
            (self.notify)(Update::Health(self.health()));
        }
        if let Some(window) = batch.window {
            self.window = window;
        }
        self.cache
            .reserve(self.window.sheets(self.sheets.len()).len());
    }

    fn refresh(&mut self) {
        self.loaded = self.document.refresh();
        if let Some(watched) = &self.watched {
            let _ = watched.send(self.document.watched());
        }
    }

    fn arrange(&mut self) {
        let Some(canvas) = self.canvas else {
            return;
        };
        match self.document.arrange(canvas) {
            Ok(sheets) => {
                self.sheets = sheets.to_vec();
                let sheets = &self.sheets;
                self.unpaintable.retain(|fingerprint| {
                    sheets.iter().any(|sheet| sheet.fingerprint == *fingerprint)
                });
                (self.notify)(Update::Arranged(self.sheets.clone()));
                self.arranged = Ok(());
            }
            Err(failure) => self.arranged = Err(failure),
        }
    }

    fn health(&self) -> Health {
        match (&self.loaded, &self.arranged) {
            (Err(failure), _) | (Ok(_), Err(failure)) => Health::Broken(failure.message.clone()),
            (Ok(loaded), Ok(())) => Health::Ready {
                warnings: loaded.warnings,
            },
        }
    }

    fn paint_next(&mut self) -> bool {
        let len = self.sheets.len();
        let walk = self.window.visible.clone().chain(self.window.sheets(len));
        let mut target = None;
        for index in walk.filter(|&index| index < len) {
            let fingerprint = self.sheets[index].fingerprint;
            let stored = self.cache.mark_used(fingerprint);
            if target.is_none() && !stored && !self.unpaintable.contains(&fingerprint) {
                target = Some(index);
            }
        }
        let Some(index) = target else {
            return false;
        };
        let fingerprint = self.sheets[index].fingerprint;
        match encode(&self.picker, self.document.paint(index)) {
            Ok(image) => {
                self.cache.insert(fingerprint, Arc::new(image));
                (self.notify)(Update::Painted);
            }
            Err(err) => {
                self.unpaintable.insert(fingerprint);
                let message = format!("cannot encode sheet {}: {err}", index + 1);
                (self.notify)(Update::Health(Health::Broken(message)));
            }
        }
        true
    }
}

#[derive(Default)]
struct Batch {
    refresh: bool,
    canvas: Option<Canvas>,
    window: Option<Window>,
    excerpt: Option<SheetPoint>,
    document: Option<Box<dyn Document>>,
}

impl Batch {
    fn collect(commands: impl Iterator<Item = Command>) -> Self {
        commands.fold(Self::default(), |batch, command| match command {
            Command::Refresh => Self {
                refresh: true,
                ..batch
            },
            Command::Arrange(canvas) => Self {
                canvas: Some(canvas),
                ..batch
            },
            Command::Show(window) => Self {
                window: Some(window),
                ..batch
            },
            Command::Excerpt(at) => Self {
                excerpt: Some(at),
                ..batch
            },
            Command::Replace(document) => Self {
                document: Some(document),
                ..batch
            },
        })
    }
}

fn encode(picker: &Picker, image: RgbaImage) -> Result<SlicedProtocol, Errors> {
    SlicedProtocol::new(picker, image.into(), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{CellSize, Zoom};

    fn canvas(width_px: u32) -> Canvas {
        Canvas {
            width_px,
            cell: CellSize {
                width: 10,
                height: 20,
            },
            zoom: Zoom(100),
        }
    }

    fn point(sheet: usize, fraction: f64) -> SheetPoint {
        SheetPoint { sheet, fraction }
    }

    #[test]
    fn window_sheets_add_the_margin_and_clamp_to_the_document() {
        let window = Window {
            visible: 3..5,
            margin: 2,
        };
        assert_eq!(window.sheets(10), 1..7);
        assert_eq!(window.sheets(6), 1..6);
        assert_eq!(window.sheets(2), 1..2);
        assert_eq!(window.sheets(1), 1..1);
        let top = Window {
            visible: 0..1,
            margin: 2,
        };
        assert_eq!(top.sheets(10), 0..3);
        assert_eq!(Window::default().sheets(0), 0..0);
    }

    #[test]
    fn batch_collect_keeps_the_latest_of_each_command() {
        let window = Window {
            visible: 2..4,
            margin: 1,
        };
        let batch = Batch::collect(
            [
                Command::Arrange(canvas(100)),
                Command::Show(Window::default()),
                Command::Excerpt(point(0, 0.25)),
                Command::Refresh,
                Command::Arrange(canvas(200)),
                Command::Show(window.clone()),
                Command::Excerpt(point(2, 0.5)),
            ]
            .into_iter(),
        );
        assert!(batch.refresh);
        assert_eq!(batch.canvas, Some(canvas(200)));
        assert_eq!(batch.window, Some(window));
        assert_eq!(batch.excerpt, Some(point(2, 0.5)));

        let empty = Batch::collect(std::iter::empty());
        assert!(!empty.refresh);
        assert_eq!(empty.canvas, None);
        assert_eq!(empty.window, None);
        assert_eq!(empty.excerpt, None);
        assert!(empty.document.is_none());
    }

    #[test]
    fn batch_collect_keeps_the_latest_replacement() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let open = |name: &str| -> Box<dyn Document> {
            Box::new(
                crate::document::pdf::PdfDocument::open(&fixtures.join(name), &Default::default())
                    .expect("the fixture exists"),
            )
        };
        let batch = Batch::collect(
            [
                Command::Replace(open("hello.pdf")),
                Command::Refresh,
                Command::Replace(open("hello.typ")),
            ]
            .into_iter(),
        );
        assert!(batch.refresh);
        let mut document = batch.document.expect("a replacement was sent");
        assert_eq!(document.watched(), [fixtures.join("hello.typ")]);
    }

    #[test]
    fn health_reports_the_load_failure_before_the_arrangement_failure() {
        let fixture =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hello.pdf");
        let document = crate::document::pdf::PdfDocument::open(&fixture, &Default::default())
            .expect("the fixture exists");
        let failure = |message: &str| Failure {
            message: message.to_owned(),
        };
        let mut renderer = Renderer {
            document: Box::new(document),
            picker: Picker::halfblocks(),
            cache: Arc::new(SheetCache::new(1)),
            notify: Arc::new(|_| {}),
            watched: None,
            canvas: None,
            sheets: Vec::new(),
            window: Window::default(),
            unpaintable: HashSet::new(),
            loaded: Ok(Loaded { warnings: 3 }),
            arranged: Ok(()),
        };
        assert_eq!(renderer.health(), Health::Ready { warnings: 3 });
        renderer.arranged = Err(failure("arrange"));
        assert_eq!(renderer.health(), Health::Broken("arrange".to_owned()));
        renderer.loaded = Err(failure("load"));
        assert_eq!(renderer.health(), Health::Broken("load".to_owned()));
        renderer.arranged = Ok(());
        assert_eq!(renderer.health(), Health::Broken("load".to_owned()));
    }
}

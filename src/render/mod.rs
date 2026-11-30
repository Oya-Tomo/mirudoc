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
use crate::document::{Canvas, Document, Fingerprint, Sheet};

pub use cache::SheetCache;

pub enum Command {
    Refresh,
    Arrange(Canvas),
    Show(Window),
}

pub enum Update {
    Arranged(Vec<Sheet>),
    Painted,
    Health(Health),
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
    notify: Notify,
) -> Sender<Command> {
    let (commands, receiver) = mpsc::channel();
    let watched = config
        .watch
        .then(|| watch::spawn(commands.clone(), Arc::clone(&notify)));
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
        if batch.refresh {
            self.refresh();
        }
        let canvas_changed = batch
            .canvas
            .is_some_and(|canvas| self.canvas != Some(canvas));
        self.canvas = batch.canvas.or(self.canvas);
        if batch.refresh || canvas_changed {
            self.arrange();
        }
        if let Some(window) = batch.window {
            self.window = window;
        }
        self.cache
            .reserve(self.window.sheets(self.sheets.len()).len());
    }

    fn refresh(&mut self) {
        (self.notify)(Update::Health(Health::Loading));
        let health = match self.document.refresh() {
            Ok(loaded) => Health::Ready {
                warnings: loaded.warnings,
            },
            Err(failure) => Health::Broken(failure.message),
        };
        (self.notify)(Update::Health(health));
        if let Some(watched) = &self.watched {
            let _ = watched.send(self.document.watched());
        }
    }

    fn arrange(&mut self) {
        let Some(canvas) = self.canvas else {
            return;
        };
        self.sheets = self.document.arrange(canvas).to_vec();
        let sheets = &self.sheets;
        self.unpaintable
            .retain(|fingerprint| sheets.iter().any(|sheet| sheet.fingerprint == *fingerprint));
        (self.notify)(Update::Arranged(self.sheets.clone()));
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
                Command::Refresh,
                Command::Arrange(canvas(200)),
                Command::Show(window.clone()),
            ]
            .into_iter(),
        );
        assert!(batch.refresh);
        assert_eq!(batch.canvas, Some(canvas(200)));
        assert_eq!(batch.window, Some(window));

        let empty = Batch::collect(std::iter::empty());
        assert!(!empty.refresh);
        assert_eq!(empty.canvas, None);
        assert_eq!(empty.window, None);
    }
}

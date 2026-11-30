mod column;
mod keymap;
mod ui;
mod viewport;

use std::sync::Arc;
use std::sync::mpsc::Sender;

use color_eyre::eyre::{Result, WrapErr, eyre};
use ratatui::crossterm::clipboard::CopyToClipboard;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use ratatui::{DefaultTerminal, Frame};
use ratatui_image::picker::ProtocolType;

use crate::app::column::Column;
use crate::app::viewport::Viewport;
use crate::config::Config;
use crate::document::{Canvas, CellSize, Document, Format, Sheet, SheetPoint, Zoom};
use crate::event::{Event, EventHandler};
use crate::render::{Command, Health, SheetCache, Update, Window};

pub use keymap::{Action, Keymap};

pub type Load = Box<dyn Fn() -> Result<(Config, Keymap, Box<dyn Document>)>>;

pub struct Setup {
    pub title: String,
    pub format: Format,
    pub protocol: ProtocolType,
    pub cell: CellSize,
    pub config: Config,
    pub cache: Arc<SheetCache>,
    pub keymap: Keymap,
    pub load: Load,
    pub events: EventHandler,
    pub renderer: Sender<Command>,
}

pub struct App {
    setup: Setup,
    sheets: Vec<Sheet>,
    column: Column,
    viewport: Viewport,
    zoom: Zoom,
    health: Health,
    canvas: Option<Canvas>,
    window: Window,
    exit: bool,
    copy: Option<SheetPoint>,
    notice: Option<String>,
    replacement: Option<Box<dyn Document>>,
}

impl App {
    pub fn new(setup: Setup) -> Self {
        let viewer = &setup.config.viewer;
        let zoom = viewer.zoom_within(viewer.zoom_default, setup.format.zoom_ceiling());
        Self {
            setup,
            sheets: Vec::new(),
            column: Column::default(),
            viewport: Viewport::default(),
            zoom,
            health: Health::Loading,
            canvas: None,
            window: Window::default(),
            exit: false,
            copy: None,
            notice: None,
            replacement: None,
        }
    }

    pub fn run(mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let size = terminal.size()?;
        self.handle_resize(size.width, size.height);
        self.sync_renderer()?;
        while !self.exit {
            terminal.draw(|frame| self.draw(frame))?;
            self.handle_events()?;
        }
        Ok(())
    }

    fn draw(&self, frame: &mut Frame) {
        frame.render_widget(self, frame.area());
    }

    fn handle_events(&mut self) -> Result<()> {
        let event = self.setup.events.next()?;
        self.handle_event(event)?;
        let pending: Vec<Event> = self.setup.events.pending().collect();
        for event in pending {
            self.handle_event(event)?;
        }
        self.sync_renderer()
    }

    fn handle_event(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Key(key_event) => self.handle_key_event(key_event),
            Event::Mouse(mouse_event) => self.handle_mouse_event(mouse_event),
            Event::Resize(width, height) => self.handle_resize(width, height),
            Event::Update(update) => self.handle_update(update),
            Event::Error(err) => return Err(err).wrap_err("cannot read terminal input"),
        }
        Ok(())
    }

    fn handle_key_event(&mut self, key_event: KeyEvent) {
        self.notice = None;
        if let Some(action) = self.setup.keymap.key_action(key_event) {
            self.update(action);
        }
    }

    fn handle_mouse_event(&mut self, mouse_event: MouseEvent) {
        self.notice = None;
        if let Some(action) = self.setup.keymap.mouse_action(mouse_event) {
            self.update(action);
        }
    }

    fn handle_resize(&mut self, width: u16, height: u16) {
        let [sheets, _] = ui::areas(
            Rect::new(0, 0, width, height),
            self.setup.config.viewer.status_line,
        );
        self.viewport.size = sheets.as_size();
        self.viewport.scroll_to(self.viewport.top, &self.column);
    }

    fn handle_update(&mut self, update: Update) {
        match update {
            Update::Arranged(sheets) => {
                let position = self.column.position(f64::from(self.viewport.top));
                let heights = sheets.iter().map(|sheet| sheet.rows(self.setup.cell));
                let gap = self.setup.config.sheet_gap(self.setup.format);
                self.column = Column::new(heights, gap);
                self.sheets = sheets;
                let row = position.map_or(0, |position| self.column.row(position));
                self.viewport.scroll_to(row, &self.column);
            }
            Update::Painted => {}
            Update::Health(health) => self.health = health,
            Update::Excerpt(text) => {
                let notice =
                    match execute!(std::io::stdout(), CopyToClipboard::to_clipboard_from(&text)) {
                        Ok(()) => match text.lines().count() {
                            1 => "copied 1 line".to_owned(),
                            lines => format!("copied {lines} lines"),
                        },
                        Err(err) => format!("cannot copy: {err}"),
                    };
                self.notice = Some(notice);
            }
            Update::ConfigChanged => match (self.setup.load)() {
                Ok((config, keymap, document)) => {
                    self.setup.cache.resize(config.viewer.cache_sheets);
                    let status_line = self.setup.config.viewer.status_line;
                    self.setup.config = config;
                    self.setup.keymap = keymap;
                    self.zoom = self
                        .setup
                        .config
                        .viewer
                        .zoom_within(self.zoom, self.setup.format.zoom_ceiling());
                    let size = self.viewport.size;
                    self.handle_resize(size.width, size.height + u16::from(status_line));
                    self.replacement = Some(document);
                    self.notice = Some("config reloaded".to_owned());
                }
                Err(err) => self.notice = Some(format!("config: {err:#}")),
            },
        }
    }

    fn update(&mut self, action: Action) {
        let config = &self.setup.config.viewer;
        let ceiling = self.setup.format.zoom_ceiling();
        let screen = i64::from(self.viewport.size.height);
        match action {
            Action::ScrollLines(rows) => self.viewport.scroll_by(i64::from(rows), &self.column),
            Action::ScrollHalfPages(halves) => {
                self.viewport
                    .scroll_by(i64::from(halves) * screen / 2, &self.column);
            }
            Action::ScrollPages(pages) => {
                self.viewport
                    .scroll_by(i64::from(pages) * screen, &self.column);
            }
            Action::Top => self.viewport.scroll_to(0, &self.column),
            Action::Bottom => self.viewport.scroll_to(u32::MAX, &self.column),
            Action::NextSheet => {
                let next = self.column.sheet_at(self.viewport.top) + 1;
                if next < self.column.len() {
                    self.viewport.scroll_to(self.column.top(next), &self.column);
                }
            }
            Action::PreviousSheet => {
                if !self.column.is_empty() {
                    let sheet = self.column.sheet_at(self.viewport.top);
                    let top = self.column.top(sheet);
                    let row = if self.viewport.top > top || sheet == 0 {
                        top
                    } else {
                        self.column.top(sheet - 1)
                    };
                    self.viewport.scroll_to(row, &self.column);
                }
            }
            Action::ZoomIn => {
                let zoom = Zoom(self.zoom.0.saturating_add(config.zoom_step));
                self.zoom = config.zoom_within(zoom, ceiling);
            }
            Action::ZoomOut => {
                let zoom = Zoom(self.zoom.0.saturating_sub(config.zoom_step));
                self.zoom = config.zoom_within(zoom, ceiling);
            }
            Action::ZoomReset => self.zoom = config.zoom_within(config.zoom_default, ceiling),
            Action::Quit => self.exit = true,
            Action::CopyAt { row } => {
                if row < self.viewport.size.height {
                    self.copy = self
                        .column
                        .position(f64::from(self.viewport.top) + f64::from(row) + 0.5)
                        .filter(|point| point.fraction < 1.0);
                }
            }
        }
    }

    fn sync_renderer(&mut self) -> Result<()> {
        let canvas = Canvas {
            width_px: u32::from(self.viewport.size.width) * u32::from(self.setup.cell.width),
            cell: self.setup.cell,
            zoom: self.zoom,
        };
        let window = Window {
            visible: self
                .column
                .visible(self.viewport.top, self.viewport.size.height),
            margin: self.setup.config.viewer.prefetch_sheets,
        };
        let stopped = |_| eyre!("the render thread stopped");
        if let Some(document) = self.replacement.take() {
            self.setup
                .renderer
                .send(Command::Replace(document))
                .map_err(stopped)?;
        }
        if self.canvas != Some(canvas) {
            self.setup
                .renderer
                .send(Command::Arrange(canvas))
                .map_err(stopped)?;
            self.canvas = Some(canvas);
        }
        if self.window != window {
            self.setup
                .renderer
                .send(Command::Show(window.clone()))
                .map_err(stopped)?;
            self.window = window;
        }
        if let Some(at) = self.copy.take() {
            self.setup
                .renderer
                .send(Command::Excerpt(at))
                .map_err(stopped)?;
        }
        Ok(())
    }
}

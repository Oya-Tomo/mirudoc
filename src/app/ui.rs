use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::{Block, Widget};
use ratatui_image::picker::ProtocolType;
use ratatui_image::sliced::{SignedPosition, SlicedImage};

use crate::app::App;
use crate::app::column::Column;
use crate::app::viewport::Viewport;
use crate::document::{CellSize, Sheet, Zoom};
use crate::render::{Health, SheetCache};

pub fn areas(area: Rect, status_line: bool) -> [Rect; 2] {
    Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(u16::from(status_line)),
    ])
    .areas(area)
}

impl Widget for &App {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let [sheet_area, status_area] = areas(area, self.setup.config.viewer.status_line);
        SheetColumn {
            sheets: &self.sheets,
            column: &self.column,
            viewport: &self.viewport,
            cache: &self.setup.cache,
            cell: self.setup.cell,
        }
        .render(sheet_area, buf);
        StatusLine {
            title: &self.setup.title,
            column: &self.column,
            viewport: &self.viewport,
            zoom: self.zoom,
            protocol: self.setup.protocol,
            health: &self.health,
            notice: self.notice.as_deref(),
        }
        .render(status_area, buf);
    }
}

struct SheetColumn<'a> {
    sheets: &'a [Sheet],
    column: &'a Column,
    viewport: &'a Viewport,
    cache: &'a SheetCache,
    cell: CellSize,
}

impl Widget for SheetColumn<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        for index in self.column.visible(self.viewport.top, area.height) {
            let sheet = &self.sheets[index];
            let top = i64::from(self.column.top(index)) - i64::from(self.viewport.top);
            let columns = sheet.columns(self.cell);
            let left = area.width.saturating_sub(columns) / 2;
            match self.cache.get(sheet.fingerprint) {
                Some(image) => {
                    let Ok(y) = i16::try_from(top) else {
                        continue;
                    };
                    let x = i16::try_from(left).unwrap_or(i16::MAX);
                    SlicedImage::new(&image, SignedPosition { x, y }).render(area, buf);
                }
                None => {
                    let hidden = u16::try_from((-top).max(0)).unwrap_or(u16::MAX);
                    let y = area
                        .y
                        .saturating_add(u16::try_from(top.max(0)).unwrap_or(u16::MAX));
                    let height = sheet.rows(self.cell).saturating_sub(hidden);
                    let placeholder =
                        Rect::new(area.x + left, y, columns, height).intersection(area);
                    Block::bordered().dim().render(placeholder, buf);
                }
            }
        }
    }
}

struct StatusLine<'a> {
    title: &'a str,
    column: &'a Column,
    viewport: &'a Viewport,
    zoom: Zoom,
    protocol: ProtocolType,
    health: &'a Health,
    notice: Option<&'a str>,
}

impl Widget for StatusLine<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let current = if self.column.is_empty() {
            0
        } else {
            self.column.sheet_at(self.viewport.top) + 1
        };
        let info = Line::from(format!(
            " {} │ {}/{} │ {}% │ {:?} ",
            self.title,
            current,
            self.column.len(),
            self.zoom.0,
            self.protocol,
        ))
        .reversed();
        let single_line = |text: &str| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let health = match (self.notice, self.health) {
            (Some(notice), _) => Line::from(single_line(notice)),
            (None, Health::Loading) => Line::from("loading…").dim(),
            (None, Health::Ready { warnings: 0 }) => Line::from("ok").green(),
            (None, Health::Ready { warnings }) => {
                Line::from(format!("{warnings} warnings")).yellow()
            }
            (None, Health::Broken(message)) => Line::from(single_line(message)).red(),
        };
        let info_width = u16::try_from(info.width()).unwrap_or(u16::MAX);
        let [info_area, health_area] =
            Layout::horizontal([Constraint::Length(info_width), Constraint::Fill(1)])
                .spacing(1)
                .areas(area);
        info.render(info_area, buf);
        let health = if health.width() <= usize::from(health_area.width) {
            health.right_aligned()
        } else {
            health.left_aligned()
        };
        health.render(health_area, buf);
    }
}

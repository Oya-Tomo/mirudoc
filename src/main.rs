use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use color_eyre::eyre::{Result, eyre};
use mirudoc::app::{App, Keymap, Load, Setup};
use mirudoc::config::{self, Config};
use mirudoc::document::{self, CellSize, Format};
use mirudoc::event::EventHandler;
use mirudoc::graphics;
use mirudoc::render::{self, SheetCache};
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    file: PathBuf,
    #[arg(long, value_enum)]
    format: Option<Format>,
    #[arg(long)]
    config: Option<PathBuf>,
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let cli = Cli::parse();
    let format = cli
        .format
        .or_else(|| Format::detect(&cli.file))
        .ok_or_else(|| {
            eyre!(
                "cannot tell the format of {} (supported extensions: .md, .typ, .pdf); \
                 pass --format md, --format typ, or --format pdf",
                cli.file.display()
            )
        })?;
    let appearance = graphics::appearance();
    let explicit = cli.config.clone();
    let file = cli.file.clone();
    let load: Load = Box::new(move || {
        let config = Config::load(explicit.as_deref())?;
        let keymap = Keymap::new(&config.keys, &config.viewer)?;
        let document = document::open(format, &file, &config, appearance)?;
        Ok((config, keymap, document))
    });
    let (config, keymap, document) = load()?;
    let title = cli.file.file_name().map_or_else(
        || cli.file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );

    ratatui::run(|terminal| {
        let picker = graphics::picker(config.viewer.protocol)?;
        if config.viewer.mouse {
            execute!(io::stdout(), EnableMouseCapture)?;
        }
        let events = EventHandler::new();
        let font_size = picker.font_size();
        let cell = CellSize {
            width: font_size.width,
            height: font_size.height,
        };
        let protocol = picker.protocol_type();
        let cache = Arc::new(SheetCache::new(config.viewer.cache_sheets));
        let renderer = render::spawn(
            document,
            picker,
            Arc::clone(&cache),
            &config.viewer,
            config::file(cli.config.as_deref()),
            events.notify(),
        );
        let mouse = config.viewer.mouse;
        let result = App::new(Setup {
            title,
            format,
            protocol,
            cell,
            config,
            cache,
            keymap,
            load,
            events,
            renderer,
        })
        .run(terminal);
        let restored = if mouse {
            execute!(io::stdout(), DisableMouseCapture)
        } else {
            Ok(())
        };
        result.and(restored.map_err(Into::into))
    })
}

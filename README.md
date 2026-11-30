<p align="center">
  <img src="assets/logo.png" alt="mirudoc logo" width="480">
</p>

# mirudoc

mirudoc previews documents inside your terminal. It displays Typst and PDF files as images using the terminal's graphics support, and redraws automatically whenever you save the file.

Typst (`.typ`) and PDF (`.pdf`) are supported today. Markdown support is in progress.

## Requirements

- Rust 1.92 or later (to build during installation)
- A terminal that can display images, through one of:
  - Kitty graphics protocol (Kitty, Ghostty, WezTerm, and others)
  - Sixel (foot, WezTerm, and others)
  - iTerm2 inline images (iTerm2, WezTerm, and others)

In a terminal that supports none of these, mirudoc falls back to a coarse display drawn with half-block characters.

## Installation

```sh
cargo install --git https://github.com/Oya-Tomo/mirudoc
```

If you have already cloned the repository, run this inside it instead:

```sh
cargo install --path .
```

## Usage

```sh
mirudoc report.typ
mirudoc paper.pdf
```

The format is detected from the file extension. To open a file with a different extension, pass `--format`:

```sh
mirudoc --format typ notes.txt
```

| Option | Description |
| --- | --- |
| `--format <typ\|pdf>` | Set the document format |
| `--config <PATH>` | Read this configuration file |
| `--help` | Show help |
| `--version` | Show the version |

A Typst document is redrawn when you save the main file or any file or image it includes. If compilation fails, the last successful view stays on screen and the error appears in the status line at the bottom.

## Keys

| Key | Action |
| --- | --- |
| `j` / `↓` | Scroll down |
| `k` / `↑` | Scroll up |
| `Ctrl-d` / `Ctrl-u` | Scroll down / up by half a screen |
| `Space` / `PageDown` / `Ctrl-f` | Scroll down by one screen |
| `PageUp` / `Ctrl-b` | Scroll up by one screen |
| `g` / `Home` | Go to the top |
| `G` / `End` | Go to the bottom |
| `n` / `]` | Go to the next page |
| `p` / `[` | Go to the previous page |
| `+` / `=` | Zoom in |
| `-` | Zoom out |
| `0` | Reset the zoom |
| `q` / `Esc` / `Ctrl-c` | Quit |

The mouse wheel scrolls as well.

At 100% zoom, a page is exactly as wide as the terminal. For Typst and PDF, 100% is the maximum.

## Configuration

mirudoc reads `~/.config/mirudoc/config.toml` (or `$XDG_CONFIG_HOME/mirudoc/config.toml` if `XDG_CONFIG_HOME` is set). Without the file, every setting uses its default. Each setting you write overrides only its own default, so list only the ones you want to change.

This example shows every setting with its default value:

```toml
[viewer]
zoom_default = 100    # zoom at startup (%)
zoom_min = 10         # lowest zoom (%)
zoom_max = 400        # highest zoom (%)
zoom_step = 10        # change per zoom in or out (%)
scroll_step = 1       # rows scrolled per key press
wheel_step = 3        # rows scrolled per mouse wheel notch
protocol = "auto"     # graphics protocol: auto / kitty / sixel / iterm2 / halfblocks
watch = true          # redraw when the files change
mouse = true          # enable mouse input
status_line = true    # show the status line at the bottom
cache_sheets = 32     # rendered pages kept in memory
prefetch_sheets = 2   # pages rendered ahead on each side of the visible ones

[typst]
# root = "/path/to/project"   # project root; defaults to the directory containing the file
font_paths = []       # additional directories to search for fonts
system_fonts = true   # use the fonts installed on the system
sheet_gap = 1         # blank rows between pages

[typst.inputs]
# values passed to sys.inputs in Typst
# version = "draft"

[pdf]
background = "#ffffff"   # color shown under transparent pages
sheet_gap = 1            # blank rows between pages
```

### Key bindings

The `[keys]` section rebinds actions. Each value is a list of keys, and only the actions you list are replaced.

```toml
[keys]
scroll_down = ["j", "down"]
scroll_up = ["k", "up"]
half_page_down = ["ctrl-d"]
half_page_up = ["ctrl-u"]
page_down = ["space", "pagedown", "ctrl-f"]
page_up = ["pageup", "ctrl-b"]
top = ["g", "home"]
bottom = ["G", "end"]
next_sheet = ["n", "]"]
previous_sheet = ["p", "["]
zoom_in = ["+", "="]
zoom_out = ["-"]
zoom_reset = ["0"]
quit = ["q", "esc", "ctrl-c"]
```

Keys are written as follows:

- A character stands for itself. Case matters: `g` and `G` are different keys.
- Modifiers are prefixes: `ctrl-`, `alt-`, and `shift-` (for example `ctrl-d` or `alt-j`).
- Named keys: `space`, `enter`, `tab`, `esc`, `backspace`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`, `pagedown`, and `f1` to `f12`.

## Troubleshooting

- **The display is coarse.** If your terminal supports images but the display is still coarse, protocol detection has failed. Set `protocol` in `[viewer]` to `kitty`, `sixel`, or `iterm2`.
- **Nothing is displayed inside tmux.** By default, tmux blocks the escape sequences that carry images. Add `set -g allow-passthrough on` to `~/.tmux.conf`.
- **mirudoc exits with a configuration error.** A misspelled setting name or an invalid value stops startup with a message pointing at the problem. Fix the file as the message says.

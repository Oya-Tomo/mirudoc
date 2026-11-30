<p align="center">
  <img src="assets/logo.png" alt="mirudoc logo" width="480">
</p>

# mirudoc

mirudoc previews documents inside your terminal. It displays Markdown, Typst, and PDF files as images using the terminal's graphics support, and redraws automatically whenever you save the file.

Supported formats are Markdown (`.md`, `.markdown`), Typst (`.typ`), and PDF (`.pdf`).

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
mirudoc notes.md
mirudoc report.typ
mirudoc paper.pdf
```

The format is detected from the file extension. To open a file with a different extension, pass `--format`:

```sh
mirudoc --format typ notes.txt
```

| Option | Description |
| --- | --- |
| `--format <md\|typ\|pdf>` | Set the document format |
| `--config <PATH>` | Read this configuration file |
| `--help` | Show help |
| `--version` | Show the version |

A document is redrawn when you save the file itself or anything it uses: the images of a Markdown document, or the files and images a Typst document includes. If a Typst document fails to compile, the last successful view stays on screen and the error appears in the status line at the bottom.

### Markdown

Markdown is laid out to the width of the terminal, so resizing the terminal rewraps the text without changing its size. mirudoc supports CommonMark and the GitHub extensions: tables, strikethrough, task lists, and footnotes.

- **Math.** `$...$` and `$$...$$` are read as LaTeX. A formula that cannot be converted is shown as its source text.
- **Images.** Local images are displayed, including those written as `<img>` tags. Images at `http://` and `https://` addresses are not fetched; their alternative text and address are shown instead.
- **Code blocks.** Code is highlighted according to its language.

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

In a Markdown document, click a block to copy its Markdown source to the clipboard. A block is a paragraph, heading, code block, table, quote, or list item; a list item is copied together with the items nested under it. The status line shows how many lines were copied. Copying uses the terminal's clipboard support (OSC 52), so it also works over SSH; inside tmux it needs `set -g set-clipboard on`.

For Typst and PDF, a page at 100% zoom is exactly as wide as the terminal, and 100% is the maximum. For Markdown, 100% shows text at about the size of the terminal's own text, and zooming changes the text size.

## Configuration

mirudoc reads `~/.config/mirudoc/config.toml` (or `$XDG_CONFIG_HOME/mirudoc/config.toml` if `XDG_CONFIG_HOME` is set). Without the file, every setting uses its default. Each setting you write overrides only its own default, so list only the ones you want to change.

Changes are applied while mirudoc is running: save the configuration file and the open document updates, with `config reloaded` shown in the status line. If the file has an error, mirudoc keeps the previous settings and shows the error instead. The same goes for your own theme and template files. Three settings in `[viewer]` are read only at startup: `protocol`, `mouse`, and `watch`.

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

[markdown]
theme = "auto"                 # color theme; "auto" follows the terminal background
light_theme = "github-light"   # theme used by "auto" on a light background
dark_theme = "github-dark"     # theme used by "auto" on a dark background
# template = "/path/to/template.typ"   # your own Typst template
max_width = "800pt"   # widest the text column gets; wider terminals center it
margin = "24pt"       # space around the text
row_height = "14pt"   # page height shown per terminal row at 100% zoom
# text fonts in order of preference; the first one installed is used
font = ["Noto Sans CJK JP", "Noto Sans JP", "Hiragino Sans", "Yu Gothic", "Noto Sans", "DejaVu Sans"]
font_size = "11pt"    # text size
lang = "ja"           # language, used for line breaking and hyphenation
code_font = []        # code fonts in order of preference; empty uses the default
# heading_numbering = "1.1"   # number the headings
tables = true         # GitHub tables
footnotes = true      # footnotes
strikethrough = true  # ~~strikethrough~~
task_lists = true     # - [ ] task lists
math = true           # $...$ as LaTeX math
sheet_rows = 40       # terminal rows covered by each rendered image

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

The `font_paths` and `system_fonts` settings in `[typst]` also apply to Markdown.

### Markdown themes

Set `theme` in `[markdown]` to one of the bundled themes:

`github-light`, `github-dark`, `catppuccin-latte`, `catppuccin-mocha`, `solarized-light`, `solarized-dark`, `nord`, `gruvbox-dark`

To use your own colors, create `~/.config/mirudoc/themes/<name>.toml` and set `theme = "<name>"`. Every key is required:

```toml
background = "#ffffff"
text = "#1f2328"
muted = "#59636e"        # quotes and footnotes
heading = "#1f2328"
link = "#0969da"
border = "#d1d9e0"       # rules, table lines, quote bars
code_background = "#f6f8fa"
code_text = "#1f2328"

[syntax]                 # code highlighting
comment = "#59636e"
keyword = "#cf222e"
string = "#0a3069"
number = "#0550ae"
function = "#6639ba"
type = "#953800"
```

To change more than colors, set `template` to your own Typst template. It must define a function `template(palette: (:), settings: (:), body)`, which receives the theme colors and the `[markdown]` settings and styles the document with set and show rules.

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

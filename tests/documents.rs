use std::fs;
use std::path::{Path, PathBuf};

use mirudoc::config::{Appearance, MarkdownConfig, PdfConfig, Rgb, TypstConfig};
use mirudoc::document::markdown::MarkdownDocument;
use mirudoc::document::pdf::PdfDocument;
use mirudoc::document::typst::TypstDocument;
use mirudoc::document::{Canvas, CellSize, Document, Sheet, SheetPoint, Zoom};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn typst_config() -> TypstConfig {
    TypstConfig {
        system_fonts: false,
        ..TypstConfig::default()
    }
}

fn canvas(width_px: u32, zoom: u16) -> Canvas {
    Canvas {
        width_px,
        cell: CellSize {
            width: 8,
            height: 16,
        },
        zoom: Zoom(zoom),
    }
}

fn check_two_sheets(document: &mut dyn Document) {
    let loaded = document.refresh().expect("the fixture is valid");
    assert_eq!(loaded.warnings, 0);

    let sheets: Vec<Sheet> = document
        .arrange(canvas(800, 100))
        .expect("arranging never fails")
        .to_vec();
    assert_eq!(sheets.len(), 2);
    for (index, sheet) in sheets.iter().enumerate() {
        assert_eq!(sheet.size.width, 800);
        let image = document.paint(index);
        assert_eq!(
            (image.width(), image.height()),
            (sheet.size.width, sheet.size.height)
        );
    }

    let again = document
        .arrange(canvas(800, 100))
        .expect("arranging never fails")
        .to_vec();
    assert_eq!(again, sheets);
    let zoomed = document
        .arrange(canvas(800, 50))
        .expect("arranging never fails")
        .to_vec();
    for (zoomed, sheet) in zoomed.iter().zip(&sheets) {
        assert_ne!(zoomed.fingerprint, sheet.fingerprint);
    }
}

#[test]
fn typst_document_produces_one_sheet_per_page() {
    let mut document =
        TypstDocument::open(&fixture("hello.typ"), &typst_config()).expect("the fixture exists");
    assert!(
        document
            .arrange(canvas(800, 100))
            .expect("arranging never fails")
            .is_empty()
    );
    check_two_sheets(&mut document);
    assert!(
        document
            .watched()
            .iter()
            .any(|path| path.ends_with("hello.typ"))
    );
}

#[test]
fn typst_errors_name_the_line_and_column() {
    let dir = std::env::temp_dir().join(format!("mirudoc-test-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("the temp dir is writable");
    let path = dir.join("broken.typ");
    fs::write(&path, "= Title\n\nSome #undefined-function() here.\n").expect("writable");

    let mut document = TypstDocument::open(&path, &typst_config()).expect("the file exists");
    let failure = document.refresh().expect_err("the source has an error");
    fs::remove_dir_all(&dir).expect("the temp dir was just created");
    assert!(
        failure.message.starts_with("broken.typ:3:7: "),
        "{}",
        failure.message
    );
}

#[test]
fn pdf_document_produces_one_sheet_per_page() {
    let mut document = PdfDocument::open(&fixture("hello.pdf"), &PdfConfig::default())
        .expect("the fixture exists");
    assert!(
        document
            .arrange(canvas(800, 100))
            .expect("arranging never fails")
            .is_empty()
    );
    check_two_sheets(&mut document);
    assert_eq!(document.watched(), [fixture("hello.pdf")]);
}

#[test]
fn opening_a_missing_file_fails() {
    assert!(TypstDocument::open(Path::new("no-such-file.typ"), &typst_config()).is_err());
    assert!(PdfDocument::open(Path::new("no-such-file.pdf"), &PdfConfig::default()).is_err());
}

fn markdown_config(theme: &str) -> MarkdownConfig {
    MarkdownConfig {
        theme: theme.to_owned(),
        ..MarkdownConfig::default()
    }
}

fn open_markdown(path: &Path, theme: &str) -> MarkdownDocument {
    MarkdownDocument::open(
        path,
        &markdown_config(theme),
        &typst_config(),
        Appearance::Light,
        None,
    )
    .expect("the file exists")
}

fn arrange(document: &mut dyn Document, canvas: Canvas) -> Vec<Sheet> {
    match document.arrange(canvas) {
        Ok(sheets) => sheets.to_vec(),
        Err(failure) => panic!("{}", failure.message),
    }
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mirudoc-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("the temp dir is writable");
    dir
}

fn render_markdown(name: &str, markdown: &str) -> Vec<Sheet> {
    let dir = scratch_dir(name);
    let path = dir.join("document.md");
    fs::write(&path, markdown).expect("the temp dir is writable");
    let mut document = open_markdown(&path, "github-light");
    let loaded = document.refresh();
    let sheets = loaded.map(|_| arrange(&mut document, canvas(800, 100)));
    fs::remove_dir_all(&dir).expect("the temp dir was just created");
    match sheets {
        Ok(sheets) => sheets,
        Err(failure) => panic!("{}", failure.message),
    }
}

fn long_markdown(last: &str) -> String {
    let paragraph = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod \
                     tempor incididunt ut labore et dolore magna aliqua. ";
    let mut markdown = String::from("# Long document\n\n");
    for index in 0..60 {
        markdown.push_str(&format!("{index}. {}\n\n", paragraph.repeat(3)));
    }
    markdown.push_str(last);
    markdown.push('\n');
    markdown
}

#[test]
fn markdown_document_splits_into_sheets_that_paint_at_their_size() {
    let mut document = open_markdown(&fixture("sample.md"), "github-light");
    assert!(arrange(&mut document, canvas(800, 100)).is_empty());
    document.refresh().expect("the fixture is readable");
    let sheets = arrange(&mut document, canvas(800, 100));
    assert!(sheets.len() > 1, "{} sheets", sheets.len());
    for (index, sheet) in sheets.iter().enumerate() {
        assert_eq!(sheet.size.width, 800);
        let image = document.paint(index);
        assert_eq!(
            (image.width(), image.height()),
            (sheet.size.width, sheet.size.height)
        );
    }
    assert_eq!(arrange(&mut document, canvas(800, 100)), sheets);
    let narrow = arrange(&mut document, canvas(320, 100));
    assert!(narrow.len() > sheets.len());
    assert!(narrow.iter().all(|sheet| sheet.size.width == 320));
    let watched = document.watched();
    assert!(watched.iter().any(|path| path.ends_with("sample.md")));
    assert!(watched.iter().any(|path| path.ends_with("pixel.png")));
    assert!(watched.iter().any(|path| path.ends_with("broken.png")));
}

#[test]
fn markdown_sheets_are_cut_from_one_page_without_gaps() {
    let mut document = open_markdown(&fixture("sample.md"), "github-light");
    document.refresh().expect("the fixture is readable");
    let sheets = arrange(&mut document, canvas(805, 100));
    let (last, full) = sheets.split_last().expect("there is at least one sheet");
    assert!(full.iter().all(|sheet| sheet.size.height == 40 * 16));
    assert!(last.size.height <= 40 * 16);
    assert!(sheets.iter().all(|sheet| sheet.size.width == 800));
}

#[test]
fn editing_the_end_keeps_the_first_sheet_fingerprint() {
    let dir = scratch_dir("edit");
    let path = dir.join("long.md");
    fs::write(&path, long_markdown("The original ending.")).expect("writable");
    let mut document = open_markdown(&path, "github-light");
    document.refresh().expect("the file is readable");
    let before = arrange(&mut document, canvas(800, 100));
    fs::write(&path, long_markdown("A different ending.")).expect("writable");
    document.refresh().expect("the file is readable");
    let after = arrange(&mut document, canvas(800, 100));
    fs::remove_dir_all(&dir).expect("the temp dir was just created");
    assert!(before.len() > 2);
    assert_eq!(before[0].fingerprint, after[0].fingerprint);
    assert_ne!(
        before.last().map(|sheet| sheet.fingerprint),
        after.last().map(|sheet| sheet.fingerprint)
    );
}

#[test]
fn a_failed_refresh_keeps_the_previous_content() {
    let dir = scratch_dir("vanish");
    let path = dir.join("gone.md");
    fs::write(&path, "# Title\n\nBody.\n").expect("writable");
    let mut document = open_markdown(&path, "github-light");
    document.refresh().expect("the file is readable");
    let sheets = arrange(&mut document, canvas(800, 100));
    fs::remove_dir_all(&dir).expect("the temp dir was just created");
    let failure = document.refresh().expect_err("the file is gone");
    assert!(failure.message.contains("gone.md"), "{}", failure.message);
    assert_eq!(arrange(&mut document, canvas(800, 100)), sheets);
}

#[test]
fn every_bundled_theme_compiles() {
    for theme in [
        "github-light",
        "github-dark",
        "catppuccin-latte",
        "catppuccin-mocha",
        "solarized-light",
        "solarized-dark",
        "nord",
        "gruvbox-dark",
    ] {
        let mut document = open_markdown(&fixture("sample.md"), theme);
        document.refresh().expect("the fixture is readable");
        assert!(
            !arrange(&mut document, canvas(800, 100)).is_empty(),
            "{theme}"
        );
    }
}

#[test]
fn an_unknown_theme_lists_the_available_names() {
    let error = MarkdownDocument::open(
        &fixture("sample.md"),
        &markdown_config("no-such-theme"),
        &typst_config(),
        Appearance::Dark,
        None,
    )
    .err()
    .expect("the theme does not exist");
    let message = error.to_string();
    assert!(message.contains("no-such-theme"), "{message}");
    assert!(message.contains("github-dark"), "{message}");
}

#[test]
fn typst_syntax_characters_compile_as_text() {
    let markdown = "# #heading $math$ *star*\n\n\
                    Hash # at sign @ref <label> dollar $ under_score_ back`tick`\n\
                    slash / // /* comment */ backslash \\ \\\\ quote \" ' tilde ~ caret ^\n\
                    brackets [ ] ( ) { } = equals == arrow -> => - minus + plus\n\
                    #let x = 1; #set text(red) #import \"x.typ\" #{ panic() } #[ ]\n\n\
                    ```\n#panic() \"unterminated\n```\n\n\
                    | `#a` | $b$ | \\| |\n| --- | --- | --- |\n| ] | [ | ); |\n\n\
                    - #item [\n- ] item\n\n\
                    1. one #\n\n\
                    > quote ]; #panic()\n\n\
                    [link ]; #x](https://example.com/\"]);) [empty]() <https://e.com/#\"]>\n\n\
                    ![alt ]; #x](missing\"]).png)\n";
    assert!(!render_markdown("syntax", markdown).is_empty());
}

#[test]
fn pseudo_random_symbols_compile() {
    let alphabet: Vec<char> = "#$*_`~[](){}<>!|\\/\"'=+-^@:;.,%&?\n \t\r\u{0}\u{7}aZ9あ"
        .chars()
        .collect();
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut markdown = String::new();
    for _ in 0..4000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let index = usize::try_from(state % alphabet.len() as u64).expect("the index fits");
        markdown.push(alphabet[index]);
    }
    assert!(!render_markdown("random", &markdown).is_empty());
}

#[test]
fn the_repository_readme_compiles() {
    let readme = Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let mut document = open_markdown(&readme, "github-dark");
    document.refresh().expect("the README is readable");
    assert!(!arrange(&mut document, canvas(800, 100)).is_empty());
    assert!(
        document
            .watched()
            .iter()
            .any(|path| path.ends_with("assets/logo.png"))
    );
}

#[test]
fn math_compiles_including_unconvertible_formulas() {
    let mut document = open_markdown(&fixture("math.md"), "github-light");
    document.refresh().expect("the fixture is readable");
    assert!(!arrange(&mut document, canvas(800, 100)).is_empty());
}

#[test]
fn extensible_arrows_compile_without_packages() {
    let assets = [
        include_str!("../assets/markdown/prelude.typ"),
        include_str!("../assets/markdown/template.typ"),
    ];
    assert!(assets.iter().all(|asset| !asset.contains("#import \"@")));
    assert!(!render_markdown("arrow", "$$A \\xrightarrow{f} B$$\n").is_empty());
}

#[test]
fn broken_and_missing_images_compile() {
    let markdown = format!(
        "![broken]({}) ![missing](no-such-image.png) <img src=\"{}\">\n",
        fixture("broken.png").display(),
        fixture("also-missing.png").display(),
    );
    assert!(!render_markdown("images", &markdown).is_empty());
}

fn ink_bands(document: &dyn Document, sheets: &[Sheet]) -> Vec<SheetPoint> {
    let rows: Vec<(usize, u32, bool)> = sheets
        .iter()
        .enumerate()
        .flat_map(|(index, _)| {
            let image = document.paint(index);
            let background = *image.get_pixel(0, 0);
            (0..image.height())
                .map(|y| {
                    let inked = (0..image.width()).any(|x| *image.get_pixel(x, y) != background);
                    (index, y, inked)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut bands = Vec::new();
    let mut start = None;
    for (position, &(_, _, inked)) in rows.iter().enumerate() {
        match (inked, start) {
            (true, None) => start = Some(position),
            (false, Some(first)) => {
                bands.push((first + position - 1) / 2);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(first) = start {
        bands.push((first + rows.len() - 1) / 2);
    }
    bands
        .into_iter()
        .map(|middle| {
            let (sheet, y, _) = rows[middle];
            SheetPoint {
                sheet,
                fraction: (f64::from(y) + 0.5) / f64::from(sheets[sheet].size.height),
            }
        })
        .collect()
}

fn copy_document() -> (String, Vec<Option<String>>) {
    let mut markdown = String::from(
        "### Third level heading\n\n\
         A single line paragraph.\n\n\
         ```text\ncode line one\ncode line two\n```\n\n\
         | left | right |\n|------|-------|\n| 1    | 2     |\n\n\
         > A quoted line.\n\n\
         - parent item\n  - child one\n  - child two\n- sibling item\n\n\
         $$x^2 + y^2 = z^2$$\n\n\
         ![pixel](pixel.png)\n\n\
         Paragraph with a note.[^n]\n\n",
    );
    let mut expected: Vec<Option<String>> = [
        "### Third level heading",
        "A single line paragraph.",
        "```text\ncode line one\ncode line two\n```",
        "| left | right |\n|------|-------|\n| 1    | 2     |",
        "> A quoted line.",
        "- parent item\n  - child one\n  - child two",
        "- child one",
        "- child two",
        "- sibling item",
        "$$x^2 + y^2 = z^2$$",
        "![pixel](pixel.png)",
        "Paragraph with a note.[^n]",
    ]
    .into_iter()
    .map(|unit| Some(unit.to_owned()))
    .collect();
    for index in 0..40 {
        let paragraph = format!("Paragraph number {index}.");
        markdown.push_str(&format!("{paragraph}\n\n"));
        expected.push(Some(paragraph));
    }
    markdown.push_str("[^n]: The footnote text.\n");
    expected.extend([None, None]);
    (markdown, expected)
}

#[test]
fn clicking_a_unit_excerpts_its_markdown_source() {
    let dir = scratch_dir("excerpt");
    let path = dir.join("document.md");
    let (markdown, expected) = copy_document();
    fs::write(&path, &markdown).expect("the temp dir is writable");
    fs::copy(fixture("pixel.png"), dir.join("pixel.png")).expect("the fixture exists");
    let mut document = open_markdown(&path, "github-light");
    document.refresh().expect("the file is readable");
    for width in [800, 560] {
        let sheets = arrange(&mut document, canvas(width, 100));
        assert!(sheets.len() >= 2, "{} sheets", sheets.len());
        let points = ink_bands(&document, &sheets);
        let excerpts: Vec<Option<String>> = points
            .iter()
            .map(|&point| document.excerpt(point))
            .collect();
        assert_eq!(excerpts, expected, "width {width}: {points:?}");
        assert!(points.iter().any(|point| point.sheet > 0));
        let top = SheetPoint {
            sheet: 0,
            fraction: 0.0,
        };
        assert_eq!(document.excerpt(top), None);
        let outside = [
            SheetPoint {
                sheet: 0,
                fraction: 1.0,
            },
            SheetPoint {
                sheet: 0,
                fraction: -0.1,
            },
            SheetPoint {
                sheet: sheets.len(),
                fraction: 0.5,
            },
        ];
        for point in outside {
            assert_eq!(document.excerpt(point), None, "{point:?}");
        }
    }
    fs::remove_dir_all(&dir).expect("the temp dir was just created");
}

#[test]
fn typst_and_pdf_documents_have_no_source_to_excerpt() {
    let point = SheetPoint {
        sheet: 0,
        fraction: 0.5,
    };
    let mut typst =
        TypstDocument::open(&fixture("hello.typ"), &typst_config()).expect("the fixture exists");
    typst.refresh().expect("the fixture is valid");
    arrange(&mut typst, canvas(800, 100));
    assert_eq!(typst.excerpt(point), None);
    let mut pdf = PdfDocument::open(&fixture("hello.pdf"), &PdfConfig::default())
        .expect("the fixture exists");
    pdf.refresh().expect("the fixture is valid");
    arrange(&mut pdf, canvas(800, 100));
    assert_eq!(pdf.excerpt(point), None);
}

#[test]
fn reopening_a_pdf_keeps_its_fingerprints_unless_the_background_changes() {
    let open = |background: Rgb| {
        let config = PdfConfig {
            background,
            ..PdfConfig::default()
        };
        let mut document =
            PdfDocument::open(&fixture("hello.pdf"), &config).expect("the fixture exists");
        document.refresh().expect("the fixture is valid");
        arrange(&mut document, canvas(800, 100))
    };
    let white = open(Rgb([0xff, 0xff, 0xff]));
    assert_eq!(open(Rgb([0xff, 0xff, 0xff])), white);
    let black = open(Rgb([0, 0, 0]));
    assert_eq!(black.len(), white.len());
    for (black, white) in black.iter().zip(&white) {
        assert_eq!(black.size, white.size);
        assert_ne!(black.fingerprint, white.fingerprint);
    }
}

#[test]
fn custom_palettes_and_templates_reload_on_refresh() {
    let directory = scratch_dir("config-directory");
    let themes = directory.join("themes");
    fs::create_dir_all(&themes).expect("the temp dir is writable");
    let palette = themes.join("mine.toml");
    let light = include_str!("../assets/themes/github-light.toml");
    fs::write(&palette, light).expect("writable");
    let dir = scratch_dir("custom-palette");
    let path = dir.join("document.md");
    fs::write(&path, "# Title\n\nSome text.\n").expect("writable");
    let template = dir.join("template.typ");
    fs::write(&template, include_str!("../assets/markdown/template.typ")).expect("writable");
    let config = MarkdownConfig {
        theme: "mine".to_owned(),
        template: Some(template.clone()),
        ..MarkdownConfig::default()
    };
    let mut document = MarkdownDocument::open(
        &path,
        &config,
        &typst_config(),
        Appearance::Light,
        Some(&directory),
    )
    .expect("the file exists");
    document.refresh().expect("the palette is valid");
    let before = arrange(&mut document, canvas(800, 100));
    let watched = document.watched();
    assert!(watched.contains(&palette), "{watched:?}");
    assert!(watched.contains(&template), "{watched:?}");

    let dark = include_str!("../assets/themes/github-dark.toml");
    fs::write(&palette, dark).expect("writable");
    document.refresh().expect("the palette is valid");
    let after = arrange(&mut document, canvas(800, 100));
    assert_eq!(after.len(), before.len());
    assert_ne!(after[0].fingerprint, before[0].fingerprint);

    fs::write(&palette, "background = 1\n").expect("writable");
    let failure = document.refresh().expect_err("the palette is broken");
    assert!(failure.message.contains("mine.toml"), "{}", failure.message);
    assert_eq!(arrange(&mut document, canvas(800, 100)), after);
    fs::remove_dir_all(&dir).expect("the temp dir was just created");
    fs::remove_dir_all(&directory).expect("the temp dir was just created");
}

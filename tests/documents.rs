use std::fs;
use std::path::{Path, PathBuf};

use mirudoc::config::{PdfConfig, TypstConfig};
use mirudoc::document::pdf::PdfDocument;
use mirudoc::document::typst::TypstDocument;
use mirudoc::document::{Canvas, CellSize, Document, Sheet, Zoom};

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

    let sheets: Vec<Sheet> = document.arrange(canvas(800, 100)).to_vec();
    assert_eq!(sheets.len(), 2);
    for (index, sheet) in sheets.iter().enumerate() {
        assert_eq!(sheet.size.width, 800);
        let image = document.paint(index);
        assert_eq!(
            (image.width(), image.height()),
            (sheet.size.width, sheet.size.height)
        );
    }

    let again = document.arrange(canvas(800, 100)).to_vec();
    assert_eq!(again, sheets);
    let zoomed = document.arrange(canvas(800, 50)).to_vec();
    for (zoomed, sheet) in zoomed.iter().zip(&sheets) {
        assert_ne!(zoomed.fingerprint, sheet.fingerprint);
    }
}

#[test]
fn typst_document_produces_one_sheet_per_page() {
    let mut document =
        TypstDocument::open(&fixture("hello.typ"), &typst_config()).expect("the fixture exists");
    assert!(document.arrange(canvas(800, 100)).is_empty());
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
    assert!(document.arrange(canvas(800, 100)).is_empty());
    check_two_sheets(&mut document);
    assert_eq!(document.watched(), [fixture("hello.pdf")]);
}

#[test]
fn opening_a_missing_file_fails() {
    assert!(TypstDocument::open(Path::new("no-such-file.typ"), &typst_config()).is_err());
    assert!(PdfDocument::open(Path::new("no-such-file.pdf"), &PdfConfig::default()).is_err());
}

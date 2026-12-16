use fyndyr::app::model::*;
use fyndyr::file_systems::kind::Kind;
use fyndyr::message_handlers::cache::cache_loaded;
use fyndyr::services::persistence::cache::load::CacheLoad;
use fyndyr::ui::icons::Icon;
use fyndyr::ui::path::icon::text_page::is_plain_text;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Once;

fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

/// Delivers the start of a file, judged as the loader judges it.
fn arrives(model: &mut Fyndyr, path: &str, text: &str) {
    arrives_as(model, path, text, is_plain_text(text.as_bytes(), true));
}

fn arrives_as(model: &mut Fyndyr, path: &str, text: &str, plain_text: bool) {
    let _ = cache_loaded(
        CacheLoad::Text {
            path: PathBuf::from(path),
            text: text.into(),
            plain_text,
        },
        model,
    );
}

#[test]
fn a_page_shows_the_start_of_a_text_file() {
    let mut model = model();
    arrives(&mut model, "/notes/a.txt", "one\ttwo\nthree\n");
    assert_eq!(
        model.page_texts[&PathBuf::from("/notes/a.txt")],
        "one two\nthree"
    );

    assert_eq!(
        model.text_cache[&PathBuf::from("/notes/a.txt")],
        "one\ttwo\nthree\n"
    );
}

#[test]
fn empty_text_files_keep_a_plain_page_and_binary_files_keep_their_icon() {
    let mut model = model();
    arrives(&mut model, "/notes/empty.txt", "");
    arrives(&mut model, "/notes/blob.txt", "PK\u{3}\u{4}\0\0\0");
    assert!(model.page_texts.is_empty());
    assert!(model.text_pages.contains(Path::new("/notes/empty.txt")));
    assert!(!model.text_pages.contains(Path::new("/notes/blob.txt")));
    assert_eq!(model.text_cache.len(), 2);
}

#[test]
fn a_file_that_stops_being_text_loses_its_lines() {
    let mut model = model();
    arrives(&mut model, "/notes/a.txt", "words");
    arrives(&mut model, "/notes/a.txt", "\0\0\0");
    assert!(model.page_texts.is_empty());
}

#[test]
fn every_text_file_gets_a_page_of_text() {
    let mut model = model();
    arrives(&mut model, "/notes/a.txt", "hello");
    arrives(&mut model, "/notes/A.TXT", "HELLO");
    arrives(&mut model, "/code/main.rs", "fn main() {}");
    arrives(&mut model, "/cfg/a.toml", "[package]");
    arrives(&mut model, "/doc/README.md", "# Hi");
    arrives(&mut model, "/notes/README", "no extension");
    for path in [
        "/notes/a.txt",
        "/notes/A.TXT",
        "/code/main.rs",
        "/cfg/a.toml",
        "/doc/README.md",
        "/notes/README",
    ] {
        assert!(model.text_pages.contains(Path::new(path)), "{path}");
        assert!(model.page_texts.contains_key(Path::new(path)), "{path}");
    }

    assert_eq!(model.text_cache.len(), 6);
}

#[test]
fn a_file_that_is_not_text_gets_no_page() {
    let mut model = model();
    arrives_as(&mut model, "/code/main.rs", "\0\0", false);
    arrives_as(&mut model, "/notes/a.txt", "\0\0", false);
    assert!(model.text_pages.is_empty());
    assert!(model.page_texts.is_empty());
}

#[test]
fn file_kinds_keep_their_own_icons() {
    assert_eq!(Kind::Text.icon(), Icon::Text);
    assert_eq!(Kind::Source.icon(), Icon::Source);
    assert_eq!(Kind::Config.icon(), Icon::Config);

    assert_eq!(Kind::Markup.icon(), Icon::Source);
    assert_eq!(Kind::from_extension(Path::new("a.txt")).icon(), Icon::Text);
    assert_eq!(Kind::from_extension(Path::new("a.TXT")).icon(), Icon::Text);
    assert_eq!(
        Kind::from_extension(Path::new("main.rs")).icon(),
        Icon::Source
    );
    assert_eq!(
        Kind::from_extension(Path::new("a.toml")).icon(),
        Icon::Config
    );
    assert_eq!(
        Kind::from_extension(Path::new("README.md")).icon(),
        Icon::Source
    );
    assert_eq!(Kind::from_extension(Path::new("README")).icon(), Icon::File);
}

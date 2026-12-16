use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use std::io;
use std::path::Path;

/// Finds files containing literal text, ignoring case.
pub struct ContentMatcher {
    matcher: RegexMatcher,
}

impl ContentMatcher {
    pub fn new(text: &str) -> Result<Self, String> {
        let matcher = RegexMatcherBuilder::new()
            .case_insensitive(true)
            .fixed_strings(true)
            .build(text)
            .map_err(|e| e.to_string())?;
        Ok(Self { matcher })
    }

    /// One searcher per thread, reused across files.
    pub fn searcher() -> Searcher {
        SearcherBuilder::new()
            .binary_detection(BinaryDetection::quit(b'\x00'))
            .line_number(false)
            .build()
    }

    /// Returns whether the file contains the text. Binary and unreadable files never match.
    pub fn file_matches(&self, searcher: &mut Searcher, path: &Path) -> bool {
        let mut sink = FirstMatch::default();
        match searcher.search_path(&self.matcher, path, &mut sink) {
            Ok(()) => sink.matched && !sink.binary,
            Err(_) => false,
        }
    }
}

/// Stops at the first match, or as soon as the file looks binary.
#[derive(Default)]
struct FirstMatch {
    matched: bool,
    binary: bool,
}

impl Sink for FirstMatch {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, _mat: &SinkMatch<'_>) -> Result<bool, io::Error> {
        self.matched = true;
        Ok(false)
    }

    fn binary_data(
        &mut self,
        _searcher: &Searcher,
        _binary_byte_offset: u64,
    ) -> Result<bool, io::Error> {
        self.binary = true;
        Ok(false)
    }
}

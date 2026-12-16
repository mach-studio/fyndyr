use crate::ui::path::icon::thumbnail::Thumbnail;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum CacheLoad {
    Image {
        path: PathBuf,
        handle: Thumbnail,
    },
    /// `plain_text`: the start read is ASCII or UTF-8 text.
    Text {
        path: PathBuf,
        text: String,
        plain_text: bool,
    },
}

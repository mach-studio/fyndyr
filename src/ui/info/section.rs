use std::fmt::{Display, Formatter, Result};

/// Sections of the Get Info overlay.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum InfoSection {
    #[default]
    General,
    More,
    Preview,
    Sharing,
}

impl Display for InfoSection {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{:?}", self)
    }
}

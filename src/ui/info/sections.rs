use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct InfoSections {
    expanded: HashSet<InfoSection>,
}

impl InfoSections {
    pub fn expand(&mut self, section: InfoSection) {
        self.expanded.insert(section);
    }
    pub fn collapse(&mut self, section: InfoSection) {
        self.expanded.remove(&section);
    }

    /// Returns whether the section starts expanded.
    pub fn expand_supported(&mut self, overlay: &InfoOverlay) {
        self.set_expanded(
            [
                InfoSection::General,
                InfoSection::Preview,
                InfoSection::Sharing,
            ]
            .into_iter()
            .filter(|section| overlay.supports_section(*section)),
        );
    }

    pub fn is_expanded(&self, section: InfoSection) -> bool {
        self.expanded.contains(&section)
    }
    pub fn set_expanded(&mut self, sections: impl IntoIterator<Item = InfoSection>) {
        self.expanded = sections.into_iter().collect();
    }
}

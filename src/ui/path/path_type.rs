#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PathType {
    #[default]
    List,
    Icon,
    Column,
}

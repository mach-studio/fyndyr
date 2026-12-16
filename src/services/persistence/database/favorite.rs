/// A favorite as stored in fyndyr.db: its label, folder and sidebar position (0 is the top).
/// Favorites are local folders, so `host` is empty for now.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Favorite {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub position: i32,
    pub host: Option<String>,
}

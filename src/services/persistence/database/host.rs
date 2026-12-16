/// A remote host as stored in fyndyr.db: its label, address, position under Remote Hosts (0 is the top)
/// and last user name. Passwords are never stored.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Host {
    pub id: i64,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub position: i32,
    pub last_username: Option<String>,
}

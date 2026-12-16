use crate::hosts::host::Host;
use crate::hosts::remote_session::RemoteSession;
use std::fmt::Debug;

#[derive(Clone, Debug)]
pub enum HostConnection {
    Connected { host: Host, session: RemoteSession },
    Connecting { host: Host },
    Disconnected { host: Host },
}

impl HostConnection {
    pub fn host(&self) -> &Host {
        match self {
            HostConnection::Connected { host, .. } | HostConnection::Connecting { host } => host,
            HostConnection::Disconnected { host } => host,
        }
    }

    pub fn host_mut(&mut self) -> &mut Host {
        match self {
            HostConnection::Connected { host, .. } | HostConnection::Connecting { host } => host,
            HostConnection::Disconnected { host } => host,
        }
    }
}

impl Default for HostConnection {
    fn default() -> Self {
        HostConnection::Disconnected {
            host: Host::default(),
        }
    }
}

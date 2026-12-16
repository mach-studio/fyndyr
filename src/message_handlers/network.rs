use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::hosts::discovery::{best_ip_v4_address, is_listed_mdns_name};
use crate::hosts::network_device::NetworkDevice;
use crate::services::sort::apply::sort_network_devices;
use crate::ui::network::sort_column::DevicesSortColumn;
use crate::ui::sidebar::selection::SidebarSelection;
use futures::channel::mpsc;
use futures::{SinkExt, StreamExt};
use iced::Task;
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::time::{Duration, Instant};

pub fn refresh_network(model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("refreshing network: {:?}", model.devices);

    model.selected_sidebar = SidebarSelection::Network;
    model.host_ip = "127.0.0.1".to_string();
    model.clear_info_overlays();
    model.search.close();
    model.stop_folder_loads();
    model.devices.clear();

    Task::perform(async {}, |_| Message::NetworkDiscovery)
}

pub fn network_discovery(model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("network discovery...");

    let generation = model.network_scan.advance();
    model.is_refreshing_network = true;
    model.devices.clear();

    let (tx, rx) = mpsc::channel(64);

    std::thread::spawn(move || discover_all(tx));

    Task::stream(rx.map(move |device| Message::NetworkDeviceFound { generation, device }))
        .chain(Task::done(Message::NetworkDiscoveryComplete { generation }))
}

pub fn network_device_found(
    generation: u64,
    device: NetworkDevice,
    model: &mut Fyndyr,
) -> Task<Message> {
    if !model.network_scan.is_current(generation) {
        tracing::trace!("ignoring {:?} from an earlier scan", device.name);
    } else if device.ip == "127.0.0.1" || device.ip == "localhost" {
        tracing::trace!("skipping {:?}", device.fullname);
    } else {
        model.devices.push(device);
    }

    Task::none()
}

pub fn network_discovery_complete(generation: u64, model: &mut Fyndyr) -> Task<Message> {
    if !model.network_scan.is_current(generation) {
        return Task::none();
    }
    model.is_refreshing_network = false;

    sort_network_devices(&mut model.devices, &model.sort_device_state);

    Task::none()
}

pub fn start_network_column_resize(column: DevicesSortColumn, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("resizing network column {}", column);

    let cursor_x = model.cursor_position.x;
    model.network_column_widths.start_resize(column, cursor_x);

    Task::none()
}

fn discover_all(mut tx: mpsc::Sender<NetworkDevice>) {
    tracing::trace!("scanning ARP for network devices...");
    // ARP: devices recently active on the network
    for device in arp_scan() {
        if !send(&mut tx, device) {
            return;
        }
    }

    // mDNS: adds names, services and models to ARP results
    mdns_scan(tx);
}

/// Sends a device to the window, waiting while the channel is full.
/// Returns false once the window has stopped listening (a newer scan, or the app closing).
fn send(tx: &mut mpsc::Sender<NetworkDevice>, device: NetworkDevice) -> bool {
    futures::executor::block_on(tx.send(device)).is_ok()
}

/// Reads the kernel's ARP table from /proc/net/arp (Linux).
#[cfg(target_os = "linux")]
fn arp_scan() -> Vec<NetworkDevice> {
    use crate::hosts::discovery::{parse_proc_net_arp, PROC_NET_ARP};

    match std::fs::read_to_string(PROC_NET_ARP) {
        Ok(text) => parse_proc_net_arp(&text),
        Err(e) => {
            tracing::warn!("[arp] couldn't read {PROC_NET_ARP}: {e}");
            Vec::new()
        }
    }
}

/// Reads `arp -a` (macOS and the BSDs).
#[cfg(not(target_os = "linux"))]
fn arp_scan() -> Vec<NetworkDevice> {
    use crate::hosts::discovery::parse_arp_line;

    let output = match std::process::Command::new("arp").arg("-a").output() {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("[arp] failed to run arp: {e}");
            return Vec::new();
        }
    };

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(parse_arp_line)
        .collect()
}

/// Maximum number of mDNS service types browsed.
const MAX_SERVICE_TYPES: usize = 128;

fn mdns_scan(mut tx: mpsc::Sender<NetworkDevice>) {
    let mut service_types: Vec<String> = [
        "_smb._tcp.local.",
        "_afpovertcp._tcp.local.",
        "_http._tcp.local.",
        "_https._tcp.local.",
        "_printer._tcp.local.",
        "_ipp._tcp.local.",
        "_ipps._tcp.local.",
        "_pdl-datastream._tcp.local.",
        "_scanner._tcp.local.",
        "_uscan._tcp.local.",
        "_ssh._tcp.local.",
        "_ftp._tcp.local.",
        "_nfs._tcp.local.",
        "_airplay._tcp.local.",
        "_raop._tcp.local.",
        "_googlecast._tcp.local.",
        "_spotify-connect._tcp.local.",
        "_hap._tcp.local.",
        "_homekit._tcp.local.",
        "_matter._tcp.local.",
        "_companion-link._tcp.local.",
        "_apple-mobdev2._tcp.local.",
        "_device-info._tcp.local.",
        "_sleep-proxy._udp.local.",
    ]
    .map(String::from)
    .to_vec();

    let mdns = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("[mdns] daemon error: {:#?}", e);
            return;
        }
    };

    // Discovers service types via the DNS-SD meta-query "_services._dns-sd._udp.local." for 1 s
    if let Ok(meta_rx) = mdns.browse("_services._dns-sd._udp.local.") {
        let meta_deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < meta_deadline {
            if let Ok(ServiceEvent::ServiceFound(svc_type, _fullname)) =
                meta_rx.recv_timeout(Duration::from_millis(50))
            {
                // Keeps each distinct service type once, up to the limit
                let svc_type = svc_type.trim();
                if service_types.len() < MAX_SERVICE_TYPES
                    && !service_types.iter().any(|known| known == svc_type)
                {
                    service_types.push(svc_type.to_string());
                }
            }
        }
        mdns.stop_browse("_services._dns-sd._udp.local.").ok();
    }

    // Browses all service types at once
    let receivers: Vec<_> = service_types
        .iter()
        .filter_map(|svc| match mdns.browse(svc) {
            Ok(r) => Some((svc.as_str(), r)),
            Err(e) => {
                tracing::error!("[mdns] browse error for {:?}: {:#?}", svc, e);
                None
            }
        })
        .collect();

    let deadline = Instant::now() + Duration::from_secs(5);

    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let mut got_any = false;

        for (_svc, receiver) in &receivers {
            while let Ok(event) = receiver.recv_timeout(Duration::from_millis(50)) {
                if let ServiceEvent::ServiceResolved(info) = event {
                    got_any = true;

                    let name = info.host.clone();

                    if !is_listed_mdns_name(&name) {
                        continue;
                    }
                    let ip = best_ip_v4_address(&info.get_addresses_v4())
                        .map_or_else(|| "127.0.0.1".to_string(), |ip| ip.to_string());
                    let port = info.get_port();

                    let entry = NetworkDevice {
                        name,
                        ip,
                        port,
                        fullname: Some(info.fullname),
                        service: Some(info.ty_domain),
                    };

                    if !send(&mut tx, entry) {
                        for (svc, _) in &receivers {
                            mdns.stop_browse(svc).ok();
                        }
                        return;
                    }
                }
            }
        }

        if remaining < Duration::from_millis(100)
            || (!got_any && remaining < Duration::from_secs(2))
        {
            break;
        }
    }

    for (svc, _) in &receivers {
        mdns.stop_browse(svc).ok();
    }
}

pub fn network_entered(model: &mut Fyndyr) -> Task<Message> {
    model.network_hover = true;
    Task::none()
}

pub fn network_exit(model: &mut Fyndyr) -> Task<Message> {
    model.network_hover = false;
    Task::none()
}

pub fn sort_devices(column: DevicesSortColumn, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("sorting devices by: {:?}", column);

    model.sort_device_state.toggle(column);

    sort_network_devices(&mut model.devices, &model.sort_device_state);

    Task::none()
}

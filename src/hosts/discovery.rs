//! Parses what network discovery reads: the system ARP table and the addresses mDNS announces.
//! Kept apart from the scan so it can be tested.
use crate::hosts::network_device::NetworkDevice;
use std::net::Ipv4Addr;

/// Reads Linux's ARP table, `/proc/net/arp`, directly, without `arp` (not installed by default on Arch).
pub const PROC_NET_ARP: &str = "/proc/net/arp";

/// Parses the devices in `/proc/net/arp`'s text:
///
/// ```text
/// IP address       HW type     Flags       HW address            Mask     Device
/// 192.168.1.42     0x1         0x2         a4:c3:f0:11:22:33     *        wlan0
/// ```
///
/// Entries still being resolved (flags 0x0, or no hardware address) are left out.
/// The table holds no names, so a device is named by its address.
pub fn parse_proc_net_arp(text: &str) -> Vec<NetworkDevice> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [ip, _hw_type, flags, mac, ..] = fields.as_slice() else {
                return None;
            };
            let addr: Ipv4Addr = ip.parse().ok()?;
            // ATF_COM (0x2): the entry is complete
            let flags = u32::from_str_radix(flags.trim_start_matches("0x"), 16).ok()?;
            if flags & 0x2 == 0 || *mac == "00:00:00:00:00:00" {
                return None;
            }
            usable_address(addr).then(|| NetworkDevice {
                name: addr.to_string(),
                ip: addr.to_string(),
                ..Default::default()
            })
        })
        .collect()
}

/// Parses one line of BSD/macOS `arp -a` (also net-tools' format on Linux):
///
/// ```text
/// ? (192.168.1.42) at a4:c3:f0:xx:xx:xx on en0 ifscope [ethernet]
/// mac-studio.local (192.168.1.151) at 00:00:00:xx:xx:xx on en0 ifscope [ethernet]
/// ? (192.168.1.9) at (incomplete) on en0 ifscope [ethernet]
/// ? (192.168.1.7) at <incomplete> on wlan0
/// ```
///
/// Entries still being resolved are left out. A device without a name ("?") is named by its address.
pub fn parse_arp_line(line: &str) -> Option<NetworkDevice> {
    let ip = line.split('(').nth(1)?.split(')').next()?;
    let addr: Ipv4Addr = ip.trim().parse().ok()?;
    if !usable_address(addr) {
        return None;
    }

    let mac_field = line.split(" at ").nth(1)?.split_whitespace().next()?;
    if mac_field.contains("incomplete") {
        return None;
    }

    let raw_name = line.split_whitespace().next()?;
    let name = if raw_name.is_empty() || raw_name == "?" {
        addr.to_string()
    } else {
        raw_name.to_string()
    };

    Some(NetworkDevice {
        name,
        ip: addr.to_string(),
        ..Default::default()
    })
}

/// Returns whether an address can't reach a device: broadcast, multicast or 0.0.0.0.
fn usable_address(addr: Ipv4Addr) -> bool {
    !(addr.is_broadcast() || addr.is_multicast() || addr.is_unspecified())
}

/// Picks the address to reach a device announcing several: private LAN first, then any other,
/// then link-local, then loopback. Ties go to the lowest numerically.
pub fn best_ip_v4_address<'a>(addrs: impl IntoIterator<Item = &'a Ipv4Addr>) -> Option<Ipv4Addr> {
    addrs
        .into_iter()
        .copied()
        .filter(|addr| usable_address(*addr))
        .min_by_key(|addr| (address_rank(*addr), u32::from(*addr)))
}

fn address_rank(addr: Ipv4Addr) -> u8 {
    if addr.is_private() {
        0
    } else if addr.is_link_local() {
        2
    } else if addr.is_loopback() {
        3
    } else {
        1
    }
}

/// Returns whether an mDNS host name is worth listing (not a placeholder).
pub fn is_listed_mdns_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('?') && !name.contains("Unknown")
}

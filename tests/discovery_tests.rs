//! Network discovery parsing: /proc/net/arp on Linux, `arp -a` elsewhere, and the address picked for an mDNS device.
use fyndyr::hosts::discovery::*;
use std::net::Ipv4Addr;

const PROC_ARP: &str = "\
IP address       HW type     Flags       HW address            Mask     Device
192.168.1.42     0x1         0x2         a4:c3:f0:11:22:33     *        wlan0
192.168.1.9      0x1         0x0         00:00:00:00:00:00     *        wlan0
10.0.0.7         0x1         0x6         de:ad:be:ef:00:01     *        eth0
255.255.255.255  0x1         0x2         ff:ff:ff:ff:ff:ff     *        eth0
garbage line
";

#[test]
fn test_proc_net_arp_lists_complete_entries() {
    let devices = parse_proc_net_arp(PROC_ARP);
    let ips: Vec<&str> = devices.iter().map(|d| d.ip.as_str()).collect();
    assert_eq!(ips, vec!["192.168.1.42", "10.0.0.7"]);
    assert_eq!(devices[0].name, "192.168.1.42");
}

#[test]
fn test_proc_net_arp_with_only_a_header_is_empty() {
    assert!(parse_proc_net_arp(PROC_ARP.lines().next().unwrap()).is_empty());
    assert!(parse_proc_net_arp("").is_empty());
}

#[test]
fn test_arp_lines_from_macos() {
    let named = parse_arp_line(
        "mac-studio.local (192.168.1.151) at 0:0:0:aa:bb:cc on en0 ifscope [ethernet]",
    )
    .unwrap();
    assert_eq!(named.name, "mac-studio.local");
    assert_eq!(named.ip, "192.168.1.151");

    let unnamed =
        parse_arp_line("? (192.168.1.42) at a4:c3:f0:1:2:3 on en0 ifscope [ethernet]").unwrap();
    assert_eq!(unnamed.name, "192.168.1.42");
}

#[test]
fn test_incomplete_arp_entries_are_skipped() {
    assert!(parse_arp_line("? (192.168.1.9) at (incomplete) on en0 ifscope [ethernet]").is_none());
    assert!(parse_arp_line("? (192.168.1.7) at <incomplete> on wlan0").is_none());
    assert!(
        parse_arp_line("? (224.0.0.251) at 1:0:5e:0:0:fb on en0 ifscope permanent [ethernet]")
            .is_none()
    );
    assert!(parse_arp_line("not an arp line").is_none());
}

fn ip(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

#[test]
fn test_the_best_address_is_private_then_lowest_by_number() {
    let addrs = [ip("192.168.1.10"), ip("192.168.1.9"), ip("169.254.3.4")];
    assert_eq!(best_ip_v4_address(&addrs), Some(ip("192.168.1.9")));
}

#[test]
fn test_link_local_and_loopback_come_last() {
    let addrs = [ip("169.254.3.4"), ip("127.0.0.1"), ip("100.64.0.5")];
    assert_eq!(best_ip_v4_address(&addrs), Some(ip("100.64.0.5")));
    assert_eq!(
        best_ip_v4_address(&[ip("127.0.0.1"), ip("169.254.3.4")]),
        Some(ip("169.254.3.4"))
    );
    assert_eq!(best_ip_v4_address(&[]), None);
}

#[test]
fn test_placeholder_mdns_names_are_not_listed() {
    assert!(is_listed_mdns_name("printer.local."));
    assert!(!is_listed_mdns_name(""));
    assert!(!is_listed_mdns_name("?.local."));
    assert!(!is_listed_mdns_name("Unknown.local."));
}

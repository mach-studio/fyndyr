use fyndyr::hosts::host_info::parse_remote_info;

const NOW: u64 = 1_800_000_000;

#[test]
fn linux_output_gives_every_field() {
    let output = "arch=x86_64\nkernel=Linux 6.12.1-arch1-1\nos=Arch Linux\ncores=16\nmem_total_kb=32768000\nmem_available_kb=16384000\nuptime=90061.42\n";
    let info = parse_remote_info(output, NOW);
    assert_eq!(info["architecture"], "x86_64");
    assert_eq!(info["kernel"], "Linux 6.12.1-arch1-1");
    assert_eq!(info["os"], "Arch Linux");
    assert_eq!(info["cores"], "16");
    assert_eq!(info["total_memory"], "33.55 GB");
    assert_eq!(info["used_memory"], "16.78 GB");
    assert_eq!(info["uptime"], "1d 01:01:01");
    assert!(info.contains_key("boot_time"));
}

#[test]
fn macos_output_has_no_used_memory_and_takes_uptime_from_boot_time() {
    let output = "arch=arm64\nkernel=Darwin 27.2.0\nos=macOS 27.2.1\ncores=10\nmem_total=68719476736\nboot={ sec = 1799913939, usec = 123 } Thu Dec  2 12:50:39 2026\n";
    let info = parse_remote_info(output, 1799913939 + 3661);
    assert_eq!(info["os"], "macOS 27.2.1");
    assert_eq!(info["total_memory"], "68.72 GB");
    assert!(!info.contains_key("used_memory"));
    assert_eq!(info["uptime"], "01:01:01");
}

#[test]
fn missing_or_garbled_values_are_left_out() {
    let info = parse_remote_info("arch=\ncores=many\nos=\nnoise\nuptime=abc\n", NOW);
    assert!(info.is_empty(), "{info:?}");
    assert!(parse_remote_info("", NOW).is_empty());
}

//! A CTB header's announced text length is limited on its own (#995).
//!
//! The files here are only a header: prefix, checksum, announced text length and
//! compressed length, with no stream behind it.

use acadrust::plot_style::PlotStyleTable;

const PREFIX: &[u8] = b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec";

fn header_only(announced: u32) -> Vec<u8> {
    let mut file = PREFIX.to_vec();
    file.resize(48, 0);
    file.extend_from_slice(&1u32.to_le_bytes()); // checksum
    file.extend_from_slice(&announced.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes()); // compressed length
    file
}

fn refusal(announced: u32) -> String {
    PlotStyleTable::from_bytes("announced.ctb", &header_only(announced))
        .expect_err("a header with no stream behind it is refused")
        .to_string()
}

#[test]
fn five_mib_announced_is_refused_from_the_header() {
    let error = refusal(5 * 1024 * 1024);
    assert!(error.contains("announces 5242880 bytes"), "{error}");
    assert!(error.contains("limit"), "{error}");
}

#[test]
fn four_gib_announced_is_refused_from_the_header() {
    let error = refusal(u32::MAX);
    assert!(error.contains("announces 4294967295 bytes"), "{error}");
    assert!(error.contains("limit"), "{error}");
}

#[test]
fn exactly_four_mib_announced_is_not_refused_for_its_size() {
    // Still an error, there is no stream, but not the announced-length one.
    let error = refusal(4 * 1024 * 1024);
    assert!(!error.contains("limit"), "{error}");
}

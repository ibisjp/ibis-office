// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A DICOM file built by hand (no DICOM crate needed) whose JPEG 2000 code stream says a size: GitHub issue #369 (`tasks/doc/test-design/issue-369.md`), shared by the tests of the
//! entries that read a file (the CLI of the app, the MCP service).
#![allow(dead_code)]

fn element(out: &mut Vec<u8>, group: u16, element: u16, vr: &[u8; 2], value: &[u8]) {
    let mut value = value.to_vec();
    if value.len() % 2 == 1 {
        value.push(if vr == b"UI" { 0 } else { b' ' });
    }
    out.extend_from_slice(&group.to_le_bytes());
    out.extend_from_slice(&element.to_le_bytes());
    out.extend_from_slice(vr);
    out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    out.extend_from_slice(&value);
}

/// A DICOM Part 10 file (explicit VR little endian, JPEG 2000 lossless) of one encapsulated code stream whose SIZ says `w` x `h` (the tags say 1 x 1).
pub fn dicom_j2k_declaring(w: u32, h: u32) -> Vec<u8> {
    let mut meta = Vec::new();
    element(&mut meta, 2, 2, b"UI", b"1.2.840.10008.5.1.4.1.1.7");
    element(&mut meta, 2, 3, b"UI", b"1.2.3.4.5.6.7.8.369");
    element(&mut meta, 2, 0x10, b"UI", b"1.2.840.10008.1.2.4.90");
    let mut out = vec![0u8; 128];
    out.extend_from_slice(b"DICM");
    element(&mut out, 2, 0, b"UL", &(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta);
    element(&mut out, 8, 0x60, b"CS", b"OT");
    element(&mut out, 0x10, 0x10, b"PN", b"LIMIT^TEST");
    element(&mut out, 0x28, 2, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 4, b"CS", b"MONOCHROME2");
    element(&mut out, 0x28, 0x10, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 0x11, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 0x100, b"US", &8u16.to_le_bytes());
    // SOC, SIZ (Lsiz 41, Rsiz 0, Xsiz, Ysiz, XOsiz 0, YOsiz 0, XTsiz, YTsiz, XTOsiz 0, YTOsiz 0, Csiz 1, one component of 8 bits, 1 x 1), EOC.
    let mut cs = vec![0xFF, 0x4F, 0xFF, 0x51, 0, 41, 0, 0];
    for v in [w, h, 0, 0, w, h, 0, 0] {
        cs.extend_from_slice(&v.to_be_bytes());
    }
    cs.extend_from_slice(&[0, 1, 7, 1, 1, 0xFF, 0xD9]);
    if cs.len() % 2 == 1 {
        cs.push(0);
    }
    // (7FE0,0010) OB of undefined length: the empty offset table, the fragment, the sequence's end.
    out.extend_from_slice(&[0xE0, 0x7F, 0x10, 0x00, b'O', b'B', 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    out.extend_from_slice(&[0xFE, 0xFF, 0x00, 0xE0, 0, 0, 0, 0]);
    out.extend_from_slice(&[0xFE, 0xFF, 0x00, 0xE0]);
    out.extend_from_slice(&(cs.len() as u32).to_le_bytes());
    out.extend_from_slice(&cs);
    out.extend_from_slice(&[0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
    out
}

/// Runs `command` and waits at most `seconds` for it to end (it is stopped and `None` is given back if it does not): its exit code, standard output and standard error.
pub fn run_within(command: &mut std::process::Command, seconds: u64) -> Option<(Option<i32>, String, String)> {
    use std::io::Read;
    let mut child = command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().expect("the program runs");
    // Counted in steps of 50 ms (the std clock is read only through the crates' `clock` modules).
    for _ in 0..seconds * 20 {
        if let Some(status) = child.try_wait().unwrap() {
            let (mut out, mut err) = (String::new(), String::new());
            let _ = child.stdout.take().unwrap().read_to_string(&mut out);
            let _ = child.stderr.take().unwrap().read_to_string(&mut err);
            return Some((status.code(), out, err));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

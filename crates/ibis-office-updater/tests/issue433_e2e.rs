// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #433 (T03): end-to-end Windows automatic update test over a local HTTP server.
//! Uses `harness = false` so a copy of this test binary acts as a harmless dummy `ibisOffice.exe`
//! (sleeping 5 s when `IBIS_433_DUMMY_APP_SLEEP=1` is set) inside `target/ibis-test-run/`.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if std::env::var_os("IBIS_433_DUMMY_APP_SLEEP").is_some() {
        std::thread::sleep(std::time::Duration::from_secs(5));
        return;
    }
    issue433_t03_end_to_end_update_succeeds_without_740();
    println!("test issue433_t03_end_to_end_update_succeeds_without_740 ... ok");
}

#[cfg(windows)]
fn issue433_t03_end_to_end_update_succeeds_without_740() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/ibis-test-run")
        .join(format!("issue433-t03-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create root");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            // Allow the detached dummy app and cmd cleanup a moment if needed, then remove best-effort.
            for _ in 0..10 {
                if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }
    }
    let _cleanup = Cleanup(root.clone());

    let self_exe = std::env::current_exe().expect("current_exe");
    let updater_src = PathBuf::from(env!("CARGO_BIN_EXE_ibisOfficeUpdater"));

    // 1. Old installed copy (writable, simulating C:\ibisOffice) with a user's own file beside it.
    let old_dir = root.join("ibisOffice");
    std::fs::create_dir_all(old_dir.join("Resources/Licenses")).expect("old Resources");
    std::fs::copy(&self_exe, old_dir.join("ibisOffice.exe")).expect("old ibisOffice.exe");
    std::fs::copy(&updater_src, old_dir.join("ibisOfficeUpdater.exe")).expect("old updater");
    std::fs::write(old_dir.join("Resources/Licenses/license.md"), b"old-0.8.11").expect("old license");
    std::fs::write(old_dir.join("user-notes.txt"), b"keep-my-notes").expect("user file");

    // 2. Stage new release zip containing the freshly built ibisOfficeUpdater.exe and updated marker file.
    let stage = root.join("stage");
    let new_bundle = stage.join("ibisOffice");
    std::fs::create_dir_all(new_bundle.join("Resources/Licenses")).expect("new Resources");
    std::fs::copy(&self_exe, new_bundle.join("ibisOffice.exe")).expect("new ibisOffice.exe");
    std::fs::copy(&updater_src, new_bundle.join("ibisOfficeUpdater.exe")).expect("new updater");
    std::fs::write(new_bundle.join("Resources/Licenses/license.md"), b"new-99.0.0").expect("new license");

    let zip_path = root.join("ibisOffice-99.0.0-Windows.zip");
    let tar_status = Command::new("tar")
        .args(["-a", "-c", "-f"])
        .arg(&zip_path)
        .arg("-C")
        .arg(&stage)
        .arg("ibisOffice")
        .status()
        .expect("tar create zip");
    assert!(tar_status.success(), "tar zip creation failed");
    let zip_bytes = Arc::new(std::fs::read(&zip_path).expect("read zip"));

    let cert_out = Command::new("certutil")
        .args(["-hashfile"])
        .arg(&zip_path)
        .arg("SHA256")
        .output()
        .expect("certutil");
    assert!(cert_out.status.success(), "certutil failed");
    let sha256 = String::from_utf8_lossy(&cert_out.stdout)
        .lines()
        .find_map(|line| {
            let joined: String = line.split_whitespace().collect::<String>().to_ascii_lowercase();
            (joined.len() == 64 && joined.bytes().all(|b| b.is_ascii_hexdigit())).then_some(joined)
        })
        .expect("parse sha256");
    let sha_bytes = Arc::new(format!("{sha256}  ibisOffice-99.0.0-Windows.zip\n").into_bytes());

    // 3. Serve the release zip and .sha256 over local HTTP.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
    let addr = listener.local_addr().expect("local_addr");
    let zip_srv = zip_bytes.clone();
    let sha_srv = sha_bytes.clone();
    let server = std::thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut req = Vec::new();
            let mut chunk = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") && req.len() < 16384 {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => req.extend_from_slice(&chunk[..n]),
                }
            }
            let first = String::from_utf8_lossy(&req).lines().next().unwrap_or("").to_string();
            let body: &[u8] = if first.contains(".sha256") {
                &sha_srv
            } else {
                &zip_srv
            };
            let header = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(body);
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            while matches!(stream.read(&mut chunk), Ok(n) if n > 0) {}
        }
    });

    // 4. Download, verify SHA-256, unpack, and launch ibisOfficeUpdater.exe via CreateProcessW.
    let workdir = root.join("Update/99.0.0");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let downloaded_zip = workdir.join("ibisOffice-99.0.0-Windows.zip");
    let base_url = format!("http://{addr}");
    let curl_zip = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "-o"])
        .arg(&downloaded_zip)
        .arg(format!("{base_url}/ibisOffice-99.0.0-Windows.zip"))
        .status()
        .expect("curl zip");
    assert!(curl_zip.success(), "curl zip failed");
    let curl_sha = Command::new("curl")
        .args(["--fail", "--silent", "--show-error"])
        .arg(format!("{base_url}/ibisOffice-99.0.0-Windows.zip.sha256"))
        .output()
        .expect("curl sha");
    assert!(curl_sha.status.success(), "curl sha failed");
    assert!(String::from_utf8_lossy(&curl_sha.stdout).to_ascii_lowercase().starts_with(&sha256));
    let _ = server.join();

    let unpacked = workdir.join("unpacked");
    std::fs::create_dir_all(&unpacked).expect("unpacked");
    let tar_x = Command::new("tar")
        .arg("-xf")
        .arg(&downloaded_zip)
        .arg("-C")
        .arg(&unpacked)
        .status()
        .expect("tar extract");
    assert!(tar_x.success(), "tar extract failed");

    let unpacked_folder = unpacked.join("ibisOffice");
    let unpacked_updater = unpacked_folder.join("ibisOfficeUpdater.exe");
    let log_path = root.join("Logs/updater.log");
    let log = ibis_office_updater::log::Log::new(&log_path, "99.0.0");

    // Spawn a short-lived dummy "old ibisOffice" process that exits quickly so wait-exit succeeds.
    let mut old_proc = Command::new("cmd")
        .args(["/C", "exit 0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("dummy old proc");
    let old_pid = old_proc.id();
    let _ = old_proc.wait();

    log.start("start-updater", &format!("{} for {} -> {}", unpacked_updater.display(), unpacked_folder.display(), old_dir.display()));
    let mut updater = Command::new(&unpacked_updater);
    updater
        .env("IBIS_433_DUMMY_APP_SLEEP", "1")
        .args(["--pid", &old_pid.to_string(), "--version", "99.0.0", "--old"])
        .arg(&old_dir)
        .arg("--new")
        .arg(&unpacked_folder)
        .arg("--log")
        .arg(&log_path)
        .arg("--workdir")
        .arg(&workdir)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = updater.spawn().unwrap_or_else(|e| panic!("start-updater failed: {e} (raw={:?})", e.raw_os_error()));
    log.ok("start-updater", "started; ibisOffice quits now");

    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(s) = child.try_wait().expect("try_wait updater") {
            break s;
        }
        assert!(Instant::now() < deadline, "ibisOfficeUpdater timed out");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(status.success(), "ibisOfficeUpdater exited with {status}");

    let log_text = std::fs::read_to_string(&log_path).expect("read updater.log");
    assert!(!log_text.contains("os error 740"), "unexpected os error 740 in updater.log:\n{log_text}");
    assert!(log_text.contains("start-updater") && log_text.contains("ok"), "missing start-updater ok:\n{log_text}");
    assert!(log_text.contains("install") && log_text.contains("the new copy is in place"), "missing install ok:\n{log_text}");
    assert!(log_text.contains("check-running") && log_text.contains("running"), "missing check-running ok:\n{log_text}");
    assert!(log_text.contains("updated to 99.0.0"), "missing update ok:\n{log_text}");
    assert_eq!(std::fs::read(old_dir.join("Resources/Licenses/license.md")).expect("new license"), b"new-99.0.0");
    assert_eq!(std::fs::read(old_dir.join("user-notes.txt")).expect("user file preserved"), b"keep-my-notes");
}

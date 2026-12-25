// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The tests of `kept_file` (the T numbers are those of `tasks/doc/test-design/kept-files.md`). What other programs do to the files is done here for real where it can be (a file opened with nobody else let in, a
//! process that ends in the middle), else by the fault at a step.

use super::fault::Fault;
use super::*;

static TOLD: Mutex<Vec<Notice>> = Mutex::new(Vec::new());

/// A folder of its own for the settings and the kept files, with nothing known of any file, one test at a time.
fn place(name: &str, act: impl FnOnce(&Path)) {
    let _one = crate::settings::tests_env_lock();
    let dir = std::env::temp_dir().join(format!("ibis-kept-{name}-{}", std::process::id())); // temp-ok: the unit test's own folder
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
    fault::reset();
    on_notice(|notice| locked(&TOLD).push(notice));
    locked(&TOLD).clear();
    act(&dir);
    fault::reset();
    unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
    let _ = std::fs::remove_dir_all(&dir);
}

fn told(path: &Path) -> Vec<What> {
    locked(&TOLD).iter().filter(|n| n.path == path).map(|n| n.what).collect()
}

fn add_line(path: &Path, line: &str) -> Result<()> {
    let line = line.to_string();
    change(path, move |text| Some(format!("{text}{line}\n")))
}

fn on_the_disk(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn broken_path(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}{BROKEN_SUFFIX}", path.file_name().unwrap().to_str().unwrap()))
}

/// Another program with the file open: what it lets the others do is `share` (1: read, 2: write, 4: delete).
#[cfg(windows)]
fn hold(path: &Path, share: u32) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
}

/// T01, T04: another program has the file for 300 milliseconds, in each of the three ways: the change is on the disk within a second, with what was there, and nobody is told anything.
#[cfg(windows)]
#[test]
fn a_file_held_for_a_moment_is_written_after_it() {
    place("moment", |dir| {
        for share in [0, 1, 1 | 2] {
            let path = dir.join(format!("{share}.txt"));
            add_line(&path, "first").unwrap();
            let held = hold(&path, share);
            let since = crate::clock::Instant::now();
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    drop(held);
                });
                add_line(&path, "second").unwrap();
            });
            assert!(since.elapsed() < Duration::from_secs(1), "share {share}: {:?}", since.elapsed());
            assert_eq!(on_the_disk(&path), "first\nsecond\n", "share {share}");
            assert_eq!(told(&path), [], "share {share}");
        }
    });
}

/// T02-T05, T07, T35: the file stays held. The changes return at once, hold in this process, are told once with the reason, and the file is as it was; with the next change after it is let go all of them are in it.
#[cfg(windows)]
#[test]
fn a_file_that_stays_held_gets_every_change_later() {
    place("held", |dir| {
        for share in [0, 1, 1 | 2] {
            let path = dir.join(format!("{share}.txt"));
            add_line(&path, "first").unwrap();
            let held = hold(&path, share);
            let since = crate::clock::Instant::now();
            assert!(add_line(&path, "0").is_err());
            assert!(since.elapsed() < Duration::from_secs(1), "{:?}", since.elapsed());
            let since = crate::clock::Instant::now();
            (1..20).for_each(|i| assert!(add_line(&path, &i.to_string()).is_err()));
            assert!(since.elapsed() < Duration::from_secs(1), "the first one waited already: {:?}", since.elapsed());
            let all: String = std::iter::once("first\n".to_string()).chain((0..20).map(|i| format!("{i}\n"))).collect();
            assert_eq!(super::held(&path).as_deref(), Some(&*all));
            assert_eq!(read_text(&path).unwrap().as_deref(), Some(&*all), "what is read has the changes that wait");
            assert_eq!(told(&path), [What::NotSaved(Reason::InUse)]);
            drop(held);
            add_line(&path, "last").unwrap();
            assert_eq!(on_the_disk(&path), format!("{all}last\n"), "share {share}");
            assert_eq!(told(&path), [What::NotSaved(Reason::InUse), What::Saved]);
        }
    });
}

/// A change that waits is written without another change: soon after the file is let go.
#[cfg(windows)]
#[test]
fn what_waits_is_written_by_itself() {
    place("itself", |dir| {
        let path = dir.join("a.txt");
        add_line(&path, "first").unwrap();
        let held = hold(&path, 1);
        assert!(add_line(&path, "second").is_err());
        assert_eq!(on_the_disk(&path), "first\n");
        drop(held);
        let since = crate::clock::Instant::now();
        while on_the_disk(&path) != "first\nsecond\n" {
            // (The tries are twice as far apart each time; another test's file may have been tried before.)
            assert!(since.elapsed() < Duration::from_secs(70), "never written");
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

/// T06: a file that cannot be read is an error, not "no file", and what its reader makes of it (its defaults) is not written over it.
#[cfg(windows)]
#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    place("unread", |dir| {
        let path = dir.join("table.tsv");
        std::fs::write(&path, "mine\t1\n").unwrap();
        let held = hold(&path, 0);
        assert!(read_text(&path).is_err());
        assert!(change_lines(&path, "default\t0\nmine\t0\n", "default\t2\nmine\t0\n", |l| l.split('\t').next().unwrap()).is_err());
        drop(held);
        add_line(&path, "x\t1").unwrap();
        assert_eq!(on_the_disk(&path), "mine\t1\ndefault\t2\nx\t1\n", "only what was chosen meanwhile");
    });
}

/// T18, T24: two windows (threads) add lines while another program holds the file for a moment again and again: every line is there, once.
#[test]
fn two_windows_and_a_program_that_holds_the_file_lose_no_line() {
    place("windows", |dir| {
        let path = dir.join("list.txt");
        add_line(&path, "first").unwrap();
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            #[cfg(windows)]
            scope.spawn(|| {
                use std::os::windows::fs::OpenOptionsExt as _;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path);
                    std::thread::sleep(Duration::from_millis(15));
                    drop(held);
                    std::thread::sleep(Duration::from_millis(15));
                }
            });
            let writers: Vec<_> = ["a", "b"].map(|w| scope.spawn({ let path = &path; move || (0..50).for_each(|i| { let _ = add_line(path, &format!("{w}{i}")); }) })).into_iter().collect();
            writers.into_iter().for_each(|w| w.join().unwrap());
            done.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        finish();
        let text = on_the_disk(&path);
        let lines: HashSet<&str> = text.lines().collect();
        assert_eq!((text.lines().count(), lines.len()), (101, 101), "{text}");
    });
}

/// The steps a writing goes through before the new file is in its place.
const BEFORE: [Step; 3] = [Step::Made, Step::Half, Step::Written];

/// T31, T32: a writing that fails at a step (the disk is full, the folder may not be written): the file is as it was, nothing is left beside it, the reason is told, and the change is written the next time.
#[test]
fn a_writing_that_fails_leaves_the_file_as_it_was() {
    place("fails", |dir| {
        for (kind, reason) in [(ErrorKind::StorageFull, Reason::DiskFull), (ErrorKind::PermissionDenied, Reason::InUse), (ErrorKind::ReadOnlyFilesystem, Reason::ReadOnly), (ErrorKind::BrokenPipe, Reason::Other)] {
            for step in BEFORE {
                let folder = dir.join(format!("{kind:?}-{step:?}"));
                let path = folder.join("a.txt");
                add_line(&path, "first").unwrap();
                fault::set(Some((step, Fault::Fails(kind))));
                assert!(add_line(&path, "second").is_err());
                assert_eq!(on_the_disk(&path), "first\n", "{step:?}");
                assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "{step:?}: something is left");
                assert_eq!(told(&path), [What::NotSaved(reason)]);
                fault::set(None);
                add_line(&path, "third").unwrap();
                assert_eq!(on_the_disk(&path), "first\nsecond\nthird\n");
            }
        }
    });
}

const ROLE: &str = "IBIS_KEPT_FILE_ENDS_AT";

/// T25: a process that ends at any step of a writing: the next one reads the file before or after it, whole, and takes away what was left.
#[test]
fn a_process_that_ends_in_the_middle_leaves_a_whole_file() {
    if let (Some(step), Some(dir)) = (std::env::var(ROLE).ok(), std::env::var_os("IBIS_SETTINGS_DIR")) {
        fault::set(BEFORE.into_iter().chain([Step::Placed]).find(|s| format!("{s:?}") == step).map(|s| (s, Fault::Ends)));
        let _ = add_line(&Path::new(&dir).join("a.txt"), "second");
        return;
    }
    place("ends", |dir| {
        let path = dir.join("a.txt");
        for step in BEFORE.into_iter().chain([Step::Placed]) {
            std::fs::write(&path, "first\n").unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "kept_file::tests::a_process_that_ends_in_the_middle_leaves_a_whole_file", "--test-threads=1"])
                .env("IBIS_SETTINGS_DIR", dir)
                .env(ROLE, format!("{step:?}"))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(!child.success(), "{step:?}: the child ended by itself");
            let after = if step == Step::Placed { "first\nsecond\n" } else { "first\n" };
            assert_eq!(read_text(&path).unwrap().as_deref(), Some(after), "{step:?}");
            add_line(&path, "third").unwrap();
            assert_eq!(on_the_disk(&path), format!("{after}third\n"));
            assert_eq!(told(&path), [], "{step:?}");
            assert!(!broken_path(&path).exists());
            assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2, "{step:?}: the file and the lock");
        }
    });
}

/// T10, T11, T13, T14: the lines that are whole and text are read, the others are not taken for anything, the user is told, and the file is copied to the byte before it is written over (the last copy only).
#[test]
fn a_broken_file_is_kept_before_it_is_written_over() {
    place("broken", |dir| {
        let mut zeros = b"a=1\n".to_vec();
        zeros.extend([0; 64]);
        let files: [(&str, &[u8], &str); 5] = [
            ("not text", b"a=1\nname=\x83\x65\nb=2\n", "a=1\nb=2\n"),
            ("cut", b"a=1\nwidth=12", "a=1\n"),
            ("cut in a character", b"a=1\nname=\xe8\xa8", "a=1\n"),
            ("zeros", &[0; 64], ""),
            ("zeros at the end", &zeros, "a=1\n"),
        ];
        let again = dir.join("again.txt");
        for (name, old, read) in files {
            for path in [dir.join(format!("{name}.txt")), again.clone()] {
                std::fs::write(&path, old).unwrap();
                fault::reset();
                locked(&TOLD).clear();
                assert_eq!(read_text(&path).unwrap().as_deref(), Some(read), "{name}");
                assert_eq!(std::fs::read(&path).unwrap(), old, "{name}: reading does not write");
                assert_eq!(told(&path), [What::Broken], "{name}");
                add_line(&path, "c=3").unwrap();
                assert_eq!(on_the_disk(&path), format!("{read}c=3\n"), "{name}");
                assert_eq!(std::fs::read(broken_path(&path)).unwrap(), old, "{name}");
            }
        }
    });
}

/// T15: a broken file that cannot be copied is not written over.
#[test]
fn a_broken_file_that_cannot_be_copied_stays() {
    place("no-copy", |dir| {
        let path = dir.join("a.txt");
        std::fs::write(&path, b"a=1\n\xff\n").unwrap();
        std::fs::create_dir(broken_path(&path)).unwrap();
        assert!(add_line(&path, "b=2").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"a=1\n\xff\n");
        assert!(matches!(*told(&path), [What::NotSaved(_)]));
    });
}

/// T08, T12, T16: no file is no text and nothing to tell; an empty file is told of, and written as usual after that; a byte order mark, carriage returns and lines of another kind are nothing broken.
#[test]
fn what_is_not_broken_is_not_told_so() {
    place("whole", |dir| {
        let none = dir.join("none.txt");
        assert_eq!(read_text(&none).unwrap(), None);
        assert_eq!(told(&none), []);
        add_line(&none, "a=1").unwrap();
        assert_eq!(on_the_disk(&none), "a=1\n");
        let empty = dir.join("empty.txt");
        std::fs::write(&empty, "").unwrap();
        assert_eq!(read_text(&empty).unwrap().as_deref(), Some(""));
        assert_eq!(told(&empty), [What::Emptied]);
        add_line(&empty, "a=1").unwrap();
        assert_eq!(on_the_disk(&empty), "a=1\n");
        let notepad = dir.join("notepad.txt");
        std::fs::write(&notepad, "\u{feff}a=1\r\n# a note\r\n\r\na=2\r\n").unwrap();
        assert_eq!(read_text(&notepad).unwrap().as_deref(), Some("a=1\n# a note\n\na=2\n"));
        add_line(&notepad, "b=3").unwrap();
        assert_eq!(on_the_disk(&notepad), "a=1\n# a note\n\na=2\nb=3\n");
        assert_eq!(told(&notepad), []);
        assert!([none, empty, notepad].iter().all(|p| !broken_path(p).exists()));
    });
}

/// T42: what the user emptied is not a file that lost what it had.
#[test]
fn a_list_the_user_emptied_stays_empty() {
    place("emptied", |dir| {
        let path = dir.join("recent.txt");
        add_line(&path, "one").unwrap();
        change(&path, |_| Some(String::new())).unwrap();
        fault::reset();
        assert_eq!(read_text(&path).unwrap().map(|t| t.trim().to_string()).as_deref(), Some(""));
        assert_eq!(told(&path), []);
    });
}

/// T29: a file that the user made read-only is not written, and the user is told why; when it may be written the change is in it.
#[test]
fn a_read_only_file_is_left_and_told() {
    place("read-only", |dir| {
        let path = dir.join("a.txt");
        add_line(&path, "first").unwrap();
        let may_write = std::fs::metadata(&path).unwrap().permissions();
        let mut read_only = may_write.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).unwrap();
        assert!(add_line(&path, "second").is_err());
        assert_eq!(on_the_disk(&path), "first\n");
        assert_eq!(told(&path), [What::NotSaved(Reason::ReadOnly)]);
        std::fs::set_permissions(&path, may_write).unwrap();
        add_line(&path, "third").unwrap();
        assert_eq!(on_the_disk(&path), "first\nsecond\nthird\n");
    });
}

/// T33, T34: the folder is made when it is not there, with what was in the file when it was taken away while the app runs; a folder that cannot be made is told.
#[test]
fn a_folder_that_is_gone_is_made_again() {
    place("folder", |dir| {
        let folder = dir.join("deep").join("er");
        let path = folder.join("a.txt");
        add_line(&path, "first").unwrap();
        std::fs::remove_dir_all(dir.join("deep")).unwrap();
        add_line(&path, "second").unwrap();
        assert_eq!(on_the_disk(&path), "first\nsecond\n");
        std::fs::remove_file(&path).unwrap();
        add_line(&path, "third").unwrap();
        assert_eq!(on_the_disk(&path), "third\n", "a file alone that is gone was deleted");
        std::fs::write(dir.join("file"), "").unwrap();
        let path = dir.join("file").join("a.txt");
        assert!(add_line(&path, "first").is_err());
        assert!(matches!(*told(&path), [What::NotSaved(_)]));
        assert_eq!(held(&path).as_deref(), Some("first\n"), "it holds in this process");
    });
}

/// T19, T22: two windows that have read the same choices and each change one: both changes are in the file, and so is a line of another version.
#[test]
fn a_change_of_choices_writes_only_what_differs() {
    place("choices", |dir| {
        let path = dir.join("table.tsv");
        let key: fn(&str) -> &str = |l| l.split('\t').next().unwrap();
        let read = "a\t1\nb\t1\nc\t1\n";
        change_lines(&path, "a\t0\nb\t1\nc\t1\n", read, key).unwrap();
        assert_eq!(on_the_disk(&path), read, "a file that was not there gets all of them");
        add_line(&path, "newer\tx").unwrap();
        change_lines(&path, read, "a\t2\nb\t1\nc\t1\n", key).unwrap();
        change_lines(&path, read, "a\t1\nc\t3\nd\t4\n", key).unwrap();
        assert_eq!(on_the_disk(&path), "a\t2\nc\t3\nnewer\tx\nd\t4\n");
        change_lines(&path, read, "a\t5\nb\t1\nc\t1\n", key).unwrap();
        assert!(on_the_disk(&path).starts_with("a\t5\n"), "the same choice: the last one");
    });
}

/// T21: a list two windows have read: what each adds and takes away is done to it.
#[test]
fn a_list_is_merged() {
    let m = |old: &[i32], new: &[i32], now: &[i32]| merged(old, new, now);
    assert_eq!(m(&[1, 2], &[1, 2, 3], &[1, 2, 4]), [1, 2, 3, 4], "both added one");
    assert_eq!(m(&[1, 2], &[1], &[1, 2, 4]), [1, 4], "one taken away here, one added there");
    assert_eq!(m(&[1, 2], &[2, 1, 3], &[2]), [2, 3], "one taken away there stays away");
    assert_eq!(m(&[1, 2, 3], &[3, 1, 2], &[1, 2, 3]), [3, 1, 2], "the new order");
    assert_eq!(m(&[], &[], &[1]), [1]);
}

/// T53: any value comes back from a line, is one line with none of what parts it, and a plain one is written as it always was.
#[test]
fn a_value_comes_back_from_a_line() {
    for value in ["", "C:\\new\\table.docx", "日本語 と 空白", "a=b", "\\n", "\\\\"] {
        assert_eq!(part(value, &['\t', '\r']), value);
        assert_eq!(whole(value), value);
    }
    for value in [" a ", "a\tb", "a\nb=c\r\n", "\u{1}", "\\\t\\t\\\\", "\u{3000}全角\u{3000}", "\u{a0}x\u{2028}", "\n"] {
        let line = part(value, &['\t', '\r']);
        assert!(line == line.trim() && !line.contains(['\n', '\r', '\t']), "{line:?}");
        assert_eq!(whole(&line), value, "{line:?}");
    }
    assert_eq!(unescape("a\\\\nb\\nc\\x\\"), "a\\nb\nc\\x\\", "each escape is read once, from the left");
}

/// T39: a file of other programs is the same to the byte where it is not changed, whatever its bytes are, and is not written when nothing changes.
#[test]
fn a_shared_file_keeps_the_other_bytes() {
    place("shared", |dir| {
        let path = dir.join("mimeapps.list");
        let old = b"[Default Applications]\r\ntext/plain=\xff\xfe.desktop\n# no line end".to_vec();
        std::fs::write(&path, &old).unwrap();
        change_shared(&path, |_| None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), old);
        change_shared(&path, |text| Some(format!("x=y\n{text}"))).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), [&b"x=y\n"[..], &old].concat());
        assert!(!broken_path(&path).exists());
        assert_eq!(told(&path), []);
    });
}

/// The decision of 4.1 Q3: a file that the quit could not write is told of at the next start, once.
#[test]
fn a_change_lost_at_the_quit_is_told_at_the_next_start() {
    place("quit", |dir| {
        let path = dir.join("a.txt");
        add_line(&path, "first").unwrap();
        fault::set(Some((Step::Made, Fault::Fails(ErrorKind::StorageFull))));
        assert!(add_line(&path, "second").is_err());
        let since = crate::clock::Instant::now();
        finish();
        assert!(since.elapsed() < Duration::from_secs(2));
        for lost in [&[What::LostAtQuit][..], &[]] {
            fault::reset();
            locked(&TOLD).clear();
            begin();
            assert_eq!(told(Path::new("a.txt")), lost);
        }
        // A quit that can write leaves nothing to tell.
        fault::set(Some((Step::Made, Fault::Fails(ErrorKind::StorageFull))));
        assert!(add_line(&path, "second").is_err());
        fault::set(None);
        finish();
        assert_eq!(on_the_disk(&path), "first\nsecond\n");
        locked(&TOLD).clear();
        begin();
        assert_eq!(told(Path::new("a.txt")), []);
    });
}

/// T17, T23: a private file is made once, the same for all that ask at once; one that is damaged is copied, made again and told of.
#[test]
fn a_private_file_is_made_once() {
    place("private", |dir| {
        let path = dir.join("seal.bin");
        let get = |byte: u8| read_or_make_private(&path, |b| b.len() == 4, || Ok(vec![byte; 4])).unwrap();
        let got: Vec<Vec<u8>> = std::thread::scope(|scope| [1, 2, 3].map(|b| scope.spawn(move || get(b))).into_iter().map(|t| t.join().unwrap()).collect());
        assert!(got.iter().all(|g| *g == got[0]), "{got:?}");
        assert_eq!(told(&path), []);
        std::fs::write(&path, b"cut").unwrap();
        assert_eq!(get(4), [4; 4]);
        assert_eq!(std::fs::read(broken_path(&path)).unwrap(), b"cut");
        assert_eq!(told(&path), [What::KeysLost]);
    });
}

/// T26: whoever reads while the file is written again and again has one of the files, whole.
#[test]
fn a_reader_never_sees_half_a_file() {
    place("reader", |dir| {
        let path = dir.join("a.txt");
        let text = |i: usize| format!("{i}\n").repeat(2000);
        change(&path, move |_| Some(text(0))).unwrap();
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| (1..200).for_each(|i| { let _ = change(&path, move |_| Some(text(i))); }));
            let mut read = 0;
            while !writer.is_finished() {
                // (Not this part's reading, which another process does not share with the writer.)
                if let Ok(now) = std::fs::read_to_string(&path) {
                    let first = now.lines().next().expect("an empty file").to_string();
                    assert_eq!(now, format!("{first}\n").repeat(2000));
                    read += 1;
                }
            }
            assert!(read > 0);
        });
    });
}

/// F11: a copy over a copy: the one there is stays when the new one cannot be made.
#[test]
fn a_backup_stays_until_the_new_one_is_whole() {
    place("backup", |dir| {
        let (document, backup) = (dir.join("a.docx"), dir.join("a.wbk"));
        std::fs::write(&document, b"one").unwrap();
        copy(&document, &backup).unwrap();
        std::fs::write(&document, b"two").unwrap();
        fault::set(Some((Step::Written, Fault::Fails(ErrorKind::StorageFull))));
        assert!(copy(&document, &backup).is_err());
        assert_eq!(std::fs::read(&backup).unwrap(), b"one");
        fault::set(None);
        copy(&document, &backup).unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), b"two");
        assert!(copy(&dir.join("none"), &backup).is_err());
        assert_eq!(std::fs::read(&backup).unwrap(), b"two");
    });
}

/// T40, T41: a link stays a link and what it leads to is written; the app's own files are the owner's alone, the broken copy too, and one the user let others read keeps that.
#[cfg(unix)]
#[test]
fn links_and_permissions_stay() {
    use std::os::unix::fs::PermissionsExt as _;
    place("unix", |dir| {
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let path = dir.join("a.txt");
        add_line(&path, "first").unwrap();
        assert_eq!(mode(&path), 0o600);
        std::fs::write(&path, b"\xff\n").unwrap();
        add_line(&path, "first").unwrap();
        assert_eq!((mode(&path), mode(&broken_path(&path))), (0o600, 0o600));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        add_line(&path, "second").unwrap();
        assert_eq!(mode(&path), 0o640);
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink("a.txt", &link).unwrap();
        add_line(&link, "third").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(on_the_disk(&path), "first\nsecond\nthird\n");
    });
}

/// T20: the choices in memory are read again when another process has written the file, and not before.
#[test]
fn a_watch_says_when_the_file_has_changed() {
    place("watch", |dir| {
        let path = dir.join("table.tsv");
        let watch = Watch::new();
        assert_eq!(watch.changed(&path).as_deref(), Some(""));
        assert_eq!(watch.changed(&path), None);
        std::fs::write(&path, "other\n").unwrap();
        std::thread::sleep(Watch::AGAIN_AFTER);
        assert_eq!(watch.changed(&path).as_deref(), Some("other\n"));
        std::thread::sleep(Watch::AGAIN_AFTER);
        assert_eq!(watch.changed(&path), None);
    });
}

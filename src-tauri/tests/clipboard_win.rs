//! Windows clipboard integration tests. They overwrite the real clipboard, so they are
//! `#[ignore]`d; run with `--ignored --test-threads=1`.

use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use hikae_lib::clipboard::{
    ClipError, LAST_SELF_WRITE_SEQ, ReadOutcome, read_clipboard, read_clipboard_gated, read_text_unless_private,
    spawn_watcher, write_payload, write_text, write_text_if_unchanged,
};
use hikae_lib::ingest::{Gate, gate};
use hikae_lib::model::Payload;
use hikae_lib::privacy::SkipReason;
use hikae_lib::settings::Settings;
use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{HSTRING, w};

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;

fn register(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Puts the given formats on the clipboard with raw Win32 calls (bypasses `write_*`).
fn raw_set(formats: &[(u32, Vec<u8>)]) {
    unsafe {
        let mut opened = false;
        for _ in 0..50 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(opened, "could not open clipboard");
        EmptyClipboard().unwrap();
        for (fmt, data) in formats {
            // A zero-length movable block is rejected by SetClipboardData; use 1 byte minimum.
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).unwrap();
            let p = GlobalLock(h) as *mut u8;
            std::ptr::write_bytes(p, 0, data.len().max(1));
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(h);
            if SetClipboardData(*fmt, Some(HANDLE(h.0))).is_err() {
                let _ = GlobalFree(Some(h));
                panic!("SetClipboardData failed");
            }
        }
        CloseClipboard().unwrap();
    }
}

fn red_png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 0, 0, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
#[ignore]
fn text_round_trip() {
    write_text("hikae test ✓").unwrap();
    assert_eq!(
        read_clipboard().unwrap().text.as_deref(),
        Some("hikae test ✓")
    );
}

#[test]
#[ignore]
fn clean_rewrite_never_overwrites_a_newer_copy() {
    write_text("https://example.com/?utm_source=x").unwrap();
    let captured = read_clipboard().unwrap().sequence;
    write_text("a newer copy").unwrap();
    assert!(write_text_if_unchanged("https://example.com/", captured).unwrap().is_none());
    assert_eq!(read_clipboard().unwrap().text.as_deref(), Some("a newer copy"));

    let current = read_clipboard().unwrap().sequence;
    assert!(write_text_if_unchanged("cleaned", current).unwrap().is_some());
    assert_eq!(read_clipboard().unwrap().text.as_deref(), Some("cleaned"));
}

#[test]
#[ignore]
fn image_round_trip() {
    let p = Payload::Image {
        png: red_png(40, 30),
        width: 40,
        height: 30,
    };
    write_payload(&p).unwrap();
    let clip = read_clipboard().unwrap();
    let img = clip.image.expect("image on clipboard");
    assert_eq!(img.dimensions(), (40, 30));
    assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
}

#[test]
#[ignore]
fn file_drop_round_trip() {
    let paths: Vec<std::path::PathBuf> = [r"C:\My Docs\report 2026.pdf", r"D:\データ\写真 1.png", r"C:\x 👍🏽\y.txt"]
        .into_iter()
        .map(Into::into)
        .collect();
    write_payload(&Payload::Files(paths.clone())).unwrap();
    let clip = read_clipboard().unwrap();
    assert_eq!(clip.files, Some(paths));
    assert_eq!(clip.text, None, "files only, no text format");
}

#[test]
#[ignore]
fn reads_exclude_monitor_flag() {
    raw_set(&[
        (CF_UNICODETEXT, utf16z("secret")),
        (
            register("ExcludeClipboardContentFromMonitorProcessing"),
            Vec::new(),
        ),
    ]);
    let clip = read_clipboard().unwrap();
    assert!(clip.flags.exclude_monitor);
    assert_eq!(clip.flags.can_include_history, None);
}

#[test]
#[ignore]
fn placeholder_clipboard_read_skips_private_content() {
    raw_set(&[
        (CF_UNICODETEXT, utf16z("private text")),
        (register("ExcludeClipboardContentFromMonitorProcessing"), Vec::new()),
    ]);
    assert_eq!(read_text_unless_private().unwrap(), None);
    raw_set(&[
        (CF_UNICODETEXT, utf16z("private text")),
        (register("CanIncludeInClipboardHistory"), 0u32.to_le_bytes().to_vec()),
    ]);
    assert_eq!(read_text_unless_private().unwrap(), None);
    raw_set(&[(CF_UNICODETEXT, utf16z("shared text"))]);
    assert_eq!(read_text_unless_private().unwrap().as_deref(), Some("shared text"));
}

#[test]
#[ignore]
fn reads_history_dword_zero() {
    raw_set(&[
        (CF_UNICODETEXT, utf16z("secret")),
        (
            register("CanIncludeInClipboardHistory"),
            0u32.to_le_bytes().to_vec(),
        ),
    ]);
    let clip = read_clipboard().unwrap();
    assert_eq!(clip.flags.can_include_history, Some(0));
    assert!(!clip.flags.exclude_monitor);
}

#[test]
#[ignore]
fn watcher_reports_external_change_but_not_self_write() {
    let (tx, rx) = mpsc::channel();
    let _h = spawn_watcher(tx);
    raw_set(&[(CF_UNICODETEXT, utf16z("external change"))]);
    rx.recv_timeout(Duration::from_secs(1))
        .expect("watcher reported external change");
    while rx.try_recv().is_ok() {}
    write_text("self write").unwrap();
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "watcher must skip Hikae's own write"
    );
}

#[test]
#[ignore]
fn read_retries_then_gives_up_when_clipboard_is_held() {
    let (ready_tx, ready_rx) = mpsc::channel();
    let holder = std::thread::spawn(move || unsafe {
        // Opened with a window as owner: Windows lets a NULL-owner open succeed while
        // another NULL-owner open is in progress in the same process.
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .unwrap();
        OpenClipboard(Some(hwnd)).unwrap();
        ready_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        CloseClipboard().unwrap();
        DestroyWindow(hwnd).unwrap();
    });
    ready_rx.recv().unwrap();
    let start = Instant::now();
    let r = read_clipboard();
    let elapsed = start.elapsed();
    assert!(matches!(r, Err(ClipError::Busy)), "expected Busy");
    assert!(elapsed < Duration::from_millis(600), "took {elapsed:?}");
    holder.join().unwrap();
}

#[test]
#[ignore]
fn skipped_clip_is_not_copied() {
    raw_set(&[
        (CF_UNICODETEXT, utf16z("secret")),
        (register("ExcludeClipboardContentFromMonitorProcessing"), Vec::new()),
    ]);
    let ignore = Settings::default().ignore_apps;
    let mut asked = false;
    let r = read_clipboard_gated(|h| {
        asked = true;
        gate(h, 0, &ignore, false)
    })
    .unwrap();
    assert!(asked, "the gate is asked while the clipboard is open");
    // `Declined` carries no clip: the text was never copied out of the clipboard.
    match r {
        ReadOutcome::Declined(g) => assert_eq!(g, Gate::Skip(SkipReason::ExcludeMonitor)),
        ReadOutcome::Read(_) => panic!("private content was read"),
    }
}

#[test]
#[ignore]
fn gated_read_recognises_own_write() {
    write_text("pasted by hikae").unwrap();
    let last = LAST_SELF_WRITE_SEQ.load(Ordering::SeqCst);
    let r = read_clipboard_gated(|h| if h.sequence == last { Err(()) } else { Ok(()) }).unwrap();
    assert!(matches!(r, ReadOutcome::Declined(())), "own write must be recognised");
    raw_set(&[(CF_UNICODETEXT, utf16z("someone else"))]);
    let r = read_clipboard_gated(|h| if h.sequence == last { Err(()) } else { Ok(()) }).unwrap();
    let ReadOutcome::Read(clip) = r else { panic!("an external copy must be read") };
    assert_eq!(clip.text.as_deref(), Some("someone else"));
}

fn dib_header(w: i32, h: i32) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&w.to_le_bytes());
    d.extend_from_slice(&h.to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&[0; 24]);
    d
}

#[test]
#[ignore]
fn image_header_over_the_size_guard_is_not_copied() {
    // Claims 20000x20000 (1.6 GB of RGBA) but holds only a header: rejected from the
    // header alone; the text is kept.
    raw_set(&[(CF_UNICODETEXT, utf16z("caption")), (CF_DIB, dib_header(20_000, 20_000))]);
    let clip = read_clipboard().unwrap();
    assert!(clip.image.is_none());
    assert_eq!(clip.text.as_deref(), Some("caption"));
}

/// A real 1x1 PNG whose IHDR is patched to claim `w`x`h` (CRC not fixed: it must never
/// reach the decoder).
fn png_claiming(w: u32, h: u32) -> Vec<u8> {
    let mut b = red_png(1, 1);
    b[16..20].copy_from_slice(&w.to_be_bytes());
    b[20..24].copy_from_slice(&h.to_be_bytes());
    b
}

#[test]
#[ignore]
fn huge_png_header_rejected_before_copy() {
    // 20000x20000 is 1.6 GB of RGBA: rejected from the IHDR alone; the text is kept.
    raw_set(&[(CF_UNICODETEXT, utf16z("caption")), (register("PNG"), png_claiming(20_000, 20_000))]);
    let clip = read_clipboard().unwrap();
    assert!(clip.image.is_none());
    assert_eq!(clip.text.as_deref(), Some("caption"));
}

#[test]
#[ignore]
fn reads_a_4k_dib() {
    let (w, h) = (3840usize, 2160usize);
    let mut dib = dib_header(w as i32, h as i32);
    dib.resize(40 + w * h * 4, 0x80);
    raw_set(&[(CF_DIB, dib)]);
    let img = read_clipboard().unwrap().image.expect("4K image read");
    assert_eq!(img.dimensions(), (w as u32, h as u32));
}

/// Paste queue: each read of the clipboard (a "paste" from this process) renders the armed
/// item; after the settle window the next one is armed; after the last the queue ends and
/// the clipboard keeps that item, fully rendered and marked private.
#[test]
#[ignore]
fn paste_queue_serves_items_in_order() {
    use hikae_lib::queue::{self, QueueHooks};
    use std::sync::{Arc, Mutex};

    let texts = ["queue item one", "queue item two"];
    let pasted = Arc::new(Mutex::new(Vec::new()));
    let seen = pasted.clone();
    let hooks = QueueHooks {
        load: Box::new(move |id| Ok(texts.get(id as usize).map(|t| Payload::Text(t.to_string())))),
        on_status: Box::new(|_| {}),
        on_pasted: Box::new(move |id| seen.lock().unwrap().push(id)),
    };
    let status = queue::start(vec![0, 1], hooks).unwrap();
    assert_eq!((status.active, status.next, status.total), (true, 1, 2));
    assert!(queue::owns_clipboard());

    let first = read_clipboard().unwrap();
    assert_eq!(first.text.as_deref(), Some("queue item one"));
    assert!(first.flags.exclude_monitor);
    assert_eq!(first.flags.can_include_history, Some(0));
    assert_eq!(first.flags.can_upload_cloud, Some(0));

    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(queue::status().next, 2);
    assert_eq!(read_clipboard().unwrap().text.as_deref(), Some("queue item two"));

    std::thread::sleep(Duration::from_millis(400));
    assert!(!queue::status().active, "finished after the last item");
    assert!(!queue::owns_clipboard());
    assert_eq!(read_clipboard().unwrap().text.as_deref(), Some("queue item two"));
    assert_eq!(*pasted.lock().unwrap(), [0, 1]);
}

/// Paste queue: an item gone before its turn (deleted, or an expired secret) is skipped,
/// and "N of M" still counts the original picks.
#[test]
#[ignore]
fn paste_queue_skips_a_missing_item() {
    use hikae_lib::queue::{self, QueueHooks};

    let texts = ["queue item one", "queue item two"];
    let hooks = QueueHooks {
        // Id 9 is gone.
        load: Box::new(move |id| Ok(texts.get(id as usize).map(|t| Payload::Text(t.to_string())))),
        on_status: Box::new(|_| {}),
        on_pasted: Box::new(|_| {}),
    };
    let status = queue::start(vec![0, 9, 1], hooks).unwrap();
    assert_eq!((status.active, status.next, status.total), (true, 1, 3));
    assert_eq!(read_clipboard().unwrap().text.as_deref(), Some("queue item one"));

    std::thread::sleep(Duration::from_millis(400));
    assert_eq!((queue::status().next, queue::status().total), (3, 3), "item 2 skipped");
    assert_eq!(read_clipboard().unwrap().text.as_deref(), Some("queue item two"));

    std::thread::sleep(Duration::from_millis(400));
    assert!(!queue::status().active, "finished after the last item");
}

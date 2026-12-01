//! Windows clipboard integration tests. They overwrite the real clipboard, so they are
//! `#[ignore]`d; run with `--ignored --test-threads=1`.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use hikae_lib::clipboard::{ClipError, read_clipboard, spawn_watcher, write_payload, write_text};
use hikae_lib::model::Payload;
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

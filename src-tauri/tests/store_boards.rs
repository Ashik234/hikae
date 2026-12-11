mod common;

use common::temp_store;
use hikae_lib::model::{ItemKind, Payload};
use hikae_lib::store::*;

fn item(kind: ItemKind, s: &str) -> NewItem {
    NewItem { kind, payload: Payload::Text(s.into()), color: None, source_app: None, secret: None }
}

fn pinned_id(s: &Store) -> i64 {
    s.list_boards().unwrap().into_iter().find(|b| b.is_system && !b.is_snippets).unwrap().id
}

fn snippets_id(s: &Store) -> i64 {
    s.list_boards().unwrap().into_iter().find(|b| b.is_snippets).unwrap().id
}

fn invalid_msg<T: std::fmt::Debug>(r: Result<T, StoreError>) -> String {
    match r {
        Err(StoreError::Invalid(m)) => m,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn pinned_cannot_be_deleted() {
    let t = temp_store();
    let s = &t.store;
    let id = pinned_id(s);
    assert_eq!(invalid_msg(s.delete_board(id)), "a built-in board cannot be deleted");
    assert!(s.list_boards().unwrap().iter().any(|b| b.id == id));
}

#[test]
fn pinned_id_is_the_system_board_that_is_not_snippets() {
    let t = temp_store();
    let s = &t.store;
    let boards = s.list_boards().unwrap();
    let pinned = boards.iter().find(|b| b.id == pinned_id(s)).unwrap();
    assert_eq!(pinned.name, "Pinned");
    assert_ne!(pinned_id(s), snippets_id(s));
}

#[test]
fn snippets_cannot_be_deleted_but_can_be_renamed() {
    let t = temp_store();
    let s = &t.store;
    let id = snippets_id(s);
    assert_eq!(invalid_msg(s.delete_board(id)), "a built-in board cannot be deleted");
    s.rename_board(id, "Clips").unwrap();
    let b = s.list_boards().unwrap().into_iter().find(|b| b.id == id).unwrap();
    assert_eq!(b.name, "Clips");
    assert!(b.is_system && b.is_snippets);
}

#[test]
fn pinned_can_be_renamed() {
    let t = temp_store();
    let s = &t.store;
    let id = pinned_id(s);
    s.rename_board(id, "Favourites").unwrap();
    let b = s.list_boards().unwrap().into_iter().find(|b| b.id == id).unwrap();
    assert_eq!(b.name, "Favourites");
    assert!(b.is_system && !b.is_snippets);
}

/// Quick paste and snippet expansion find the system boards by id, never by name.
#[test]
fn renamed_system_boards_are_still_found_by_id() {
    let t = temp_store();
    let s = &t.store;
    let (pinned, snippets) = (pinned_id(s), snippets_id(s));
    s.rename_board(pinned, "Snippets old").unwrap();
    s.rename_board(snippets, "Pinned").unwrap();
    assert_eq!(hikae_lib::quickpaste::board_for(None, &s.list_boards().unwrap()), Some(pinned));
    assert_eq!(s.snippets_board_id().unwrap(), Some(snippets));
    let id = s.insert_or_bump(item(ItemKind::Text, "Hi {date}"), 1).unwrap().id;
    s.add_to_board(id, snippets).unwrap();
    assert!(s.is_snippet(id).unwrap());
}

#[test]
fn user_board_rename_still_works() {
    let t = temp_store();
    let s = &t.store;
    let w = s.create_board("Work").unwrap();
    assert!(!w.is_snippets);
    s.rename_board(w.id, "Office").unwrap();
    let b = s.list_boards().unwrap().into_iter().find(|b| b.id == w.id).unwrap();
    assert_eq!(b.name, "Office");
    assert!(!b.is_system && !b.is_snippets);
}

#[test]
fn is_snippet_only_for_text_kinds_on_the_board() {
    let t = temp_store();
    let s = &t.store;
    let snippets = snippets_id(s);
    let work = s.create_board("Work").unwrap().id;
    let text = s.insert_or_bump(item(ItemKind::Text, "a reply"), 1).unwrap().id;
    s.add_to_board(text, work).unwrap();
    assert!(!s.is_snippet(text).unwrap(), "only on Work");
    s.add_to_board(text, snippets).unwrap();
    assert!(s.is_snippet(text).unwrap());
    s.remove_from_board(text, snippets).unwrap();
    assert!(!s.is_snippet(text).unwrap(), "removed from Snippets");
    for (kind, body) in [
        (ItemKind::Link, "https://example.com"),
        (ItemKind::Color, "#112233"),
        (ItemKind::Json, "{\"a\": 1}"),
        (ItemKind::Code, "fn main() {}"),
    ] {
        let id = s.insert_or_bump(item(kind, body), 2).unwrap().id;
        s.add_to_board(id, snippets).unwrap();
        assert!(s.is_snippet(id).unwrap(), "{kind:?}");
    }
    let img = {
        let im = image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        im.write_to(&mut out, image::ImageFormat::Png).unwrap();
        Payload::Image { png: out.into_inner(), width: 2, height: 2 }
    };
    let image = s
        .insert_or_bump(NewItem { kind: ItemKind::Image, payload: img, color: None, source_app: None, secret: None }, 3)
        .unwrap()
        .id;
    s.add_to_board(image, snippets).unwrap();
    assert!(!s.is_snippet(image).unwrap(), "an image is never a snippet");
    assert!(!s.is_snippet(999).unwrap());
}

#[test]
fn board_names_unique_and_trimmed() {
    let t = temp_store();
    let s = &t.store;
    let w = s.create_board("  Work  ").unwrap();
    assert_eq!(w.name, "Work");
    assert!(!w.is_system);
    assert!(matches!(s.create_board("Work"), Err(StoreError::Invalid(_))));
    assert!(matches!(s.create_board("   "), Err(StoreError::Invalid(_))));
    let p = s.create_board("Personal").unwrap();
    assert!(matches!(s.rename_board(p.id, " Work "), Err(StoreError::Invalid(_))));
    s.rename_board(p.id, " Home ").unwrap();
    assert!(s.list_boards().unwrap().iter().any(|b| b.name == "Home"));
}

#[test]
fn deleting_board_keeps_items() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(item(ItemKind::Text, "keep me"), 1).unwrap().id;
    let b = s.create_board("Temp").unwrap();
    s.add_to_board(id, b.id).unwrap();
    s.delete_board(b.id).unwrap();
    let d = s.item_detail(id).unwrap().unwrap();
    assert!(d.summary.board_ids.is_empty());
}

#[test]
fn add_to_board_is_idempotent_and_remove_works() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(item(ItemKind::Text, "x"), 1).unwrap().id;
    let b = s.create_board("B").unwrap();
    s.add_to_board(id, b.id).unwrap();
    s.add_to_board(id, b.id).unwrap();
    let count = |s: &Store| s.list_boards().unwrap().into_iter().find(|x| x.id == b.id).unwrap().item_count;
    assert_eq!(count(s), 1);
    s.remove_from_board(id, b.id).unwrap();
    assert_eq!(count(s), 0);
    s.remove_from_board(id, b.id).unwrap();
}

#[test]
fn reorder_boards_sets_positions() {
    let t = temp_store();
    let s = &t.store;
    let a = s.create_board("A").unwrap();
    let b = s.create_board("B").unwrap();
    let p = pinned_id(s);
    let sn = snippets_id(s);
    s.reorder_boards(&[b.id, p, a.id, sn]).unwrap();
    let ids: Vec<i64> = s.list_boards().unwrap().iter().map(|x| x.id).collect();
    assert_eq!(ids, vec![b.id, p, a.id, sn]);
}

#[test]
fn pending_queues_drain_after_set() {
    let t = temp_store();
    let s = &t.store;
    let l = s.insert_or_bump(item(ItemKind::Link, "https://example.com"), 1).unwrap().id;
    s.insert_or_bump(item(ItemKind::Text, "not a link"), 2).unwrap();
    let img = {
        let im = image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        im.write_to(&mut out, image::ImageFormat::Png).unwrap();
        Payload::Image { png: out.into_inner(), width: 2, height: 2 }
    };
    let i = s
        .insert_or_bump(NewItem { kind: ItemKind::Image, payload: img, color: None, source_app: None, secret: None }, 3)
        .unwrap()
        .id;

    assert_eq!(s.pending_links(10).unwrap(), vec![(l, "https://example.com".to_string())]);
    assert_eq!(s.pending_ocr(10).unwrap(), vec![i]);

    s.set_link_meta(l, LinkMetaRow { title: None, favicon_png: None, status: "failed".into() }, 4)
        .unwrap();
    s.set_ocr(i, OcrRow { text: String::new(), lang: "en".into(), status: "unavailable".into(), words: None }, 5)
        .unwrap();
    assert!(s.pending_links(10).unwrap().is_empty());
    assert!(s.pending_ocr(10).unwrap().is_empty());
}

#[test]
fn board_item_ids_in_display_order() {
    let t = temp_store();
    let s = &t.store;
    let board = s.create_board("Work").unwrap();
    let ids: Vec<i64> = ["a", "b", "c"]
        .iter()
        .map(|x| s.insert_or_bump(item(ItemKind::Text, x), 1).unwrap().id)
        .collect();
    for id in &ids {
        s.add_to_board(*id, board.id).unwrap();
    }
    assert_eq!(s.board_item_ids(board.id).unwrap(), vec![ids[2], ids[1], ids[0]]);
    // Copying the first item again brings it to the front.
    s.insert_or_bump(item(ItemKind::Text, "a"), 10).unwrap();
    assert_eq!(s.board_item_ids(board.id).unwrap(), vec![ids[0], ids[2], ids[1]]);
    assert!(s.board_item_ids(9999).unwrap().is_empty());
}

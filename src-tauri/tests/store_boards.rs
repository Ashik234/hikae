mod common;

use common::temp_store;
use hikae_lib::model::{ItemKind, Payload};
use hikae_lib::store::*;

fn item(kind: ItemKind, s: &str) -> NewItem {
    NewItem { kind, payload: Payload::Text(s.into()), color: None, source_app: None, secret: None }
}

fn pinned_id(s: &Store) -> i64 {
    s.list_boards().unwrap().into_iter().find(|b| b.is_system).unwrap().id
}

#[test]
fn pinned_cannot_be_deleted() {
    let t = temp_store();
    let s = &t.store;
    let id = pinned_id(s);
    assert!(matches!(s.delete_board(id), Err(StoreError::Invalid(_))));
    assert!(s.list_boards().unwrap().iter().any(|b| b.id == id));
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
    s.reorder_boards(&[b.id, p, a.id]).unwrap();
    let ids: Vec<i64> = s.list_boards().unwrap().iter().map(|x| x.id).collect();
    assert_eq!(ids, vec![b.id, p, a.id]);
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
fn board_item_ids_in_position_order() {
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
    assert_eq!(s.board_item_ids(board.id).unwrap(), ids);
    // Re-adding the first item moves it to the end.
    s.remove_from_board(ids[0], board.id).unwrap();
    s.add_to_board(ids[0], board.id).unwrap();
    assert_eq!(s.board_item_ids(board.id).unwrap(), vec![ids[1], ids[2], ids[0]]);
    assert!(s.board_item_ids(9999).unwrap().is_empty());
}

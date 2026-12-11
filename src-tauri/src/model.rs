use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What sort of secret the detector thinks a text is. Drives the list label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SecretKind {
    ApiKey,
    Token,
    Card,
    PrivateKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Text,
    Link,
    Color,
    Json,
    Code,
    Image,
    /// Copied files: their paths only, one per line in the stored text.
    File,
}

/// Library filter. `Code` matches both `Code` and `Json` items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    All,
    Links,
    Images,
    Code,
    Colors,
    Files,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    pub id: i64,
    pub kind: ItemKind,
    /// First 500 chars of text; OCR snippet for images.
    pub preview: String,
    /// Link page title.
    pub title: Option<String>,
    /// Link host.
    pub domain: Option<String>,
    pub has_favicon: bool,
    /// Normalized color value for swatch.
    pub color: Option<String>,
    pub image_size: Option<(u32, u32)>,
    pub source_app: Option<String>,
    /// Unix ms.
    pub last_copied_at: i64,
    /// Pastes from Hikae.
    pub use_count: i64,
    /// Copies: 1 for the first, plus one for each duplicate copy.
    pub copy_count: i64,
    pub board_ids: Vec<i64>,
    /// Stored size: PNG bytes for images, UTF-8 bytes for text.
    pub byte_size: i64,
    /// Set when the text looks like a secret; the list shows a mask instead of the text.
    pub secret: Option<SecretKind>,
    /// Unix ms at which a secret is deleted; `None` = it stays.
    pub expires_at: Option<i64>,
    /// The link as copied, before tracking was cleaned from it.
    pub original: Option<String>,
    /// How many tracking parameters were removed from the link.
    pub cleaned: Option<u32>,
    /// A file item's row fields; `None` for other kinds.
    pub files: Option<FileSummary>,
}

/// What a file item's row shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSummary {
    /// The first file's name (the last part of its path).
    pub first_name: String,
    /// The folder holding the first file.
    pub first_folder: String,
    /// How many paths the item keeps.
    pub count: u32,
    /// How many more paths the copy had that were not kept (over the cap).
    pub dropped: u32,
}

/// One path of a file item, as its preview lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub folder: String,
    /// Whether the path exists now (checked when the detail is read, not at capture).
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    pub summary: ItemSummary,
    pub text: Option<String>,
    pub ocr_text: Option<String>,
    pub ocr_status: Option<String>,
    /// `None`: not scanned for word boxes yet. `Some(vec![])`: scanned, no words found.
    pub ocr_words: Option<Vec<OcrWordBox>>,
    /// Every path of a file item, in order; `None` for other kinds.
    pub files: Option<Vec<FileEntry>>,
    /// The QR codes read from an image; `None` when not scanned yet or none were found.
    pub qr: Option<QrInfo>,
}

/// The text of the QR codes in an image (joined with line breaks). A secret code (a token, a
/// Wi-Fi password) has `text: None`; `reveal_qr` returns it on request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrInfo {
    pub text: Option<String>,
    pub secret: bool,
}

/// One recognized word; coordinates are in original image pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrWordBox {
    pub t: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub position: i64,
    pub is_system: bool,
    /// The Snippets system board (the one `app_state.snippets_board` names).
    pub is_snippets: bool,
    pub item_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payload {
    Text(String),
    Image { png: Vec<u8>, width: u32, height: u32 },
    Files(Vec<PathBuf>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detected {
    pub kind: ItemKind,
    pub color: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_detail_serializes_ocr_words_camel_case() {
        let summary = ItemSummary {
            id: 1,
            kind: ItemKind::Image,
            preview: String::new(),
            title: None,
            domain: None,
            has_favicon: false,
            color: None,
            image_size: None,
            source_app: None,
            last_copied_at: 0,
            use_count: 0,
            copy_count: 1,
            board_ids: vec![],
            byte_size: 0,
            secret: None,
            expires_at: None,
            original: None,
            cleaned: None,
            files: None,
        };
        let d = ItemDetail {
            summary,
            text: None,
            ocr_text: None,
            ocr_status: None,
            ocr_words: Some(vec![OcrWordBox { t: "a".into(), x: 1.0, y: 2.0, w: 3.0, h: 4.0 }]),
            files: None,
            qr: Some(QrInfo { text: None, secret: true }),
        };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"ocrWords\""), "{json}");
        assert!(json.contains("\"t\":\"a\""), "{json}");
        assert!(json.contains("\"qr\":{\"text\":null,\"secret\":true}"), "{json}");
    }
}

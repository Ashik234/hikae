use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Text,
    Link,
    Color,
    Json,
    Code,
    Image,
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
    pub use_count: i64,
    pub board_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    pub summary: ItemSummary,
    pub text: Option<String>,
    pub ocr_text: Option<String>,
    pub ocr_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub position: i64,
    pub is_system: bool,
    pub item_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payload {
    Text(String),
    Image { png: Vec<u8>, width: u32, height: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detected {
    pub kind: ItemKind,
    pub color: Option<String>,
}

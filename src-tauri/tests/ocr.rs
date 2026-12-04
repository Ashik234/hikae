use hikae_lib::ocr::{OcrOutcome, ocr_available, recognize};

#[test]
fn recognizes_fixture_text() {
    if !ocr_available() {
        println!("skipping recognizes_fixture_text: no Windows OCR recognizer is installed");
        return;
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ocr-hello.png");
    let img = image::open(path).unwrap().to_rgba8();
    let (width, height) = (img.width() as f32, img.height() as f32);
    match recognize(&img).unwrap() {
        OcrOutcome::Text { text, lang, words } => {
            assert!(text.contains("OCR test 42"), "unexpected OCR text: {text:?}");
            assert!(!lang.is_empty());
            // The only check of the assumption that BoundingRect is in bitmap pixels (and is
            // scaled back to the original image): every box lies within the image.
            assert!(!words.is_empty(), "no word boxes");
            const SLACK: f32 = 1.0; // rounding in the engine and in the scale-back
            for (i, b) in words.iter().enumerate() {
                assert!(b.w > 0.0 && b.h > 0.0, "box {i} is empty");
                assert!(b.x >= -SLACK && b.y >= -SLACK, "box {i} starts outside the image");
                assert!(
                    b.x + b.w <= width + SLACK && b.y + b.h <= height + SLACK,
                    "box {i} ends outside the {width}x{height} image"
                );
            }
        }
        OcrOutcome::Unavailable => panic!("ocr_available() was true but recognize found no engine"),
    }
}

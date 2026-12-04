use hikae_lib::ocr::{OcrOutcome, ocr_available, recognize};

#[test]
fn recognizes_fixture_text() {
    if !ocr_available() {
        println!("skipping recognizes_fixture_text: no Windows OCR recognizer is installed");
        return;
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ocr-hello.png");
    let img = image::open(path).unwrap().to_rgba8();
    match recognize(&img).unwrap() {
        OcrOutcome::Text { text, lang, .. } => {
            assert!(text.contains("OCR test 42"), "unexpected OCR text: {text:?}");
            assert!(!lang.is_empty());
        }
        OcrOutcome::Unavailable => panic!("ocr_available() was true but recognize found no engine"),
    }
}

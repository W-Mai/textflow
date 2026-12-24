use super::*;

#[test]
fn arabic_forms_have_consistent_advance() {
    assert_eq!(arabic_form('ب', 2), Some(0xFE91));
    assert_eq!(
        DemoFont.glyph_advance(GlyphId::new('ب' as u16)).unwrap(),
        DemoFont.glyph_advance(GlyphId::new(0xFE91)).unwrap()
    );
}

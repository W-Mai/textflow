#[cfg(feature = "script-arabic")]
mod arabic_proofs {
    use crate::bidi::Direction;
    use crate::shaping::{GlyphBuffer, GlyphId, GlyphMask, ShapeRequest, ShapedGlyph, TextRange};
    use crate::shaping_math;
    use crate::unicode::Script;

    use super::super::{assign_joining_masks, FINA, INIT, ISOL, MEDI};

    fn check_arabic_joining(text: &str) {
        let mut chars = ['\0'; 4];
        let mut storage = [ShapedGlyph::default(); 4];
        let mut count = 0usize;
        for (start, ch) in text.char_indices() {
            let end = start + ch.len_utf8();
            chars[count] = ch;
            storage[count] = ShapedGlyph::new(
                GlyphId::new(ch as u16),
                TextRange::new(start as u32, end as u32),
            );
            count += 1;
        }

        let request =
            ShapeRequest::new(text, 0..text.len(), Direction::RightToLeft, Script::Arabic);
        let mut glyphs = GlyphBuffer::new(&mut storage[..count], count).unwrap();
        let joined = assign_joining_masks(&request, &mut glyphs).unwrap();

        let mut any_joined = false;
        let mut non_transparent = [0usize; 4];
        let mut nt_len = 0usize;

        for i in 0..count {
            let mask = glyphs.mask(i).unwrap();
            let class = shaping_math::arabic_joining_u32(chars[i] as u32);
            let is_unsafe = glyphs.get(i).unwrap().unsafe_to_break();

            // Disjoint single-bit positional masks (or NONE for transparent marks).
            assert!(
                mask == GlyphMask::NONE
                    || mask == ISOL
                    || mask == INIT
                    || mask == MEDI
                    || mask == FINA
            );
            assert!(mask.bits().count_ones() <= 1);

            if class == shaping_math::ARABIC_JOINING_TRANSPARENT {
                assert_eq!(mask, GlyphMask::NONE);
                assert!(!is_unsafe);
            } else {
                assert_ne!(mask, GlyphMask::NONE);
                let glyph_joined = mask != ISOL;
                assert_eq!(is_unsafe, glyph_joined);
                any_joined |= glyph_joined;
                non_transparent[nt_len] = i;
                nt_len += 1;
            }
        }

        assert_eq!(joined, any_joined);

        if nt_len > 0 {
            let first_mask = glyphs.mask(non_transparent[0]).unwrap();
            assert!(first_mask == ISOL || first_mask == INIT);
            let last_mask = glyphs.mask(non_transparent[nt_len - 1]).unwrap();
            assert!(last_mask == ISOL || last_mask == FINA);
        }

        // Joining across every adjacent pair of non-transparent letters must be symmetric.
        for k in 0..nt_len.saturating_sub(1) {
            let left = glyphs.mask(non_transparent[k]).unwrap();
            let right = glyphs.mask(non_transparent[k + 1]).unwrap();
            let left_joins_next = left == INIT || left == MEDI;
            let right_joins_prev = right == FINA || right == MEDI;
            assert_eq!(left_joins_next, right_joins_prev);
        }
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn proof_arabic_joining_masks_disjoint_and_symmetric() {
        let tag: u8 = kani::any();
        kani::assume(tag < 10);
        match tag {
            0 => check_arabic_joining("ب"),
            1 => check_arabic_joining("ا"),
            2 => check_arabic_joining("\u{064E}"),
            3 => check_arabic_joining("بب"),
            4 => check_arabic_joining("با"),
            5 => check_arabic_joining("اب"),
            6 => check_arabic_joining("بسب"),
            7 => check_arabic_joining("ب\u{064E}س"),
            8 => check_arabic_joining("ب\u{0650}ا"),
            _ => check_arabic_joining("ب!س "),
        }
    }
}

#[cfg(feature = "script-devanagari")]
mod devanagari_proofs {
    use crate::bidi::Direction;
    use crate::shaping::{GlyphBuffer, GlyphId, ShapeRequest, ShapedGlyph, TextRange};
    use crate::unicode::Script;

    use super::super::reorder_devanagari_prebase_matra;

    fn check_devanagari_permutation(text: &str) {
        let mut storage = [ShapedGlyph::default(); 4];
        let mut count = 0usize;
        for (start, ch) in text.char_indices() {
            let end = start + ch.len_utf8();
            storage[count] = ShapedGlyph::new(
                GlyphId::new(count as u16),
                TextRange::new(start as u32, end as u32),
            );
            count += 1;
        }
        let before = storage;

        let request = ShapeRequest::new(
            text,
            0..text.len(),
            Direction::LeftToRight,
            Script::Devanagari,
        );
        let mut glyphs = GlyphBuffer::new(&mut storage[..count], count).unwrap();
        reorder_devanagari_prebase_matra(&request, &mut glyphs);

        assert_eq!(glyphs.len(), count);
        let mut seen = [false; 4];
        for glyph in glyphs.glyphs() {
            let idx = glyph.glyph_id().value() as usize;
            assert!(idx < count);
            assert!(!seen[idx]);
            seen[idx] = true;
            assert_eq!(*glyph, before[idx]);
        }
        for i in 0..count {
            assert!(seen[i]);
        }
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn proof_devanagari_prebase_matra_is_permutation() {
        let tag: u8 = kani::any();
        kani::assume(tag < 10);
        match tag {
            0 => check_devanagari_permutation("\u{0915}"),
            1 => check_devanagari_permutation("\u{0915}\u{093F}"),
            2 => check_devanagari_permutation("\u{0915}\u{093E}"),
            3 => check_devanagari_permutation("\u{093F}\u{0915}"),
            4 => check_devanagari_permutation("\u{0915}\u{094D}\u{0938}\u{093F}"),
            5 => check_devanagari_permutation("\u{0915}\u{094D}\u{0930}\u{093F}"),
            6 => check_devanagari_permutation("\u{0930}\u{094D}\u{0915}\u{093F}"),
            7 => check_devanagari_permutation("\u{0915} \u{093F}"),
            8 => check_devanagari_permutation("\u{0915}\u{093F}\u{0938}\u{093F}"),
            _ => check_devanagari_permutation(" \u{093F} "),
        }
    }
}

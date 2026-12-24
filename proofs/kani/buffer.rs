use super::SliceWriter;

#[kani::proof]
#[kani::unwind(7)]
fn proof_slice_writer_exact_capacity_and_overflow_isolation() {
    let sentinel: u16 = kani::any();
    let mut backing = [sentinel; 4];
    let cap: usize = kani::any();
    kani::assume(cap <= backing.len());

    let pushes: usize = kani::any();
    kani::assume(pushes <= 5);
    let values: [u16; 5] = kani::any();
    let mutate_last: [bool; 5] = kani::any();
    let mut expected = [0u16; 4];

    {
        let mut writer = SliceWriter::new(&mut backing[..cap]);
        assert!(writer.last_mut().is_none());
        #[cfg(feature = "shaping")]
        {
            assert_eq!(writer.required(), 0);
            assert!(writer.written_mut().is_empty());
        }

        for i in 0..pushes {
            writer.push(values[i]);
            if i < cap {
                expected[i] = values[i];
                let last = writer.last_mut().unwrap();
                assert_eq!(*last, values[i]);
                if mutate_last[i] {
                    *last = values[i].wrapping_add(1);
                    expected[i] = *last;
                }
            } else {
                // Once overflowed, `last_mut` must never alias or corrupt an in-bounds slot.
                assert!(writer.last_mut().is_none());
            }

            #[cfg(feature = "shaping")]
            {
                assert_eq!(writer.required(), i + 1);
                let written = writer.written_mut();
                let written_len = (i + 1).min(cap);
                assert_eq!(written.len(), written_len);
                for j in 0..written_len {
                    assert_eq!(written[j], expected[j]);
                }
            }
        }

        match writer.finish() {
            Ok(slice) => {
                assert!(pushes <= cap);
                assert_eq!(slice.len(), pushes);
                for j in 0..pushes {
                    assert_eq!(slice[j], expected[j]);
                }
            }
            Err(required) => {
                assert!(pushes > cap);
                assert_eq!(required, pushes);
            }
        }
    }

    let written_len = pushes.min(cap);
    for j in 0..written_len {
        assert_eq!(backing[j], expected[j]);
    }
    for j in written_len..backing.len() {
        assert_eq!(backing[j], sentinel);
    }
}

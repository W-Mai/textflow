use super::*;

#[test]
fn reports_exact_required_capacity_after_overflow() {
    let mut output = [0; 1];
    let mut writer = SliceWriter::new(&mut output);
    writer.push(1);
    writer.push(2);

    assert_eq!(writer.finish(), Err(2));
    assert_eq!(output, [1]);
}

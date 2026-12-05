use super::{callbacks::RawVadInterval, progress::RawProgress};
use std::mem::{align_of, offset_of, size_of};

#[test]
fn native_records_match_header_compiled_fixture_layout() {
    assert_eq!(size_of::<i32>(), 4);
    assert_eq!(size_of::<RawProgress>(), 32);
    assert_eq!(align_of::<RawProgress>(), 8);
    assert_eq!(offset_of!(RawProgress, stage), 0);
    assert_eq!(offset_of!(RawProgress, completed), 8);
    assert_eq!(offset_of!(RawProgress, total), 16);
    assert_eq!(offset_of!(RawProgress, fraction), 24);
    assert_eq!(size_of::<RawVadInterval>(), 16);
    assert_eq!(align_of::<RawVadInterval>(), 8);
    assert_eq!(offset_of!(RawVadInterval, start_seconds), 0);
    assert_eq!(offset_of!(RawVadInterval, end_seconds), 8);
}

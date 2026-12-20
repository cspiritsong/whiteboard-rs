use chrono::{FixedOffset, Utc};
use whiteboard_rs::pystr::format_minute;
use whiteboard_rs::store::new_entry_id;

#[test]
fn fixed_offset_east() {
    let zone = FixedOffset::east_opt(8 * 3600).unwrap();
    assert_eq!(
        format_minute(1700000000, &zone).as_deref(),
        Some("2023-11-15 06:13")
    );
}

#[test]
fn fixed_offset_west() {
    let zone = FixedOffset::west_opt(5 * 3600).unwrap();
    assert_eq!(
        format_minute(1700000000, &zone).as_deref(),
        Some("2023-11-14 17:13")
    );
}

#[test]
fn out_of_range_is_none() {
    assert_eq!(format_minute(i64::MAX, &Utc), None);
}

#[test]
fn entry_id_uuid_rules() {
    let ids: Vec<String> = (0..50).map(|_| new_entry_id().unwrap()).collect();
    for id in &ids {
        assert_eq!(id.len(), 13, "{id}");
        assert!(id.starts_with('w'), "{id}");
        assert!(
            id.chars()
                .skip(1)
                .all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{id}"
        );
    }
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 50);
    assert!(ids.iter().any(|id| !id.ends_with('4')));
}

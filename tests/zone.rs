//! An offer's zones are the family's zone type from `caiz`, not a local copy.

#[test]
fn offer_zones_are_caiz_zones() {
    let zones: Vec<caib::model::Zone> = caiz::ALL.to_vec();
    assert_eq!(zones, caiz::ALL);
}

#[test]
fn a_zone_is_its_name_and_no_table() {
    assert!(serde_json::from_str::<caib::model::Zone>(r#"{"public":null}"#).is_err());
}

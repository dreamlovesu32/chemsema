use chemsema_engine::Engine;
use serde_json::json;

#[test]
fn new_bands_follow_draft_range_and_lane_in_display_space() {
    for (unit, start, end, mid) in [
        (1, 100, 10000, 1000.),
        (2, 10000, 100, 1000.),
        (0, -20, 120, 50.),
        (3, 120, -20, 50.),
    ] {
        let mut draft = json!({"startRange":start,"endRange":end,"unitId":unit,
            "lanes":[{"bands":[{"value":mid}]},{"bands":[]}]});
        let original = draft.clone();
        assert_eq!(
            Engine::suggest_chromatography_value("gel", &draft, 1),
            Some(mid)
        );
        let next = Engine::suggest_chromatography_value("gel", &draft, 0).unwrap();
        assert_ne!(next, mid);
        assert!(next > start.min(end) as f64 && next < start.max(end) as f64);
        assert_eq!(draft, original);
        draft["endRange"] = json!(start);
        assert_eq!(Engine::suggest_chromatography_value("gel", &draft, 1), None);
    }
}
#[test]
fn repeated_spots_fill_distinct_positions_in_the_selected_lane() {
    let mut draft = json!({"lanes":[{"spots":[]},{"spots":[{"rf":0.5}]}]});
    for i in 0..10 {
        let rf = Engine::suggest_chromatography_value("tlc", &draft, 0).unwrap();
        if i == 0 {
            assert_eq!(rf, 0.15);
        }
        assert!(rf > 0.0 && rf < 1.0);
        let spots = draft["lanes"][0]["spots"].as_array_mut().unwrap();
        assert!(spots.iter().all(|s| s["rf"] != rf));
        spots.push(json!({"rf":rf}));
    }
    assert_eq!(Engine::suggest_chromatography_value("tlc", &draft, 2), None);
    draft["lanes"][1]["spots"][0]["rf"] = json!(null);
    assert_eq!(Engine::suggest_chromatography_value("tlc", &draft, 1), None);
}

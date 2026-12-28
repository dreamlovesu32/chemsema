use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document,
};

const TLC: &str = r#"<CDXML><page id="1"><tlcplate id="2" BoundingBox="10 20 185 204">
<tlclane id="3"><tlcspot id="4" Rf="0.15" Width="327680" Height="327680"/><tlcspot id="5" Rf="0.45" Width="327680" Height="327680"/></tlclane>
<tlclane id="6"><tlcspot id="7" Rf="0.5" Width="327680" Height="327680"/></tlclane>
</tlcplate></page></CDXML>"#;

#[test]
fn multiple_lanes_and_spots_are_not_appended_again_on_save() {
    let mut doc = parse_cdxml_document(TLC, None).unwrap();
    for _ in 0..3 {
        let xml = document_to_cdxml(&doc);
        assert_eq!(xml.matches("<tlclane ").count(), 2);
        assert_eq!(xml.matches("<tlcspot ").count(), 3);
        for rf in ["0.15", "0.45", "0.5"] {
            assert_eq!(xml.matches(&format!("Rf=\"{rf}\"")).count(), 1);
        }
        let reopened = parse_cdxml_document(&xml, None).unwrap();
        doc = parse_cdx_document(&document_to_cdx(&reopened).unwrap(), None).unwrap();
    }
}

#[test]
fn removed_lane_and_spot_stay_removed_after_both_exports() {
    let mut doc = parse_cdx_document(&chemsema_engine::cdxml_to_cdx(TLC).unwrap(), None).unwrap();
    let lanes = doc.objects[0]
        .payload
        .extra
        .get_mut("lanes")
        .unwrap()
        .as_array_mut()
        .unwrap();
    lanes.pop().unwrap();
    lanes[0]["spots"].as_array_mut().unwrap().remove(0);
    for xml in [
        document_to_cdxml(&doc),
        document_to_cdxml(&parse_cdx_document(&document_to_cdx(&doc).unwrap(), None).unwrap()),
    ] {
        assert_eq!(xml.matches("<tlclane ").count(), 1);
        assert_eq!(xml.matches("<tlcspot ").count(), 1);
        assert!(xml.contains("Rf=\"0.45\""));
    }
}

#[test]
fn tlc_border_keeps_stroke_color_separate_from_background_and_spot() {
    let input = r#"<CDXML><colortable><color r="1" g="1" b="1"/><color r="0" g="0" b="0"/><color r="1" g="0" b="0"/><color r="0" g="0" b="1"/></colortable><page id="1">
    <tlcplate id="2" BoundingBox="10 20 185 204" color="4"><tlclane id="3"><tlcspot id="4" Rf="0.5" Width="327680" Height="327680" color="5"/></tlclane></tlcplate></page></CDXML>"#;
    let doc = parse_cdxml_document(input, None).unwrap();
    for d in [
        &doc,
        &parse_cdxml_document(&document_to_cdxml(&doc), None).unwrap(),
        &parse_cdx_document(&document_to_cdx(&doc).unwrap(), None).unwrap(),
    ] {
        let style = d
            .styles
            .values()
            .find(|s| s["kind"] == "shape" && s["fill"] == "#ffffff")
            .unwrap();
        assert_eq!(style["stroke"], "#ff0000");
        assert_eq!(
            d.objects[0].payload.extra["lanes"][0]["spots"][0]["color"],
            "#0000ff"
        );
    }
}

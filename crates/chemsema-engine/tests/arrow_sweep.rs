use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document,
};
#[test]
fn signed_sweep_restores_the_editable_solid_arrow_variant() {
    for (deg, kind, expected) in [
        (120, "Solid", "curved-mirror"),
        (-120, "Solid", "curved"),
        (0, "Solid", "solid"),
        (120, "Hollow", "hollow"),
        (-120, "Hollow", "hollow"),
    ] {
        let source = format!(
            r#"<CDXML><page id="1"><arrow id="2" Head3D="355.9 338.05 0" Tail3D="238.9 338.05 0" LineWidth="2" LineType="Bold" Center3D="297.4 304.28 0" MajorAxisEnd3D="364.95 304.28 0" MinorAxisEnd3D="297.4 371.82 0" ArrowheadHead="Full" ArrowheadTail="HalfLeft" ArrowheadType="{kind}" HeadSize="4500" ArrowheadCenterSize="3938" ArrowheadWidth="1126" AngularSize="{deg}" NoGo="Hash"/></page></CDXML>"#
        );
        let doc = parse_cdxml_document(&source, None).unwrap();
        let xml = document_to_cdxml(&doc);
        let bin = document_to_cdx(&doc).unwrap();
        for d in [
            &doc,
            &parse_cdxml_document(&xml, None).unwrap(),
            &parse_cdx_document(&bin, None).unwrap(),
        ] {
            let h = &d.objects[0].payload.extra["arrowHead"];
            assert_eq!(h["kind"], expected, "{deg} {kind}");
            assert_eq!(h["curve"].as_f64().unwrap_or(0.), deg as f64);
            assert_eq!(h["tail"], "half-left");
            assert_eq!(h["head"], "full");
            assert_eq!(h["noGo"], "hash");
        }
    }
}

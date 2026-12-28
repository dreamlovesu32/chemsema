use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document,
};
#[test]
fn edited_spot_and_band_colors_are_included_in_the_export_palette() {
    let xml = r#"<CDXML><page id="1">
    <tlcplate id="2" BoundingBox="0 0 100 140"><tlclane id="3">
      <tlcspot id="4" Rf="0.4" Width="393216" Height="262144"/>
    </tlclane></tlcplate>
    <gepplate id="5" BoundingBox="135 0 235 140" UnitID="1" StartRange="10" EndRange="100">
      <geplane id="6"><gepband id="7" BandValue="60" Width="655360" Height="196608"/></geplane>
    </gepplate></page></CDXML>"#;
    let mut doc = parse_cdxml_document(xml, None).unwrap();
    for obj in &mut doc.objects {
        if let Some(g) = &mut obj.payload.gel_electrophoresis {
            g.lanes[0].bands[0].color = "#3366cc".into();
            g.lanes[0].bands[0].alpha = 0.4;
        } else if let Some(lanes) = obj.payload.extra.get_mut("lanes") {
            lanes[0]["spots"][0]["color"] = "#a14c2f".into();
            lanes[0]["spots"][0]["alpha"] = 0.6.into();
        }
    }
    let cdxml = document_to_cdxml(&doc);
    let bytes = document_to_cdx(&doc).unwrap();
    for d in [
        parse_cdxml_document(&cdxml, None).unwrap(),
        parse_cdx_document(&bytes, None).unwrap(),
    ] {
        let gel = d
            .objects
            .iter()
            .find_map(|o| o.payload.gel_electrophoresis.as_ref())
            .unwrap();
        let band = &gel.lanes[0].bands[0];
        assert_eq!(band.color.to_lowercase(), "#3366cc");
        assert_eq!(band.alpha, 0.4);
        let lanes = d
            .objects
            .iter()
            .find_map(|o| o.payload.extra.get("lanes"))
            .unwrap();
        let spot = &lanes[0]["spots"][0];
        assert_eq!(spot["color"].as_str().unwrap().to_lowercase(), "#a14c2f");
        assert_eq!(spot["alpha"], 0.6);
    }
}

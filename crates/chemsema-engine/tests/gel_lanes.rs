use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document,
};
#[test]
fn gel_lane_order_and_deletions_survive_import_edit_export() {
    let xml = r#"<CDXML><page id="1">
    <gepplate id="5" BoundingBox="135 0 235 140" UnitID="1" StartRange="10" EndRange="100">
      <geplane id="6"><gepband id="7" BandValue="60" Width="655360" Height="196608"/></geplane>
      <geplane id="8"><gepband id="9" BandValue="20" Width="655360" Height="196608"/>
      <gepband id="10" BandValue="30" Width="655360" Height="196608"/></geplane>
      <geplane id="11"><gepband id="12" BandValue="40" Width="655360" Height="196608"/></geplane>
    </gepplate></page></CDXML>"#;
    let input = parse_cdxml_document(xml, None).unwrap();
    let bin = document_to_cdx(&input).unwrap();
    for mut doc in [input, parse_cdx_document(&bin, None).unwrap()] {
        let lanes = &mut doc.objects[0]
            .payload
            .gel_electrophoresis
            .as_mut()
            .unwrap()
            .lanes;
        lanes.remove(0);
        lanes[0].bands.remove(0);
        lanes.swap(0, 1);
        let cdxml = document_to_cdxml(&doc);
        let bytes = document_to_cdx(&doc).unwrap();
        for d in [
            parse_cdxml_document(&cdxml, None).unwrap(),
            parse_cdx_document(&bytes, None).unwrap(),
        ] {
            let g = d.objects[0].payload.gel_electrophoresis.as_ref().unwrap();
            let values: Vec<Vec<f64>> = g
                .lanes
                .iter()
                .map(|l| l.bands.iter().map(|b| b.value).collect())
                .collect();
            assert_eq!(values, vec![vec![40.], vec![30.]]);
        }
    }
}

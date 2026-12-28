use chemsema_engine::{document_to_cdxml, parse_cdx_document, parse_cdxml_document};

fn property(out: &mut Vec<u8>, tag: u16, data: &[u8]) {
    out.extend(tag.to_le_bytes());
    out.extend((data.len() as u16).to_le_bytes());
    out.extend(data);
}
fn object(out: &mut Vec<u8>, tag: u16, id: u32) {
    out.extend(tag.to_le_bytes());
    out.extend(id.to_le_bytes());
}

// Minimal records with the layout observed in ChemDraw 22.2 binary saves.
fn plate(start: &[u8], axis: f64) -> Vec<u8> {
    let mut out = b"VjCD0100\x04\x03\x02\x01".to_vec();
    out.resize(22, 0);
    object(&mut out, 0x8000, 0);
    object(&mut out, 0x8001, 1);
    object(&mut out, 0x802c, 10);
    for (tag, y, x) in [
        (0x209, 60, 60),
        (0x20a, 60, 180),
        (0x20b, 200, 180),
        (0x20c, 200, 60),
    ] {
        let coords = [(y * 65536i32).to_le_bytes(), (x * 65536i32).to_le_bytes()].concat();
        property(&mut out, tag, &coords);
    }
    property(&mut out, 0xaa4, &[]);
    property(&mut out, 0xab4, &1i32.to_le_bytes());
    property(&mut out, 0xab5, start);
    property(&mut out, 0xab6, &100i32.to_le_bytes());
    property(&mut out, 0xab3, &[]);
    property(&mut out, 0xaba, &axis.to_le_bytes());
    for (id, value, width, height) in [(11, 75i32, 12, 3), (13, 25i32, 10, 4)] {
        object(&mut out, 0x802f, id);
        object(&mut out, 0x802d, id + 1);
        property(&mut out, 0xab8, &value.to_le_bytes());
        if id == 11 {
            property(&mut out, 0xab7, &[]);
            property(&mut out, 0xa08, &128u16.to_le_bytes());
            property(&mut out, 0x306, &0u16.to_le_bytes());
        }
        property(&mut out, 0x812, &(width * 65536i32).to_le_bytes());
        property(&mut out, 0x813, &(height * 65536i32).to_le_bytes());
        out.extend([0; 4]);
    }
    out.extend([0; 10]);
    out
}

#[test]
fn native_gel_is_editable_and_retains_both_bands() {
    let doc = parse_cdx_document(&plate(&10i32.to_le_bytes(), 711.5), None).unwrap();
    let xml = document_to_cdxml(&doc);
    for d in [&doc, &parse_cdxml_document(&xml, None).unwrap()] {
        let gels: Vec<_> = d
            .scene_objects()
            .iter()
            .filter_map(|o| o.payload.gel_electrophoresis.as_ref())
            .collect();
        assert_eq!(gels.len(), 1);
        let g = gels[0];
        assert_eq!(
            (g.unit_id, g.start_range, g.end_range, g.axis_width),
            (1, 10., 100., 711.5)
        );
        assert!(g.show_scale && g.show_borders);
        assert_eq!(g.lanes.len(), 2);
        assert!(g.lanes.iter().all(|l| l.bands.len() == 1));
        let a = &g.lanes[0].bands[0];
        let b = &g.lanes[1].bands[0];
        assert_eq!(
            (a.value, a.width, a.height, a.curve_type),
            (75., 12., 3., 128)
        );
        assert_eq!(
            (b.value, b.width, b.height, b.curve_type),
            (25., 10., 4., 0)
        );
        assert!(a.show_value && !b.show_value);
        assert_eq!(a.alpha, 0.);
        assert!(b.alpha > 0.);
    }
}

#[test]
fn malformed_gel_data_is_not_silently_replaced() {
    for bytes in [
        plate(&[10, 0], 711.5),
        plate(&10i32.to_le_bytes(), f64::NAN),
    ] {
        assert!(parse_cdx_document(&bytes, None).is_err());
    }
}

#[test]
fn generated_marker_stays_inside_plate_and_fixed_point_width_is_exact() {
    let mut bytes = plate(&10i32.to_le_bytes(), 711.5);
    let w = bytes.windows(4).position(|v| v == [0x12, 8, 4, 0]).unwrap() + 4;
    bytes[w..w + 4].copy_from_slice(&616669i32.to_le_bytes());
    let lane = bytes.windows(2).position(|v| v == [0x2f, 0x80]).unwrap();
    let mut marker = Vec::new();
    object(&mut marker, 0x802e, 81);
    property(&mut marker, 0xd00, &[0, 0]);
    property(&mut marker, 8, b"marker");
    object(&mut marker, 0x8006, 82);
    property(&mut marker, 0x200, &[0; 8]);
    property(&mut marker, 0x700, b"\0\0cached label");
    marker.extend([0; 4]);
    bytes.splice(lane..lane, marker);
    let d = parse_cdx_document(&bytes, None).unwrap();
    let objects = d.scene_objects();
    assert_eq!(objects.len(), 1);
    let g = objects[0].payload.gel_electrophoresis.as_ref().unwrap();
    assert_eq!(g.lanes[0].bands[0].width, 616669. / 65536.);
}

#[test]
fn edited_binary_gel_cannot_silently_reuse_input_values() {
    let mut doc = parse_cdx_document(&plate(&10i32.to_le_bytes(), 711.5), None).unwrap();
    doc.objects[0]
        .payload
        .gel_electrophoresis
        .as_mut()
        .unwrap()
        .lanes[0]
        .bands[0]
        .value = 60.;
    let bytes = chemsema_engine::document_to_cdx(&doc).expect("write edited native bands");
    let reopened = parse_cdx_document(&bytes, None).unwrap();
    let g = reopened.objects[0]
        .payload
        .gel_electrophoresis
        .as_ref()
        .unwrap();
    assert_eq!(g.lanes.len(), 2);
    assert_eq!(g.lanes[0].bands[0].value, 60.);
    assert_eq!(g.lanes[1].bands[0].value, 25.);
    assert_eq!(
        g.lanes,
        doc.objects[0]
            .payload
            .gel_electrophoresis
            .as_ref()
            .unwrap()
            .lanes
    );
}

#[test]
fn native_gel_keeps_omitted_curve_default_but_preserves_explicit_zero() {
    let doc = parse_cdx_document(&plate(&10i32.to_le_bytes(), 711.5), None).unwrap();
    let xml = document_to_cdxml(&doc);
    let band = xml
        .split("<gepband ")
        .nth(2)
        .unwrap()
        .split('>')
        .next()
        .unwrap();
    assert!(!band.contains("CurveType="), "{band}");
    for unit in [0, 1] {
        let xml = format!(
            r#"<CDXML><page id="1"><gepplate id="2" BoundingBox="0 0 120 180" UnitID="{unit}" StartRange="10" EndRange="100"><geplane id="3"><gepband id="4" BandValue="75" Width="655360" Height="196608" CurveType="0"/></geplane></gepplate></page></CDXML>"#
        );
        let exported = document_to_cdxml(&parse_cdxml_document(&xml, None).unwrap());
        assert!(exported.contains("CurveType=\"0\""));
    }
}

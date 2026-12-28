use chemsema_engine::{cdxml_to_cdx, document_to_cdx, parse_cdx_document};
fn alpha_input(alpha: &str) -> Vec<u8> {
    let xml = format!(
        r#"<CDXML><page id="1"><tlcplate id="2" BoundingBox="10 20 185 204" alpha="{alpha}"><tlclane id="3"><tlcspot id="4" Rf="0.15" alpha="{alpha}" Width="327680" Height="327680"/></tlclane></tlcplate></page></CDXML>"#
    );
    cdxml_to_cdx(&xml).unwrap()
}
fn check(mut input: Vec<u8>, expected: f64) {
    for _ in 0..3 {
        let doc = parse_cdx_document(&input, None).unwrap();
        let x = &doc.objects[0].payload.extra;
        for actual in [
            x["alpha"].as_f64().unwrap(),
            x["lanes"][0]["spots"][0]["alpha"].as_f64().unwrap(),
        ] {
            assert!(
                (actual - expected).abs() <= 0.5 / 65535. + 1e-12,
                "{actual} vs {expected}"
            );
        }
        input = document_to_cdx(&doc).unwrap();
    }
}
#[test]
fn fractional_opacity_survives_binary_conversion() {
    for n in [0.5, 0.25, 1. / 65535., 0., 1.] {
        check(alpha_input(&n.to_string()), n);
    }
}
fn with_raw_opacity(tag: u16, value: u16) -> Vec<u8> {
    let mut bytes=cdxml_to_cdx(r#"<CDXML><page id="1"><tlcplate id="2" BoundingBox="10 20 185 204"><tlclane id="3"><tlcspot id="4" Rf="0.15" Width="327680" Height="327680"/></tlclane></tlcplate></page></CDXML>"#).unwrap();
    for header in [[0x1d, 0x80, 2, 0, 0, 0], [0x1f, 0x80, 4, 0, 0, 0]] {
        let at = bytes.windows(6).position(|v| v == header).unwrap() + 6;
        bytes.splice(
            at..at,
            [tag.to_le_bytes(), 2u16.to_le_bytes(), value.to_le_bytes()].concat(),
        );
    }
    bytes
}
#[test]
fn native_one_step_alpha_is_not_opaque() {
    check(with_raw_opacity(0x0306, 1), 1. / 65535.);
}
#[test]
fn legacy_one_still_means_opaque_and_larger_values_are_scaled() {
    check(with_raw_opacity(0x0303, 1), 1.);
    check(with_raw_opacity(0x0303, 32768), 32768. / 65535.);
}
#[test]
fn edited_opacity_wins_over_raw_source() {
    for tag in [0x0303, 0x0306] {
        let mut doc = parse_cdx_document(&with_raw_opacity(tag, 1), None).unwrap();
        let x = &mut doc.objects[0].payload.extra;
        x.insert("alpha".into(), 0.25.into());
        x.get_mut("lanes").unwrap()[0]["spots"][0]["alpha"] = 0.25.into();
        check(document_to_cdx(&doc).unwrap(), 0.25);
    }
}

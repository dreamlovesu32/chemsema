use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document, render_document,
    Bond, BondLinePattern, ChemSemaDocument, Engine, Point, RenderPrimitive, RenderRole,
    ResourceData,
};
use serde_json::json;

mod support;
use support::read_optional_cdxml_fixture;

#[test]
fn cdx_export_explicitly_rejects_gel_electrophoresis_for_both_public_paths() {
    let cdxml = r#"<CDXML><page id="1">
        <gepplate id="2" BoundingBox="0 0 120 180" StartRange="0" EndRange="1">
          <geplane id="3" LabelText="1">
            <gepband id="4" BandValue="0.5" Width="655360" Height="196608"/>
          </geplane>
        </gepplate>
      </page></CDXML>"#;
    let document = parse_cdxml_document(cdxml, None).expect("gel CDXML imports");
    assert!(document
        .scene_objects()
        .iter()
        .any(|object| object.payload.gel_electrophoresis.is_some()));

    for result in [
        document_to_cdx(&document),
        chemsema_engine::cdxml_to_cdx(cdxml),
    ] {
        let error = result.expect_err("CDX must not silently discard a gel plate");
        assert!(error.contains("gel electrophoresis"), "{error}");
        assert!(error.contains("CCJS or CDXML"), "{error}");
    }
}

#[test]
fn parse_cdxml_imports_rest_fixture_special_bonds_and_table() {
    let Some(cdxml) = read_optional_cdxml_fixture("rest.cdxml") else {
        return;
    };
    let document = parse_cdxml_document(&cdxml, Some("rest")).expect("rest cdxml should parse");

    let bonds: Vec<_> = document
        .resources
        .values()
        .filter_map(|resource| match &resource.data {
            ResourceData::Fragment(fragment) => Some(fragment.bonds.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(bonds.len(), 2);
    assert!(bonds
        .iter()
        .any(|bond| bond.line_styles.main == BondLinePattern::Wavy));
    assert!(bonds.iter().any(|bond| {
        bond.stereo
            .as_ref()
            .is_some_and(|stereo| stereo.kind == "hollow-wedge" && stereo.wide_end == "end")
    }));

    let table = document
        .objects
        .iter()
        .find(|object| object.id == "obj_table_001")
        .expect("table should import");
    assert_eq!(table.object_type, "table");
    let table_data = table.payload.table.as_ref().expect("native table data");
    assert_eq!((table_data.rows, table_data.columns), (2, 2));
    let tlc = document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_tlc_001")
        .expect("tlc plate should import");
    assert_eq!(tlc.object_type, "shape");
    assert_eq!(tlc.payload.extra.get("kind"), Some(&json!("tlcPlate")));
    assert_eq!(tlc.transform.translate, [365.29, 138.75]);
    assert_eq!(tlc.payload.bbox, Some([0.0, 0.0, 102.37, 172.13]));
    let lanes = tlc
        .payload
        .extra
        .get("lanes")
        .and_then(serde_json::Value::as_array)
        .expect("tlc plate should preserve lanes");
    assert_eq!(lanes.len(), 9, "{lanes:?}");
    assert!(lanes.iter().all(|lane| {
        lane.get("spots")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|spots| !spots.is_empty())
    }));

    let primitives = render_document(&document);
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Path {
            role: RenderRole::DocumentBond,
            bond_id: Some(bond_id),
            d,
            line_join,
            ..
        } if bond_id == "28" && d.contains(" C ") && line_join.as_deref() == Some("bevel")
    )));
    let hollow_wedge_paths: Vec<_> = primitives
        .iter()
        .filter(|primitive| {
            matches!(
                primitive,
                RenderPrimitive::Path {
                    role: RenderRole::DocumentBond,
                    bond_id: Some(bond_id),
                    line_join,
                    ..
                } if bond_id == "32" && line_join.as_deref() == Some("miter")
            )
        })
        .collect();
    assert_eq!(hollow_wedge_paths.len(), 1, "{hollow_wedge_paths:?}");
    let table_graphics: Vec<_> = primitives
        .iter()
        .filter(|primitive| {
            matches!(
                primitive,
                RenderPrimitive::Path {
                    role: RenderRole::DocumentGraphic,
                    object_id: Some(object_id),
                    ..
                } if object_id == "obj_table_001"
            )
        })
        .collect();
    assert_eq!(table_graphics.len(), 16, "{table_graphics:?}");
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Polygon {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object_id),
            ..
        } if object_id == "obj_shape_tlc_001"
    )));
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Ellipse {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object_id),
            ..
        } if object_id == "obj_shape_tlc_001"
    )));
}

#[test]
fn gel_scale_uses_physical_line_width_and_preserves_external_axis_metadata() {
    let cdxml = read_optional_cdxml_fixture("gel-electrophoresis.cdxml")
        .expect("gel electrophoresis fixture")
        .replace("AxisWidth=\"1\"", "AxisWidth=\"711.5\"");
    let document = parse_cdxml_document(&cdxml, Some("chemdraw-axis-width"))
        .expect("a real ChemDraw axis-width value should parse");
    let plate = document
        .objects
        .iter()
        .find(|object| object.payload.gel_electrophoresis.is_some())
        .expect("native gel plate");
    let gel = plate
        .payload
        .gel_electrophoresis
        .as_ref()
        .expect("typed gel data");
    let scale_lines = render_document(&document)
        .into_iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Path {
                object_id: Some(id),
                stroke_width,
                ..
            } if id == plate.id => Some(stroke_width),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(!scale_lines.is_empty(), "gel scale must be rendered");
    assert!(scale_lines.into_iter().all(|width| width <= gel.line_width));
    assert!(document_to_cdxml(&document).contains("AxisWidth=\"711.5\""));
}

#[test]
fn cdxml_gel_marker_cache_does_not_create_independent_text_or_arrows() {
    let marker = r#"<marker TagType="Unknown" Name="marker">
        <t p="106.50 80.80" BoundingBox="104.45 74.56 121.10 81.56"><s>1.88</s></t>
        <arrow BoundingBox="104.45 79.51 107.84 81.56" FillType="None"
            ArrowheadType="Solid" Head3D="107.67 79.98 0" Tail3D="104.62 81.10 0"/>
    </marker>"#;
    let source = format!(
        r#"<CDXML><page id="1">
        <gepplate id="10" BoundingBox="60 60 180 200" UnitID="1" StartRange="10" EndRange="100">
          {marker}<geplane id="11">
            <gepband id="12" BandValue="75" ShowValue="yes">{marker}</gepband>
          </geplane>
          <marker TagType="Unknown" Name="authored"><t p="140 95"><s>Gel note</s></t></marker>
        </gepplate>
        <marker TagType="Unknown" Name="marker"><t p="200 80"><s>Page note</s></t></marker>
        </page></CDXML>"#
    );
    let document = parse_cdxml_document(&source, None).expect("gel imports");
    assert_eq!(
        document.objects.len(),
        3,
        "the plate and the two authored texts"
    );
    let plate = document
        .objects
        .iter()
        .find(|object| object.payload.gel_electrophoresis.is_some())
        .unwrap();
    for caption in ["Gel note", "Page note"] {
        assert!(
            document.objects.iter().any(|object| {
                object
                    .payload
                    .extra
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    == Some(caption)
            }),
            "authored caption must remain editable: {caption}"
        );
    }
    let primitives = render_document(&document);
    let labels = primitives
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Text {
                text, object_id, ..
            } if text == "1.88" => Some(object_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(labels, vec![&Some(plate.id.clone())]);
}

#[test]
fn cdxml_gel_plate_uses_its_page_background_when_opaque() {
    for (transparency, expected_fill) in [("", "#ff0000"), ("Transparent=\"yes\"", "none")] {
        let source = format!(
            r#"<CDXML bgcolor="2"><colortable><color r="1" g="0" b="0"/></colortable>
            <page id="1"><gepplate id="10" BoundingBox="60 60 180 200" {transparency}/>
            </page></CDXML>"#
        );
        let document = parse_cdxml_document(&source, None).expect("gel imports");
        assert!(
            render_document(&document).iter().any(|primitive| matches!(
                primitive, RenderPrimitive::Polygon { fill, .. } if fill == expected_fill
            )),
            "expected the imported gel plate to use {expected_fill}"
        );
    }
}

#[test]
fn mass_scale_gel_uses_the_native_wells_band_contours_and_hit_centers() {
    let source = r#"<CDXML><colortable><color r="1" g="0" b="0"/></colortable><page id="1">
        <gepplate id="10" TopLeft="72 68" TopRight="222 68" BottomRight="222 208"
          BottomLeft="72 208" UnitID="1" StartRange="10" EndRange="100"
          Transparent="yes" LineWidth="1">
          <geplane id="11"><gepband id="12" BandValue="75" Width="786432"
            Height="196608" ShowValue="yes" color="2"/></geplane>
          <geplane id="13"><gepband id="14" BandValue="65" Width="786432"
            Height="196608" CurveType="128"/></geplane>
          <geplane id="15"><gepband id="16" BandValue="55" Width="786432"
            Height="196608" CurveType="0"/></geplane>
        </gepplate>
        </page></CDXML>"#;
    let document = parse_cdxml_document(source, None).expect("native gel imports");
    let primitives = render_document(&document);
    let outline = primitives
        .iter()
        .find_map(|primitive| match primitive {
            RenderPrimitive::Polygon { points, fill, .. } if fill == "none" => Some(points),
            _ => None,
        })
        .expect("transparent gel retains its outline");
    let bottom_edges = outline
        .iter()
        .filter(|point| (point.y - 75.5).abs() < 0.001)
        .map(|point| point.x - 72.0)
        .collect::<Vec<_>>();
    for (actual, expected) in bottom_edges
        .iter()
        .zip([23.3333, 53.3333, 60.0, 90.0, 96.6667, 126.6667])
    {
        assert!((actual - expected).abs() < 0.001);
    }
    assert_eq!(bottom_edges.len(), 6, "each well has a 30 pt bottom edge");
    let (_, bounds) = primitives
        .iter()
        .find_map(|primitive| match primitive {
            RenderPrimitive::Path {
                stroke,
                stroke_width,
                points,
                ..
            } if stroke == "#ff0000" => Some((stroke_width, points)),
            _ => None,
        })
        .expect("an omitted curve type renders a colored outline");
    assert!((bounds[1].x - bounds[0].x - 13.0).abs() < 0.001);
    assert!((bounds[2].y - bounds[0].y - 4.0).abs() < 0.001);
    assert!(primitives.iter().any(|primitive| matches!(
        primitive, RenderPrimitive::Text { text, fill, .. }
          if text == "1.88" && fill.as_deref() == Some("#ff0000")
    )));
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(source)
        .expect("native gel loads");
    let hit = engine
        .tlc_spot_hit_test(Point::new(110.333333, 90.805))
        .expect("native band hits");
    assert_eq!(hit.lane_index, 0);
    assert!((hit.center.x - 110.333333).abs() < 0.001);
}

#[test]
fn gel_electrophoresis_import_render_and_export_are_native() {
    let Some(cdxml) = read_optional_cdxml_fixture("gel-electrophoresis.cdxml") else {
        return;
    };
    let document = parse_cdxml_document(&cdxml, Some("gel-electrophoresis"))
        .expect("gel electrophoresis fixture should parse");
    let plate = document
        .objects
        .iter()
        .find(|object| object.payload.gel_electrophoresis.is_some())
        .expect("native gel plate");
    assert_eq!(plate.payload.extra.get("kind"), Some(&json!("gelPlate")));
    let gel = plate
        .payload
        .gel_electrophoresis
        .as_ref()
        .expect("typed gel data");
    assert_eq!(gel.lanes.len(), 2);
    assert_eq!(gel.lanes[0].label_text, "A");
    assert_eq!(gel.lanes[0].bands[0].value, 75.0);
    assert!((gel.lanes[0].bands[0].alpha - 0.500_007_6).abs() < 0.001);
    assert_eq!(gel.lanes[1].bands[0].curve_type, 0);

    let primitives = render_document(&document);
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Polygon {
            object_id: Some(id),
            ..
        } if id == &plate.id
    )));
    assert_eq!(
        primitives
            .iter()
            .filter(|primitive| matches!(
                primitive,
                RenderPrimitive::FilledPath {
                    object_id: Some(id),
                    ..
                } if id == &plate.id
            ))
            .count(),
        2
    );
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Text {
            object_id: Some(id),
            text,
            ..
        } if id == &plate.id && text == "75"
    )));

    let exported = document_to_cdxml(&document);
    for token in [
        "<gepplate",
        "<geplane",
        "<gepband",
        "BandValue=\"75\"",
        "ShowScale=\"yes\"",
        "LabelText=\"A\"",
    ] {
        assert!(exported.contains(token), "missing {token}: {exported}");
    }
    let reparsed = parse_cdxml_document(&exported, Some("gel-roundtrip"))
        .expect("exported gel plate should parse");
    let reparsed_gel = reparsed
        .objects
        .iter()
        .find_map(|object| object.payload.gel_electrophoresis.as_ref())
        .expect("round-tripped gel data");
    assert_eq!(reparsed_gel.lanes.len(), 2);
    assert_eq!(reparsed_gel.lanes[0].bands[0].value, 75.0);
}

#[test]
fn plasmid_map_import_render_and_export_are_native() {
    let Some(cdxml) = read_optional_cdxml_fixture("plasmid-map.cdxml") else {
        return;
    };
    let document =
        parse_cdxml_document(&cdxml, Some("plasmid-map")).expect("plasmid fixture should parse");
    let map = document
        .objects
        .iter()
        .find(|object| object.payload.plasmid_map.is_some())
        .expect("native plasmid map");
    assert_eq!(map.payload.extra.get("kind"), Some(&json!("plasmidMap")));
    let plasmid = map
        .payload
        .plasmid_map
        .as_ref()
        .expect("typed plasmid data");
    assert_eq!(plasmid.number_base_pairs, 12_000);
    assert_eq!(
        (plasmid.regions[0].start, plasmid.regions[0].end),
        (1_000, 11_000)
    );
    assert!(plasmid.regions[0].arrow_at_end);
    assert_eq!(
        plasmid
            .markers
            .iter()
            .map(|marker| marker.position)
            .collect::<Vec<_>>(),
        vec![1_000, 11_000]
    );
    let [_, _, width, height] = map.payload.bbox.expect("plasmid selection bounds");
    let expected_marker_extent = 2.0 * (34.0 + 48.18 + 12.0 * 2.0);
    assert!(width >= expected_marker_extent, "{width}");
    assert_eq!(width, height);

    let region_offset_cdxml = cdxml.replacen("RegionOffset=\"0\"", "RegionOffset=\"9000\"", 1);
    let region_offset_document =
        parse_cdxml_document(&region_offset_cdxml, Some("plasmid-region-offset"))
            .expect("offset plasmid fixture should parse");
    let region_offset_width = region_offset_document
        .objects
        .iter()
        .find(|object| object.payload.plasmid_map.is_some())
        .and_then(|object| object.payload.bbox)
        .map(|bbox| bbox[2])
        .expect("offset plasmid selection bounds");
    assert!(
        region_offset_width >= 2.0 * (34.0 + 90.0 + 3.0),
        "{region_offset_width}"
    );

    let primitives = render_document(&document);
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Ellipse {
            object_id: Some(id),
            ..
        } if id == &map.id
    )));
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::Text {
            object_id: Some(id),
            text,
            ..
        } if id == &map.id && text == "12000 bp"
    )));

    let exported = document_to_cdxml(&document);
    for token in [
        "<plasmidmap",
        "NumberBasePairs=\"12000\"",
        "<plasmidregion",
        "RegionStart=\"1000\"",
        "<plasmidmarker",
        "Value=\"11000\"",
    ] {
        assert!(exported.contains(token), "missing {token}: {exported}");
    }
    let reparsed = parse_cdxml_document(&exported, Some("plasmid-roundtrip"))
        .expect("round trip should parse");
    let reparsed_plasmid = reparsed
        .objects
        .iter()
        .find_map(|object| object.payload.plasmid_map.as_ref())
        .expect("round-tripped plasmid data");
    assert_eq!(reparsed_plasmid.number_base_pairs, 12_000);
    assert_eq!(reparsed_plasmid.regions.len(), 1);
    assert_eq!(reparsed_plasmid.markers.len(), 2);

    let cdx = document_to_cdx(&document).expect("plasmid CDX should write");
    let reopened =
        parse_cdx_document(&cdx, Some("plasmid-cdx")).expect("plasmid CDX should reopen");
    let reopened_plasmid = reopened
        .objects
        .iter()
        .find_map(|object| object.payload.plasmid_map.as_ref())
        .expect("CDX preserves native plasmid data");
    assert_eq!(reopened_plasmid.number_base_pairs, 12_000);
    assert_eq!(
        (
            reopened_plasmid.regions[0].start,
            reopened_plasmid.regions[0].end,
            reopened_plasmid.regions[0].arrow_at_end,
        ),
        (
            plasmid.regions[0].start,
            plasmid.regions[0].end,
            plasmid.regions[0].arrow_at_end,
        )
    );
    assert_eq!(
        reopened_plasmid
            .markers
            .iter()
            .map(|marker| marker.position)
            .collect::<Vec<_>>(),
        plasmid
            .markers
            .iter()
            .map(|marker| marker.position)
            .collect::<Vec<_>>()
    );
}

#[test]
fn native_gel_units_share_logarithmic_band_geometry() {
    let original = read_optional_cdxml_fixture("gel-electrophoresis.cdxml")
        .expect("gel electrophoresis fixture");
    for (unit, axis, caption, tick) in [
        (1, "log(Mass/kDa)", "1.88", "1.60"),
        (2, "Mass(kDa)", "75 kDa", "40"),
        (3, "Distance", "0.12", "0.40"),
    ] {
        let mut engine = Engine::new();
        let cdxml = original.replace("UnitID=\"0\"", &format!("UnitID=\"{unit}\""));
        engine.load_cdxml_document(&cdxml).expect("native gel");
        let primitives = render_document(&engine.state().document);
        let labels = primitives
            .iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            labels.contains(&axis),
            "missing axis for unit {unit}: {labels:?}"
        );
        assert!(
            labels.contains(&caption),
            "missing band value for unit {unit}"
        );
        assert!(labels.contains(&tick), "missing scale tick for unit {unit}");
        let plate_top = 60.0;
        let plate_height = 140.0;
        let migration_height = plate_height - 17.5;
        let y_for_band = |value: f64| plate_top + 7.5 + migration_height * (2.0 - value.log10());
        let x = 100.0;
        let begin = engine
            .begin_tlc_spot_drag(Point::new(x, y_for_band(75.0)))
            .expect("rendered native band is hit at its log value");
        assert!((begin.center.y - y_for_band(75.0)).abs() < 0.02);
        let moved = engine
            .finish_tlc_spot_drag(Point::new(x, y_for_band(50.0)))
            .expect("native band drag");
        assert!((moved.rf - 50.0).abs() < 0.02, "{moved:?}");
    }
}

#[test]
fn gel_band_drag_updates_semantic_band_value() {
    let Some(cdxml) = read_optional_cdxml_fixture("gel-electrophoresis.cdxml") else {
        return;
    };
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(&cdxml)
        .expect("gel electrophoresis fixture should load");
    let plate = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.payload.gel_electrophoresis.is_some())
        .expect("gel plate");
    let [_, _, width, height] = plate.payload.bbox.expect("gel bbox");
    let gel = plate
        .payload
        .gel_electrophoresis
        .as_ref()
        .expect("gel data");
    let lane_x = plate.transform.translate[0] + width / 3.0;
    let plate_y = plate.transform.translate[1];
    let start_range = gel.start_range;
    let end_range = gel.end_range;
    let y_for_value =
        |value: f64| plate_y + height * (1.0 - (value - start_range) / (end_range - start_range));
    let begin = engine
        .begin_tlc_spot_drag(Point::new(lane_x, y_for_value(75.0)))
        .expect("gel band drag should begin");
    assert_eq!(begin.value_kind, "band-value");
    let finished = engine
        .finish_tlc_spot_drag(Point::new(lane_x, y_for_value(50.0)))
        .expect("gel band drag should finish");
    assert!((finished.rf - 50.0).abs() < 0.02, "{finished:?}");
    let value = engine
        .state()
        .document
        .objects
        .iter()
        .find_map(|object| object.payload.gel_electrophoresis.as_ref())
        .and_then(|gel| gel.lanes.first())
        .and_then(|lane| lane.bands.first())
        .map(|band| band.value)
        .expect("updated band value");
    assert!((value - 50.0).abs() < 0.02, "{value}");
}

#[test]
fn parse_cdxml_exports_rest_fixture_special_bonds_and_table_tags() {
    let Some(cdxml) = read_optional_cdxml_fixture("rest.cdxml") else {
        return;
    };
    let document = parse_cdxml_document(&cdxml, Some("rest")).expect("rest cdxml should parse");
    let exported = document_to_cdxml(&document);

    assert!(exported.contains("Display=\"Wavy\""), "{exported}");
    assert!(
        exported.contains("Display=\"HollowWedgeBegin\""),
        "{exported}"
    );
    assert!(exported.contains("<table "), "{exported}");
    assert!(exported.contains("<tlcplate"), "{exported}");
    assert!(exported.contains("<tlclane"), "{exported}");
    assert!(exported.contains("<tlcspot"), "{exported}");
    assert!(exported.contains("BoundsInParent="), "{exported}");
}

#[test]
fn load_cdxml_document_preserves_rest_fixture_tlc_plate_for_editing() {
    let Some(cdxml) = read_optional_cdxml_fixture("rest.cdxml") else {
        return;
    };
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(&cdxml)
        .expect("rest cdxml should load");

    let tlc = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_tlc_001")
        .expect("loaded editing document should keep tlc plate");
    assert_eq!(tlc.payload.extra.get("kind"), Some(&json!("tlcPlate")));
    let lanes = tlc
        .payload
        .extra
        .get("lanes")
        .and_then(serde_json::Value::as_array)
        .expect("loaded tlc plate should preserve lanes");
    assert_eq!(lanes.len(), 9, "{lanes:?}");
}

#[test]
fn parse_cdxml_imports_orbital_fixture_templates_and_styles() {
    let Some(cdxml) = read_optional_cdxml_fixture("orbital.cdxml") else {
        return;
    };
    let document =
        parse_cdxml_document(&cdxml, Some("orbital")).expect("orbital cdxml should parse");

    let orbitals: Vec<_> = document
        .objects
        .iter()
        .filter(|object| object.payload.extra.get("kind") == Some(&json!("orbital")))
        .collect();
    assert_eq!(orbitals.len(), 21, "{orbitals:#?}");

    let p_default = orbitals
        .iter()
        .find(|object| object.id == "obj_shape_orbital_004")
        .expect("p orbital should import");
    assert_eq!(
        p_default.payload.extra.get("orbitalTemplate"),
        Some(&json!("p"))
    );
    assert_eq!(
        p_default.payload.extra.get("orbitalStyle"),
        Some(&json!("shaded"))
    );
    assert_eq!(
        p_default.payload.extra.get("orbitalPhase"),
        Some(&json!("plus"))
    );

    let hybrid_minus = orbitals
        .iter()
        .find(|object| object.id == "obj_shape_orbital_011")
        .expect("hybrid minus orbital should import");
    assert_eq!(
        hybrid_minus.payload.extra.get("orbitalTemplate"),
        Some(&json!("hybrid"))
    );
    assert_eq!(
        hybrid_minus.payload.extra.get("orbitalStyle"),
        Some(&json!("shaded"))
    );
    assert_eq!(
        hybrid_minus.payload.extra.get("orbitalPhase"),
        Some(&json!("minus"))
    );

    let dz2_plus_filled = orbitals
        .iter()
        .find(|object| object.id == "obj_shape_orbital_021")
        .expect("dz2 plus filled orbital should import");
    assert_eq!(
        dz2_plus_filled.payload.extra.get("orbitalTemplate"),
        Some(&json!("dz2"))
    );
    assert_eq!(
        dz2_plus_filled.payload.extra.get("orbitalStyle"),
        Some(&json!("filled"))
    );
    assert_eq!(
        dz2_plus_filled.payload.extra.get("orbitalPhase"),
        Some(&json!("plus"))
    );

    let primitives = render_document(&document);
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::FilledPath {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object_id),
            fill,
            ..
        } if object_id == "obj_shape_orbital_005" && fill == "#000000"
    )));
    assert!(primitives.iter().any(|primitive| matches!(
        primitive,
        RenderPrimitive::FilledPath {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object_id),
            fill,
            ..
        } if object_id == "obj_shape_orbital_004" && fill != "#ffffff"
    )));
}

#[test]
fn load_cdxml_document_preserves_orbital_axes_for_editing() {
    let Some(cdxml) = read_optional_cdxml_fixture("orbital.cdxml") else {
        return;
    };
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(&cdxml)
        .expect("orbital cdxml should load");

    let p_default = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_orbital_004")
        .expect("p orbital should exist");
    let axis_start = p_default
        .payload
        .extra
        .get("axisStart")
        .and_then(serde_json::Value::as_array)
        .expect("axisStart should be stored");
    let axis_end = p_default
        .payload
        .extra
        .get("axisEnd")
        .and_then(serde_json::Value::as_array)
        .expect("axisEnd should be stored");
    assert_eq!(axis_start[0].as_f64(), Some(235.47));
    assert_eq!(axis_start[1].as_f64(), Some(137.25));
    assert_eq!(axis_end[0].as_f64(), Some(235.47));
    assert_eq!(axis_end[1].as_f64(), Some(155.25));
}

#[test]
fn parse_cdxml_exports_orbital_fixture_orbital_tags() {
    let Some(cdxml) = read_optional_cdxml_fixture("orbital.cdxml") else {
        return;
    };
    let document =
        parse_cdxml_document(&cdxml, Some("orbital")).expect("orbital cdxml should parse");
    let exported = document_to_cdxml(&document);

    assert!(exported.contains("GraphicType=\"Orbital\""), "{exported}");
    assert!(exported.contains("OrbitalType=\"sShaded\""), "{exported}");
    assert!(exported.contains("OrbitalType=\"pFilled\""), "{exported}");
    assert!(
        exported.contains("OrbitalType=\"hybridMinus\""),
        "{exported}"
    );
    assert!(
        exported.contains("OrbitalType=\"dz2PlusFilled\""),
        "{exported}"
    );
    assert!(
        exported.contains("OrbitalType=\"lobeShaded\""),
        "{exported}"
    );
}

#[test]
fn tlc_plate_spot_drag_updates_rf() {
    let Some(cdxml) = read_optional_cdxml_fixture("rest.cdxml") else {
        return;
    };
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(&cdxml)
        .expect("rest cdxml should load");

    let tlc = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_tlc_001")
        .expect("loaded editing document should keep tlc plate");
    let [_, _, width, height] = tlc.payload.bbox.expect("tlc bbox");
    let origin_fraction = tlc
        .payload
        .extra
        .get("originFraction")
        .and_then(serde_json::Value::as_f64)
        .expect("origin fraction");
    let solvent_fraction = tlc
        .payload
        .extra
        .get("solventFrontFraction")
        .and_then(serde_json::Value::as_f64)
        .expect("solvent fraction");
    let first_lane = tlc
        .payload
        .extra
        .get("lanes")
        .and_then(serde_json::Value::as_array)
        .and_then(|lanes| lanes.first())
        .expect("first tlc lane");
    let offset = first_lane
        .get("offset")
        .and_then(serde_json::Value::as_f64)
        .expect("lane offset");
    let initial_rf = first_lane
        .get("spots")
        .and_then(serde_json::Value::as_array)
        .and_then(|spots| spots.first())
        .and_then(|spot| spot.get("rf"))
        .and_then(serde_json::Value::as_f64)
        .expect("first tlc spot rf");
    let tx = tlc.transform.translate[0];
    let ty = tlc.transform.translate[1];
    let lane_x = tx + width * offset;
    let origin_y = ty + height * (1.0 - origin_fraction);
    let solvent_y = ty + height * solvent_fraction;
    let start = Point::new(lane_x, origin_y - (origin_y - solvent_y) * initial_rf);
    let target_rf = 0.25;
    let target = Point::new(lane_x, origin_y - (origin_y - solvent_y) * target_rf);

    let context_hit: serde_json::Value =
        serde_json::from_str(&engine.context_hit_test_json(start)).expect("TLC context hit JSON");
    assert_eq!(context_hit["kind"], "object");
    assert_eq!(context_hit["objectId"], "obj_shape_tlc_001");
    assert_eq!(context_hit["objectType"], "shape");
    assert_eq!(context_hit["selected"], false);
    engine.select_at_point(start, false);
    let selected_context_hit: serde_json::Value =
        serde_json::from_str(&engine.context_hit_test_json(start))
            .expect("selected TLC context hit JSON");
    assert_eq!(selected_context_hit["objectId"], "obj_shape_tlc_001");
    assert_eq!(selected_context_hit["selected"], true);

    let begin = engine
        .begin_tlc_spot_drag(start)
        .expect("spot drag should begin");
    assert_eq!(begin.object_id, "obj_shape_tlc_001");
    assert_eq!(begin.lane_index, 0);
    assert_eq!(begin.spot_index, 0);

    let updated = engine
        .update_tlc_spot_drag(target)
        .expect("spot drag should update");
    assert!(
        (updated.rf - target_rf).abs() < 0.02,
        "expected rf close to {target_rf}, got {updated:?}"
    );

    let finished = engine
        .finish_tlc_spot_drag(target)
        .expect("spot drag should finish");
    assert!(
        (finished.rf - target_rf).abs() < 0.02,
        "expected final rf close to {target_rf}, got {finished:?}"
    );

    let tlc_after = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_tlc_001")
        .expect("tlc plate should remain in document");
    let rf_after = tlc_after
        .payload
        .extra
        .get("lanes")
        .and_then(serde_json::Value::as_array)
        .and_then(|lanes| lanes.first())
        .and_then(|lane| lane.get("spots"))
        .and_then(serde_json::Value::as_array)
        .and_then(|spots| spots.first())
        .and_then(|spot| spot.get("rf"))
        .and_then(serde_json::Value::as_f64)
        .expect("updated rf should persist");
    assert!(
        (rf_after - target_rf).abs() < 0.02,
        "expected persisted rf close to {target_rf}, got {rf_after}"
    );

    assert!(
        engine.undo(),
        "spot drag should be one undoable transaction"
    );
    let rf_after_undo = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_tlc_001")
        .and_then(|object| object.payload.extra.get("lanes"))
        .and_then(serde_json::Value::as_array)
        .and_then(|lanes| lanes.first())
        .and_then(|lane| lane.get("spots"))
        .and_then(serde_json::Value::as_array)
        .and_then(|spots| spots.first())
        .and_then(|spot| spot.get("rf"))
        .and_then(serde_json::Value::as_f64)
        .expect("undo should restore TLC spot RF");
    assert!((rf_after_undo - initial_rf).abs() < 0.0001);

    assert!(engine.redo(), "spot drag should redo as one transaction");
    let rf_after_redo = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.id == "obj_shape_tlc_001")
        .and_then(|object| object.payload.extra.get("lanes"))
        .and_then(serde_json::Value::as_array)
        .and_then(|lanes| lanes.first())
        .and_then(|lane| lane.get("spots"))
        .and_then(serde_json::Value::as_array)
        .and_then(|spots| spots.first())
        .and_then(|spot| spot.get("rf"))
        .and_then(serde_json::Value::as_f64)
        .expect("redo should restore moved TLC spot RF");
    assert!((rf_after_redo - target_rf).abs() < 0.02);
}

#[test]
fn editor_gel_band_drag_updates_value_with_atomic_history() {
    let mut engine = Engine::new();
    let result: serde_json::Value = serde_json::from_str(
        &engine
            .execute_command_json(
                &json!({
                    "type": "add-shape",
                    "kind": "gel-plate",
                    "style": "solid",
                    "color": "#ff0000",
                    "begin": { "x": 110.0, "y": 20.0 },
                    "end": { "x": 190.0, "y": 140.0 }
                })
                .to_string(),
            )
            .expect("gel plate command should execute"),
    )
    .expect("gel plate command result should be JSON");
    assert_eq!(result["changed"], true);

    let start = Point::new(120.0, 80.0);
    let target = Point::new(120.0, 50.0);
    let context_hit: serde_json::Value =
        serde_json::from_str(&engine.context_hit_test_json(start)).expect("gel context hit JSON");
    assert_eq!(context_hit["kind"], "object");
    assert_eq!(context_hit["objectId"], "obj_shape_1");
    assert_eq!(context_hit["objectType"], "shape");
    assert_eq!(context_hit["selected"], false);
    engine.select_at_point(start, false);
    let selected_context_hit: serde_json::Value =
        serde_json::from_str(&engine.context_hit_test_json(start))
            .expect("selected gel context hit JSON");
    assert_eq!(selected_context_hit["objectId"], "obj_shape_1");
    assert_eq!(selected_context_hit["selected"], true);
    let begin = engine
        .begin_tlc_spot_drag(start)
        .expect("gel band drag should begin");
    assert_eq!(begin.object_id, "obj_shape_1");
    assert_eq!(begin.value_kind, "band-value");
    assert!((begin.rf - 0.5).abs() < 0.0001);
    let finish = engine
        .finish_tlc_spot_drag(target)
        .expect("gel band drag should finish");
    assert!((finish.rf - 0.75).abs() < 0.0001);

    let band_value = |engine: &Engine| {
        engine
            .state()
            .document
            .objects
            .iter()
            .find(|object| object.id == "obj_shape_1")
            .and_then(|object| object.payload.gel_electrophoresis.as_ref())
            .and_then(|gel| gel.lanes.first())
            .and_then(|lane| lane.bands.first())
            .map(|band| band.value)
            .expect("first gel band value")
    };
    assert!((band_value(&engine) - 0.75).abs() < 0.0001);
    assert!(engine.undo());
    assert!((band_value(&engine) - 0.5).abs() < 0.0001);
    assert!(engine.redo());
    assert!((band_value(&engine) - 0.75).abs() < 0.0001);
}

#[test]
fn parse_cdxml_preserves_default_and_acs_hash_spacing_presets_for_dashed_bonds() {
    for (fixture, expected_hash_spacing) in [("dash.cdxml", 2.7), ("dash-acs.cdxml", 2.5)] {
        let Some(cdxml) = read_optional_cdxml_fixture(fixture) else {
            continue;
        };
        let document = parse_cdxml_document(&cdxml, Some(fixture)).expect("cdxml should parse");
        let defaults = &document.document.meta["import"]["cdxml"]["defaults"];
        assert_eq!(
            defaults["hashSpacing"].as_f64(),
            Some(expected_hash_spacing),
            "{fixture} defaults"
        );

        let bond = imported_fragment_bond(&document, "obj_mol_001", "85");
        assert_eq!(
            bond.hash_spacing,
            Some(expected_hash_spacing),
            "{fixture} bond hash spacing"
        );
        assert_eq!(bond.margin_width, None, "{fixture} bond margin width");
        assert_eq!(
            bond.label_clip_margin, None,
            "{fixture} bond label clip margin"
        );
        assert_eq!(
            bond.line_styles.main,
            BondLinePattern::Dashed,
            "{fixture} dashed bond style"
        );
    }
}

#[test]
fn parse_cdxml_uses_document_hash_spacing_for_dashed_lines() {
    for (fixture, expected_dash) in [("dash.cdxml", 2.7_f64), ("dash-acs.cdxml", 2.5_f64)] {
        let Some(cdxml) = read_optional_cdxml_fixture(fixture) else {
            continue;
        };
        let mut engine = Engine::new();
        engine
            .load_cdxml_document(&cdxml)
            .expect("cdxml should load into engine");
        let svg = engine.document_svg();
        let expected_dash = (expected_dash * 100.0_f64).round() / 100.0;
        let expected_dash_attr = format!("stroke-dasharray=\"{expected_dash}\"");

        assert!(
            svg.contains(&expected_dash_attr),
            "{fixture} expected {expected_dash_attr} in {svg}"
        );
        assert!(svg.contains("stroke-linecap=\"butt\""), "{fixture} cap");
        assert!(svg.contains("stroke-linejoin=\"miter\""), "{fixture} join");
    }
}

#[test]
fn tlc_plate_guides_use_document_hash_spacing() {
    let Some(cdxml) = read_optional_cdxml_fixture("rest.cdxml") else {
        return;
    };
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(&cdxml)
        .expect("cdxml should load into engine");
    let svg = engine.document_svg();
    let expected_dash = (2.7_f64 * 100.0).round() / 100.0;
    let expected_dash_attr = format!("stroke-dasharray=\"{expected_dash}\"");
    let dash_occurrences = svg.matches(&expected_dash_attr).count();

    assert!(
        dash_occurrences >= 2,
        "expected at least 2 TLC dash guides with {expected_dash_attr}, svg={svg}"
    );
}

fn imported_fragment_bond<'a>(
    document: &'a ChemSemaDocument,
    object_id: &str,
    bond_id: &str,
) -> &'a Bond {
    let fragment_ref = document
        .objects
        .iter()
        .find(|object| object.id == object_id)
        .and_then(|object| object.payload.resource_ref.as_deref())
        .expect("molecule object should reference fragment resource");
    document
        .resources
        .get(fragment_ref)
        .and_then(|resource| match &resource.data {
            ResourceData::Fragment(fragment) => Some(fragment),
            _ => None,
        })
        .and_then(|fragment| fragment.bonds.iter().find(|bond| bond.id == bond_id))
        .unwrap_or_else(|| panic!("bond {bond_id} missing from fragment {fragment_ref}"))
}

#[test]
fn plasmid_export_preserves_arc_and_arrow_end_across_origin() {
    let source = include_str!("fixtures/cdxml/plasmid-map.cdxml");
    for (start, end, sweep, head_is_right) in [
        (1000, 11000, 300.0, true),
        (11000, 1000, 60.0, false),
        (3001, 9001, 180.0, true),
    ] {
        let input = source
            .replace("RegionStart=\"1000\"", &format!("RegionStart=\"{start}\""))
            .replace("RegionEnd=\"11000\"", &format!("RegionEnd=\"{end}\""));
        let document = parse_cdxml_document(&input, None).unwrap();
        let binary = document_to_cdx(&document).unwrap();
        for xml in [
            document_to_cdxml(&document),
            chemsema_engine::cdx_to_cdxml(&binary).unwrap(),
        ] {
            let region = xml
                .split_once("<plasmidregion")
                .unwrap()
                .1
                .split_once('>')
                .unwrap()
                .0;
            let attribute = |key: &str| {
                let prefix = format!("{key}=\"");
                region
                    .split_once(&prefix)
                    .unwrap()
                    .1
                    .split_once('"')
                    .unwrap()
                    .0
            };
            let x = |key| {
                attribute(key)
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            assert_eq!(attribute("AngularSize").parse::<f64>().unwrap(), sweep);
            assert_eq!(attribute("ArrowheadTail"), "Full");
            assert_eq!(x("Head3D") > x("Center3D"), head_is_right);
            assert_eq!(x("Tail3D") < x("Center3D"), head_is_right);
        }
    }
}

#[test]
fn plasmid_marker_text_survives_indented_cdxml_and_repeated_cdx_reopen() {
    let source = include_str!("fixtures/cdxml/plasmid-map.cdxml").replace(
        r#"><s font="3" size="12" color="0">1000</s></t>"#,
        ">\n  <s font=\"3\"> ori </s>\n  <s font=\"3\"> A </s>\n</t>",
    );
    let mut document = parse_cdxml_document(&source, None).unwrap();
    for step in 0..=4 {
        let map = document
            .scene_objects()
            .into_iter()
            .find_map(|o| o.payload.plasmid_map.as_ref())
            .unwrap();
        assert_eq!(map.markers[0].label, " ori  A ", "step {step}");
        assert_eq!(map.markers[1].label, "11000", "step {step}");
        if step < 4 {
            document = if step % 2 == 0 {
                parse_cdx_document(&document_to_cdx(&document).unwrap(), None).unwrap()
            } else {
                parse_cdxml_document(&document_to_cdxml(&document), None).unwrap()
            };
        }
    }
}

#[test]
fn plasmid_markers_keep_distinct_owners_at_the_same_position() {
    let input = include_str!("fixtures/cdxml/plasmid-map.cdxml").replace(
        "</plasmidregion></plasmidmap>",
        r#"</plasmidregion>
        <plasmidregion id="20" RegionStart="11000" RegionEnd="1000">
            <plasmidmarker id="21" Value="1000"><t><s>wrapped</s></t></plasmidmarker>
        </plasmidregion>
        <plasmidmarker id="22" Value="1000"><t><s>free</s></t></plasmidmarker>
        </plasmidmap>"#,
    );
    let doc = parse_cdxml_document(&input, None).unwrap();
    let xml = parse_cdxml_document(&document_to_cdxml(&doc), None).unwrap();
    let cdx = parse_cdx_document(&document_to_cdx(&doc).unwrap(), None).unwrap();
    for document in [doc, xml, cdx] {
        let map = document
            .scene_objects()
            .into_iter()
            .find_map(|o| o.payload.plasmid_map.as_ref())
            .unwrap();
        map.validate().unwrap();
        assert_eq!(map.markers.len(), 4);
        for (label, expected) in [
            ("1000", Some(1000)),
            ("11000", Some(1000)),
            ("wrapped", Some(11000)),
            ("free", None),
        ] {
            let marker = map.markers.iter().find(|m| m.label == label).unwrap();
            let owner = marker
                .region_id
                .as_ref()
                .map(|id| map.regions.iter().find(|r| &r.id == id).unwrap().start);
            assert_eq!(owner, expected, "{label}");
        }
        let mut invalid = map.clone();
        invalid.markers[0].region_id = Some("missing".into());
        assert!(invalid.validate().is_err());
    }
}

#[test]
fn gel_band_alpha_uses_chemdraw_reader_units() {
    let xml = include_str!("fixtures/cdxml/gel-electrophoresis.cdxml");
    let mut doc = parse_cdxml_document(xml, None).unwrap();
    let gel = doc
        .objects
        .iter_mut()
        .find_map(|o| o.payload.gel_electrophoresis.as_mut())
        .unwrap();
    gel.lanes[0].bands[0].alpha = 0.5;
    let saved = document_to_cdxml(&doc);
    let band = saved
        .split_once("<gepband ")
        .unwrap()
        .1
        .split_once('>')
        .unwrap()
        .0;
    assert!(band.contains(r#"alpha="32768""#), "{band}");
}

#[test]
fn gel_alpha_roundtrip_keeps_nearly_invisible_bands_translucent() {
    let xml = include_str!("fixtures/cdxml/gel-electrophoresis.cdxml");
    let mut doc = parse_cdxml_document(xml, None).unwrap();
    for alpha in [0.0, 1.0 / 65535.0, 0.00001526, 0.0001, 0.5, 1.0] {
        let gel = doc
            .objects
            .iter_mut()
            .find_map(|o| o.payload.gel_electrophoresis.as_mut())
            .unwrap();
        gel.alpha = alpha;
        gel.lanes[0].bands[0].alpha = alpha;
        let mut saved = document_to_cdxml(&doc);
        for _ in 0..3 {
            let copy = parse_cdxml_document(&saved, None).unwrap();
            let gel = copy
                .objects
                .iter()
                .find_map(|o| o.payload.gel_electrophoresis.as_ref())
                .unwrap();
            for actual in [gel.alpha, gel.lanes[0].bands[0].alpha] {
                assert!(
                    (actual - alpha).abs() <= 0.5 / 65535.0 + 1e-12,
                    "{alpha} became {actual}"
                );
            }
            saved = document_to_cdxml(&copy);
        }
    }
}

#[test]
fn tlc_and_plasmid_alpha_roundtrip_accepts_both_cdxml_scales() {
    let tlc = r#"<CDXML><page id="1"><tlcplate id="2" TopLeft="10 10" TopRight="110 10" BottomLeft="10 110" BottomRight="110 110" alpha="0.00001526"><tlclane id="3"><tlcspot id="4" Rf="0.5" alpha="0.00001526" Width="327680" Height="327680"/></tlclane></tlcplate></page></CDXML>"#;
    let map = include_str!("fixtures/cdxml/plasmid-map.cdxml").replacen(
        "<plasmidregion",
        r#"<plasmidregion alpha="0.00001526""#,
        1,
    );
    for (raw, expected) in [
        ("0.00001526", 0.00001526),
        ("0.5", 0.5),
        ("1", 1.0),
        ("32768", 32768.0 / 65535.0),
        ("65535", 1.0),
    ] {
        for (xml, is_map) in [(tlc, false), (map.as_str(), true)] {
            let mut doc = parse_cdxml_document(&xml.replace("0.00001526", raw), None).unwrap();
            for _ in 0..3 {
                doc = parse_cdxml_document(&document_to_cdxml(&doc), None).unwrap();
                if is_map {
                    let map = doc
                        .objects
                        .iter()
                        .find_map(|o| o.payload.plasmid_map.as_ref())
                        .unwrap();
                    assert!((map.regions[0].alpha - expected).abs() < 1e-12);
                } else {
                    let plate = doc
                        .objects
                        .iter()
                        .find(|o| o.payload.extra.contains_key("lanes"))
                        .unwrap();
                    let fields = &plate.payload.extra;
                    for value in [&fields["alpha"], &fields["lanes"][0]["spots"][0]["alpha"]] {
                        assert!((value.as_f64().unwrap() - expected).abs() < 1e-12);
                    }
                }
            }
        }
    }
}

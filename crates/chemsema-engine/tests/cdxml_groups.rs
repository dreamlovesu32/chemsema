use chemsema_engine::{
    cdx_to_cdxml, document_to_cdx, document_to_cdxml, parse_cdxml_document, parse_document_json,
    ChemSemaDocument, Engine,
};
use serde_json::json;

const PNG_HEX: &str = "89504E470D0A1A0A0000000D49484452000000010000000108060000001F15C4890000000D4944415408D763F8FFFF3F030008FC02FEA7A6A00000000049454E44AE426082";

fn assert_group_contains(document: &ChemSemaDocument, expected: &[&str]) {
    assert_eq!(
        document.objects.len(),
        1,
        "no grouped object may escape to the page"
    );
    let group = &document.objects[0];
    assert_eq!(group.object_type, "group");
    let mut actual: Vec<_> = group
        .children
        .iter()
        .map(|child| child.object_type.as_str())
        .collect();
    actual.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

#[test]
fn imported_molecule_keeps_one_owner_through_group_history_and_interchange() {
    let source = r#"<CDXML><page id="1">
      <fragment id="10" SourceTag="retained-with-fragment">
        <n id="11" p="100 100"/><n id="12" p="128 114"/>
        <n id="13" p="155 100" Element="8"/>
        <b id="14" B="11" E="12" Order="2"/><b id="15" B="12" E="13"/>
      </fragment>
      <t id="20" p="104 150" InterpretChemically="no"><s>Office parity</s></t>
    </page></CDXML>"#;
    let mut engine = Engine::new();
    engine.load_cdxml_document(source).unwrap();
    engine.select_all();
    assert!(engine.group_selection());

    let verify_xml = |xml: &str, grouped: bool| {
        assert_eq!(xml.matches("<fragment ").count(), 1, "{xml}");
        assert_eq!(xml.matches("<b ").count(), 2, "{xml}");
        let imported = parse_cdxml_document(xml, None).unwrap();
        if grouped {
            assert_group_contains(&imported, &["molecule", "text"]);
        } else {
            assert!(!xml.contains("<group "), "{xml}");
            assert_eq!(imported.objects.len(), 2, "{xml}");
            assert!(
                imported
                    .objects
                    .iter()
                    .all(|object| object.object_type != "group"),
                "{xml}"
            );
        }
    };

    let grouped = engine.document_cdxml();
    verify_xml(&grouped, true);
    assert!(grouped.contains("SourceTag=\"retained-with-fragment\""));
    verify_xml(
        &cdx_to_cdxml(&document_to_cdx(&engine.state().document).unwrap()).unwrap(),
        true,
    );
    assert!(engine.undo());
    verify_xml(&engine.document_cdxml(), false);
    assert!(engine.redo());
    verify_xml(&engine.document_cdxml(), true);

    engine.load_cdxml_document(&grouped).unwrap();
    engine.select_all();
    assert!(engine.ungroup_selection());
    verify_xml(&engine.document_cdxml(), false);
    assert!(engine.undo());
    verify_xml(&engine.document_cdxml(), true);
    assert!(engine.redo());
    verify_xml(&engine.document_cdxml(), false);
}

#[test]
fn deleting_an_imported_group_does_not_reintroduce_source_objects_on_save() {
    let source = r#"<CDXML><page id="1">
      <group id="10">
        <t id="11" p="105 100" InterpretChemically="no"><s>reaction note</s></t>
        <arrow id="12" Tail3D="135 115 0" Head3D="180 115 0" ArrowheadHead="Full"/>
      </group>
      <fragment id="20">
        <n id="21" p="50 115"/><n id="22" p="80 115"/>
        <b id="23" B="21" E="22" Order="2"/>
      </fragment>
      <unrecognizedTag id="70" UserValue="keep-surrounding-source"/>
    </page></CDXML>"#;
    let mut engine = Engine::new();
    engine.load_cdxml_document(source).unwrap();
    engine.select_all();
    assert!(engine.group_selection());
    let grouped = engine.document_cdxml();
    assert!(grouped.contains("reaction note") && grouped.contains("<fragment "));

    let assert_empty_export = |engine: &Engine| {
        assert!(engine.state().document.objects.is_empty());
        let xml = engine.document_cdxml();
        assert!(!xml.contains("reaction note"), "{xml}");
        assert!(!xml.contains("<arrow "), "{xml}");
        assert!(!xml.contains("<fragment "), "{xml}");
        assert!(xml.contains("keep-surrounding-source"), "{xml}");
        let cdx = document_to_cdx(&engine.state().document).unwrap();
        let reopened = cdx_to_cdxml(&cdx).unwrap();
        assert!(!reopened.contains("reaction note"), "{reopened}");
        assert!(!reopened.contains("<fragment "), "{reopened}");
    };

    engine.select_all();
    assert!(engine.delete_selection());
    assert_empty_export(&engine);
    assert!(engine.undo());
    assert_eq!(engine.document_cdxml(), grouped);
    assert!(engine.redo());
    assert_empty_export(&engine);
}

#[test]
fn known_terminal_nickname_exports_a_collapsed_fragment_for_chemical_readers() {
    let source = r#"<CDXML><page id="1">
      <fragment id="50">
        <n id="51" p="217 222"/>
        <n id="52" p="247 208" NodeType="Nickname" GenericNickname="OMe">
          <t p="247 212" BoundingBox="242 199 275 215" InterpretChemically="yes">
            <s font="3" size="12">OMe</s>
          </t>
        </n>
        <b id="53" B="51" E="52" />
      </fragment>
    </page></CDXML>"#;
    let document = parse_cdxml_document(source, None).unwrap();
    let check = |xml: &str| {
        assert_eq!(xml.matches("<fragment ").count(), 2, "{xml}");
        assert_eq!(xml.matches("NodeType=\"Fragment\"").count(), 1, "{xml}");
        assert_eq!(
            xml.matches("NodeType=\"ExternalConnectionPoint\"").count(),
            1,
            "{xml}"
        );
        assert_eq!(xml.matches("Element=\"8\"").count(), 1, "{xml}");
        assert_eq!(xml.matches("<b ").count(), 3, "{xml}");
        let reopened = parse_cdxml_document(xml, None).unwrap();
        let editable = reopened.editable_fragments();
        assert_eq!(editable.len(), 1);
        assert_eq!(editable[0].fragment.nodes.len(), 2);
        assert_eq!(editable[0].fragment.bonds.len(), 1);
        assert!(editable[0]
            .fragment
            .nodes
            .iter()
            .any(|node| { node.label.as_ref().is_some_and(|label| label.text == "OMe") }));
        reopened
    };
    let reopened = check(&document_to_cdxml(&document));
    check(&document_to_cdxml(&reopened));
    check(&cdx_to_cdxml(&document_to_cdx(&document).unwrap()).unwrap());

    let unknown = parse_cdxml_document(&source.replace("OMe", "OXYZ"), None).unwrap();
    let unknown = document_to_cdxml(&unknown);
    assert_eq!(unknown.matches("<fragment ").count(), 1);
    assert!(unknown.contains("NodeType=\"Nickname\""));
}

#[test]
fn nested_text_run_colors_and_fonts_survive_cdxml_export() {
    let source = r#"<CDXML><page id="1"><group id="2"><t id="3" p="30 30">
      <s font="3" size="10">AD</s></t></group></page></CDXML>"#;
    let mut document = parse_cdxml_document(source, None).unwrap();
    let text = &mut document.objects[0].children[0];
    text.payload.extra.insert(
        "runs".to_string(),
        json!([
            {"text": "A", "fontFamily": "Arial", "fontSize": 10, "fill": "#ff8000"},
            {"text": "D", "fontFamily": "Symbol", "fontSize": 10, "fill": "#ff8000"}
        ]),
    );

    let exported = document_to_cdxml(&document);
    let reopened = parse_cdxml_document(&exported, None).unwrap();
    let runs = &reopened.objects[0].children[0].payload.extra["runs"];
    assert_eq!(runs[0]["fill"], "#ff8000");
    assert_eq!(runs[1]["fill"], "#ff8000");
    assert_eq!(runs[1]["fontFamily"], "Symbol");
}

#[test]
fn imported_auto_line_height_does_not_gain_caption_line_height() {
    let source = r#"<CDXML><page id="1"><t id="2" p="30 30" LineHeight="auto">
      <s font="3" size="10">caption</s></t></page></CDXML>"#;
    let document = parse_cdxml_document(source, None).unwrap();
    let exported = document_to_cdxml(&document);
    let reopened = parse_cdxml_document(&exported, None).unwrap();
    assert!(reopened.objects[0].meta["import"]["cdxml"]["captionLineHeight"].is_null());
}

#[test]
fn first_bond_width_does_not_replace_document_default() {
    let source = r#"<CDXML LineWidth="0.6"><page id="1"><fragment id="2">
      <n id="3" p="20 20"/><n id="4" p="40 20"/>
      <b id="5" B="3" E="4" LineWidth="1.13"/>
    </fragment></page></CDXML>"#;
    let document = parse_cdxml_document(source, None).unwrap();
    let exported = document_to_cdxml(&document);
    let root = exported
        .lines()
        .find(|line| line.starts_with("<CDXML "))
        .unwrap();
    assert!(root.contains(" LineWidth=\"0.6\""), "{root}");
    assert!(exported.contains("LineWidth=\"1.13\""));
}

#[test]
fn grouped_image_and_fragment_graphics_survive_native_and_cdxml_round_trips() {
    let source = format!(
        r#"<CDXML><page id="1"><group id="2">
      <embeddedobject id="3" BoundingBox="20 20 40 40" PNG="{PNG_HEX}"/>
      <fragment id="4"><graphic id="5" GraphicType="Orbital" OrbitalType="lobe" BoundingBox="60 20 80 40"/></fragment>
      <fragment id="6"><n id="7" p="100 20"/><n id="8" p="120 20"/><b id="9" B="7" E="8"/>
        <t id="10" p="100 50"><s font="3" size="10">caption</s></t>
      </fragment>
    </group></page></CDXML>"#
    );
    let document = parse_cdxml_document(&source, None).unwrap();
    let expected = ["image", "shape", "molecule", "text"];
    assert_group_contains(&document, &expected);
    let saved = serde_json::to_string(&document).unwrap();
    let reopened = parse_document_json(&saved).unwrap();
    assert_group_contains(&reopened, &expected);
    let exported = document_to_cdxml(&reopened);
    assert_group_contains(&parse_cdxml_document(&exported, None).unwrap(), &expected);
}

#[test]
fn standalone_image_inside_nested_groups_keeps_both_groups() {
    let source = format!(
        r#"<CDXML><page id="1"><group id="2"><group id="3">
      <embeddedobject id="4" BoundingBox="20 20 40 40" PNG="{PNG_HEX}"/>
    </group></group></page></CDXML>"#
    );
    let document = parse_cdxml_document(&source, None).unwrap();
    assert_group_contains(&document, &["group"]);
    let inner = &document.objects[0].children[0];
    assert_eq!(inner.children.len(), 1);
    assert_eq!(inner.children[0].object_type, "image");
}

#[test]
fn grouping_existing_special_object_fixtures_captures_every_page_object() {
    for source in [
        include_str!("fixtures/cdxml/rest.cdxml"),
        include_str!("fixtures/cdxml/gel-electrophoresis.cdxml"),
        include_str!("fixtures/cdxml/plasmid-map.cdxml"),
    ] {
        let original = parse_cdxml_document(source, None).unwrap();
        let page_start = source.find("<page").unwrap();
        let content_start = page_start + source[page_start..].find('>').unwrap() + 1;
        let content_end = source.rfind("</page>").unwrap();
        let grouped = format!(
            "{}<group id=\"900000001\">{}</group>{}",
            &source[..content_start],
            &source[content_start..content_end],
            &source[content_end..]
        );
        let document = parse_cdxml_document(&grouped, None).unwrap();
        let expected: Vec<_> = original
            .objects
            .iter()
            .map(|obj| obj.object_type.as_str())
            .collect();
        assert_group_contains(&document, &expected);
        assert_eq!(document.resources.len(), original.resources.len());
    }
}

#[test]
fn grouped_electron_symbols_keep_atom_links_and_charge_on_repeated_reload() {
    for (symbol, expected_charge) in [
        ("Plus", 1),
        ("Minus", -1),
        ("RadicalCation", 1),
        ("RadicalAnion", -1),
    ] {
        for depth in 0..=2 {
            let mut body = format!(
                r#"<fragment id="2"><n id="3" p="30 30" Element="7"/>
              <graphic id="4" GraphicType="Symbol" SymbolType="{symbol}" BoundingBox="32 24 38 24"><represent object="3" attribute="Charge"/></graphic>
            </fragment>"#
            );
            for level in 0..depth {
                body = format!("<group id=\"{}\">{body}</group>", 100 + level);
            }
            let source = format!("<CDXML><page id=\"1\">{body}</page></CDXML>");
            let mut engine = chemsema_engine::Engine::new();
            engine.load_cdxml_document(&source).unwrap();
            for _ in 0..3 {
                let saved = engine.document_json().unwrap();
                let document = parse_document_json(&saved).unwrap();
                let node = document.editable_fragments()[0]
                    .fragment
                    .nodes
                    .iter()
                    .find(|node| node.id == "3")
                    .unwrap();
                assert_eq!(
                    node.charge, expected_charge,
                    "{symbol} at group depth {depth}"
                );
                assert_eq!(
                    chemsema_engine::node_radical_count(node),
                    i32::from(symbol.starts_with("Radical"))
                );
                let symbol_object = document
                    .scene_objects()
                    .into_iter()
                    .find(|object| object.object_type == "symbol")
                    .unwrap();
                assert_eq!(symbol_object.payload.extra["attachedAtomId"], "3");
                assert!(document.links.iter().any(|link| link.kind == "atom-symbol"
                    && link
                        .endpoints
                        .iter()
                        .any(|endpoint| endpoint.entity_id == symbol_object.id)
                    && link
                        .endpoints
                        .iter()
                        .any(|endpoint| endpoint.entity_id == "3")));
                engine.load_document_json(&saved).unwrap();
            }
        }
    }
}

#[test]
fn compound_symbol_representation_does_not_count_existing_atom_attributes_twice() {
    for (symbol, charge) in [("RadicalCation", 1), ("RadicalAnion", -1)] {
        for attribute in ["Charge", "Radical"] {
            for grouped in [false, true] {
                let body = format!(
                    r#"<fragment id="2"><n id="3" p="30 30" Element="7" Charge="{charge}" Radical="Doublet"/>
                  <graphic id="4" GraphicType="Symbol" SymbolType="{symbol}" BoundingBox="32 24 38 24"><represent object="3" attribute="{attribute}"/></graphic>
                </fragment>"#
                );
                let body = if grouped {
                    format!("<group id=\"5\">{body}</group>")
                } else {
                    body
                };
                let mut engine = chemsema_engine::Engine::new();
                engine
                    .load_cdxml_document(&format!("<CDXML><page id=\"1\">{body}</page></CDXML>"))
                    .unwrap();
                for _ in 0..3 {
                    let saved = engine.document_json().unwrap();
                    let document = parse_document_json(&saved).unwrap();
                    let node = &document.editable_fragments()[0].fragment.nodes[0];
                    assert_eq!(node.charge, charge, "{symbol} via {attribute}");
                    assert_eq!(
                        chemsema_engine::node_radical_count(node),
                        1,
                        "{symbol} via {attribute}"
                    );
                    assert_eq!(
                        chemsema_engine::document_to_svg(&document)
                            .matches('•')
                            .count(),
                        0,
                        "the explicit symbol supplies the dot; do not add an atom annotation"
                    );
                    engine.load_document_json(&saved).unwrap();
                }
            }
        }
    }
}

#[test]
fn represented_electron_suppresses_only_the_redundant_radical_annotation() {
    for (symbol, expected_annotations) in [("Electron", 0), ("LonePair", 1)] {
        let source = format!(
            r#"<CDXML><page id="1"><group id="5"><fragment id="2">
          <n id="3" p="30 30" Element="7" Radical="Doublet"/>
          <graphic id="4" GraphicType="Symbol" SymbolType="{symbol}" BoundingBox="32 24 38 24"><represent object="3" attribute="Radical"/></graphic>
        </fragment></group></page></CDXML>"#
        );
        let mut engine = chemsema_engine::Engine::new();
        engine.load_cdxml_document(&source).unwrap();
        let document = parse_document_json(&engine.document_json().unwrap()).unwrap();
        assert_eq!(
            chemsema_engine::node_radical_count(
                &document.editable_fragments()[0].fragment.nodes[0]
            ),
            1
        );
        assert_eq!(
            chemsema_engine::document_to_svg(&document)
                .matches('•')
                .count(),
            expected_annotations,
            "a lone pair is not an unpaired-electron symbol"
        );
    }
}

#[test]
fn anonymous_cdxml_group_round_trips_as_one_owner() {
    let source = r#"<CDXML><page id="30">
      <group id="0" Integral="yes" GroupHint="retain-on-renumber">
        <curve id="31" CurvePoints="0 8 10 10 20 12 25 20 29 23 30 26"/>
        <curve id="32" CurvePoints="30 35 32 39 38 42 48 40 52 46 57 55"/>
      </group>
      <group id="90" GroupHint="existing-numeric-id">
        <curve id="91" CurvePoints="90 95 100 100 120 102 125 110 129 123 133 128"/>
      </group>
    </page></CDXML>"#;
    let document = parse_cdxml_document(source, None).unwrap();
    let reopened = parse_document_json(&serde_json::to_string(&document).unwrap()).unwrap();
    for xml in [
        document_to_cdxml(&reopened),
        cdx_to_cdxml(&document_to_cdx(&reopened).unwrap()).unwrap(),
    ] {
        assert_eq!(xml.matches("<group ").count(), 2, "{xml}");
        assert_eq!(xml.matches("<curve ").count(), 3, "{xml}");
        assert!(!xml.contains("<group id=\"0\""), "{xml}");
        assert!(xml.contains("Integral=\"yes\""), "{xml}");
        let round_trip = parse_cdxml_document(&xml, None).unwrap();
        assert_eq!(round_trip.objects.len(), 2, "{xml}");
        let groups = round_trip
            .interchange_object("cdxml", &[])
            .unwrap()
            .children
            .iter()
            .find(|object| object.name == "page")
            .unwrap()
            .children
            .iter()
            .filter(|object| object.name == "group")
            .collect::<Vec<_>>();
        let main = groups
            .iter()
            .find(|group| group.properties.get("Integral").is_some())
            .unwrap();
        assert_ne!(main.id.as_deref(), Some("0"));
        assert_eq!(
            main.children
                .iter()
                .filter(|child| child.name == "curve")
                .count(),
            2
        );
        let neighbor = groups
            .iter()
            .find(|group| group.id.as_deref() == Some("90"))
            .unwrap();
        assert_eq!(
            neighbor
                .children
                .iter()
                .filter(|child| child.name == "curve")
                .count(),
            1
        );
    }
}

#[test]
fn hidden_drawing_objects_survive_both_chemdraw_encodings() {
    let fragment = r#"<fragment id="2"><n id="3" p="40 50"/><n id="4" p="70 50"/><b id="5" B="3" E="4"/></fragment>"#;
    for depth in 0..=2 {
        let mut drawing = fragment.to_string();
        for i in 0..depth {
            drawing = format!(r#"<group id="{}">{drawing}</group>"#, i + 10);
        }
        let xml = format!(r#"<CDXML><page id="1">{drawing}</page></CDXML>"#);
        let mut document = parse_cdxml_document(&xml, None).unwrap();
        document.objects[0].visible = false;
        for native in [false, true] {
            if native {
                // A newly drawn bond has no imported XML to fall back on.
                document.interchange.clear();
            }
            for encoded in [
                document_to_cdxml(&document),
                cdx_to_cdxml(&document_to_cdx(&document).unwrap()).unwrap(),
            ] {
                let restored = parse_cdxml_document(&encoded, None).unwrap();
                assert_eq!(restored.objects.len(), 1, "depth {depth}");
                let mut current = &restored.objects[0];
                assert!(!current.visible);
                for _ in 0..depth {
                    assert_eq!(current.object_type, "group");
                    assert_eq!(current.children.len(), 1);
                    current = &current.children[0];
                    assert!(current.visible);
                }
                assert_eq!(current.object_type, "molecule");
                let id = current.payload.resource_ref.as_ref().unwrap();
                let graph = restored.resources[id].data.as_fragment().unwrap();
                assert_eq!(graph.nodes.len(), 2);
                assert_eq!(graph.bonds.len(), 1);
                assert!(restored.editable_fragments().is_empty());
            }
        }
    }
}

#[test]
fn hidden_drawing_bracket_pair_keeps_individual_visibility() {
    let source = r#"<CDXML><page id="1">
        <graphic id="2" GraphicType="Bracket" BracketType="Round" BoundingBox="30 80 30 20"/>
        <graphic id="3" GraphicType="Bracket" BracketType="Round" BoundingBox="130 20 130 80"/>
    </page></CDXML>"#;
    for (parent, left, right) in [
        (true, true, true),
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        let mut doc = parse_cdxml_document(source, None).unwrap();
        let group = &mut doc.objects[0];
        group.visible = parent;
        group.children[0].visible = left;
        group.children[1].visible = right;
        for encoded in [
            document_to_cdxml(&doc),
            cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
        ] {
            assert!(!encoded.contains("<group"));
            let restored = parse_cdxml_document(&encoded, None).unwrap();
            let pair = &restored.objects[0];
            assert_eq!(pair.children.len(), 2);
            assert_eq!(pair.visible && pair.children[0].visible, parent && left);
            assert_eq!(pair.visible && pair.children[1].visible, parent && right);
        }
    }
}

#[test]
fn hidden_drawing_lines_and_arrows_keep_visibility() {
    let source = r#"<CDXML><page id="1">
        <graphic id="2" GraphicType="Line" BoundingBox="110 50 20 50" Visible="no"/>
        <arrow id="3" Head3D="110 65 0" Tail3D="20 65 0" ArrowheadHead="Full" Visible="no"/>
        <graphic id="4" GraphicType="Line" BoundingBox="110 80 20 80"/>
    </page></CDXML>"#;
    let doc = parse_cdxml_document(source, None).unwrap();
    assert_eq!(doc.objects.len(), 3);
    assert_eq!(doc.objects.iter().filter(|o| !o.visible).count(), 2);
    for encoded in [
        document_to_cdxml(&doc),
        cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
    ] {
        let restored = parse_cdxml_document(&encoded, None).unwrap();
        assert_eq!(restored.objects.len(), 3);
        for kind in ["arrow", "line"] {
            assert_eq!(
                restored
                    .objects
                    .iter()
                    .filter(|o| !o.visible && o.meta["import"]["cdxml"]["kind"] == kind)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn hidden_drawing_curve_preserves_control_points_and_arrowhead() {
    let source = r#"<CDXML><page id="1">
        <curve id="2" CurvePoints="10 30 20 30 30 40 50 40 60 30 70 30"
            CurveType="8" ArrowheadHead="Full" Visible="no"/>
    </page></CDXML>"#;
    let doc = parse_cdxml_document(source, None).unwrap();
    let curve = &doc.objects[0];
    assert!(!curve.visible);
    assert_eq!(curve.payload.extra["head"], "full");
    for encoded in [
        document_to_cdxml(&doc),
        cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
    ] {
        let restored = parse_cdxml_document(&encoded, None).unwrap();
        assert_eq!(restored.objects.len(), 1);
        let object = &restored.objects[0];
        assert!(!object.visible);
        for key in ["head", "curvePoints", "curveType"] {
            assert_eq!(object.payload.extra[key], curve.payload.extra[key]);
        }
    }
}

#[test]
fn hidden_drawing_shapes_retain_visibility_in_both_formats() {
    for tag in [
        r#"graphic GraphicType="Rectangle""#,
        r#"graphic GraphicType="Rectangle" RectangleType="RoundEdge""#,
        r#"graphic GraphicType="Oval" Center3D="60 55 0" MajorAxisEnd3D="100 55 0" MinorAxisEnd3D="60 80 0""#,
        r#"graphic GraphicType="Orbital" OrbitalType="lobe""#,
        r#"tlcplate OriginFraction="0.1" SolventFrontFraction="0.9""#,
    ] {
        let source = format!(
            r#"<CDXML><page id="1"><{tag} id="2" BoundingBox="20 30 100 80" Visible="no"/></page></CDXML>"#
        );
        let mut doc = parse_cdxml_document(&source, None).unwrap();
        assert!(!doc.objects[0].visible, "{tag}");
        for visible in [true, false] {
            doc.objects[0].visible = visible;
            for encoded in [
                document_to_cdxml(&doc),
                cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
            ] {
                let restored = parse_cdxml_document(&encoded, None).unwrap();
                assert_eq!(restored.objects.len(), 1, "{tag}");
                assert_eq!(restored.objects[0].visible, visible, "{tag}");
                assert_eq!(
                    restored.objects[0].payload.extra["kind"],
                    doc.objects[0].payload.extra["kind"]
                );
            }
        }
    }
}

#[test]
fn hidden_drawing_menu_commands_are_undoable_and_respect_locks() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(r#"<CDXML><page id="1">
        <group id="2" Visible="no">
            <graphic id="3" GraphicType="Rectangle" BoundingBox="10 20 90 60"/>
            <graphic id="4" GraphicType="Rectangle" BoundingBox="110 20 190 60" Visible="no"/>
        </group>
    </page></CDXML>"#).unwrap();
    let start = engine.revision();
    let show = r#"{"type":"show-all-objects"}"#;
    let hide = r#"{"type":"hide-selection"}"#;
    engine.execute_command_json(show).unwrap();
    assert_eq!(engine.revision(), start + 1);
    assert!(engine.state().document.scene_objects().iter().all(|o| o.visible));
    engine.execute_command_json(show).unwrap();
    assert_eq!(engine.revision(), start + 1);
    assert!(engine.undo());
    assert!(!engine.state().document.objects[0].visible);
    assert!(!engine.state().document.objects[0].children[1].visible);
    assert!(engine.redo());
    engine.select_all();
    assert!(engine.set_selection_locked(true));
    let locked = engine.revision();
    engine.execute_command_json(hide).unwrap();
    assert_eq!(engine.revision(), locked);
    engine.execute_command_json(r#"{"type":"unlock-all-objects"}"#).unwrap();
    assert_eq!(engine.revision(), locked + 1);
    engine.select_all();
    engine.execute_command_json(hide).unwrap();
    assert_eq!(engine.revision(), locked + 2);
    assert!(!engine.state().document.objects[0].visible);
    assert!(engine.state().document.objects[0].children.iter().all(|o| o.visible));
    assert!(engine.state().selection.is_empty());
    assert!(engine.undo());
    assert!(engine.state().document.objects[0].visible);
}

#[test]
fn hidden_drawing_molecule_visibility_survives_stripped_container_flags() {
    for grouped in [false, true] {
        let body = r#"<fragment id="3"><n id="4" p="20 50"/><n id="5" p="40 50"/>
            <b id="6" B="4" E="5" Order="1"/></fragment>"#;
        let content = if grouped {
            format!(r#"<group id="2" Visible="no">{body}</group>"#)
        } else {
            body.replace("<fragment ", r#"<fragment Visible="no" "#)
        };
        let xml = format!(r#"<CDXML><page id="1">{content}</page></CDXML>"#);
        let doc = parse_cdxml_document(&xml, None).unwrap();
        for encoded in [
            document_to_cdxml(&doc),
            cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
        ] {
            let original = parse_cdxml_document(&encoded, None).unwrap();
            assert!(!original.objects[0].visible);
            if grouped {
                assert!(original.objects[0].children[0].visible);
            }
            let mut stripped = String::new();
            for line in encoded.lines() {
                if line.contains("<fragment ") || line.contains("<group ") {
                    stripped.push_str(&line.replace(r#" Visible="no""#, ""));
                } else {
                    stripped.push_str(line);
                }
                stripped.push('\n');
            }
            assert_eq!(stripped.matches(r#"Visible="no""#).count(), 3);
            let restored = parse_cdxml_document(&stripped, None).unwrap();
            let mol = if grouped { &restored.objects[0].children[0] } else { &restored.objects[0] };
            assert!(!mol.visible);
            let partial = stripped.replacen(r#" Visible="no""#, "", 1);
            let restored = parse_cdxml_document(&partial, None).unwrap();
            assert!(restored.scene_objects().iter().all(|object| object.visible));
        }
    }
}

#[test]
fn hidden_drawing_show_persists_without_erasing_partial_source_visibility() {
    for flags in [true, false] {
        let xml = format!(
            r#"<CDXML><page id="1"><fragment id="2">
            <n id="3" p="10 10" Visible="no"/><n id="4" p="40 10" Visible="no"/>
            <b id="5" B="3" E="4" Order="1" Visible="{}"/>
            </fragment></page></CDXML>"#, if flags { "no" } else { "yes" }
        );
        let mut engine = Engine::new();
        engine.load_cdxml_document(&xml).unwrap();
        assert_eq!(engine.state().document.objects[0].visible, !flags);
        engine.execute_command_json(r#"{"type":"show-all-objects"}"#).unwrap();
        let saved = engine.document_cdxml();
        assert_eq!(saved.matches(r#"Visible="no""#).count(), if flags { 0 } else { 2 });
        assert!(parse_cdxml_document(&saved, None).unwrap().objects[0].visible);
    }
}

#[test]
fn hidden_drawing_cdx_show_does_not_revive_binary_source_flags() {
    let source = r#"<CDXML><page id="1">
        <graphic id="2" GraphicType="Rectangle" BoundingBox="10 20 90 60" Visible="no"/>
        <fragment id="3" Visible="no"><n id="4" p="20 70"/><n id="5" p="40 70"/>
        <b id="6" B="4" E="5" Order="1"/></fragment>
    </page></CDXML>"#;
    let doc = parse_cdxml_document(source, None).unwrap();
    let encoded = document_to_cdx(&doc).unwrap();
    let mut engine = Engine::new();
    engine.load_cdx_document(&encoded).unwrap();
    assert!(engine.state().document.objects.iter().all(|o| !o.visible));
    engine.execute_command_json(r#"{"type":"show-all-objects"}"#).unwrap();
    let saved = document_to_cdx(&engine.state().document).unwrap();
    assert!(!cdx_to_cdxml(&saved).unwrap().contains(r#"Visible="no""#));
    engine.load_cdx_document(&saved).unwrap();
    assert!(engine.state().document.objects.iter().all(|o| o.visible));
}

#[test]
fn hidden_drawing_mixed_group_survives_loss_of_container_visibility() {
    let xml = r#"<CDXML><page id="1">
      <group id="2" Visible="no">
        <group id="3">
          <graphic id="4" GraphicType="Rectangle" BoundingBox="10 20 100 80"/>
          <arrow id="5" Tail3D="20 50 0" Head3D="90 50 0" ArrowheadHead="Full"/>
          <t id="6" p="10 10"><s>Catalyst</s></t>
        </group>
      </group>
      <graphic id="7" GraphicType="Rectangle" BoundingBox="110 20 200 80"/>
    </page></CDXML>"#;
    let doc = parse_cdxml_document(xml, None).unwrap();
    for encoded in [
        document_to_cdxml(&doc),
        cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
    ] {
        let stripped = encoded.lines().map(|line| {
            if line.contains("<group ") {
                line.replace(r#" Visible="no""#, "")
            } else {
                line.to_owned()
            }
        }).collect::<Vec<_>>().join("\n");
        let restored = parse_cdxml_document(&stripped, None).unwrap();
        let group = restored.objects.iter().find(|obj| obj.object_type == "group").unwrap();
        let leaves = &group.children[0].children;
        assert_eq!(leaves.len(), 3);
        assert!(leaves.iter().all(|o| !o.visible));
        assert!(restored.objects.iter().any(|obj| obj.object_type == "shape" && obj.visible));
    }
    assert!(doc.scene_objects().iter().filter(|obj| obj.object_type != "group").all(|obj| obj.visible));
}

#[test]
fn hidden_drawing_symbol_and_image_survive_without_source_cache() {
    let xml = format!(r#"<CDXML><page id="1" BoundingBox="0 0 300 200">
        <graphic id="2" Visible="no" GraphicType="Symbol" SymbolType="Plus" BoundingBox="20 20 32 20"/>
        <embeddedobject id="3" Visible="no" BoundingBox="20 20 60 60" PNG="{PNG_HEX}"/>
        <t id="4" p="70 70"><s>Control</s></t>
    </page></CDXML>"#);
    let mut doc = parse_cdxml_document(&xml, None).unwrap();
    doc.interchange.clear();
    for visible in [false, true] {
        for kind in ["image", "symbol"] {
            let item = doc.objects.iter_mut().find(|o| o.object_type == kind).unwrap();
            assert!(!item.visible);
            item.visible = visible;
        }
        for encoded in [
            document_to_cdxml(&doc),
            cdx_to_cdxml(&document_to_cdx(&doc).unwrap()).unwrap(),
        ] {
            let restored = parse_cdxml_document(&encoded, None).unwrap();
            for kind in ["image", "symbol", "text"] {
                let mut objects = restored.objects.iter().filter(|o| o.object_type == kind);
                assert_eq!(objects.next().unwrap().visible, visible || kind == "text");
                assert!(objects.next().is_none());
            }
        }
    }
}

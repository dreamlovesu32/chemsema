use chemsema_engine::Engine;

#[test]
fn template_fusion_preserves_charged_atoms_and_rejects_lossy_attachment() {
    let make = |atoms: &str| {
        format!(
            r#"<CDXML BondLength="20"><page id="1"><fragment id="2">
        {atoms}</fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#
        )
    };
    let target = make(r#"<n id="3" p="100 100"/><n id="4" p="120 100"/><b id="8" B="3" E="4"/>"#);
    let charged = make(
        r#"<n id="3" p="100 100" Element="7" Charge="1"/>
        <n id="4" p="120 100"/><n id="5" p="110 117.32"/>
        <b id="8" B="3" E="4"/><b id="9" B="4" E="5"/><b id="10" B="5" E="3"/>"#,
    );
    let pair = make(
        r#"<n id="3" p="100 100" Element="7" Charge="1"/>
        <n id="4" p="120 100" Element="8" Charge="-1"/><b id="8" B="3" E="4"/>"#,
    );
    let insert = |engine: &mut Engine, xml: &str, x, y| {
        let palette: serde_json::Value = serde_json::from_str(
            &engine
                .template_library_palette_json("functional", "Functional", xml)
                .unwrap(),
        )
        .unwrap();
        let template = palette["templates"][0]["documentJson"].as_str().unwrap();
        engine.insert_document_template_json_at("functional:001", template, x, y)
    };
    for x in [100.0, 110.0] {
        let mut engine = Engine::new();
        engine.load_cdxml_document(&target).unwrap();
        let before = engine.document_cdxml();
        let revision = engine.revision();
        let err = insert(&mut engine, &pair, x, 100.0).unwrap_err();
        assert!(err.contains("empty canvas"));
        assert_eq!(engine.revision(), revision);
        assert_eq!(engine.document_cdxml(), before);
        assert!(insert(&mut engine, &charged, x, 100.0).unwrap());
        let mut reopened = Engine::new();
        reopened
            .load_cdxml_document(&engine.document_cdxml())
            .unwrap();
        let entries = reopened.state().document.editable_fragments();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0]
                .fragment
                .nodes
                .iter()
                .filter(|node| node.atomic_number == 7 && node.charge == 1)
                .count(),
            1
        );
        assert!(engine.undo());
        assert_eq!(engine.document_cdxml(), before);
        assert!(insert(&mut engine, &pair, 240.0, 210.0).unwrap());
        assert_eq!(engine.state().document.editable_fragments().len(), 2);
    }
}

#[test]
fn automatic_isotope_label_tracks_order_after_cdx_reopen() {
    use chemsema_engine::{BondVariant, PointerEvent, Tool, ToolState};
    for explicit in ["", r#"NumHydrogens="3""#, r#"NumHydrogens="1""#] {
        let xml = format!(
            r#"<CDXML BondLength="30"><page id="1"><fragment id="2">
            <n id="3" p="120 130" Isotope="13" {explicit}/><n id="4" p="150 130"/>
            <b id="6" B="3" E="4" Order="1"/>
            </fragment></page></CDXML>"#
        );
        let mut engine = Engine::new();
        engine.load_cdxml_document(&xml).unwrap();
        engine
            .load_cdx_document(&engine.document_cdx().unwrap())
            .unwrap();
        let check = |e: &Engine, h: u8| {
            let fragment = e.state().document.editable_fragment().unwrap().fragment;
            let atom = fragment
                .nodes
                .iter()
                .find(|n| n.atom_properties.isotope_mass.is_some())
                .unwrap();
            let expected = if explicit.ends_with("1\"") { 1 } else { h };
            assert_eq!(atom.num_hydrogens, expected);
            let text = if expected == 1 {
                "13CH".to_string()
            } else {
                format!("13CH{expected}")
            };
            assert_eq!(
                atom.label.as_ref().unwrap().source_text.as_deref(),
                Some(text.as_str())
            );
            assert!(e
                .document_cdxml()
                .contains(&format!("NumHydrogens=\"{expected}\"")));
        };
        check(&engine, 3);
        engine.set_tool_state(ToolState {
            active_tool: Tool::Bond,
            bond_variant: BondVariant::Single,
            ..ToolState::default()
        });
        let event = || PointerEvent {
            x: 135.0,
            y: 130.0,
            button: Some(0),
            alt_key: false,
        };
        engine.pointer_down(event());
        engine.pointer_up(event());
        check(&engine, 2);
        assert!(engine.undo());
        check(&engine, 3);
        assert!(engine.redo());
        check(&engine, 2);
    }
}

#[test]
fn replacing_a_cdxml_bond_does_not_restore_the_imported_style_or_reassign_an_isotope() {
    use chemsema_engine::{BondVariant, PointerEvent, Tool, ToolState};
    for attrs in [r#"id="6""#, ""] {
        for redraw in [true, false] {
            let xml = format!(
                r#"<CDXML BondLength="30"><page id="1"><fragment id="2">
                <n id="3" p="120 130" Isotope="13" SourceTag="removed"/>
                <n id="4" p="150 130"/><n id="5" p="165 156"/>
                <b {attrs} B="3" E="4" Display="WedgeBegin" SourceBondTag="old"/>
                <b id="7" B="4" E="5" SourceBondTag="kept"/>
                </fragment></page></CDXML>"#
            );
            let mut engine = Engine::new();
            engine.load_cdxml_document(&xml).unwrap();
            let event = |x, y| PointerEvent {
                x,
                y,
                button: Some(0),
                alt_key: false,
            };
            let tool = |active_tool| ToolState {
                active_tool,
                bond_variant: BondVariant::Single,
                ..ToolState::default()
            };
            if redraw {
                engine.set_tool_state(tool(Tool::Delete));
                engine.pointer_down(event(135.0, 130.0));
                engine.pointer_up(event(135.0, 130.0));
                engine.set_tool_state(tool(Tool::Bond));
                engine.pointer_down(event(150.0, 130.0));
                engine.pointer_move(event(174.0, 106.0));
                engine.pointer_up(event(174.0, 106.0));
            } else {
                engine.set_tool_state(tool(Tool::Bond));
                engine.pointer_down(event(135.0, 130.0));
                engine.pointer_up(event(135.0, 130.0));
            }
            let saved = engine.document_cdxml();
            assert_eq!(saved.matches("<b ").count(), 2);
            assert!(!saved.contains("WedgeBegin"), "{saved}");
            assert_eq!(saved.contains(r#"Isotope="13""#), !redraw);
            assert_eq!(saved.contains(r#"SourceBondTag="old""#), !redraw);
            assert!(saved.contains(r#"SourceBondTag="kept""#));
            assert!(engine.undo());
            assert!(engine.redo());
            assert_eq!(engine.document_cdxml(), saved);
        }
    }
}

#[test]
fn erased_bond_does_not_return_beside_a_surviving_double_bond() {
    use chemsema_engine::{PointerEvent, Tool, ToolState};
    for (other, start) in [
        ("", "4"),
        (r#"<n id="7" p="140 70"/>"#, "7"),
        (r#"</fragment><fragment id="9"><n id="7" p="140 70"/>"#, "7"),
    ] {
        let xml = format!(
            r#"<CDXML BondLength="40"><page id="1"><fragment id="2">
            <n id="3" p="20 70"/><n id="4" p="60 70"/><b id="5" B="3" E="4"/>
            {other}<n id="6" p="180 70"/>
            <b id="8" B="{start}" E="6" Order="2" SourceBondTag="kept"/>
            </fragment></page></CDXML>"#
        );
        let mut engine = Engine::new();
        engine.load_cdxml_document(&xml).unwrap();
        engine.set_tool_state(ToolState {
            active_tool: Tool::Delete,
            ..ToolState::default()
        });
        let event = || PointerEvent {
            x: 40.0,
            y: 70.0,
            button: Some(0),
            alt_key: false,
        };
        engine.pointer_down(event());
        engine.pointer_up(event());
        let saved = engine.document_cdxml();
        assert_eq!(saved.matches("<n ").count(), 2, "{saved}");
        assert_eq!(saved.matches("<b ").count(), 1, "{saved}");
        assert!(saved.contains(r#"Order="2""#));
        assert!(saved.contains(r#"SourceBondTag="kept""#));
        assert!(engine.undo());
        assert_eq!(engine.document_cdxml().matches("<b ").count(), 2);
        assert!(engine.redo());
        assert_eq!(engine.document_cdxml(), saved);
    }
}

#[test]
fn erased_last_imported_bond_stays_deleted_on_save_and_redo() {
    use chemsema_engine::{PointerEvent, Tool, ToolState};
    for (y, binary) in [
        ("70", false),
        ("0", false),
        ("bad", false),
        ("70", true),
        ("0", true),
    ] {
        let xml = format!(
            r#"<CDXML BondLength="40"><page id="1"><fragment id="2" BoundingBox="10 40 90 100">
            <n id="3" p="20 {y}"/><n id="4" p="60 {y}"/><b id="5" B="3" E="4"/>
            </fragment></page></CDXML>"#
        );
        let mut engine = Engine::new();
        engine.load_cdxml_document(&xml).unwrap();
        if binary {
            let bytes = engine.document_cdx().unwrap();
            engine.load_cdx_document(&bytes).unwrap();
        }
        engine.set_tool_state(ToolState {
            active_tool: Tool::Delete,
            ..ToolState::default()
        });
        let event = || PointerEvent {
            x: 40.0,
            y: y.parse().unwrap_or(0.0),
            button: Some(0),
            alt_key: false,
        };
        engine.pointer_down(event());
        engine.pointer_up(event());
        let check = |engine: &Engine| {
            let saved = engine.document_cdxml();
            assert!(!saved.contains("<b "), "{y}: {saved}");
            let mut reopened = Engine::new();
            reopened.load_cdxml_document(&saved).unwrap();
            assert!(!reopened.document_cdxml().contains("<b "));
            reopened
                .load_cdx_document(&engine.document_cdx().unwrap())
                .unwrap();
            assert!(!reopened.document_cdxml().contains("<b "));
        };
        check(&engine);
        assert!(engine.undo());
        assert!(engine.document_cdxml().contains("<b "));
        assert!(engine.redo());
        check(&engine);
    }
}

#[test]
fn literal_zero_outside_a_fragment_box_is_not_a_parse_fallback() {
    use chemsema_engine::{hit_test_bond, Point};
    let xml = r#"<CDXML BondLength="20"><page id="1">
        <fragment id="2" BoundingBox="50 50 90 90">
          <n id="3" p="0 0"/><n id="4" p="20 0"/>
          <b id="5" B="3" E="4"/>
        </fragment></page></CDXML>"#;
    let mut engine = Engine::new();
    engine.load_cdxml_document(xml).unwrap();
    assert!(hit_test_bond(&engine.state().document, Point::new(10.0, 0.0), 1.0).is_some());
}

#[test]
fn imported_bonds_outside_a_stale_fragment_box_remain_editable() {
    use chemsema_engine::{hit_test_bond, Point};
    for bounds in ["0 0 20 20", "99 99 105 105", "90 90 130 130"] {
        let xml = format!(
            r#"<CDXML BondLength="20"><page id="1">
            <fragment id="2" BoundingBox="{bounds}">
              <n id="3" p="100 100"/><n id="4" p="120 100"/>
              <b id="5" B="3" E="4"/>
            </fragment></page></CDXML>"#
        );
        let mut engine = Engine::new();
        engine.load_cdxml_document(&xml).unwrap();
        let check = |e: &Engine| {
            let doc = &e.state().document;
            assert!(hit_test_bond(doc, Point::new(110.0, 100.0), 1.0).is_some());
            assert!(hit_test_bond(doc, Point::new(10.0, 10.0), 1.0).is_none());
        };
        check(&engine);
        let mut reopened = Engine::new();
        reopened
            .load_cdxml_document(&engine.document_cdxml())
            .unwrap();
        check(&reopened);
    }
}

#[test]
fn repeated_ring_templates_reuse_the_whole_shared_path() {
    let ring = r#"<CDXML BondLength="30"><page id="1"><fragment id="2">
      <n id="3" p="195.31 139.33"/><n id="4" p="225.31 139.33"/>
      <n id="5" p="240.31 165.31"/><n id="6" p="225.31 191.29"/>
      <n id="7" p="195.31 191.29"/><n id="8" p="180.31 165.31"/>
      <b id="9" B="3" E="4"/><b id="10" B="4" E="5"/><b id="11" B="5" E="6"/>
      <b id="12" B="6" E="7"/><b id="13" B="7" E="8"/><b id="14" B="8" E="3"/>
      </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let mut engine = Engine::new();
    engine.load_cdxml_document(ring).unwrap();
    let palette: serde_json::Value = serde_json::from_str(
        &engine
            .template_library_palette_json("rings", "Rings", ring)
            .unwrap(),
    )
    .unwrap();
    let tpl = palette["templates"][0]["documentJson"].as_str().unwrap();
    let insert = |e: &mut Engine, x, y| {
        e.insert_document_template_json_at("rings:001", tpl, x, y)
            .unwrap()
    };
    let check = |e: &Engine, atoms, bonds| {
        let fragments = e.state().document.editable_fragments();
        assert_eq!(fragments.len(), 1);
        let f = fragments[0].fragment;
        assert_eq!((f.nodes.len(), f.bonds.len()), (atoms, bonds));
        for (i, n) in f.nodes.iter().enumerate() {
            assert!(f.nodes[..i]
                .iter()
                .all(|other| n.point().distance(other.point()) > 29.9));
        }
    };
    assert!(insert(&mut engine, 210.31, 139.33));
    check(&engine, 10, 11);
    let revision = engine.revision();
    assert!(!insert(&mut engine, 210.31, 139.33));
    assert_eq!(revision, engine.revision());
    assert!(insert(&mut engine, 232.81, 152.32));
    check(&engine, 13, 15);
    assert!(engine.undo());
    check(&engine, 10, 11);
    assert!(engine.redo());
    check(&engine, 13, 15);
    let mut reopened = Engine::new();
    reopened
        .load_cdxml_document(&engine.document_cdxml())
        .unwrap();
    check(&reopened, 13, 15);
}

#[test]
fn spiro_template_centers_both_arms_in_the_open_sector() {
    let ring = r#"<CDXML BondLength="14.4"><page id="1"><fragment id="2">
        <n id="3" p="100 100"/><n id="4" p="114.4 100"/><n id="5" p="121.6 112.47"/>
        <n id="6" p="114.4 124.94"/><n id="7" p="100 124.94"/><n id="8" p="92.8 112.47"/>
        <b id="9" B="3" E="4"/><b id="10" B="4" E="5"/><b id="11" B="5" E="6"/>
        <b id="12" B="6" E="7"/><b id="13" B="7" E="8"/><b id="14" B="8" E="3"/>
        </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let mut engine = Engine::new();
    engine.load_cdxml_document(ring).unwrap();
    let palette: serde_json::Value = serde_json::from_str(
        &engine
            .template_library_palette_json("rings", "Rings", ring)
            .unwrap(),
    )
    .unwrap();
    let template = palette["templates"][0]["documentJson"].as_str().unwrap();
    assert!(engine
        .insert_document_template_json_at("rings:001", template, 100.0, 100.0)
        .unwrap());
    let check = |engine: &Engine| {
        let fragments = engine.state().document.editable_fragments();
        assert_eq!(fragments.len(), 1);
        let f = fragments[0].fragment;
        assert_eq!(f.nodes.len(), 11);
        assert_eq!(f.bonds.len(), 12);
        for (i, node) in f.nodes.iter().enumerate() {
            for other in &f.nodes[..i] {
                assert!(node.point().distance(other.point()) > 14.3);
            }
        }
    };
    check(&engine);
    assert!(engine.undo());
    assert_eq!(
        engine.state().document.editable_fragments()[0]
            .fragment
            .nodes
            .len(),
        6
    );
    assert!(engine.redo());
    check(&engine);
    let mut reopened = Engine::new();
    reopened
        .load_cdxml_document(&engine.document_cdxml())
        .unwrap();
    check(&reopened);
}

#[test]
fn fused_template_rings_stay_on_opposite_sides_of_the_shared_bond() {
    let ring = |edge: &str, y: f64| {
        format!(
            r#"<CDXML BondLength="14.4"><page id="1"><fragment id="2">
        <n id="3" p="100 100"/><n id="4" p="114.4 100"/><n id="5" p="107.2 {y}"/>
        <b id="6" {edge}/><b id="7" B="4" E="5"/><b id="8" B="5" E="3"/>
        </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#
        )
    };
    let direct = r#"B="3" E="4""#;
    let check = |engine: &Engine| {
        let fragments = engine.state().document.editable_fragments();
        assert_eq!(fragments.len(), 1);
        let fragment = fragments[0].fragment;
        assert_eq!(fragment.nodes.len(), 4);
        assert_eq!(fragment.bonds.len(), 5);
        let ys: Vec<_> = fragment
            .nodes
            .iter()
            .map(|n| fragments[0].world_point_for_node(n).y)
            .collect();
        assert!(ys.iter().any(|&y| y < 90.0), "{ys:?}");
        assert!(ys.iter().any(|&y| y > 110.0), "{ys:?}");
    };
    for edge in [direct, r#"B="4" E="3""#] {
        for y in [87.53, 112.47] {
            let mut engine = Engine::new();
            engine.load_cdxml_document(&ring(edge, 112.47)).unwrap();
            let palette: serde_json::Value = serde_json::from_str(
                &engine
                    .template_library_palette_json("rings", "Rings", &ring(direct, y))
                    .unwrap(),
            )
            .unwrap();
            let template = palette["templates"][0]["documentJson"].as_str().unwrap();
            assert!(engine
                .insert_document_template_json_at("rings:001", template, 107.2, 100.0)
                .unwrap());
            check(&engine);
            assert!(engine.undo());
            assert_eq!(
                engine.state().document.editable_fragments()[0]
                    .fragment
                    .nodes
                    .len(),
                3
            );
            assert!(engine.redo());
            check(&engine);
            let mut reopened = Engine::new();
            reopened
                .load_cdxml_document(&engine.document_cdxml())
                .unwrap();
            check(&reopened);
        }
    }
}

#[test]
fn engine_exposes_ui_palette_payloads() {
    let engine = Engine::new();

    let toolbar_colors: serde_json::Value =
        serde_json::from_str(&engine.toolbar_color_palette_json(r##"["#336699"]"##)).unwrap();
    assert_eq!(toolbar_colors["type"], "toolbar-color-palette");
    assert!(toolbar_colors["colors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["value"] == "#336699"));

    let color_dialog: serde_json::Value =
        serde_json::from_str(&engine.color_dialog_palette_json("#ff0000", r##"["#336699"]"##))
            .unwrap();
    assert_eq!(color_dialog["type"], "color-dialog");
    assert_eq!(color_dialog["selected"], "#ff0000");
    assert!(color_dialog["basicColors"].as_array().unwrap().len() >= 48);

    let text_symbols: serde_json::Value =
        serde_json::from_str(&engine.text_symbol_palette_json()).unwrap();
    assert_eq!(text_symbols["type"], "text-symbol-palette");
    assert!(text_symbols["groups"].as_array().unwrap().len() >= 3);

    let elements: serde_json::Value = serde_json::from_str(&engine.element_palette_json()).unwrap();
    assert_eq!(elements["type"], "periodic-table");
    assert_eq!(elements["current"]["symbol"], "P");
    assert!(elements["elements"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["symbol"] == "C" && entry["color"]["background"] == "#000000"));
}

#[test]
fn engine_applies_element_palette_selection() {
    let mut engine = Engine::new();

    assert!(engine
        .apply_element_palette_json(r#"{"symbol":"O"}"#)
        .unwrap());

    let elements: serde_json::Value = serde_json::from_str(&engine.element_palette_json()).unwrap();
    assert_eq!(elements["current"]["symbol"], "O");
    assert_eq!(elements["current"]["atomicNumber"], 8);
}

#[test]
fn engine_builds_template_palette_documents_and_icons_from_cdxml_pages() {
    let engine = Engine::new();
    let source = r#"<CDXML BondLength="14.4">
      <page id="1"><fragment id="2"><n id="3" p="0 0"/><n id="4" p="14.4 0"/><b id="5" B="3" E="4"/></fragment><annotation Keyword="Name" Content="ethane"/></page>
      <page id="6"><graphic id="7" GraphicType="Rectangle" RectangleType="Plain" BoundingBox="10 10 40 30"/></page>
      <templategrid NumRows="1" NumColumns="2" PaneHeight="24" extent="24 24"/>
    </CDXML>"#;
    let palette: serde_json::Value = serde_json::from_str(
        &engine
            .template_library_palette_json("test-library", "Test Library", source)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(palette["type"], "template-library-palette");
    assert_eq!(palette["library"]["templateCount"], 2);
    assert_eq!(palette["templates"][0]["id"], "test-library:page-1");
    assert_eq!(palette["templates"][0]["label"], "ethane");
    assert!(palette["templates"][0]["iconSvg"]
        .as_str()
        .unwrap()
        .contains("cc-kernel-template-icon"));
    assert!(palette["templates"][0]["documentJson"]
        .as_str()
        .unwrap()
        .contains("\"resources\""));
}

#[test]
fn document_template_insertion_centers_content_and_preserves_styles() {
    let source = r#"<CDXML><page id="1"><graphic id="2" GraphicType="Rectangle" RectangleType="Plain" BoundingBox="10 10 40 30"/></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let engine = Engine::new();
    let palette: serde_json::Value = serde_json::from_str(
        &engine
            .template_library_palette_json("shapes", "Shapes", source)
            .unwrap(),
    )
    .unwrap();
    let mut template_document: serde_json::Value =
        serde_json::from_str(palette["templates"][0]["documentJson"].as_str().unwrap()).unwrap();
    template_document["styles"]["style_template_custom"] = serde_json::json!({
        "kind": "shape",
        "stroke": "#d12f2f",
        "strokeWidth": 2.25,
        "fill": "#f8dddd"
    });
    template_document["entities"]["scene"][0]["styleRef"] =
        serde_json::json!("style_template_custom");

    let mut target = Engine::new();
    assert!(target
        .insert_document_template_json_at(
            "shapes:001",
            &serde_json::to_string(&template_document).unwrap(),
            100.0,
            200.0,
        )
        .unwrap());
    let bounds = target
        .render_bounds(chemsema_engine::RenderBoundsScope::Selection)
        .unwrap();
    assert!(
        ((bounds[0] + bounds[2]) * 0.5 - 100.0).abs() < 0.02,
        "{bounds:?}"
    );
    assert!(
        ((bounds[1] + bounds[3]) * 0.5 - 200.0).abs() < 0.02,
        "{bounds:?}"
    );
    assert!(target.state().document.styles.values().any(|style| {
        style.get("stroke").and_then(serde_json::Value::as_str) == Some("#d12f2f")
    }));
}

#[test]
fn molecular_template_click_on_atom_merges_primary_node_and_uses_open_direction() {
    let template_cdxml = r#"<CDXML BondLength="14.4"><page id="1"><fragment id="2">
      <n id="3" p="0 0"/><n id="4" p="12.47 -7.2"/><n id="5" p="24.94 0"/>
      <b id="6" B="3" E="4"/><b id="7" B="4" E="5" Order="2"/>
    </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let palette_engine = Engine::new();
    let palette: serde_json::Value = serde_json::from_str(
        &palette_engine
            .template_library_palette_json("functional", "Functional", template_cdxml)
            .unwrap(),
    )
    .unwrap();
    let template_json = palette["templates"][0]["documentJson"].as_str().unwrap();

    let mut target = Engine::new();
    target
        .load_cdxml_document(
            r#"<CDXML BondLength="14.4"><page id="10"><fragment id="11">
              <n id="12" p="100 100"/><n id="13" p="112.47 92.8"/><n id="14" p="124.94 100"/>
              <b id="15" B="12" E="13"/><b id="16" B="13" E="14" Order="2"/>
            </fragment></page></CDXML>"#,
        )
        .unwrap();
    let changed = target
        .insert_document_template_json_at("functional:001", template_json, 100.0, 100.0)
        .unwrap();
    assert!(
        changed,
        "selection={:?} fragments={:?}",
        target.state().selection,
        target
            .state()
            .document
            .editable_fragments()
            .into_iter()
            .map(|entry| (
                entry.object.id.clone(),
                entry
                    .fragment
                    .nodes
                    .iter()
                    .map(|node| (node.id.clone(), entry.world_point_for_node(node)))
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
    );

    let fragments = target.state().document.editable_fragments();
    assert_eq!(fragments.len(), 1);
    assert_eq!(fragments[0].fragment.nodes.len(), 5);
    assert_eq!(fragments[0].fragment.bonds.len(), 4);
    let anchor = fragments[0]
        .fragment
        .nodes
        .iter()
        .find(|node| node.id == "12")
        .unwrap();
    let anchor_point = fragments[0].world_point_for_node(anchor);
    let attached = fragments[0]
        .fragment
        .bonds
        .iter()
        .find(|bond| (bond.begin == "12" || bond.end == "12") && bond.id != "15")
        .unwrap();
    let other_id = if attached.begin == "12" {
        &attached.end
    } else {
        &attached.begin
    };
    let other = fragments[0]
        .fragment
        .nodes
        .iter()
        .find(|node| &node.id == other_id)
        .unwrap();
    let other_point = fragments[0].world_point_for_node(other);
    assert!(
        other_point.x < anchor_point.x,
        "attached template should turn into the open half-plane: {anchor_point:?} -> {other_point:?}"
    );
}

#[test]
fn molecular_template_click_on_bond_fuses_primary_bond_and_keeps_target_bond() {
    let template_cdxml = r#"<CDXML BondLength="14.4"><page id="1"><fragment id="2">
      <n id="3" p="0 0"/><n id="4" p="12.47 -7.2"/><n id="5" p="24.94 0"/>
      <b id="6" B="3" E="4"/><b id="7" B="4" E="5" Order="2"/>
    </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let palette_engine = Engine::new();
    let palette: serde_json::Value = serde_json::from_str(
        &palette_engine
            .template_library_palette_json("functional", "Functional", template_cdxml)
            .unwrap(),
    )
    .unwrap();
    let template_json = palette["templates"][0]["documentJson"].as_str().unwrap();

    let mut target = Engine::new();
    target
        .load_cdxml_document(
            r#"<CDXML BondLength="14.4"><page id="10"><fragment id="11">
              <n id="12" p="100 100"/><n id="13" p="112.47 92.8"/><n id="14" p="124.94 100"/>
              <b id="15" B="12" E="13"/><b id="16" B="13" E="14" Order="2"/>
            </fragment></page></CDXML>"#,
        )
        .unwrap();
    assert!(target
        .insert_document_template_json_at(
            "functional:001",
            template_json,
            (112.47 + 124.94) * 0.5,
            (92.8 + 100.0) * 0.5,
        )
        .unwrap());

    let fragments = target.state().document.editable_fragments();
    assert_eq!(fragments.len(), 1);
    assert_eq!(fragments[0].fragment.nodes.len(), 4);
    assert_eq!(fragments[0].fragment.bonds.len(), 3);
    let retained = fragments[0]
        .fragment
        .bonds
        .iter()
        .find(|bond| bond.id == "16")
        .unwrap();
    assert_eq!(retained.order, 2);
    assert_eq!(
        fragments[0]
            .fragment
            .bonds
            .iter()
            .filter(|bond| {
                (bond.begin == "13" && bond.end == "14") || (bond.begin == "14" && bond.end == "13")
            })
            .count(),
        1,
        "the source fusion bond must be discarded instead of duplicated",
    );
}

#[test]
fn molecular_template_fusion_remaps_semantic_references_to_retained_entities() {
    let template_cdxml = r#"<CDXML BondLength="14.4"><page id="1"><fragment id="2">
      <n id="3" p="0 0"/><n id="4" p="14.4 0"/><n id="5" p="7.2 -12.47"/>
      <b id="6" B="3" E="4" Order="2"/><b id="7" B="4" E="5"/><b id="8" B="5" E="3"/>
    </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let palette_engine = Engine::new();
    let palette: serde_json::Value = serde_json::from_str(
        &palette_engine
            .template_library_palette_json("semantic", "Semantic", template_cdxml)
            .unwrap(),
    )
    .unwrap();
    let mut template: serde_json::Value =
        serde_json::from_str(palette["templates"][0]["documentJson"].as_str().unwrap()).unwrap();
    let resource_id = template["entities"]["scene"][0]["payload"]["resourceRef"]
        .as_str()
        .unwrap()
        .to_string();
    let fragment = &mut template["resources"][&resource_id]["data"];
    fragment["stereo"] = serde_json::json!([{
        "kind": "doubleBond",
        "id": "stereo-template",
        "bond": "6",
        "leftReference": "3",
        "rightReference": "5",
        "relation": "opposite"
    }]);
    fragment["interactions"] = serde_json::json!([{
        "id": "interaction-template",
        "kind": "coordination",
        "centers": [
            {"role": "donor", "atoms": ["3"]},
            {"role": "acceptor", "atoms": ["5"]}
        ]
    }]);
    fragment["coloredAreas"] = serde_json::json!([{
        "id": "area-template",
        "color": "#00ff00",
        "basisBonds": ["6", "7", "8"]
    }]);

    let mut target = Engine::new();
    target
        .load_cdxml_document(
            r#"<CDXML BondLength="14.4"><page id="10"><fragment id="11">
              <n id="12" p="100 100"/><n id="13" p="114.4 100"/>
              <b id="15" B="12" E="13" Order="2"/>
            </fragment></page></CDXML>"#,
        )
        .unwrap();
    assert!(target
        .insert_document_template_json_at(
            "semantic:001",
            &serde_json::to_string(&template).unwrap(),
            107.2,
            100.0,
        )
        .unwrap());

    let fragments = target.state().document.editable_fragments();
    assert_eq!(fragments.len(), 1);
    let fragment = fragments[0].fragment;
    let stereo = serde_json::to_value(&fragment.stereo).unwrap();
    assert_eq!(stereo[0]["bond"], "15");
    assert_eq!(stereo[0]["leftReference"], "12");
    let interactions = serde_json::to_value(&fragment.interactions).unwrap();
    assert_eq!(interactions[0]["centers"][0]["atoms"][0], "12");
    assert!(fragment.colored_areas[0]
        .basis_bonds
        .iter()
        .any(|bond| bond == "15"));
}

#[test]
fn document_template_scales_from_library_bond_length_to_target_bond_length() {
    let template_cdxml = r#"<CDXML BondLength="14.4"><page id="1"><fragment id="2">
      <n id="3" p="0 0"/><n id="4" p="14.4 0"/><b id="5" B="3" E="4"/>
    </fragment></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let palette_engine = Engine::new();
    let palette: serde_json::Value = serde_json::from_str(
        &palette_engine
            .template_library_palette_json("scale", "Scale", template_cdxml)
            .unwrap(),
    )
    .unwrap();
    let mut target = Engine::new();
    target
        .load_cdxml_document(
            r#"<CDXML BondLength="28.8"><page id="10"><fragment id="11">
              <n id="12" p="0 0"/><n id="13" p="28.8 0"/><b id="14" B="12" E="13"/>
            </fragment></page></CDXML>"#,
        )
        .unwrap();
    assert!(target
        .insert_document_template_json_at(
            "scale:001",
            palette["templates"][0]["documentJson"].as_str().unwrap(),
            200.0,
            200.0,
        )
        .unwrap());
    let inserted = target
        .state()
        .document
        .editable_fragments()
        .into_iter()
        .find(|entry| entry.object.id != "11")
        .unwrap();
    let begin = inserted.world_point_for_node(&inserted.fragment.nodes[0]);
    let end = inserted.world_point_for_node(&inserted.fragment.nodes[1]);
    assert!((begin.distance(end) - 28.8).abs() < 0.02);
}

#[test]
fn nonmolecular_template_over_atom_uses_explicit_center_placement() {
    let source = r#"<CDXML><page id="1"><graphic id="2" GraphicType="Rectangle" RectangleType="Plain" BoundingBox="10 10 40 30"/></page><templategrid NumRows="1" NumColumns="1" PaneHeight="24" extent="24 24"/></CDXML>"#;
    let palette_engine = Engine::new();
    let palette: serde_json::Value = serde_json::from_str(
        &palette_engine
            .template_library_palette_json("shape", "Shape", source)
            .unwrap(),
    )
    .unwrap();
    let mut target = Engine::new();
    target
        .load_cdxml_document(
            r#"<CDXML><page id="10"><fragment id="11"><n id="12" p="100 100"/></fragment></page></CDXML>"#,
        )
        .unwrap();
    assert!(target
        .insert_document_template_json_at(
            "shape:001",
            palette["templates"][0]["documentJson"].as_str().unwrap(),
            100.0,
            100.0,
        )
        .unwrap());
    let bounds = target
        .render_bounds(chemsema_engine::RenderBoundsScope::Selection)
        .unwrap();
    assert!(((bounds[0] + bounds[2]) * 0.5 - 100.0).abs() < 0.02);
    assert!(((bounds[1] + bounds[3]) * 0.5 - 100.0).abs() < 0.02);
}

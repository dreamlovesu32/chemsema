use chemsema_engine::{document_to_sdf, parse_sdf_document, AtomRadical};

const MOL: &str = "\n  Test\n\n  0  0  0     0  0            999 V3000
M  V30 BEGIN CTAB
M  V30 COUNTS 3 2 0 0 0
M  V30 BEGIN ATOM
M  V30 34 C -1.5 0 0 0 MA-
M  V30 SS=13
M  V30 75 C 0 0 0 0 RAD=2 VAL=3
M  V30 9 O 1.5 0 0 0 CHG=-1
M  V30 END ATOM
M  V30 BEGIN BOND
M  V30 15 1 75 34 CFG=1
M  V30 41 1 75 9 CFG=3
M  V30 END BOND
M  V30 END CTAB
M  END
>  <Note>
line $$$$ data
中文

$$$$
";

#[test]
fn v3000_sparse_indices_continuations_and_stereo_survive_editable_roundtrip() {
    let mut source = MOL.replace('\n', "\r\n");
    for _ in 0..3 {
        let doc = parse_sdf_document(&source, None).unwrap();
        let f = doc.editable_fragments()[0].fragment;
        assert_eq!(f.nodes[0].atom_properties.isotope_mass, Some(13));
        assert_eq!(f.nodes[1].atom_properties.radical, AtomRadical::Doublet);
        assert_eq!(f.nodes[2].charge, -1);
        for (b, target, stereo) in [(0, 0, "solid-wedge"), (1, 2, "hashed-wedge")] {
            assert_eq!(f.bonds[b].begin, f.nodes[1].id);
            assert_eq!(f.bonds[b].end, f.nodes[target].id);
            assert_eq!(f.bonds[b].stereo.as_ref().unwrap().kind, stereo);
        }
        source = document_to_sdf(&doc).unwrap();
        assert!(source.contains("V3000") && source.contains("line $$$$ data\n中文"));
    }
}

#[test]
fn v3000_rejects_unrepresentable_or_broken_second_record() {
    for (a, b) in [
        ("34 C", "34 *"),
        ("34 C", "75 C"),
        ("9 O", "9 [O,N]"),
        ("CFG=1", "CFG=2"),
        ("1 75 34", "1 75 77"),
        ("1 75 34", "1 75 75"),
        ("1 75 34", "4 75 34"),
        ("CHG=-1", "CHG=-1 CHG=1"),
        ("CHG=-1", "CHG=NaN"),
        ("-1.5", "NaN"),
        ("COUNTS 3", "COUNTS 3000000000"),
        (
            "END CTAB",
            "BEGIN COLLECTION\nM  V30 END COLLECTION\nM  V30 END CTAB",
        ),
        ("0 0 RAD", "1 0 RAD"),
        ("0 0 RAD", "0 3 RAD"),
        ("END ATOM", "END OTHER"),
    ] {
        let bad = MOL.replace(a, b);
        let err = parse_sdf_document(&format!("{MOL}{bad}"), None).unwrap_err();
        assert!(err.contains("Record 2"), "{err} {b}");
    }
}

#[test]
fn mixed_sdf_records_with_empty_titles_keep_record_boundaries() {
    let one="\n  Test\n\n  1  0  0  0  0  0            999 V2000\n    0.0000    0.0000    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\nM  END\n$$$$\n";
    let doc = parse_sdf_document(&format!("{one}{MOL}{one}"), None).unwrap();
    let out = document_to_sdf(&doc).unwrap();
    assert_eq!(out.matches("V2000").count(), 2);
    assert_eq!(out.matches("V3000").count(), 1);
    assert_eq!(
        parse_sdf_document(&out, None)
            .unwrap()
            .editable_fragments()
            .len(),
        3
    );
}

#[test]
fn edited_atom_does_not_export_stale_source_valence() {
    let mut doc = parse_sdf_document(MOL, None).unwrap();
    let id = doc.editable_fragments()[0].object.id.clone();
    assert!(document_to_sdf(&doc).unwrap().contains("VAL=3"));
    doc.editable_fragment_mut_for_object(&id)
        .unwrap()
        .fragment
        .nodes[1]
        .charge = 1;
    let out = document_to_sdf(&doc).unwrap();
    assert!(!out.contains("VAL=3"));
    assert_eq!(
        parse_sdf_document(&out, None).unwrap().editable_fragments()[0]
            .fragment
            .nodes[1]
            .charge,
        1
    );
}

#[test]
fn large_chain_uses_v3000_without_truncating_indices() {
    use std::fmt::Write;
    let mut record=String::from("chain\n  Test\n\n  0  0  0     0  0            999 V3000\nM  V30 BEGIN CTAB\nM  V30 COUNTS 1001 1000 0 0 0\nM  V30 BEGIN ATOM\n");
    for i in 1..=1001 {
        writeln!(record, "M  V30 {i} C {i} 0 0 0").unwrap();
    }
    record.push_str("M  V30 END ATOM\nM  V30 BEGIN BOND\n");
    for i in 1..=1000 {
        writeln!(record, "M  V30 {i} 1 {i} {}", i + 1).unwrap();
    }
    record.push_str("M  V30 END BOND\nM  V30 END CTAB\nM  END\n$$$$\n");
    let doc = parse_sdf_document(&record, None).unwrap();
    let out = document_to_sdf(&doc).unwrap();
    assert!(out.contains("V3000"));
    let reopened = parse_sdf_document(&out, None).unwrap();
    let f = reopened.editable_fragments()[0].fragment;
    assert_eq!((f.nodes.len(), f.bonds.len()), (1001, 1000));
    assert_eq!(f.bonds[999].end, f.nodes[1000].id);
}

#[test]
fn salt_keeps_one_record_through_native_save_and_reopen() {
    let salt="salt\n  Test\n\n  0  0  0     0  0            999 V3000\nM  V30 BEGIN CTAB\nM  V30 COUNTS 2 0 0 0 0\nM  V30 BEGIN ATOM\nM  V30 1 Na 0 0 0 0 CHG=1\nM  V30 2 Cl 1 0 0 0 CHG=-1\nM  V30 END ATOM\nM  V30 END CTAB\nM  END\n>  <ID>\nsalt-1\n\n$$$$\n";
    let mut e = chemsema_engine::Engine::new();
    e.load_sdf_document(salt).unwrap();
    let saved = e.document_json().unwrap();
    for data in [
        saved.clone(),
        saved.replace("\"preserveDisconnectedComponents\":true", "\"legacy\":true"),
    ] {
        e.load_document_json(&data).unwrap();
        let out = e.document_sdf().unwrap();
        assert_eq!(out.matches("$$$$").count(), 1);
        assert_eq!(out.matches("salt-1").count(), 1);
        assert_eq!(
            e.state().document.editable_fragments()[0]
                .fragment
                .nodes
                .len(),
            2
        );
    }
}

#[test]
fn mol_export_preserves_isotope_and_radical_without_sd_fields() {
    let atom = "    0.0000    0.0000    0.0000 C   0  3  0  0  0  0  0  0  0  0  0  0";
    let source=format!("carbon\n  Test\n\n  1  0  0  0  0  0            999 V2000\n{atom}\nM  ISO  1   1  13\nM  RAD  1   1   2\nM  END\n>  <ID>\nsource-1\n\n$$$$\n");
    let mut e = chemsema_engine::Engine::new();
    e.load_sdf_document(&source).unwrap();
    let out = e.document_mol().unwrap();
    assert!(out.ends_with("M  END\n"));
    assert!(!out.contains("source-1") && !out.contains("$$$$"));
    let doc = parse_sdf_document(&out, None).unwrap();
    let node = &doc.editable_fragments()[0].fragment.nodes[0];
    assert_eq!(node.atom_properties.isotope_mass, Some(13));
    assert_eq!(node.atom_properties.radical, AtomRadical::Doublet);
    assert_eq!(node.charge, 0);
    assert!(e.document_sdf().unwrap().contains("source-1"));
    let legacy = source.replace("M  RAD  1   1   2\n", "");
    assert_eq!(
        parse_sdf_document(&legacy, None)
            .unwrap()
            .editable_fragments()[0]
            .fragment
            .nodes[0]
            .charge,
        1
    );
}

#[test]
fn mol_export_rejects_multiple_records_without_editing() {
    let mut e = chemsema_engine::Engine::new();
    e.load_sdf_document(&format!("{MOL}{MOL}")).unwrap();
    let before = e.document_json().unwrap();
    assert!(e.document_mol().unwrap_err().contains("multiple records"));
    assert_eq!(e.document_json().unwrap(), before);
}

#[test]
fn mol_import_materializes_attached_labels_and_preserves_skeletal_carbons() {
    let doc = parse_sdf_document(MOL, None).unwrap();
    let f = doc.editable_fragments()[0].fragment;
    for (node, count) in f.nodes.iter().zip([3, 1, 0]) {
        let label = node.label.as_ref().expect("annotated atom needs visible label");
        assert!(label.text.contains(&node.element));
        assert_eq!(node.num_hydrogens, count);
        assert!(!label.glyph_polygons.is_empty());
    }
    let plain = MOL.replace(" MA-\nM  V30 SS=13", "").replace(" RAD=2 VAL=3", "");
    let doc = parse_sdf_document(&plain, None).unwrap();
    let f = doc.editable_fragments()[0].fragment;
    assert!(f.nodes[0].label.is_none() && f.nodes[1].label.is_none());
    assert_eq!(f.nodes[2].label.as_ref().unwrap().text.matches('O').count(), 1);
}

#[test]
fn v2000_zwitterion_labels_show_hydrogens_and_both_charges() {
    let source = "charged
     RDKit          2D

  6  5  0  0  0  0  0  0  0  0999 V2000
    1.5000   -1.2990    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0
    0.7500    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
    1.5000    1.2990    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
   -0.7500   -0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
   -1.5000    1.2990    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0
   -1.5000   -1.2990    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0
  1  2  1  0
  2  3  1  6
  2  4  1  0
  4  5  2  0
  4  6  1  0
M  CHG  2   1   1   6  -1
M  END
";
    let doc = parse_sdf_document(source, None).unwrap();
    let f = doc.editable_fragments()[0].fragment;
    for (index, formula, count) in [(0, "NH3+", 3), (4, "O", 0), (5, "O-", 0)] {
        let atom = &f.nodes[index];
        assert_eq!(atom.num_hydrogens, count);
        let label = atom.label.as_ref().expect("missing heteroatom label");
        assert_eq!(label.source_text.as_deref().unwrap_or(&label.text), formula);
        assert!(!label.glyph_polygons.is_empty());
    }
    assert!(f.nodes[1..4].iter().all(|n| n.label.is_none()));
}

#[test]
fn mol_bare_ions_are_checked_against_element_charge_and_valence() {
    let mut engine = chemsema_engine::Engine::new();
    engine.load_sdf_document(MOL).unwrap();
    let snapshot = engine.document_json().unwrap();
    let doc: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    let oxygen = &doc["resources"]["sdf_mol_001"]["data"]["nodes"][2];
    assert_eq!(oxygen["label"]["sourceText"], "O-");
    assert_ne!(oxygen["label"]["meta"]["labelRecognition"]["status"], "invalid");
}

#[test]
fn paste_sdf_is_one_undoable_edit_and_rejects_broken_batches_atomically() {
    let mut engine = chemsema_engine::Engine::new();
    engine.load_sdf_document(MOL).unwrap();
    let before = engine.document_sdf().unwrap();
    let start = engine.revision();
    let batch = format!("{MOL}{MOL}");
    assert!(engine.paste_sdf(&batch).unwrap());
    assert_eq!(engine.revision(), start + 1);
    let after = engine.document_sdf().unwrap();
    assert_eq!(after.matches("$$$$\n").count(), 3);
    assert_eq!(after.matches("中文").count(), 3);
    let unchanged = engine.document_json().unwrap();
    let invalid = format!("{MOL}{}", MOL.replace("CFG=1", "CFG=2"));
    assert!(engine.paste_sdf(&invalid).is_err());
    assert_eq!(engine.revision(), start + 1);
    assert_eq!(engine.document_json().unwrap(), unchanged);
    assert!(engine.undo());
    assert_eq!(engine.document_sdf().unwrap(), before);
    assert!(engine.redo());
    assert_eq!(engine.document_sdf().unwrap(), after);
}

#[test]
fn paste_single_mol_with_blank_title_keeps_chirality_and_charge() {
    let mut engine = chemsema_engine::Engine::new();
    let mol = MOL.split(">  <Note>").next().unwrap().replace('\n', "\r\n");
    assert!(engine.paste_sdf(&mol).unwrap());
    let out = engine.document_mol().unwrap();
    let doc = parse_sdf_document(&out, None).unwrap();
    let f = doc.editable_fragments()[0].fragment;
    assert_eq!(f.nodes.len(), 3);
    assert_eq!(f.nodes[0].atom_properties.isotope_mass, Some(13));
    assert_eq!(f.nodes[1].atom_properties.radical, AtomRadical::Doublet);
    assert_eq!(f.nodes[2].charge, -1);
    assert_eq!(f.bonds[0].stereo.as_ref().unwrap().kind, "solid-wedge");
    assert_eq!(f.bonds[1].stereo.as_ref().unwrap().kind, "hashed-wedge");
}

#[test]
fn repeated_mol_paste_keeps_previous_drawing_clear() {
    use chemsema_engine::{Engine, RenderBoundsScope};
    let mut engine = Engine::new();
    for _ in 0..4 {
        let old = engine.render_bounds(RenderBoundsScope::Document);
        assert!(engine.paste_sdf(MOL).unwrap());
        let pasted = engine.render_bounds(RenderBoundsScope::Selection).unwrap();
        if old.is_none() {
            assert!(pasted[3] < 200.0, "blank sheet displaced first paste: {pasted:?}");
        }
        if let Some(existing) = old {
            assert!(pasted[0] > existing[2] || pasted[1] > existing[3],
                "new structure overlaps previous row: {pasted:?} vs {existing:?}");
        }
    }
}

#[test]
fn delete_second_sdf_record_bond_preserves_first_record_after_reopen() {
    use chemsema_engine::{Engine, PointerEvent, Tool, ToolState};
    let mut engine = Engine::new();
    engine.load_sdf_document(&MOL.repeat(2)).unwrap();
    let saved = engine.document_json().unwrap();
    engine.load_document_json(&saved).unwrap();
    let read = |e: &Engine| -> serde_json::Value {
        serde_json::from_str(&e.document_json().unwrap()).unwrap()
    };
    let before = read(&engine);
    let first = &before["resources"]["sdf_mol_001"]["data"];
    let second = &before["resources"]["sdf_mol_002"]["data"];
    for field in ["nodes", "bonds"] {
        assert_ne!(first[field][0]["id"], second[field][0]["id"]);
    }
    let origin = &before["entities"]["scene"][1]["transform"]["translate"];
    let midpoint = |i: usize| {
        origin[i].as_f64().unwrap()
            + (second["nodes"][0]["position"][i].as_f64().unwrap()
                + second["nodes"][1]["position"][i].as_f64().unwrap())
                * 0.5
    };
    engine.set_tool_state(ToolState {
        active_tool: Tool::Delete,
        ..ToolState::default()
    });
    let event = || PointerEvent {
        x: midpoint(0),
        y: midpoint(1),
        button: Some(0),
        alt_key: false,
    };
    engine.pointer_down(event());
    engine.pointer_up(event());
    let after = read(&engine);
    assert_eq!(&after["resources"]["sdf_mol_001"]["data"], first);
    let bonds = &after["resources"]["sdf_mol_002"]["data"]["bonds"];
    assert_eq!(bonds.as_array().unwrap().len(), 1);
    assert!(engine.undo());
    assert_eq!(read(&engine)["resources"], before["resources"]);
}

#[test]
fn legacy_sdf_ids_migrate_once_and_selection_properties_target_the_right_record() {
    use chemsema_engine::Engine;
    let mut e = Engine::new();
    e.load_sdf_document(&MOL.repeat(2)).unwrap();
    let read = |engine: &Engine| -> serde_json::Value {
        serde_json::from_str(&engine.document_json().unwrap()).unwrap()
    };
    let mut old = read(&e);
    let first = old["resources"]["sdf_mol_001"]["data"].clone();
    old["resources"]["sdf_mol_002"]["data"] = first.clone();
    e.load_document_json(&old.to_string()).unwrap();
    let migrated = read(&e);
    let second = &migrated["resources"]["sdf_mol_002"]["data"];
    for field in ["nodes", "bonds"] {
        assert_ne!(first[field][0]["id"], second[field][0]["id"]);
    }
    assert_eq!(second["bonds"][0]["begin"], second["nodes"][1]["id"]);
    assert_eq!(second["bonds"][0]["end"], second["nodes"][0]["id"]);
    e.load_document_json(&migrated.to_string()).unwrap();
    assert_eq!(read(&e)["resources"], migrated["resources"]);
    let origin = &migrated["entities"]["scene"][1]["transform"]["translate"];
    let midpoint = |i: usize| {
        origin[i].as_f64().unwrap()
            + (second["nodes"][0]["position"][i].as_f64().unwrap()
                + second["nodes"][1]["position"][i].as_f64().unwrap())
                * 0.5
    };
    e.select_at_point(chemsema_engine::Point::new(midpoint(0), midpoint(1)), false);
    assert!(e.set_bond_property_for_selection("topology", Some("chain")));
    let changed = read(&e);
    // Loading a native snapshot normalizes label polygons. Compare editing
    // against the reopened document, not pre-serialization glyph coordinates.
    assert_eq!(changed["resources"]["sdf_mol_001"], migrated["resources"]["sdf_mol_001"]);
    assert_eq!(changed["resources"]["sdf_mol_001"]["data"]["bonds"], first["bonds"]);
    assert_ne!(&changed["resources"]["sdf_mol_002"]["data"], second);
    assert!(e.undo());
    assert_eq!(read(&e)["resources"], migrated["resources"]);
}

const TWO_ATOM_RECORD: &str = "\n  Test\n\n  0  0  0     0  0            999 V3000
M  V30 BEGIN CTAB
M  V30 COUNTS 2 1 0 0 0
M  V30 BEGIN ATOM
M  V30 1 C -0.75 0 0 0
M  V30 2 O 0.75 0 0 0
M  V30 END ATOM
M  V30 BEGIN BOND
M  V30 1 1 1 2
M  V30 END BOND
M  V30 END CTAB
M  END
$$$$
";

#[test]
fn query_bonds_and_ring_counts_roundtrip_in_both_ctab_versions() {
    use chemsema_engine::{BondQueryOrder::*, BondTopology, RingBondCount};
    for (kind, orders) in [
        (5, [Single, Double]),
        (6, [Single, Aromatic]),
        (7, [Double, Aromatic]),
    ] {
        for (rbc, count) in [
            (-1, RingBondCount::NoRingBonds),
            (-2, RingBondCount::AsDrawn),
            (2, RingBondCount::SimpleRing),
            (3, RingBondCount::Fusion),
            (4, RingBondCount::SpiroOrHigher),
        ] {
            let v2 = format!(
                "query\n  Test\n\n  2  1  0  0  0  0            999 V2000
    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
    1.5000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
  1  2  {kind}  0  0  2  0
M  RBC  1   2{rbc:4}
M  END\n$$$$\n"
            );
            let v3 = TWO_ATOM_RECORD
                .replace("2 O 0.75 0 0 0", &format!("2 C 0.75 0 0 0 RBCNT={rbc}"))
                .replace("1 1 1 2", &format!("1 {kind} 1 2 TOPO=2"));
            for mut text in [v2, v3] {
                for _ in 0..2 {
                    let doc = parse_sdf_document(&text, None).unwrap();
                    let f = doc.editable_fragments()[0].fragment;
                    assert_eq!(f.bonds[0].properties.query_orders, orders);
                    assert_eq!(f.bonds[0].properties.topology, BondTopology::Chain);
                    assert_eq!(
                        f.nodes[0].atom_properties.ring_bond_count,
                        RingBondCount::Unspecified
                    );
                    assert_eq!(f.nodes[1].atom_properties.ring_bond_count, count);
                    text = document_to_sdf(&doc).unwrap();
                }
            }
        }
    }
}

#[test]
fn topology_and_stereo_coexist_and_invalid_queries_fail_closed() {
    let source = MOL.replace("CFG=1", "TOPO=1 CFG=1");
    let doc = parse_sdf_document(&source, None).unwrap();
    let saved = document_to_sdf(&doc).unwrap();
    assert!(saved.contains("CFG=1 TOPO=1"));
    for invalid in ["TOPO=1 TOPO=2", "TOPO=3", "CFG=1 CFG=1"] {
        assert!(parse_sdf_document(&MOL.replace("CFG=1", invalid), None).is_err());
    }
    for invalid in ["RBCNT=99", "RBCNT=-1 RBCNT=2"] {
        assert!(parse_sdf_document(&MOL.replace("CHG=-1", invalid), None).is_err());
    }
}

#[test]
fn record_order_does_not_change_context_menus_or_label_edit_layout() {
    use chemsema_engine::{Engine, Point, TextEditLayoutRequest};
    let inspect = |offset: f64| {
        let mut e = Engine::new();
        e.load_sdf_document(&TWO_ATOM_RECORD.repeat(2)).unwrap();
        let bond = Point::new(offset + 81.0, 54.0);
        e.select_at_point(bond, false);
        let bond_menu = e.context_menu_json(&e.context_hit_test_json(bond), false);
        let label = Point::new(offset + 108.0, 54.0);
        e.select_at_point(label, false);
        assert!(e.set_chemical_check_for_selection(false));
        let label_menu = e.context_menu_json(&e.context_hit_test_json(label), false);
        assert!(label_menu.contains("\"Font\""));
        let session = e.begin_text_edit(label).unwrap();
        let layout = e.preview_text_edit_layout(&TextEditLayoutRequest { session, selection: None });
        (bond_menu, label_menu, layout.width, layout.height)
    };
    assert_eq!(inspect(0.0), inspect(126.0));
}

#[test]
fn label_style_survives_chemical_relayout_and_native_reopen() {
    use chemsema_engine::{Engine, Point};
    let mut e = Engine::new();
    e.load_sdf_document(&TWO_ATOM_RECORD.repeat(2)).unwrap();
    e.select_at_point(Point::new(234.0, 54.0), false);
    let read = |e: &Engine| -> serde_json::Value {
        serde_json::from_str(&e.document_json().unwrap()).unwrap()
    };
    let initial = read(&e);
    assert!(e.apply_text_style_to_selection("font-family", "Times New Roman"));
    assert!(e.apply_text_style_to_selection("font-size", "16"));
    assert!(e.apply_text_style_to_selection("italic", "true"));
    assert!(e.undo());
    assert!(e.redo());
    let snapshot = e.document_json().unwrap();
    e.load_document_json(&snapshot).unwrap();
    let doc = read(&e);
    let first = &doc["resources"]["sdf_mol_001"]["data"]["nodes"][1]["label"];
    assert_eq!(first["runs"], initial["resources"]["sdf_mol_001"]["data"]["nodes"][1]["label"]["runs"]);
    let second = &doc["resources"]["sdf_mol_002"]["data"]["nodes"][1]["label"];
    for run in [&second["runs"][0], &second["meta"]["sourceRuns"][0]] {
        assert_eq!(run["fontFamily"], "Times New Roman");
        assert_eq!(run["fontSize"].as_f64(), Some(16.0));
        assert_eq!(run["fontStyle"], "italic");
        assert_eq!(run["text"], "OH");
    }
}

#[test]
fn smiles_insertion_keeps_existing_sdf_records_independent_and_labels_visible() {
    use chemsema_engine::{EditorCommand, Engine};
    for locked in [false, true] {
        let mut e = Engine::new();
        e.load_sdf_document(&TWO_ATOM_RECORD.repeat(2)).unwrap();
        let read = |engine: &Engine| -> serde_json::Value {
            serde_json::from_str(&engine.document_json().unwrap()).unwrap()
        };
        let mut base = read(&e);
        for item in base["entities"]["scene"].as_array_mut().unwrap() {
            item["locked"] = locked.into();
        }
        e.load_document_json(&base.to_string()).unwrap();
        let before = read(&e);
        let result = e.execute_command(EditorCommand::InsertSmiles {
            smiles: "CCF".into(), x: 330.0, y: 116.0,
        }).unwrap();
        assert!(result.changed);
        let after = read(&e);
        for id in ["sdf_mol_001", "sdf_mol_002"] {
            assert_eq!(before["resources"][id], after["resources"][id]);
        }
        let resource = after["entities"]["scene"][2]["payload"]["resourceRef"].as_str().unwrap();
        let f = &after["resources"][resource]["data"];
        assert_eq!(f["nodes"][2]["label"]["sourceText"], "F");
        assert_eq!(e.document_sdf().unwrap().matches("$$$$").count(), 3);
        assert!(e.undo());
        assert_eq!(read(&e)["resources"], before["resources"]);
        assert!(e.redo());
        e.load_document_json(&e.document_json().unwrap()).unwrap();
        assert_eq!(e.document_sdf().unwrap().matches("$$$$").count(), 3);
    }
}

#[test]
fn drawing_a_free_bond_does_not_modify_the_first_sdf_record() {
    use chemsema_engine::{Engine, PointerEvent, Tool, ToolState};
    let mut engine = Engine::new();
    engine.load_sdf_document(&TWO_ATOM_RECORD.repeat(2)).unwrap();
    let read = |engine: &Engine| -> serde_json::Value {
        serde_json::from_str(&engine.document_json().unwrap()).unwrap()
    };
    let before = read(&engine);
    engine.set_tool_state(ToolState {
        active_tool: Tool::Bond,
        ..ToolState::default()
    });
    let event = || PointerEvent {
        x: 330.0,
        y: 116.0,
        button: Some(0),
        alt_key: false,
    };
    engine.pointer_down(event());
    engine.pointer_up(event());
    let after = read(&engine);
    for id in ["sdf_mol_001", "sdf_mol_002"] {
        assert_eq!(before["resources"][id], after["resources"][id]);
    }
    assert_eq!(engine.document_sdf().unwrap().matches("$$$$").count(), 3);
    assert!(engine.undo());
    assert_eq!(read(&engine)["resources"], before["resources"]);
    assert!(engine.redo());
    assert_eq!(read(&engine)["resources"], after["resources"]);
}

#[test]
fn smiles_ring_closure_keeps_the_ligand_slot_in_wedge_projection() {
    use chemsema_engine::{EditorCommand, Engine};
    for (s, expected) in [
        ("C[C@H]1CCCC[C@@H]1O", ["solid-wedge", "hashed-wedge"]),
        ("C[C@@H]1CCCC[C@H]1O", ["hashed-wedge", "solid-wedge"]),
    ] {
        let mut engine = Engine::new();
        engine.execute_command(EditorCommand::InsertSmiles {
            smiles: s.into(),
            x: 60.0,
            y: 60.0,
        }).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&engine.document_json().unwrap()).unwrap();
        let bonds = doc["resources"].as_object().unwrap().values()
            .find_map(|resource| resource["data"]["bonds"].as_array()).unwrap();
        let wedges = bonds.iter().filter_map(|bond| bond["stereo"]["kind"].as_str()).collect::<Vec<_>>();
        assert_eq!(wedges, expected);
    }
}

#[test]
fn bracket_smiles_open_valences_survive_native_reopen_and_export() {
    use chemsema_engine::{EditorCommand, Engine};
    for (s, rad) in [
        ("[CH3]", " RAD=2"),
        ("C[CH2]", " RAD=2"),
        ("[OH]", " RAD=2"),
        ("[O]", " RAD=3"),
        ("[13CH3]CO", ""),
        ("[NH4+]", ""),
        ("[Cl-]", ""),
        ("CO", ""),
    ] {
        let mut e = Engine::new();
        e.execute_command(EditorCommand::InsertSmiles {
            smiles: s.into(), x: 60.0, y: 60.0,
        }).unwrap();
        e.load_document_json(&e.document_json().unwrap()).unwrap();
        let sdf = e.document_sdf().unwrap();
        if rad.is_empty() {
            assert!(!sdf.contains(" RAD="), "{s}");
        } else {
            assert!(sdf.contains(rad), "{s}: {sdf}");
        }
    }
}

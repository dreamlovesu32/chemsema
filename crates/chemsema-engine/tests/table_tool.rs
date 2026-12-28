use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document, Engine, Point,
    PointerEvent, RenderBoundsScope, TableLineStyle, Tool,
};
use serde_json::Value;

const TABLE_CONTENT_CDXML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<CDXML BoundingBox="0 0 300 200" LineWidth="0.75" LabelFont="3" LabelSize="10">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 300 200">
    <table id="40" BoundingBox="40 40 240 140" Z="1">
      <page id="41" BoundingBox="40 40 140 140" BoundsInParent="40 40 140 140">
        <t id="411" p="65 85" BoundingBox="60 75 100 95"><s font="3" size="10" face="0">Cell A</s></t>
        <border id="412" Side="top" LineWidth="0"/>
        <border id="413" Side="left" LineType="Bold" LineWidth="1.25"/>
      </page>
      <page id="42" BoundingBox="140 40 240 140" BoundsInParent="140 40 240 140">
        <fragment id="420">
          <n id="421" p="165 90" Element="6"/>
          <n id="422" p="195 90" Element="8"/>
          <b id="423" B="421" E="422" Order="1"/>
        </fragment>
        <border id="424" Side="bottom" LineType="Wavy" LineWidth="0.8"/>
      </page>
    </table>
  </page>
</CDXML>"#;

fn execute(engine: &mut Engine, command: Value) -> Value {
    serde_json::from_str(
        &engine
            .execute_command_json(&command.to_string())
            .expect("table command should execute"),
    )
    .expect("command result should be JSON")
}

#[test]
fn add_table_is_native_and_round_trips_cell_borders() {
    let mut engine = Engine::new();
    let result = execute(
        &mut engine,
        serde_json::json!({
            "type": "add-table",
            "begin": {"x": 20.0, "y": 30.0},
            "end": {"x": 220.0, "y": 130.0},
            "rows": 2,
            "columns": 4
        }),
    );
    assert_eq!(result["changed"], true);
    let table = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .expect("native table object");
    let data = table.payload.table.as_ref().expect("typed table payload");
    assert_eq!((data.rows, data.columns), (2, 4));
    assert_eq!(data.cells.len(), 8);
    assert_eq!(data.row_guides, vec![0.0, 50.0, 100.0]);
    assert_eq!(data.column_guides, vec![0.0, 50.0, 100.0, 150.0, 200.0]);

    let table_id = table.id.clone();
    execute(
        &mut engine,
        serde_json::json!({
            "type": "edit-table",
            "objectId": table_id,
            "row": 0,
            "column": 1,
            "action": "border-dashed"
        }),
    );
    let cdxml = engine.document_cdxml();
    assert!(cdxml.contains("<table "), "{cdxml}");
    assert!(cdxml.contains("<border "), "{cdxml}");
    assert!(cdxml.contains("LineType=\"Dashed\""), "{cdxml}");

    let reopened = parse_cdxml_document(&cdxml, Some("table")).expect("table CDXML reopens");
    let data = reopened
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .and_then(|object| object.payload.table.as_ref())
        .expect("reopened typed table");
    assert_eq!((data.rows, data.columns), (2, 4));
    let cell = data
        .cells
        .iter()
        .find(|cell| cell.row == 0 && cell.column == 1)
        .expect("edited cell");
    assert_eq!(
        cell.borders.top.as_ref().map(|border| border.line_style),
        Some(TableLineStyle::Dashed)
    );
}

#[test]
fn table_tool_drag_requests_kernel_insert_dialog() {
    let mut engine = Engine::new();
    let mut tool = engine.state().tool.clone();
    tool.active_tool = Tool::Table;
    engine.set_tool_state(tool);
    engine.pointer_down(PointerEvent {
        x: 10.0,
        y: 20.0,
        button: Some(0),
        alt_key: false,
    });
    engine.pointer_move(PointerEvent {
        x: 110.0,
        y: 80.0,
        button: Some(0),
        alt_key: false,
    });
    engine.pointer_up(PointerEvent {
        x: 110.0,
        y: 80.0,
        button: Some(0),
        alt_key: false,
    });
    let dialog: Value =
        serde_json::from_str(&engine.take_pending_dialog_json()).expect("dialog JSON");
    assert_eq!(dialog["kind"], "insert-table");
    assert_eq!(dialog["bounds"]["begin"], serde_json::json!([10.0, 20.0]));
    assert_eq!(dialog["bounds"]["end"], serde_json::json!([110.0, 80.0]));
}

#[test]
fn table_row_and_column_edits_are_structural_and_undoable() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        serde_json::json!({
            "type": "add-table",
            "begin": {"x": 0.0, "y": 0.0},
            "end": {"x": 120.0, "y": 80.0},
            "rows": 2,
            "columns": 2
        }),
    );
    let id = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .expect("table")
        .id
        .clone();
    for action in ["add-row-after", "add-column-before"] {
        execute(
            &mut engine,
            serde_json::json!({
                "type": "edit-table",
                "objectId": id.clone(),
                "row": 0,
                "column": 0,
                "action": action
            }),
        );
    }
    let object = engine
        .state()
        .document
        .find_scene_object(&id)
        .expect("table object");
    let table = object.payload.table.as_ref().expect("table");
    assert_eq!((table.rows, table.columns), (3, 3));
    assert_eq!(table.cells.len(), 9);
    assert_eq!(object.payload.bbox, Some([0.0, 0.0, 180.0, 120.0]));

    execute(&mut engine, serde_json::json!({"type": "undo"}));
    let table = engine
        .state()
        .document
        .find_scene_object(&id)
        .and_then(|object| object.payload.table.as_ref())
        .expect("table after undo");
    assert_eq!((table.rows, table.columns), (3, 2));
    assert!(document_to_cdxml(&engine.state().document).contains("<table "));
}

#[test]
fn table_import_associates_nested_contents_and_preserves_official_border_styles() {
    let document =
        parse_cdxml_document(TABLE_CONTENT_CDXML, Some("table-content")).expect("table imports");
    let table = document
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .and_then(|object| object.payload.table.as_ref())
        .expect("native table");
    let first = table
        .cells
        .iter()
        .find(|cell| (cell.row, cell.column) == (0, 0))
        .expect("first cell");
    let second = table
        .cells
        .iter()
        .find(|cell| (cell.row, cell.column) == (0, 1))
        .expect("second cell");
    assert_eq!(first.content_object_ids.len(), 1, "{first:?}");
    assert_eq!(second.content_object_ids.len(), 1, "{second:?}");
    assert_eq!(
        first.borders.top.as_ref().map(|border| border.visible),
        Some(false)
    );
    assert_eq!(
        first.borders.left.as_ref().map(|border| border.line_style),
        Some(TableLineStyle::Bold)
    );
    assert_eq!(
        second
            .borders
            .bottom
            .as_ref()
            .map(|border| border.line_style),
        Some(TableLineStyle::Wavy)
    );

    let exported = document_to_cdxml(&document);
    let table_start = exported.find("<table ").expect("table tag");
    let table_end = exported.find("</table>").expect("table close");
    let text_position = exported.find("<t ").expect("nested text");
    let fragment_position = exported.find("<fragment ").expect("nested fragment");
    assert!(
        table_start < text_position && text_position < table_end,
        "{exported}"
    );
    assert!(
        table_start < fragment_position && fragment_position < table_end,
        "{exported}"
    );
    assert!(exported.contains("LineWidth=\"0\""), "{exported}");
    assert!(exported.contains("LineType=\"Bold\""), "{exported}");
    assert!(exported.contains("LineType=\"Wavy\""), "{exported}");
}

#[test]
fn native_cell_local_and_legacy_page_positions_render_in_the_same_cells() {
    let local = TABLE_CONTENT_CDXML
        .replace("65 85", "25 45")
        .replace("60 75 100 95", "20 35 60 55")
        .replace("165 90", "25 50")
        .replace("195 90", "55 50");
    let native = parse_cdxml_document(&local, None).unwrap();
    let legacy = parse_cdxml_document(TABLE_CONTENT_CDXML, None).unwrap();
    let native_objects: Vec<_> = native
        .objects
        .iter()
        .map(|object| (&object.object_type, object.transform.translate))
        .collect();
    let legacy_objects: Vec<_> = legacy
        .objects
        .iter()
        .map(|object| (&object.object_type, object.transform.translate))
        .collect();
    assert_eq!(native_objects, legacy_objects);
    let written = document_to_cdxml(&legacy);
    assert!(written.contains("p=\"25 50\""), "{written}");
    assert!(written.contains("p=\"55 50\""), "{written}");
    let reopened = parse_cdxml_document(&written, None).unwrap();
    assert_eq!(reopened.objects[0].transform, legacy.objects[0].transform);
}

#[test]
fn native_table_survives_cdx_round_trip() {
    let document =
        parse_cdxml_document(TABLE_CONTENT_CDXML, Some("table-cdx")).expect("table imports");
    let cdx = document_to_cdx(&document).expect("table CDX writes");
    let reopened = parse_cdx_document(&cdx, Some("table-cdx")).expect("table CDX reopens");
    let table = reopened
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .and_then(|object| object.payload.table.as_ref())
        .expect("native table after CDX");
    assert_eq!((table.rows, table.columns), (1, 2));
    assert_eq!(table.cells.len(), 2);
    assert_eq!(
        table.cells[0]
            .borders
            .left
            .as_ref()
            .map(|border| border.line_style),
        Some(TableLineStyle::Bold)
    );
}

#[test]
fn table_selection_moves_resizes_and_copies_as_one_native_object() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        serde_json::json!({
            "type": "add-table",
            "begin": {"x": 20.0, "y": 30.0},
            "end": {"x": 140.0, "y": 110.0},
            "rows": 2,
            "columns": 3
        }),
    );
    assert!(engine.select_all());
    let before = engine
        .render_bounds(RenderBoundsScope::Selection)
        .expect("table selection bounds");
    let center = Point::new((before[0] + before[2]) * 0.5, (before[1] + before[3]) * 0.5);
    assert!(engine.begin_selection_move_at_point(center, false, false));
    assert!(engine.finish_selection_move(Point::new(center.x + 12.0, center.y + 8.0), true));
    let moved = engine
        .render_bounds(RenderBoundsScope::Selection)
        .expect("moved table bounds");
    assert!(engine.begin_selection_resize("se", Point::new(moved[2], moved[3])));
    assert!(engine.finish_selection_resize(Point::new(moved[2] + 30.0, moved[3] + 20.0)));
    let table = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .and_then(|object| object.payload.table.as_ref())
        .expect("resized native table");
    assert_eq!(table.column_guides.last().copied(), Some(150.0));
    assert_eq!(table.row_guides.last().copied(), Some(100.0));

    assert!(engine.copy_selection());
    assert!(engine.paste_clipboard());
    let tables = engine
        .state()
        .document
        .objects
        .iter()
        .filter(|object| object.object_type == "table")
        .collect::<Vec<_>>();
    assert_eq!(tables.len(), 2);
    let first_ids = tables[0]
        .payload
        .table
        .as_ref()
        .unwrap()
        .cells
        .iter()
        .map(|cell| cell.id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let second_ids = tables[1]
        .payload
        .table
        .as_ref()
        .unwrap()
        .cells
        .iter()
        .map(|cell| cell.id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    assert!(first_ids.is_disjoint(&second_ids));
}

#[test]
fn moving_and_copying_a_table_carries_its_cell_contents() {
    let mut engine = Engine::new();
    engine
        .load_cdxml_document(TABLE_CONTENT_CDXML)
        .expect("table content loads");
    let table_id = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "table")
        .expect("table")
        .id
        .clone();
    let content_ids = engine
        .state()
        .document
        .find_scene_object(&table_id)
        .and_then(|object| object.payload.table.as_ref())
        .unwrap()
        .cells
        .iter()
        .flat_map(|cell| cell.content_object_ids.iter().cloned())
        .collect::<Vec<_>>();
    let before = content_ids
        .iter()
        .map(|id| {
            engine
                .state()
                .document
                .find_scene_object(id)
                .unwrap()
                .transform
                .translate
        })
        .collect::<Vec<_>>();

    assert!(engine.begin_selection_move_at_point(Point::new(130.0, 130.0), false, false));
    assert_eq!(
        engine.state().selection.arrow_objects,
        vec![table_id.clone()]
    );
    assert!(engine.finish_selection_move(Point::new(140.0, 145.0), true));
    for (id, original) in content_ids.iter().zip(before) {
        let moved = engine
            .state()
            .document
            .find_scene_object(id)
            .unwrap()
            .transform
            .translate;
        assert_eq!(moved, [original[0] + 10.0, original[1] + 15.0]);
    }

    assert!(engine.copy_selection());
    assert!(engine.paste_clipboard());
    let pasted = engine
        .state()
        .document
        .objects
        .iter()
        .filter(|object| object.object_type == "table")
        .find(|object| object.id != table_id)
        .expect("pasted table");
    let pasted_content = pasted
        .payload
        .table
        .as_ref()
        .unwrap()
        .cells
        .iter()
        .flat_map(|cell| cell.content_object_ids.iter())
        .collect::<Vec<_>>();
    assert_eq!(pasted_content.len(), content_ids.len());
    assert!(pasted_content.iter().all(|id| !content_ids.contains(id)));
    assert!(pasted_content.iter().all(|id| engine
        .state()
        .document
        .find_scene_object(id)
        .is_some()));
}

#[test]
fn deleting_imported_table_cell_content_keeps_the_other_cell_and_reopens() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
    let table = engine
        .state()
        .document
        .scene_objects()
        .into_iter()
        .find(|object| object.object_type == "table")
        .unwrap()
        .payload
        .table
        .as_ref()
        .unwrap();
    let text_id = table.cells[0].content_object_ids[0].clone();
    let molecule_id = table.cells[1].content_object_ids[0].clone();
    let before = engine.document_json().unwrap();

    execute(
        &mut engine,
        serde_json::json!({
            "type": "select-targets",
            "targets": { "objects": [text_id] }
        }),
    );
    assert!(engine.delete_selection());
    let assert_empty_text_cell = |engine: &Engine| {
        let native =
            chemsema_engine::parse_document_json(&engine.document_json().unwrap()).unwrap();
        let table = native
            .scene_objects()
            .into_iter()
            .find_map(|object| object.payload.table.as_ref())
            .unwrap();
        assert!(table.cells[0].content_object_ids.is_empty());
        assert_eq!(table.cells[1].content_object_ids, [molecule_id.clone()]);
        let xml = engine.document_cdxml();
        assert!(!xml.contains("Cell A"), "{xml}");
        let cdx = document_to_cdx(&native).unwrap();
        let reopened = parse_cdx_document(&cdx, Some("reopened table")).unwrap();
        let table = reopened
            .scene_objects()
            .into_iter()
            .find_map(|object| object.payload.table.as_ref())
            .unwrap();
        assert!(table.cells[0].content_object_ids.is_empty());
        assert_eq!(table.cells[1].content_object_ids.len(), 1);
        assert_eq!(reopened.editable_fragments().len(), 1);
    };
    assert_empty_text_cell(&engine);
    assert!(engine.undo());
    assert_eq!(engine.document_json().unwrap(), before);
    assert!(engine.redo());
    assert_empty_text_cell(&engine);
}

#[test]
fn hidden_table_hides_cell_contents_without_changing_their_own_visibility() {
    let mut doc = parse_cdxml_document(TABLE_CONTENT_CDXML, None).unwrap();
    let table = doc.objects.iter_mut().find(|o| o.object_type == "table").unwrap();
    table.visible = false;
    let ids = table.payload.table.as_ref().unwrap().cells.iter()
        .flat_map(|c| c.content_object_ids.iter().cloned())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|id| doc.find_scene_object(id).unwrap().visible));
    assert!(chemsema_engine::render_document(&doc).is_empty());
    assert!(chemsema_engine::render_document_targets(
        &doc, &Default::default(), &Default::default(), &ids,
    ).is_empty());
    assert!(doc.editable_fragments().is_empty());
    doc.objects.iter_mut().find(|o| o.object_type == "table").unwrap().visible = true;
    assert!(!chemsema_engine::render_document(&doc).is_empty());
    assert_eq!(doc.editable_fragments().len(), 1);
}

#[test]
fn hidden_table_reveal_refreshes_cell_contents() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(&TABLE_CONTENT_CDXML.replace("<table ", "<table Visible=\"no\" ")).unwrap();
    let ids: Vec<_> = engine.state().document.objects.iter()
        .find_map(|o| o.payload.table.as_ref()).unwrap().cells.iter()
        .flat_map(|c| c.content_object_ids.iter().cloned()).collect();
    assert_eq!(ids.len(), 2);
    let result = execute(&mut engine, serde_json::json!({"type":"show-all-objects"}));
    for id in ids {
        assert!(result["targets"]["objects"].as_array().unwrap()
            .iter().any(|value| value.as_str() == Some(id.as_str())));
    }
}

#[test]
fn hidden_table_does_not_capture_new_bonds() {
    let attr = "Visible=\"no\"";
    let mut engine = Engine::new();
    let xml = TABLE_CONTENT_CDXML.replace("<table ", &format!("<table {attr} "));
    engine.load_cdxml_document(&xml).unwrap();
    let original = engine.state().document.objects.iter()
        .find(|o| o.object_type == "molecule").unwrap().clone();
    let id = original.payload.resource_ref.clone().unwrap();
    let resource = engine.state().document.resources[&id].clone();
    let point = || PointerEvent {
        x: 180.0,
        y: 90.0,
        button: Some(0),
        alt_key: false,
    };
    engine.pointer_down(point());
    engine.pointer_up(point());
    let doc = &engine.state().document;
    assert_eq!(doc.resources[&id], resource);
    assert_eq!(doc.objects.iter().filter(|o| o.object_type == "molecule").count(), 2);
}

#[test]
fn table_edit_new_caption_belongs_to_cell_and_clears_with_it() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
    let mut tool = engine.state().tool.clone();
    tool.active_tool = Tool::Text;
    engine.set_tool_state(tool);
    let mut session = engine.begin_text_edit(Point::new(64.0, 117.0)).unwrap();
    session.text = "Sample 12".into();
    assert!(engine.apply_text_edit(session));
    let doc = &engine.state().document;
    let table = doc.objects.iter().find(|o| o.object_type == "table").unwrap();
    let table_id = table.id.clone();
    let ids = table.payload.table.as_ref().unwrap().cells[0].content_object_ids.clone();
    assert_eq!(ids.len(), 2);
    for reloaded in [
        parse_cdxml_document(&document_to_cdxml(doc), None).unwrap(),
        parse_cdx_document(&document_to_cdx(doc).unwrap(), None).unwrap(),
    ] {
        let cells = &reloaded.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap().cells;
        assert_eq!(cells[0].content_object_ids.len(), 2);
        assert_eq!(cells[1].content_object_ids.len(), 1);
    }
    execute(&mut engine, serde_json::json!({
        "type":"edit-table","objectId":table_id,"row":0,"column":0,"action":"clear-contents"
    }));
    assert!(ids.iter().all(|id| engine.state().document.find_scene_object(id).is_none()));
    assert!(engine.undo());
    assert!(ids.iter().all(|id| engine.state().document.find_scene_object(id).is_some()));
}

#[test]
fn table_edit_inserting_and_removing_guides_moves_contents_with_cells() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
    let doc = &engine.state().document;
    let table = doc.objects.iter().find(|o| o.object_type == "table").unwrap();
    let table_id = table.id.clone();
    let cells = &table.payload.table.as_ref().unwrap().cells;
    let ids = [cells[0].content_object_ids[0].clone(), cells[1].content_object_ids[0].clone()];
    let positions = |doc: &chemsema_engine::ChemSemaDocument| {
        ids.each_ref().map(|id| doc.find_scene_object(id).unwrap().transform.translate)
    };
    let initial = positions(doc);
    for (action, dx, dy) in [
        ("add-row-before", 0.0, 100.0),
        ("add-column-before", 100.0, 100.0),
        ("delete-column", 0.0, 100.0),
        ("delete-row", 0.0, 0.0),
    ] {
        let result = execute(&mut engine, serde_json::json!({
            "type":"edit-table","objectId":table_id,"row":0,"column":0,"action":action
        }));
        assert_eq!(result["changed"], true);
        assert_eq!(positions(&engine.state().document), initial.map(|[x,y]| [x+dx,y+dy]), "{action}");
    }
}

#[test]
fn table_edit_removed_cell_contents_do_not_return_from_source_cache() {
    let input = parse_cdxml_document(TABLE_CONTENT_CDXML, None).unwrap();
    for action in ["clear-contents", "delete-column", "delete-row"] {
        for binary in [false, true] {
            let mut engine = Engine::new();
            if binary {
                engine.load_cdx_document(&document_to_cdx(&input).unwrap()).unwrap();
            } else {
                engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
            }
            let table_id = engine.state().document.objects.iter()
                .find(|o| o.object_type == "table").unwrap().id.clone();
            for (op, row) in [("add-row-before", 0), (action, 1)] {
                let result = execute(&mut engine, serde_json::json!({
                    "type":"edit-table","objectId":table_id,"row":row,"column":0,"action":op
                }));
                assert_eq!(result["changed"], true);
            }
            let doc = &engine.state().document;
            for saved in [
                parse_cdxml_document(&document_to_cdxml(doc), None).unwrap(),
                parse_cdx_document(&document_to_cdx(doc).unwrap(), None).unwrap(),
            ] {
                assert!(!saved.objects.iter().any(|o| o.object_type == "text"), "{action} {binary}");
                let mols = saved.objects.iter().filter(|o| o.object_type == "molecule").count();
                assert_eq!(mols, usize::from(action != "delete-row"));
            }
        }
    }
}

#[test]
fn table_edit_missing_or_reused_cell_page_ids_do_not_orphan_contents() {
    for marker in ["", " id=\"0\"", " id=\"41\""] {
        let xml = TABLE_CONTENT_CDXML.replace(" id=\"41\"", marker).replace(" id=\"42\"", marker);
        let doc = parse_cdxml_document(&xml, None).unwrap();
        for item in [&doc, &parse_cdxml_document(&document_to_cdxml(&doc), None).unwrap(),
            &parse_cdx_document(&document_to_cdx(&doc).unwrap(), None).unwrap()] {
            let cells = &item.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap().cells;
            assert_ne!(cells[0].id, cells[1].id);
            assert_eq!(cells[0].content_object_ids.len(), 1);
            assert_eq!(cells[1].content_object_ids.len(), 1);
            assert_eq!(item.objects.iter().filter(|o| o.object_type == "molecule").count(), 1);
            assert_eq!(item.find_scene_object(&cells[1].content_object_ids[0]).unwrap().transform.translate, [165.0,75.0]);
        }
    }
}

#[test]
fn table_edit_free_bond_stays_in_its_own_cell_or_on_the_canvas() {
    for (x, y, column) in [(285., 85., None), (72., 115., Some(0)), (166., 121., Some(1))] {
        let mut engine = Engine::new();
        engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
        let before = engine.state().document.clone();
        let original = before.objects.iter().find(|o| o.object_type == "molecule").unwrap();
        let resource = original.payload.resource_ref.as_ref().unwrap();
        let event = || PointerEvent { x, y, button: Some(0), alt_key: false };
        engine.pointer_down(event());
        engine.pointer_up(event());
        let document = &engine.state().document;
        assert_eq!(document.resources[resource], before.resources[resource]);
        let added = document.objects.iter()
            .find(|o| o.object_type == "molecule" && o.id != original.id).unwrap();
        let cells = &document.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap().cells;
        assert_eq!(cells.iter().position(|c| c.content_object_ids.contains(&added.id)), column);
        for saved in [
            parse_cdxml_document(&document_to_cdxml(document), None).unwrap(),
            parse_cdx_document(&document_to_cdx(document).unwrap(), None).unwrap(),
        ] {
            let cells = &saved.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap().cells;
            assert_eq!(cells[0].content_object_ids.len(), 1 + usize::from(column == Some(0)));
            assert_eq!(cells[1].content_object_ids.len(), 1 + usize::from(column == Some(1)));
            assert_eq!(saved.objects.iter().filter(|o| o.object_type == "molecule").count(), 2);
        }
        assert!(engine.undo());
        assert_eq!(engine.state().document.objects, before.objects);
        assert!(engine.redo());
    }
}

#[test]
fn table_edit_ring_and_chain_respect_cell_boundaries_and_endpoints() {
    for template in ["ring-6", "chain"] {
        for (x, y, cell) in [(300., 100., None), (85., 103., Some(0)), (189., 119., Some(1))] {
            let mut engine = Engine::new();
            engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
            let before = engine.state().document.clone();
            let original = before.objects.iter().find(|o| o.object_type == "molecule").unwrap();
            let resource = original.payload.resource_ref.as_ref().unwrap();
            let mut tool = engine.state().tool.clone();
            tool.active_tool = Tool::Templates;
            tool.template = template.to_string();
            engine.set_tool_state(tool);
            let event = |x,y| PointerEvent { x, y, button: Some(0), alt_key: false };
            engine.pointer_down(event(x,y));
            let end = if template == "chain" { x + 40. } else { x };
            if end != x {
                engine.pointer_move(event(end,y));
            }
            engine.pointer_up(event(end,y));
            let doc = &engine.state().document;
            assert_eq!(doc.resources[resource], before.resources[resource]);
            let added = doc.objects.iter().find(|o| o.object_type == "molecule" && o.id != original.id).unwrap();
            let cells = &doc.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap().cells;
            assert_eq!(cells.iter().position(|c| c.content_object_ids.contains(&added.id)), cell);
            let fragment = doc.resources[added.payload.resource_ref.as_ref().unwrap()].data.as_fragment().unwrap();
            let atom = &fragment.nodes[0];
            let pos = [atom.position[0]+added.transform.translate[0],atom.position[1]+added.transform.translate[1]];
            let count = fragment.bonds.len();
            assert!(count > 0);
            let key = added.payload.resource_ref.clone().unwrap();
            engine.pointer_down(event(pos[0],pos[1]));
            engine.pointer_move(event(pos[0],pos[1]-60.));
            engine.pointer_up(event(pos[0],pos[1]-60.));
            let doc = &engine.state().document;
            assert!(doc.resources[&key].data.as_fragment().unwrap().bonds.len() > count, "{template} {x} {pos:?} {key}");
            assert_eq!(doc.resources[resource], before.resources[resource]);
            assert!(engine.undo());
            assert!(engine.undo());
            assert_eq!(engine.state().document.objects, before.objects);
        }
    }
}

#[test]
fn table_edit_new_graphics_move_and_clear_with_their_cell() {
    for kind in [Tool::Arrow, Tool::Shape] {
        let mut engine = Engine::new();
        engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
        let mut tool = engine.state().tool.clone();
        tool.active_tool = kind;
        engine.set_tool_state(tool);
        let event = |x,y| PointerEvent { x, y, button: Some(0), alt_key: false };
        engine.pointer_down(event(60.,105.));
        engine.pointer_move(event(111.,127.));
        engine.pointer_up(event(111.,127.));
        let doc = &engine.state().document;
        let table = doc.objects.iter().find(|o| o.object_type == "table").unwrap();
        let table_id = table.id.clone();
        let cells = &table.payload.table.as_ref().unwrap().cells;
        assert_eq!(cells[0].content_object_ids.len(), 2);
        let id = cells[0].content_object_ids[1].clone();
        let obj = doc.find_scene_object(&id).unwrap();
        let world_y = |obj: &chemsema_engine::SceneObject| {
            let payload = serde_json::to_value(&obj.payload).unwrap();
            obj.transform.translate[1] + payload["points"][0][1].as_f64()
                .or_else(|| payload["center"][1].as_f64())
                .or_else(|| payload["bbox"][1].as_f64()).unwrap()
        };
        let y = world_y(obj);
        let ty = obj.object_type.clone();
        for reloaded in [
            parse_cdxml_document(&document_to_cdxml(doc), None).unwrap(),
            parse_cdx_document(&document_to_cdx(doc).unwrap(), None).unwrap(),
        ] {
            let cells = &reloaded.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap().cells;
            assert_eq!(cells[0].content_object_ids.len(), 2);
            assert_eq!(cells[1].content_object_ids.len(), 1);
            let restored = cells[0].content_object_ids.iter()
                .filter_map(|id| reloaded.find_scene_object(id))
                .find(|o| o.object_type == ty).unwrap();
            assert!((world_y(restored) - y).abs() < 0.01, "{ty} {} {y}", world_y(restored));
            if restored.payload.extra.get("kind").and_then(Value::as_str) == Some("circle") {
                assert_eq!(restored.transform.translate, [0.0, 0.0]);
            }
        }
        for (row, action) in [(0,"add-row-before"),(1,"clear-contents")] {
            execute(&mut engine, serde_json::json!({
                "type":"edit-table","objectId":table_id,"row":row,"column":0,"action":action
            }));
            if row == 0 {
                assert!((world_y(engine.state().document.find_scene_object(&id).unwrap()) - y - 100.).abs() < 0.01);
            }
        }
        assert!(engine.state().document.find_scene_object(&id).is_none());
        assert!(engine.undo());
        assert!(engine.state().document.find_scene_object(&id).is_some());
    }
}

#[test]
fn table_edit_drag_undo_restores_all_cell_contents() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
    let mut tool = engine.state().tool.clone();
    tool.active_tool = Tool::Select;
    engine.set_tool_state(tool);
    let before = engine.state().document.clone();
    let table = before.objects.iter().find(|o| o.object_type == "table").unwrap();
    let ids: Vec<_> = table.payload.table.as_ref().unwrap().cells.iter()
        .flat_map(|c| c.content_object_ids.iter()).collect();
    assert_eq!(ids.len(), 2);
    assert!(engine.begin_selection_move_at_point(Point::new(170.,119.),false,false));
    assert!(engine.update_selection_move(Point::new(176.,128.),false));
    assert!(engine.finish_selection_move(Point::new(176.,128.),false));
    let after = engine.state().document.clone();
    for id in ids.iter().copied().chain(std::iter::once(&table.id)) {
        let [x,y] = before.find_scene_object(id).unwrap().transform.translate;
        assert_eq!(after.find_scene_object(id).unwrap().transform.translate, [x+6., y+9.]);
    }
    for _ in 0..2 {
        assert!(engine.undo());
        for id in &ids {
            assert_eq!(engine.state().document.find_scene_object(id).unwrap().transform.translate,
                before.find_scene_object(id).unwrap().transform.translate);
        }
        assert_eq!(engine.state().document.objects, before.objects);
        assert!(engine.redo());
        assert_eq!(engine.state().document.objects, after.objects);
    }
}

#[test]
fn table_edit_binary_cell_order_follows_insertions_and_deletions() {
    let input = parse_cdxml_document(TABLE_CONTENT_CDXML, None).unwrap();
    let mut bytes = document_to_cdx(&input).unwrap();
    for (action, rows, cols, caption, molecule) in [
        ("add-row-before", 2, 2, (1,0), (1,1)),
        ("add-column-before", 2, 3, (1,1), (1,2)),
        ("delete-row", 1, 3, (0,1), (0,2)),
        ("delete-column", 1, 2, (0,0), (0,1)),
    ] {
        let mut engine = Engine::new();
        engine.load_cdx_document(&bytes).unwrap();
        let table_id = engine.state().document.objects.iter()
            .find(|o| o.object_type == "table").unwrap().id.clone();
        let result = execute(&mut engine, serde_json::json!({
            "type":"edit-table","objectId":table_id,"row":0,"column":0,"action":action
        }));
        assert_eq!(result["changed"], true);
        bytes = document_to_cdx(&engine.state().document).unwrap();
        let saved = parse_cdx_document(&bytes,None).unwrap();
        let table = saved.objects.iter().find_map(|o| o.payload.table.as_ref()).unwrap();
        assert_eq!((table.rows,table.columns),(rows,cols));
        assert_eq!(table.cells.len(),rows*cols);
        for (i,c) in table.cells.iter().enumerate() {
            let pos = (i/cols,i%cols);
            assert_eq!((c.row,c.column),pos,"{action} binary page order");
            let types: Vec<_> = c.content_object_ids.iter()
                .map(|id| saved.find_scene_object(id).unwrap().object_type.as_str()).collect();
            let expected = if pos==caption { vec!["text"] } else if pos==molecule { vec!["molecule"] } else { vec![] };
            assert_eq!(types,expected,"{action} {pos:?}");
        }
    }
}

#[test]
fn table_edit_drag_targets_cell_contents_before_table_background() {
    let mut engine = Engine::new();
    engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
    let mut tool = engine.state().tool.clone();
    tool.active_tool = Tool::Select;
    engine.set_tool_state(tool);
    let before = engine.state().document.clone();
    let table = before.objects.iter().find(|o| o.object_type == "table").unwrap();
    for (start, is_text) in [(Point::new(74.,82.),true),(Point::new(180.,90.),false)] {
        engine.clear_selection();
        assert!(engine.begin_selection_move_at_point(start,false,false));
        let end = Point::new(start.x+6.,start.y+9.);
        assert!(engine.update_selection_move(end,false));
        assert!(engine.finish_selection_move(end,false));
        let current = &engine.state().document;
        assert_eq!(current.find_scene_object(&table.id).unwrap().transform.translate,
            table.transform.translate);
        let text = before.objects.iter().find(|o| o.object_type == "text").unwrap();
        assert_eq!(current.find_scene_object(&text.id).unwrap().transform.translate != text.transform.translate,is_text);
        assert_eq!(current.resources != before.resources,!is_text);
        assert!(engine.undo());
        assert_eq!(engine.state().document.objects,before.objects);
        assert_eq!(engine.state().document.resources,before.resources);
    }
}

#[test]
fn table_edit_cross_cell_move_survives_clear_and_reopen() {
    let input = parse_cdxml_document(TABLE_CONTENT_CDXML, None).unwrap();
    for binary in [false, true] {
        for (start, from, to, kind) in [
            (Point::new(74.,82.),0,1,"text"),
            (Point::new(180.,90.),1,0,"molecule"),
        ] {
            let mut engine = Engine::new();
            if binary {
                engine.load_cdx_document(&document_to_cdx(&input).unwrap()).unwrap();
            } else {
                engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
            }
            let mut tool = engine.state().tool.clone();
            tool.active_tool = Tool::Select;
            engine.set_tool_state(tool);
            let before = engine.state().document.clone();
            let table = before.objects.iter().find(|o| o.object_type=="table").unwrap();
            let id = &table.payload.table.as_ref().unwrap().cells[from].content_object_ids[0];
            let end = Point::new(start.x + if from==0 {100.} else {-100.},start.y);
            assert!(engine.begin_selection_move_at_point(start,false,false));
            assert!(engine.update_selection_move(end,false));
            assert!(engine.finish_selection_move(end,false));
            let moved = engine.state().document.clone();
            let cells = &moved.find_scene_object(&table.id).unwrap().payload.table.as_ref().unwrap().cells;
            assert!(!cells[from].content_object_ids.contains(id));
            assert!(cells[to].content_object_ids.contains(id));
            assert!(engine.undo());
            assert_eq!(engine.state().document.objects,before.objects);
            assert_eq!(engine.state().document.resources,before.resources);
            assert!(engine.redo());
            assert_eq!(engine.state().document.objects,moved.objects);
            for action in ["clear-contents","delete-column"] {
                let result = execute(&mut engine,serde_json::json!({
                    "type":"edit-table","objectId":table.id,"row":0,"column":from,"action":action
                }));
                let doc=&engine.state().document;
                assert!(doc.find_scene_object(id).is_some());
                for reopened in [
                    parse_cdxml_document(&document_to_cdxml(doc),None).unwrap(),
                    parse_cdx_document(&document_to_cdx(doc).unwrap(),None).unwrap(),
                ] {
                    let cells=&reopened.objects.iter().find_map(|o|o.payload.table.as_ref()).unwrap().cells;
                    let index=if action=="delete-column" {0} else {to};
                    assert_eq!(cells[index].content_object_ids.len(),2,"{binary} {action} {kind}");
                    assert_eq!(reopened.objects.iter().filter(|o|o.object_type==kind).count(),1,"{binary} {action} {kind}");
                }
                assert_eq!(result["changed"],action=="delete-column");
                if result["changed"]==true { assert!(engine.undo()); }
            }
        }
    }
}

#[test]
fn table_edit_duplicate_preserves_source_and_assigns_new_cell_content() {
    for (point,column,kind) in [
        (Point::new(72.,82.),0,"text"),
        (Point::new(180.,90.),1,"molecule"),
    ] {
        let mut engine=Engine::new();
        engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
        engine.select_at_point(point,false);
        let before=engine.state().document.clone();
        let table=before.objects.iter().find(|o|o.object_type=="table").unwrap();
        let cell=&table.payload.table.as_ref().unwrap().cells[column];
        assert!(engine.duplicate_selection());
        let after=engine.state().document.clone();
        let ids=&after.find_scene_object(&table.id).unwrap().payload.table.as_ref().unwrap().cells[column].content_object_ids;
        assert_eq!(ids.len(),2,"{kind}");
        let new_id=ids.iter().find(|id|!cell.content_object_ids.contains(id)).unwrap();
        assert_eq!(after.find_scene_object(new_id).unwrap().object_type,kind);
        for (id,resource) in &before.resources {
            assert_eq!(&after.resources[id],resource);
        }
        assert!(engine.undo());
        assert_eq!(engine.state().document.objects,before.objects);
        assert!(engine.redo());
        assert_eq!(engine.state().document.objects,after.objects);
        for d in [
            parse_cdxml_document(&document_to_cdxml(&after),None).unwrap(),
            parse_cdx_document(&document_to_cdx(&after).unwrap(),None).unwrap(),
        ] {
            let t=d.objects.iter().find_map(|o|o.payload.table.as_ref()).unwrap();
            assert_eq!(t.cells[column].content_object_ids.len(),2,"{kind}");
            assert_eq!(d.objects.iter().filter(|o|o.object_type==kind).count(),2);
        }
    }
}

#[test]
fn table_edit_fit_keeps_caption_and_neighbouring_bond_inside_shared_row() {
    for col in [0, 1] {
        let mut engine = Engine::new();
        engine.load_cdxml_document(TABLE_CONTENT_CDXML).unwrap();
        let before = engine.state().document.clone();
        let id = before.objects.iter().find(|o| o.object_type == "table").unwrap().id.clone();
        let fit = serde_json::json!({
            "type":"edit-table","objectId":id,"row":0,"column":col,"action":"size-to-fit-contents"
        });
        assert_eq!(execute(&mut engine, fit.clone())["changed"], true);
        let after = engine.state().document.clone();
        let table = after.find_scene_object(&id).unwrap().payload.table.as_ref().unwrap();
        assert!(table.row_guides[1] < 100.);
        assert!(table.column_guides[col+1] - table.column_guides[col] < 100.);
        for cell in &table.cells {
            let item = after.find_scene_object(&cell.content_object_ids[0]).unwrap();
            let [x, y] = item.transform.translate;
            let [u, v] = if item.object_type == "text" {
                [x, y]
            } else {
                let node = &after.editable_fragments()[0].fragment.nodes[0];
                [x + node.position[0], y + node.position[1]]
            };
            let left = 40. + table.column_guides[cell.column];
            let right = 40. + table.column_guides[cell.column + 1];
            assert!(left <= u && u < right && 40. <= v && v < 40. + table.row_guides[1],
                "fit column {col} left {} outside at {u},{v}: {table:?}", item.object_type);
        }
        assert_eq!(execute(&mut engine, fit)["changed"], false);
        assert!(engine.undo());
        assert_eq!(engine.state().document.objects, before.objects);
        assert!(engine.redo());
        assert_eq!(engine.state().document.objects, after.objects);
    }
}

use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdxml_document, render_document, Engine, LinkPolicy,
    StoichiometryBindingState, StoichiometryCalculationState, StoichiometryValueOrigin,
};
use serde_json::json;

const STOICHIOMETRY_CDXML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<CDXML BoundingBox="0 0 500 400" LineWidth="0.75" BoldWidth="1.5"
 LabelFont="3" LabelSize="10" CaptionFont="3" CaptionSize="10">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <colortable><color r="0" g="0" b="0"/></colortable>
  <page id="1" BoundingBox="0 0 500 400">
    <fragment id="10" BoundingBox="30 40 90 80">
      <n id="11" p="40 60" Element="6"/>
      <n id="12" p="70 60" Element="8"/>
      <b id="13" B="11" E="12" Order="1"/>
    </fragment>
    <fragment id="20" BoundingBox="250 40 310 80">
      <n id="21" p="260 60" Element="6"/>
      <n id="22" p="290 60" Element="7"/>
      <b id="23" B="21" E="22" Order="1"/>
    </fragment>
    <graphic id="30" GraphicType="Line" ArrowType="FullHead"
      BoundingBox="120 60 220 60" Head3D="220 60 0" Tail3D="120 60 0"/>
    <scheme id="40">
      <step id="41" ReactionStepReactants="10" ReactionStepProducts="20"
        ReactionStepArrows="30"/>
    </scheme>
    <stoichiometrygrid id="50" BoundingBox="60 130 360 310"
      LineWidth="0.75" BoldWidth="1.5" MarginWidth="2" LabelFont="3"
      LabelSize="10" LabelFace="0" color="2">
      <sgcomponent id="51" ComponentIsHeader="yes" Visible="yes" Width="86">
        <sgdatum id="511" SGPropertyType="Mass" SGDataType="Number"
          SGDataValue="" IsReadOnly="no"/>
      </sgcomponent>
      <sgcomponent id="52" ComponentIsReactant="yes" ComponentReferenceID="10"
        Visible="yes" Width="72">
        <sgdatum id="521" SGPropertyType="MolecularWeight" SGDataType="Number"
          SGDataValue="44.01" IsReadOnly="yes"/>
        <sgdatum id="522" SGPropertyType="Mass" SGDataType="Number"
          SGDataValue="100" IsEdited="yes"/>
      </sgcomponent>
      <sgcomponent id="53" ComponentIsReactant="no" ComponentReferenceID="20"
        Visible="yes" Width="72">
        <sgdatum id="531" SGPropertyType="MolecularWeight" SGDataType="Number"
          SGDataValue="41.05" IsReadOnly="yes"/>
      </sgcomponent>
    </stoichiometrygrid>
  </page>
</CDXML>"#;

#[test]
fn cdxml_import_builds_native_reaction_and_stoichiometry_models() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let step = &document.reaction_schemes[0].steps[0];
    assert_eq!(step.reactant_entity_ids.len(), 1);
    assert_eq!(step.product_entity_ids.len(), 1);
    assert_eq!(step.arrow_object_ids.len(), 1);
    let object = document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .expect("native grid object");
    let grid = object
        .payload
        .stoichiometry_grid
        .as_ref()
        .expect("typed grid payload");
    grid.validate().expect("grid invariants");
    assert_eq!(grid.binding_state, StoichiometryBindingState::Current);
    assert_eq!(
        grid.source_reaction_step_id.as_deref(),
        Some(step.id.as_str())
    );
    assert_eq!(grid.components.len(), 3);
    assert!(grid
        .data
        .iter()
        .any(|datum| { datum.origin == StoichiometryValueOrigin::Authored && datum.is_edited }));
    assert!(render_document(&document)
        .iter()
        .any(|primitive| primitive.object_id() == Some(object.id.as_str())));
}

#[test]
fn stoichiometry_cdxml_and_ccjs_round_trip_native_fields() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let ccjs = serde_json::to_string(&document).expect("CCJS serialization");
    let reopened_ccjs: chemsema_engine::ChemSemaDocument =
        serde_json::from_str(&ccjs).expect("CCJS reopens");
    assert_eq!(reopened_ccjs.reaction_schemes, document.reaction_schemes);
    let cdxml = document_to_cdxml(&document);
    for token in [
        "<scheme ",
        "<step ",
        "ReactionStepReactants=",
        "<stoichiometrygrid ",
        "<sgcomponent ",
        "<sgdatum ",
        "ComponentReferenceID=",
        "SGPropertyType=",
        "SGDataType=",
        "SGDataValue=",
        "IsEdited=\"yes\"",
    ] {
        assert!(cdxml.contains(token), "missing {token}\n{cdxml}");
    }
    let reopened = parse_cdxml_document(&cdxml, Some("roundtrip")).expect("exported CDXML reopens");
    let grid = reopened
        .objects
        .iter()
        .find_map(|object| object.payload.stoichiometry_grid.as_ref())
        .expect("reopened grid");
    grid.validate().expect("reopened grid invariants");
}

#[test]
fn authored_mass_drives_amount_without_overwriting_authored_cells() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .expect("load native document");
    let grid = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .unwrap();
    let object_id = grid.id.clone();
    let component_id = grid
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap()
        .components
        .iter()
        .find(|component| component.reference_entity_id.is_some())
        .unwrap()
        .id
        .clone();
    engine
        .execute_command_json(
            &json!({
                "type": "edit-stoichiometry-grid",
                "objectId": object_id,
                "action": "add-row",
                "entityId": "Amount"
            })
            .to_string(),
        )
        .expect("add amount row");
    let amount_row = engine
        .state()
        .document
        .find_scene_object(&object_id)
        .and_then(|object| object.payload.stoichiometry_grid.as_ref())
        .unwrap()
        .rows
        .iter()
        .find(|row| row.property_type == "Amount")
        .unwrap()
        .id
        .clone();
    engine
        .execute_command_json(
            &json!({
                "type": "set-stoichiometry-datum",
                "objectId": object_id,
                "componentId": component_id,
                "rowId": amount_row,
                "value": "2.5",
                "unit": "mmol"
            })
            .to_string(),
        )
        .expect("author amount");
    let datum = engine
        .state()
        .document
        .find_scene_object(&object_id)
        .and_then(|object| object.payload.stoichiometry_grid.as_ref())
        .unwrap()
        .data
        .iter()
        .find(|datum| datum.component_id == component_id && datum.row_id == amount_row)
        .unwrap();
    assert_eq!(datum.origin, StoichiometryValueOrigin::Authored);
    assert_eq!(datum.value.display, "2.5");
    assert_eq!(
        datum.calculation_state,
        StoichiometryCalculationState::Inconsistent
    );
}

#[test]
fn inserting_after_middle_grid_deletions_keeps_ids_and_cell_references_unique() {
    let fixture = STOICHIOMETRY_CDXML.replace(
        "<scheme id=\"40\">",
        r#"<fragment id="60"><n id="61" p="385 80"/><n id="62" p="415 80"/>
        <b id="63" B="61" E="62" Order="1"/></fragment><scheme id="40">"#,
    );
    let document = parse_cdxml_document(&fixture, Some("stoichiometry")).unwrap();
    let reactant_id = document.reaction_schemes[0].steps[0].reactant_entity_ids[0].clone();
    let product_id = &document.reaction_schemes[0].steps[0].product_entity_ids[0];
    let third_molecule = document
        .objects
        .iter()
        .find(|object| {
            object.object_type == "molecule" && object.id != reactant_id && &object.id != product_id
        })
        .unwrap()
        .id
        .clone();
    let grid_object = document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .unwrap();
    let grid_id = grid_object.id.clone();
    let reactant_component = grid_object
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap()
        .components
        .iter()
        .find(|component| component.reference_entity_id.as_deref() == Some(&reactant_id))
        .unwrap()
        .id
        .clone();
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .unwrap();
    let edit = |engine: &mut Engine, action: &str, target: &str| {
        engine
            .execute_command_json(
                &json!({"type": "edit-stoichiometry-grid", "objectId": grid_id,
                        "action": action, "entityId": target})
                .to_string(),
            )
            .unwrap();
    };
    edit(&mut engine, "add-row", "Amount");
    edit(&mut engine, "add-row", "Density");
    let amount_id = engine
        .state()
        .document
        .find_scene_object(&grid_id)
        .unwrap()
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|row| row.property_type == "Amount")
        .unwrap()
        .id
        .clone();
    edit(&mut engine, "delete-row", &amount_id);
    edit(&mut engine, "add-row", "Amount");
    edit(&mut engine, "add-component", &third_molecule);
    edit(&mut engine, "delete-component", &reactant_component);
    edit(&mut engine, "add-component", &reactant_id);
    let grid = engine
        .state()
        .document
        .find_scene_object(&grid_id)
        .unwrap()
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap();
    grid.validate().expect("unique rows, columns and data");
    assert_eq!(
        grid.rows
            .iter()
            .filter(|row| row.property_type == "Amount")
            .count(),
        1
    );
    assert_eq!(
        grid.components
            .iter()
            .filter(|col| col.reference_entity_id.as_deref() == Some(&reactant_id))
            .count(),
        1
    );
}

#[test]
fn unlink_freezes_grid_without_creating_private_link_relation() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .expect("load native document");
    let object_id = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .unwrap()
        .id
        .clone();
    engine
        .execute_command_json(
            &json!({
                "type": "bind-stoichiometry-grid",
                "objectId": object_id,
                "reactionStepId": null,
                "policy": "unlinked"
            })
            .to_string(),
        )
        .expect("detach command");
    let object = engine
        .state()
        .document
        .find_scene_object(&object_id)
        .unwrap();
    assert_eq!(object.link_policy, LinkPolicy::Unlinked);
    let grid = object.payload.stoichiometry_grid.as_ref().unwrap();
    assert_eq!(grid.binding_state, StoichiometryBindingState::Detached);
    assert!(grid.source_reaction_step_id.is_none());
    assert!(grid
        .components
        .iter()
        .any(|component| component.reference_entity_id.is_some()));
    let detached_cdxml = engine.document_cdxml();
    assert!(
        !detached_cdxml.contains("ComponentReferenceID="),
        "{detached_cdxml}"
    );
    assert!(engine
        .state()
        .document
        .links
        .iter()
        .all(|relation| relation.kind != "reaction-stoichiometry"));
    engine
        .execute_command_json(
            &json!({
                "type": "bind-stoichiometry-grid",
                "objectId": object_id,
                "reactionStepId": null,
                "policy": "auto"
            })
            .to_string(),
        )
        .expect("auto rebind command");
    assert!(engine.undo());
    assert_eq!(engine.document_cdxml(), detached_cdxml);
    assert!(engine.redo());
    let rebound = engine
        .state()
        .document
        .find_scene_object(&object_id)
        .unwrap();
    assert_eq!(rebound.link_policy, LinkPolicy::Auto);
    assert!(rebound
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap()
        .source_reaction_step_id
        .is_some());
}

#[test]
fn deleting_a_reaction_step_orphans_its_grid_without_deleting_the_grid() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let step_id = document.reaction_schemes[0].steps[0].id.clone();
    let grid_id = document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .expect("native grid object")
        .id
        .clone();
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .expect("load native document");

    assert!(engine
        .delete_logical_object("reaction-step", &step_id)
        .expect("delete reaction step"));
    let grid_object = engine
        .state()
        .document
        .find_scene_object(&grid_id)
        .expect("grid survives deleted source step");
    let grid = grid_object
        .payload
        .stoichiometry_grid
        .as_ref()
        .expect("typed grid payload");
    assert!(grid.source_reaction_step_id.is_none());
    assert_eq!(grid.binding_state, StoichiometryBindingState::Orphaned);
    assert_eq!(grid_object.link_policy, LinkPolicy::Unlinked);
    assert!(grid
        .data
        .iter()
        .all(|datum| datum.origin != StoichiometryValueOrigin::Calculated));
}

#[test]
fn cdx_export_rejects_unrepresentable_stoichiometry_grid_explicitly() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let error = document_to_cdx(&document).expect_err("CDX cannot represent the native grid");
    assert!(error.contains("no verified StoichiometryGrid"));
    let error = chemsema_engine::cdxml_to_cdx(STOICHIOMETRY_CDXML)
        .expect_err("the desktop CDXML writer path must also reject the native grid");
    assert!(error.contains("no verified StoichiometryGrid"));
}

#[test]
fn portable_clipboard_remaps_reaction_step_and_grid_binding_together() {
    let document =
        parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).expect("valid CDXML");
    let mut source = Engine::new();
    source
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .expect("load native document");
    assert!(source.select_all());
    let clipboard = source
        .clipboard_selection_json()
        .expect("serialize clipboard")
        .expect("clipboard content");
    let mut target = Engine::new();
    assert!(target
        .paste_clipboard_json(&clipboard)
        .expect("paste native clipboard"));
    let grid = target
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .expect("pasted grid");
    let step_id = grid
        .payload
        .stoichiometry_grid
        .as_ref()
        .and_then(|grid| grid.source_reaction_step_id.as_deref())
        .expect("pasted grid remains bound");
    assert!(target
        .state()
        .document
        .reaction_schemes
        .iter()
        .flat_map(|scheme| scheme.steps.iter())
        .any(|step| step.id == step_id));
}

#[test]
fn stoichiometry_grid_cells_are_selectable_and_open_the_value_editor() {
    let document = parse_cdxml_document(STOICHIOMETRY_CDXML, Some("stoichiometry")).unwrap();
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .unwrap();
    let object = engine
        .state()
        .document
        .objects
        .iter()
        .find(|object| object.object_type == "stoichiometry-grid")
        .unwrap();
    let grid_id = object.id.clone();
    let [left, top] = object.transform.translate;
    let grid = object.payload.stoichiometry_grid.as_ref().unwrap();
    let mass_row = grid
        .rows
        .iter()
        .find(|row| row.property_type == "Mass")
        .unwrap();
    let actual_component = grid
        .components
        .iter()
        .find(|component| !component.is_header)
        .unwrap();
    let mass_row_top = grid
        .rows
        .iter()
        .take_while(|row| row.id != mass_row.id)
        .filter(|row| row.visible)
        .map(|row| row.height)
        .sum::<f64>();
    let cell = chemsema_engine::Point::new(
        left + grid
            .components
            .iter()
            .find(|component| component.is_header)
            .unwrap()
            .width
            + actual_component.width * 0.5,
        top + 28.0 + mass_row_top + mass_row.height * 0.5,
    );
    let hit = engine.context_hit_test_json(cell);
    let hit_data: serde_json::Value = serde_json::from_str(&hit).unwrap();
    assert_eq!(hit_data["objectId"], grid_id);
    assert_eq!(hit_data["stoichiometryCell"]["propertyType"], "Mass");
    assert_eq!(
        hit_data["stoichiometryCell"]["componentId"],
        actual_component.id
    );
    engine.select_at_point(cell, false);
    assert_eq!(engine.state().selection.arrow_objects, [grid_id.clone()]);
    let menu: Vec<serde_json::Value> =
        serde_json::from_str(&engine.context_menu_json(&hit, false)).unwrap();
    assert!(menu
        .iter()
        .any(|item| item["command"] == "stoichiometry-datum-dialog"));

    let upper_left = chemsema_engine::Point::new(left - 2.0, top - 2.0);
    let lower_right = chemsema_engine::Point::new(left + 330.0, top + 200.0);
    engine.select_in_rect(upper_left, lower_right, false);
    assert!(engine.state().selection.arrow_objects.contains(&grid_id));
}

#[test]
fn unit_only_amount_change_stays_linked_to_reactant_mass() {
    let doc = parse_cdxml_document(STOICHIOMETRY_CDXML, None).unwrap();
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&doc).unwrap())
        .unwrap();
    let object = engine
        .state()
        .document
        .objects
        .iter()
        .find(|o| o.object_type == "stoichiometry-grid")
        .unwrap();
    let id = object.id.clone();
    let grid = object.payload.stoichiometry_grid.as_ref().unwrap();
    let component = grid
        .components
        .iter()
        .find(|c| c.reference_entity_id.is_some())
        .unwrap()
        .id
        .clone();
    let mass = grid
        .rows
        .iter()
        .find(|r| r.property_type == "Mass")
        .unwrap()
        .id
        .clone();
    engine.execute_command_json(&json!({
        "type":"edit-stoichiometry-grid", "objectId":id, "action":"add-row", "entityId":"Amount"
    }).to_string()).unwrap();
    let amount = engine
        .state()
        .document
        .find_scene_object(&id)
        .unwrap()
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.property_type == "Amount")
        .unwrap()
        .id
        .clone();
    let read = |e: &Engine| {
        e.state()
            .document
            .find_scene_object(&id)
            .unwrap()
            .payload
            .stoichiometry_grid
            .as_ref()
            .unwrap()
            .data
            .iter()
            .find(|d| d.component_id == component && d.row_id == amount)
            .unwrap()
            .clone()
    };
    let edit = |e: &mut Engine, row: &str, value: &str, unit: &str| {
        e.execute_command_json(
            &json!({"type":"set-stoichiometry-datum", "objectId":id,
            "componentId":component,"rowId":row,"value":value,"unit":unit})
            .to_string(),
        )
        .unwrap()
    };
    assert!(engine.undo());
    assert!(!engine
        .state()
        .document
        .find_scene_object(&id)
        .unwrap()
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .any(|r| r.id == amount));
    assert!(engine.redo());
    edit(&mut engine, &mass, "64.084173", "mg");
    let precise = read(&engine);
    edit(&mut engine, &mass, "0.064084173", "g");
    assert_eq!(read(&engine).value, precise.value);
    assert!(engine.undo());
    let revision = engine.revision();
    edit(&mut engine, &mass, "64.084173", "mg");
    assert_eq!(engine.revision(), revision);
    assert!(engine.redo());
    assert_eq!(read(&engine).value, precise.value);
    edit(&mut engine, &mass, "64.084", "mg");
    let original = read(&engine);
    assert_eq!(original.origin, StoichiometryValueOrigin::Calculated);
    assert_eq!(original.value.unit.as_deref(), Some("mmol"));
    let revision = engine.revision();
    edit(&mut engine, &amount, &original.value.display, "mmol");
    assert_eq!(engine.revision(), revision);
    let number = original.value.canonical.parse::<f64>().unwrap();
    let micros = (number * 1000.).to_string();
    edit(&mut engine, &amount, &micros, "µmol");
    let converted = read(&engine);
    assert_eq!(converted.origin, StoichiometryValueOrigin::Calculated);
    assert_eq!(converted.value.unit.as_deref(), Some("µmol"));
    assert_eq!(engine.revision(), revision + 1);
    edit(&mut engine, &mass, "128.168", "mg");
    let doubled = read(&engine);
    assert_eq!(doubled.origin, StoichiometryValueOrigin::Calculated);
    assert_eq!(doubled.value.unit.as_deref(), Some("µmol"));
    assert!((doubled.value.canonical.parse::<f64>().unwrap() - 2000. * number).abs() < 1e-8);
}

#[test]
fn mass_precision_and_unit_survive_cdxml_reopen() {
    let mut doc = parse_cdxml_document(STOICHIOMETRY_CDXML, None).unwrap();
    let grid = doc
        .objects
        .iter_mut()
        .find_map(|o| o.payload.stoichiometry_grid.as_mut())
        .unwrap();
    let cell = grid
        .data
        .iter_mut()
        .find(|d| d.value.display == "100")
        .unwrap();
    cell.value.canonical = "64.084173".into();
    cell.value.display = "64.0842".into();
    cell.value.unit = Some("mg".into());
    for _ in 0..2 {
        let text = document_to_cdxml(&doc);
        assert!(text.contains(r#"SGDataValue="64.084173 mg""#));
        doc = parse_cdxml_document(&text, None).unwrap();
        let grid = doc
            .objects
            .iter()
            .find_map(|o| o.payload.stoichiometry_grid.as_ref())
            .unwrap();
        let mass = grid
            .data
            .iter()
            .find(|d| d.value.unit.as_deref() == Some("mg"))
            .unwrap();
        assert_eq!(mass.value.canonical, "64.084173");
        assert_eq!(mass.value.display, "64.084173");
    }
}
#[test]
fn numeric_field_splits_only_known_units_for_the_property() {
    for (text, unit) in [
        ("12.3 mg", Some("mg")),
        ("12.3 µg", Some("µg")),
        ("12.3 mol", None),
        ("12.3 mg approx", None),
        ("12.3", None),
    ] {
        let xml = STOICHIOMETRY_CDXML
            .replace(r#"SGDataValue="100""#, &format!(r#"SGDataValue="{text}""#));
        let doc = parse_cdxml_document(&xml, None).unwrap();
        let grid = doc
            .objects
            .iter()
            .find_map(|o| o.payload.stoichiometry_grid.as_ref())
            .unwrap();
        let cell = grid
            .data
            .iter()
            .find(|d| d.value.display.starts_with("12.3"))
            .unwrap();
        assert_eq!(cell.value.unit.as_deref(), unit);
        if unit.is_none() && text.contains(' ') {
            assert!(cell.value.canonical.is_empty());
        }
        assert_eq!(
            cell.value.display,
            if unit.is_some() { "12.3" } else { text }
        );
        assert!(document_to_cdxml(&doc).contains(&format!(r#"SGDataValue="{text}""#)));
    }
}

#[test]
fn analysis_creates_a_single_reversible_grid() {
    let document = parse_cdxml_document(STOICHIOMETRY_CDXML, None).unwrap();
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&document).unwrap())
        .unwrap();
    let before = engine.document_cdxml();
    assert!(engine.analyze_stoichiometry(Some("41")));
    let after = engine.document_cdxml();
    assert_eq!(after.matches("<stoichiometrygrid ").count(), 2);
    assert!(engine.undo());
    assert_eq!(engine.document_cdxml(), before);
    assert!(!engine.can_undo());
    assert!(!engine.analyze_stoichiometry(Some("missing")));
    assert!(!engine.can_undo());
    assert!(engine.redo());
    assert_eq!(engine.document_cdxml(), after);
}

#[test]
fn long_quantities_fit_without_changing_stored_precision() {
    use chemsema_engine::RenderPrimitive;
    for (raw, edited, expected) in [
        ("1940.180835603996 µmol", "no", "1940.1808 µmol"),
        ("0.064084173123456789 g", "yes", "0.064084173123456789 g"),
        ("3.3 mg", "yes", "3.3 mg"),
    ] {
        let xml = STOICHIOMETRY_CDXML
            .replace(
                r#"SGPropertyType="Mass""#,
                if raw.ends_with("µmol") {
                    r#"SGPropertyType="Amount""#
                } else {
                    r#"SGPropertyType="Mass""#
                },
            )
            .replace(
                r#"SGDataValue="100" IsEdited="yes""#,
                &format!(r#"SGDataValue="{raw}" IsEdited="{edited}""#),
            );
        let doc = parse_cdxml_document(&xml, None).unwrap();
        let primitives = render_document(&doc);
        let size = primitives
            .iter()
            .find_map(|p| match p {
                RenderPrimitive::Text {
                    text,
                    font_size,
                    runs,
                    ..
                } if text == expected => {
                    assert_eq!(runs[0].font_size, Some(*font_size));
                    Some(*font_size)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {expected}"));
        assert!(size > 0.0 && size <= 10.0);
        if raw.starts_with("0.064") {
            assert!(size < 7.0);
        }
        if raw == "3.3 mg" {
            assert_eq!(size, 10.0);
        }
        assert!(document_to_cdxml(&doc).contains(&format!(r#"SGDataValue="{raw}""#)));
    }
}

#[test]
fn switching_an_imported_amount_unit_keeps_it_linked_to_mass() {
    let xml=STOICHIOMETRY_CDXML.replace(r#"SGDataValue="100" IsEdited="yes"/>"#,
        r#"SGDataValue="64.084 mg" IsEdited="yes"/>
        <sgdatum id="523" SGPropertyType="Amount" SGDataType="Number" SGDataValue="2000 µmol" IsEdited="no"/>"#);
    let doc = parse_cdxml_document(&xml, None).unwrap();
    let mut engine = Engine::new();
    engine
        .load_document_json(&serde_json::to_string(&doc).unwrap())
        .unwrap();
    let obj = doc
        .objects
        .iter()
        .find(|o| o.payload.stoichiometry_grid.is_some())
        .unwrap();
    let g = obj.payload.stoichiometry_grid.as_ref().unwrap();
    let edit = |e: &mut Engine, prop: &str, value: &str, unit: &str| {
        let row = &g.rows.iter().find(|r| r.property_type == prop).unwrap().id;
        let col = &g
            .components
            .iter()
            .find(|c| c.reference_entity_id.is_some())
            .unwrap()
            .id;
        e.execute_command_json(&json!({"type":"set-stoichiometry-datum","objectId":obj.id,"componentId":col,"rowId":row,"value":value,"unit":unit}).to_string()).unwrap();
    };
    let revision = engine.revision();
    edit(&mut engine, "Amount", "2000", "µmol");
    assert_eq!(engine.revision(), revision);
    edit(&mut engine, "Amount", "2", "mmol");
    edit(&mut engine, "Mass", "128.168", "mg");
    let grid = engine
        .state()
        .document
        .find_scene_object(&obj.id)
        .unwrap()
        .payload
        .stoichiometry_grid
        .as_ref()
        .unwrap();
    let amount = grid
        .data
        .iter()
        .find(|d| d.value.unit.as_deref() == Some("mmol"))
        .unwrap();
    assert!(!amount.is_edited);
    assert_eq!(amount.origin, StoichiometryValueOrigin::Calculated);
    assert!((amount.value.canonical.parse::<f64>().unwrap() - 4.0).abs() < 1e-9);
}

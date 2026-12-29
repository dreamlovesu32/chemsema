use chemsema_engine::{Engine, RenderPrimitive};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn execute(engine: &mut Engine, command: Value) -> Value {
    let result = engine
        .execute_command_json(&command.to_string())
        .expect("command executes");
    serde_json::from_str(&result).expect("command result json")
}

fn document_value(engine: &Engine) -> Value {
    serde_json::from_str(&engine.document_json().expect("document json")).expect("document value")
}

fn created_object_id(result: &Value) -> String {
    result["created"]["objects"][0]
        .as_str()
        .expect("created object id")
        .to_string()
}

fn created_node_id(result: &Value, index: usize) -> String {
    result["created"]["nodes"][index]
        .as_str()
        .expect("created node id")
        .to_string()
}

fn created_bond_id(result: &Value) -> String {
    result["created"]["bonds"][0]
        .as_str()
        .expect("created bond id")
        .to_string()
}

fn find_object(value: &Value, object_id: &str) -> Value {
    value["entities"]["scene"]
        .as_array()
        .expect("scene entities array")
        .iter()
        .find(|object| object["id"].as_str() == Some(object_id))
        .cloned()
        .expect("object by id")
}

fn find_node(value: &Value, node_id: &str) -> Value {
    for resource in value["resources"].as_object().expect("resources").values() {
        if let Some(nodes) = resource["data"]["nodes"].as_array() {
            if let Some(node) = nodes
                .iter()
                .find(|node| node["id"].as_str() == Some(node_id))
            {
                return node.clone();
            }
        }
    }
    panic!("node {node_id} not found");
}

fn find_bond(value: &Value, bond_id: &str) -> Value {
    for resource in value["resources"].as_object().expect("resources").values() {
        if let Some(bonds) = resource["data"]["bonds"].as_array() {
            if let Some(bond) = bonds
                .iter()
                .find(|bond| bond["id"].as_str() == Some(bond_id))
            {
                return bond.clone();
            }
        }
    }
    panic!("bond {bond_id} not found");
}

fn node_position(value: &Value, node_id: &str) -> (f64, f64) {
    let node = find_node(value, node_id);
    let position = node["position"].as_array().expect("node position");
    (
        position[0].as_f64().expect("x"),
        position[1].as_f64().expect("y"),
    )
}

fn document_bond_count(value: &Value) -> usize {
    value["resources"]
        .as_object()
        .expect("resources")
        .values()
        .filter_map(|resource| resource["data"]["bonds"].as_array())
        .map(Vec::len)
        .sum()
}

fn rendered_bond_ids(primitives: &[RenderPrimitive]) -> BTreeSet<String> {
    primitives
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Line { bond_id, .. }
            | RenderPrimitive::Polygon { bond_id, .. }
            | RenderPrimitive::Polyline { bond_id, .. }
            | RenderPrimitive::Path { bond_id, .. }
            | RenderPrimitive::FilledPath { bond_id, .. } => bond_id.clone(),
            _ => None,
        })
        .collect()
}

fn rendered_node_ids(primitives: &[RenderPrimitive]) -> BTreeSet<String> {
    primitives
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Circle { node_id, .. }
            | RenderPrimitive::Polygon { node_id, .. }
            | RenderPrimitive::Rect { node_id, .. }
            | RenderPrimitive::FilledPath { node_id, .. }
            | RenderPrimitive::Text { node_id, .. } => node_id.clone(),
            _ => None,
        })
        .collect()
}

fn crossing_document_value() -> Value {
    json!({
        "format": { "name": "chemsema", "version": "0.1" },
        "document": {
            "id": "doc_crossing",
            "title": "crossing",
            "page": { "width": 140.0, "height": 140.0, "background": "#ffffff" }
        },
        "objects": [{
            "id": "obj_molecule_001",
            "type": "molecule",
            "visible": true,
            "zIndex": 10,
            "payload": { "resourceRef": "mol_001" }
        }],
        "resources": {
            "mol_001": {
                "type": "molecule_fragment2d",
                "encoding": "chemsema.molecule.fragment2d",
                "data": {
                    "schema": "chemsema.molecule.fragment2d",
                    "bbox": [20.0, 20.0, 100.0, 100.0],
                    "nodes": [
                        { "id": "n1", "element": "C", "atomicNumber": 6, "position": [20.0, 60.0], "charge": 0, "numHydrogens": 0 },
                        { "id": "n2", "element": "C", "atomicNumber": 6, "position": [100.0, 60.0], "charge": 0, "numHydrogens": 0 },
                        { "id": "n3", "element": "C", "atomicNumber": 6, "position": [60.0, 20.0], "charge": 0, "numHydrogens": 0 },
                        { "id": "n4", "element": "C", "atomicNumber": 6, "position": [60.0, 100.0], "charge": 0, "numHydrogens": 0 }
                    ],
                    "bonds": [
                        { "id": "b_under", "begin": "n1", "end": "n2", "order": 1, "strokeWidth": 1.0, "marginWidth": 2.0 },
                        { "id": "b_over", "begin": "n3", "end": "n4", "order": 1, "strokeWidth": 1.0, "marginWidth": 2.0 }
                    ]
                }
            }
        }
    })
}

fn shared_junction_document_value() -> Value {
    json!({
        "format": { "name": "chemsema", "version": "0.1" },
        "document": {
            "id": "doc_shared_junction",
            "title": "shared junction",
            "page": { "width": 140.0, "height": 140.0, "background": "#ffffff" }
        },
        "objects": [{
            "id": "obj_molecule_001",
            "type": "molecule",
            "visible": true,
            "zIndex": 10,
            "payload": { "resourceRef": "mol_001" }
        }],
        "resources": {
            "mol_001": {
                "type": "molecule_fragment2d",
                "encoding": "chemsema.molecule.fragment2d",
                "data": {
                    "schema": "chemsema.molecule.fragment2d",
                    "bbox": [20.0, 20.0, 100.0, 100.0],
                    "nodes": [
                        {
                            "id": "n0",
                            "element": "O",
                            "atomicNumber": 8,
                            "position": [60.0, 60.0],
                            "charge": 0,
                            "numHydrogens": 0,
                            "label": {
                                "text": "O",
                                "position": [60.0, 60.0],
                                "box": [56.0, 54.0, 64.0, 66.0],
                                "align": "center",
                                "anchor": "middle",
                                "fontSize": 12.0,
                                "glyphPolygons": [[[56.0, 54.0], [64.0, 54.0], [64.0, 66.0], [56.0, 66.0]]]
                            }
                        },
                        { "id": "n1", "element": "C", "atomicNumber": 6, "position": [20.0, 60.0], "charge": 0, "numHydrogens": 0 },
                        { "id": "n2", "element": "C", "atomicNumber": 6, "position": [90.0, 95.0], "charge": 0, "numHydrogens": 0 },
                        { "id": "n3", "element": "C", "atomicNumber": 6, "position": [110.0, 25.0], "charge": 0, "numHydrogens": 0 },
                        { "id": "n4", "element": "C", "atomicNumber": 6, "position": [125.0, 45.0], "charge": 0, "numHydrogens": 0 }
                    ],
                    "bonds": [
                        { "id": "b_dragged", "begin": "n0", "end": "n1", "order": 1, "strokeWidth": 1.0, "marginWidth": 2.0 },
                        { "id": "b_neighbor", "begin": "n0", "end": "n2", "order": 1, "strokeWidth": 1.0, "marginWidth": 2.0 },
                        { "id": "b_unrelated", "begin": "n3", "end": "n4", "order": 1, "strokeWidth": 1.0, "marginWidth": 2.0 }
                    ]
                }
            }
        }
    })
}

#[test]
fn execute_command_json_add_bond_tracks_revision_and_targets() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );

    assert_eq!(result["changed"], true);
    assert_eq!(result["beforeRevision"], 0);
    assert_eq!(result["revision"], 1);
    assert_eq!(result["command"]["type"], "add-bond");
    assert_eq!(result["created"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(result["created"]["bonds"].as_array().unwrap().len(), 1);
    assert_eq!(result["canUndo"], true);
    assert_eq!(engine.revision(), 1);
}

#[test]
fn execute_command_json_add_bond_accepts_explicit_double_placement() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 2,
            "variant": "double",
            "doublePlacement": "left"
        }),
    );
    let bond_id = created_bond_id(&result);
    let document = document_value(&engine);
    let bond = find_bond(&document, &bond_id);

    assert_eq!(bond["order"], 2);
    assert_eq!(bond["double"]["placement"], "left");
    assert_eq!(bond["double"]["frozen"], true);

    let nested = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 140.0 },
            "end": { "x": 148.0, "y": 140.0 },
            "order": 2,
            "variant": "double",
            "double": { "placement": "right" }
        }),
    );
    let nested_bond_id = created_bond_id(&nested);
    let document = document_value(&engine);
    let nested_bond = find_bond(&document, &nested_bond_id);

    assert_eq!(nested_bond["double"]["placement"], "right");
    assert_eq!(nested_bond["double"]["frozen"], true);
}

#[test]
fn execute_command_json_add_bond_accepts_line_weight_override() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 2,
            "variant": "double",
            "doublePlacement": "right",
            "lineWeights": { "main": "bold" }
        }),
    );
    let bond_id = created_bond_id(&result);
    let document = document_value(&engine);
    let bond = find_bond(&document, &bond_id);

    assert_eq!(bond["order"], 2);
    assert_eq!(bond["double"]["placement"], "right");
    assert_eq!(bond["double"]["frozen"], true);
    assert_eq!(bond["lineWeights"]["main"], "bold");
    assert_eq!(bond["lineWeights"]["left"], "normal");
    assert_eq!(bond["lineWeights"]["right"], "normal");
}

#[test]
fn execute_command_json_add_bond_accepts_stroke_override() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single",
            "stroke": "#cc3355"
        }),
    );
    let bond_id = created_bond_id(&result);
    let document = document_value(&engine);
    let bond = find_bond(&document, &bond_id);
    assert_eq!(bond["stroke"], "#cc3355");

    execute(&mut engine, json!({ "type": "undo" }));
    execute(&mut engine, json!({ "type": "redo" }));
    let redone = find_bond(&document_value(&engine), &bond_id);
    assert_eq!(redone["stroke"], "#cc3355");
}

#[test]
fn plan_bond_returns_engine_landing_geometry_without_changing_document() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "plan-bond",
            "begin": { "x": 100.0, "y": 120.0 },
            "angle": 0.0,
            "bondLength": 20.0,
            "order": 1,
            "variant": "single"
        }),
    );

    assert_eq!(result["changed"], false);
    assert_eq!(result["revision"], 0);
    assert_eq!(result["output"]["schema"], "chemsema.plan.bond.v1");
    assert_eq!(result["output"]["angleSource"], "explicit-angle");
    assert_eq!(result["output"]["command"]["type"], "add-bond");
    assert_eq!(result["output"]["command"]["end"]["x"], 120.0);
    assert_eq!(result["output"]["command"]["end"]["y"], 120.0);
    assert!(
        result["output"]["keypadSlots"]
            .as_array()
            .expect("keypad slots")
            .iter()
            .any(|slot| slot["key"] == "5"),
        "plan-bond should expose a default numeric keypad slot"
    );
}

#[test]
fn plan_template_reports_benzene_vertices_and_edges_without_inserting() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "plan-template",
            "template": "benzene",
            "x": 100.0,
            "y": 100.0,
            "angle": 270.0,
            "bondLength": 20.0
        }),
    );

    let output = &result["output"];
    assert_eq!(result["changed"], false);
    assert_eq!(output["schema"], "chemsema.plan.template.v1");
    assert_eq!(output["anchorKind"], "center");
    assert_eq!(output["vertices"].as_array().expect("vertices").len(), 6);
    assert_eq!(output["edges"].as_array().expect("edges").len(), 6);
    assert_eq!(
        output["edges"]
            .as_array()
            .expect("edges")
            .iter()
            .filter(|edge| edge["order"] == 2)
            .count(),
        3
    );
    assert_eq!(output["insertCommand"]["type"], "insert-template");
}

#[test]
fn insert_template_can_use_endpoint_anchor_and_explicit_angle() {
    let mut engine = Engine::new();
    let first_bond = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 120.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let anchor_id = created_node_id(&first_bond, 0);

    let result = execute(
        &mut engine,
        json!({
            "type": "insert-template",
            "template": "benzene",
            "x": 100.0,
            "y": 100.0,
            "anchor": { "nodeId": anchor_id, "x": 100.0, "y": 100.0 },
            "angle": 0.0,
            "bondLength": 20.0
        }),
    );

    assert_eq!(result["changed"], true);
    assert_eq!(document_bond_count(&document_value(&engine)), 7);
}

#[test]
fn add_bond_from_existing_atom_marks_existing_endpoint_for_incremental_render() {
    let mut engine = Engine::new();
    let first = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let existing_node_id = created_node_id(&first, 0);
    let existing_bond_id = created_bond_id(&first);

    let second = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "nodeId": existing_node_id, "x": 100.0, "y": 100.0 },
            "end": { "x": 124.0, "y": 141.57 },
            "order": 1,
            "variant": "single"
        }),
    );
    let new_bond_id = created_bond_id(&second);

    assert_eq!(second["changed"], true);
    assert!(
        second["targets"]["nodes"]
            .as_array()
            .expect("target nodes")
            .iter()
            .any(|node| node.as_str() == Some(existing_node_id.as_str())),
        "existing endpoint should be included so desktop incremental render refreshes bond contacts: {second}"
    );

    let target_nodes: BTreeSet<String> = second["targets"]["nodes"]
        .as_array()
        .expect("target nodes")
        .iter()
        .filter_map(|node| node.as_str().map(ToString::to_string))
        .collect();
    let target_bonds: BTreeSet<String> = second["targets"]["bonds"]
        .as_array()
        .expect("target bonds")
        .iter()
        .filter_map(|bond| bond.as_str().map(ToString::to_string))
        .collect();
    let rendered = engine.render_targets(&target_nodes, &target_bonds, &BTreeSet::new());
    let rendered_bonds = rendered_bond_ids(&rendered);
    assert!(
        rendered_bonds.contains(&existing_bond_id) && rendered_bonds.contains(&new_bond_id),
        "desktop partial render should redraw both bonds at the changed junction: {rendered_bonds:?}"
    );
}

#[test]
fn render_targets_for_moved_terminal_node_include_shared_junction_bonds() {
    let mut engine = Engine::new();
    engine
        .load_document_json(&shared_junction_document_value().to_string())
        .expect("document should load");

    let target_nodes = BTreeSet::from(["n1".to_string()]);
    let rendered = engine.render_targets(&target_nodes, &BTreeSet::new(), &BTreeSet::new());
    let rendered_bonds = rendered_bond_ids(&rendered);
    let rendered_nodes = rendered_node_ids(&rendered);

    assert!(
        rendered_bonds.contains("b_dragged") && rendered_bonds.contains("b_neighbor"),
        "moving a terminal atom must refresh all bonds sharing the affected junction: {rendered_bonds:?}"
    );
    assert!(
        !rendered_bonds.contains("b_unrelated"),
        "partial render should stay local to the changed junction: {rendered_bonds:?}"
    );
    assert!(
        rendered_nodes.contains("n0"),
        "partial render should refresh labels at affected bond contact nodes: {rendered_nodes:?}"
    );
}

#[test]
fn direct_text_commands_create_and_update_text() {
    let mut engine = Engine::new();

    let add = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "Yield 85%",
            "fontFamily": "Arial",
            "fontSize": 10.0,
            "fill": "#000000"
        }),
    );
    assert_eq!(add["changed"], true);
    assert_eq!(add["command"]["type"], "add-text");
    let object_id = created_object_id(&add);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-text-runs",
            "objectId": object_id,
            "runs": [
                { "text": "H2O", "script": "chemical" }
            ]
        }),
    );
    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-text-runs");
    assert_eq!(update["updated"]["objects"][0], object_id);

    let document = document_value(&engine);
    let object = find_object(&document, object_id.as_str());
    assert_eq!(object["payload"]["text"], "H2O");
    assert_eq!(object["payload"]["sourceRuns"][0]["script"], "chemical");
}

#[test]
fn direct_node_label_runs_update_endpoint_label() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 1);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "OMe", "script": "chemical" }
            ]
        }),
    );

    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-node-label-runs");
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["label"]["sourceText"], "OMe");
    assert_eq!(node["label"]["meta"]["sourceRuns"][0]["text"], "OMe");
}

#[test]
fn direct_node_label_runs_can_override_source_text_for_visible_order() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 1);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "text": "HN",
            "runs": [
                { "text": "HN", "script": "normal" }
            ],
            "sourceText": "NH",
            "box": [120.0, 92.0, 144.0, 104.0],
            "anchorOffset": [28.0, 8.0],
            "preserveMeasuredBox": true,
            "defaultChemical": false
        }),
    );

    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-node-label-runs");
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["label"]["text"], "HN");
    assert_eq!(node["label"]["sourceText"], "NH");
    assert_eq!(node["label"]["position"], json!([120.0, 100.2]));
    assert_eq!(node["label"]["box"], json!([120.0, 92.0, 144.0, 104.0]));
    assert_eq!(node["label"]["meta"]["sourceRuns"][0]["text"], "NH");
    assert_eq!(node["label"]["meta"]["sourceRuns"][0]["script"], "normal");
    assert_eq!(
        node["label"]["meta"]["measuredGeometry"]["box"],
        json!([120.0, 92.0, 144.0, 104.0])
    );
    assert_eq!(
        node["label"]["meta"]["measuredGeometry"]["textPosition"],
        json!([120.0, 100.2])
    );
}

#[test]
fn direct_node_label_runs_can_stack_visible_text_above_source_runs() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 100.0, "y": 148.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 0);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "text": "NH",
            "runs": [
                { "text": "NH", "script": "normal" }
            ],
            "sourceText": "NH",
            "displayMode": "stack-above",
            "defaultChemical": false
        }),
    );

    assert_eq!(update["changed"], true);
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    let label = &node["label"];
    assert_eq!(label["text"], json!("H\nN"));
    assert_eq!(label["sourceText"], json!("NH"));
    assert!(label.get("runs").is_none());
    assert_eq!(label["lines"], json!(["H", "N"]));
    assert_eq!(label["lineRuns"][0][0]["text"], json!("H"));
    assert_eq!(label["lineRuns"][1][0]["text"], json!("N"));
    assert_eq!(label["meta"]["sourceRuns"][0]["text"], json!("NH"));
    assert_eq!(label["layout"], json!("attached-group-above"));
}

#[test]
fn direct_node_charge_updates_attached_label_valence_semantics() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 2,
            "variant": "double",
            "doublePlacement": "center"
        }),
    );
    let node_id = created_node_id(&add, 0);
    execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "NH2", "script": "chemical" }
            ]
        }),
    );

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-charge",
            "nodeId": node_id,
            "charge": 1
        }),
    );

    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-node-charge");
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["charge"], json!(1));
    assert_eq!(node["label"]["sourceText"], "NH2");
    assert_eq!(node["label"]["text"], "H2N");
}

#[test]
fn direct_node_label_runs_can_preserve_user_edited_hydrogen_source_text() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 2,
            "variant": "double",
            "doublePlacement": "center"
        }),
    );
    let node_id = created_node_id(&add, 1);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "NH2", "script": "chemical" }
            ],
            "preserveImplicitHydrogenLabel": true
        }),
    );

    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-node-label-runs");
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["element"], "N");
    assert_eq!(node["charge"], json!(0));
    assert_eq!(node["numHydrogens"], json!(1));
    assert_eq!(node["label"]["sourceText"], "NH2");
    assert_eq!(node["label"]["text"], "NH2");
    assert_eq!(
        node["label"]["meta"]["implicitHydrogenLabel"]["userEdited"],
        json!(true)
    );
}

#[test]
fn interpret_chemically_selection_toggle_updates_label_semantics() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 1);
    execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "NMe4", "script": "chemical" }
            ]
        }),
    );
    execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "nodes": [node_id] }
        }),
    );

    let update = execute(
        &mut engine,
        json!({
            "type": "set-interpret-chemically-for-selection",
            "enabled": false
        }),
    );

    assert_eq!(update["changed"], true);
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    let label = &node["label"];
    assert_eq!(label["meta"]["defaultChemical"], json!(false));
    assert_eq!(label["meta"]["sourceRuns"][0]["script"], "chemical");
    assert_eq!(label["meta"].get("labelRecognition"), None);
    assert_eq!(node["meta"].get("labelRecognition"), None);
    assert!(
        engine
            .document_cdxml()
            .contains("InterpretChemically=\"no\""),
        "nonchemical labels should export as InterpretChemically=no"
    );
}

#[test]
fn implicit_hydrogen_count_selection_override_can_hide_and_restore_auto_label() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 1);
    execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "N", "script": "chemical" }
            ]
        }),
    );
    execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "nodes": [node_id] }
        }),
    );

    let hidden = execute(
        &mut engine,
        json!({
            "type": "set-implicit-hydrogen-count-for-selection",
            "count": 0
        }),
    );

    assert_eq!(hidden["changed"], true);
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["numHydrogens"], json!(0));
    assert_eq!(node["meta"]["numHydrogensOverride"], json!(0));
    assert_eq!(node["label"]["text"], "N");
    assert!(
        engine.document_cdxml().contains("NumHydrogens=\"0\""),
        "explicit hidden hydrogens must survive CDXML export"
    );

    let auto = execute(
        &mut engine,
        json!({
            "type": "set-implicit-hydrogen-count-for-selection",
            "count": null
        }),
    );

    assert_eq!(auto["changed"], true);
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["numHydrogens"], json!(2));
    assert_eq!(node["meta"].get("numHydrogensOverride"), None);
    assert_eq!(node["label"]["text"], "NH2");
}

#[test]
fn direct_node_label_runs_can_preserve_measured_endpoint_box() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 0);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "Ph", "script": "normal" }
            ],
            "box": [72.0, 92.0, 96.0, 104.0],
            "anchorOffset": [28.0, 8.0],
            "textPosition": [71.2, 104.0],
            "glyphPolygons": [
                [[72.0, 92.0], [84.0, 92.0], [84.0, 104.0], [72.0, 104.0]],
                [[86.0, 92.0], [96.0, 92.0], [96.0, 104.0], [86.0, 104.0]]
            ],
            "preserveMeasuredBox": true,
            "defaultChemical": true
        }),
    );

    assert_eq!(update["changed"], true);
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["label"]["text"], "Ph");
    assert_eq!(node["label"]["position"], json!([71.2, 104.0]));
    assert_eq!(node["label"]["box"], json!([72.0, 92.0, 96.0, 104.0]));
    assert_ne!(
        node["label"]["glyphPolygons"],
        json!([
            [[72.0, 92.0], [84.0, 92.0], [84.0, 104.0], [72.0, 104.0]],
            [[86.0, 92.0], [96.0, 92.0], [96.0, 104.0], [86.0, 104.0]]
        ]),
        "external rectangles must not override kernel glyph geometry"
    );
    assert_eq!(
        node["label"]["meta"]["measuredGeometry"]["box"],
        json!([72.0, 92.0, 96.0, 104.0])
    );
    assert_eq!(
        node["label"]["meta"]["measuredGeometry"]["textPosition"],
        json!([71.2, 104.0])
    );
    assert!(
        node["label"]["meta"].get("import").is_none(),
        "source-neutral command geometry must not be encoded as CDXML import metadata"
    );
    assert!(node["label"]["meta"]
        .get("glyphPolygonsAuthoritative")
        .is_none());
    assert!(node["label"]["meta"]
        .get("ocrGlyphPolygonsAuthoritative")
        .is_none());
    assert_eq!(
        node["label"]["meta"]["measuredTextPositionAuthoritative"],
        json!(true)
    );

    let mut reloaded = Engine::new();
    execute(
        &mut reloaded,
        json!({
            "type": "load-document",
            "format": "json",
            "content": document.to_string()
        }),
    );
    let reloaded_document = document_value(&reloaded);
    let reloaded_node = find_node(&reloaded_document, &node_id);
    assert_eq!(
        reloaded_node["label"]["glyphPolygons"],
        node["label"]["glyphPolygons"]
    );
    assert_eq!(reloaded_node["label"]["position"], json!([71.2, 104.0]));
}

#[test]
fn direct_node_label_runs_preserve_measured_text_position_when_rebuilding_glyphs() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 0);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-node-label-runs",
            "nodeId": node_id,
            "runs": [
                { "text": "Ph", "script": "normal" }
            ],
            "box": [72.0, 92.0, 96.0, 104.0],
            "anchorOffset": [28.0, 8.0],
            "textPosition": [71.2, 104.0],
            "preserveMeasuredBox": true,
            "defaultChemical": true
        }),
    );

    assert_eq!(update["changed"], true);
    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["label"]["text"], "Ph");
    assert_eq!(node["label"]["position"], json!([71.2, 104.0]));
    assert_eq!(node["label"]["box"], json!([72.0, 92.0, 96.0, 104.0]));
    assert!(node["label"]["glyphPolygons"]
        .as_array()
        .is_some_and(|polygons| !polygons.is_empty()));
    assert_eq!(
        node["label"]["meta"]["measuredTextPositionAuthoritative"],
        json!(true)
    );
    assert_eq!(
        node["label"]["meta"]["measuredGeometry"]["box"],
        json!([72.0, 92.0, 96.0, 104.0])
    );
    assert_eq!(
        node["label"]["meta"]["measuredGeometry"]["textPosition"],
        json!([71.2, 104.0])
    );
    assert!(
        node["label"]["meta"].get("import").is_none(),
        "source-neutral command geometry must not be encoded as CDXML import metadata"
    );
    assert!(node["label"]["meta"]
        .get("glyphPolygonsAuthoritative")
        .is_none());
    assert!(node["label"]["meta"]
        .get("ocrGlyphPolygonsAuthoritative")
        .is_none());

    let mut reloaded = Engine::new();
    execute(
        &mut reloaded,
        json!({
            "type": "load-document",
            "format": "json",
            "content": document.to_string()
        }),
    );
    let reloaded_document = document_value(&reloaded);
    let reloaded_node = find_node(&reloaded_document, &node_id);
    assert_eq!(reloaded_node["label"]["position"], json!([71.2, 104.0]));
    assert_eq!(
        reloaded_node["label"]["box"],
        json!([72.0, 92.0, 96.0, 104.0])
    );
}

#[test]
fn move_targets_moves_bond_endpoints_by_delta() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let first_node_id = created_node_id(&add, 0);
    let second_node_id = created_node_id(&add, 1);
    let bond_id = created_bond_id(&add);

    let moved = execute(
        &mut engine,
        json!({
            "type": "move-targets",
            "targets": { "bonds": [bond_id] },
            "delta": { "dx": 10.0, "dy": -5.0 }
        }),
    );

    assert_eq!(moved["changed"], true);
    assert_eq!(moved["command"]["type"], "move-targets");
    let document = document_value(&engine);
    assert_eq!(node_position(&document, &first_node_id), (110.0, 95.0));
    assert_eq!(node_position(&document, &second_node_id), (158.0, 95.0));
}

#[test]
fn scale_targets_stretches_bond_endpoints_by_factor() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let first_node_id = created_node_id(&add, 0);
    let second_node_id = created_node_id(&add, 1);
    let bond_id = created_bond_id(&add);

    let scaled = execute(
        &mut engine,
        json!({
            "type": "scale-targets",
            "targets": { "bonds": [bond_id] },
            "scaleX": 2.0,
            "scaleY": 1.0,
            "pivot": { "x": 100.0, "y": 100.0 }
        }),
    );

    assert_eq!(scaled["changed"], true);
    assert_eq!(scaled["command"]["type"], "scale-targets");
    let document = document_value(&engine);
    assert_eq!(node_position(&document, &first_node_id), (100.0, 100.0));
    assert_eq!(node_position(&document, &second_node_id), (196.0, 100.0));
}

#[test]
fn moving_over_crossing_bond_restores_and_reopens_the_under_bond_gap() {
    let mut engine = Engine::new();
    engine
        .load_document_json(&crossing_document_value().to_string())
        .unwrap();
    let initial = serde_json::to_value(engine.render_list()).unwrap();
    for dx in [65.0, -65.0] {
        let moved = execute(
            &mut engine,
            json!({
                "type": "move-targets",
                "targets": { "bonds": ["b_over"] },
                "delta": { "dx": dx, "dy": 0.0 }
            }),
        );
        let bonds: BTreeSet<String> =
            serde_json::from_value(moved["targets"]["bonds"].clone()).unwrap();
        assert!(bonds.contains("b_under"), "missing lower bond at dx={dx}");
        let patch = engine.render_targets(&BTreeSet::new(), &bonds, &BTreeSet::new());
        let full = serde_json::to_value(engine.render_list()).unwrap();
        assert_eq!(serde_json::to_value(patch).unwrap(), full);
        if dx < 0.0 {
            assert_eq!(full, initial);
        } else {
            assert_ne!(full, initial);
        }
    }
}

#[test]
fn moving_under_crossing_bond_marks_over_bond_for_incremental_render() {
    let mut engine = Engine::new();
    engine
        .load_document_json(&crossing_document_value().to_string())
        .expect("document should load");

    let moved = execute(
        &mut engine,
        json!({
            "type": "move-targets",
            "targets": { "bonds": ["b_under"] },
            "delta": { "dx": 0.0, "dy": 60.0 }
        }),
    );

    let target_bonds: BTreeSet<String> = moved["targets"]["bonds"]
        .as_array()
        .expect("target bonds")
        .iter()
        .filter_map(|bond| bond.as_str().map(ToString::to_string))
        .collect();
    assert!(
        target_bonds.contains("b_under") && target_bonds.contains("b_over"),
        "moving the lower crossing bond must also refresh the upper knockout owner: {moved}"
    );

    let target_nodes: BTreeSet<String> = moved["targets"]["nodes"]
        .as_array()
        .expect("target nodes")
        .iter()
        .filter_map(|node| node.as_str().map(ToString::to_string))
        .collect();
    let rendered = engine.render_targets(&target_nodes, &target_bonds, &BTreeSet::new());
    let rendered_bonds = rendered_bond_ids(&rendered);
    assert!(
        rendered_bonds.contains("b_over"),
        "desktop partial render should return the refreshed upper bond: {rendered_bonds:?}"
    );
}

#[test]
fn rotate_targets_rotates_text_object_by_degrees() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "rotatable"
        }),
    );
    let object_id = created_object_id(&add);

    let rotated = execute(
        &mut engine,
        json!({
            "type": "rotate-targets",
            "targets": { "objects": [object_id] },
            "center": { "x": 120.0, "y": 80.0 },
            "degrees": 90.0
        }),
    );

    assert_eq!(rotated["changed"], true);
    assert_eq!(rotated["command"]["type"], "rotate-targets");
    let document = document_value(&engine);
    let object = find_object(&document, &object_id);
    assert_eq!(object["transform"]["translate"], json!([120.0, 80.0]));
    assert_eq!(object["transform"]["rotate"], 90.0);
}

#[test]
fn select_targets_enables_selection_arrange_command() {
    let mut engine = Engine::new();
    let first = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 10.0, "y": 10.0 },
            "text": "A",
            "box": [0.0, 0.0, 10.0, 10.0]
        }),
    );
    let second = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 40.0, "y": 30.0 },
            "text": "B",
            "box": [0.0, 0.0, 10.0, 10.0]
        }),
    );
    let third = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 100.0, "y": 50.0 },
            "text": "C",
            "box": [0.0, 0.0, 30.0, 10.0]
        }),
    );
    let object_ids = vec![
        created_object_id(&first),
        created_object_id(&second),
        created_object_id(&third),
    ];

    let selected = execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "objects": object_ids }
        }),
    );

    assert_eq!(selected["changed"], false);
    assert_eq!(selected["output"]["selectionChanged"], true);
    assert_eq!(selected["output"]["counts"]["textObjects"], 3);

    let arranged = execute(
        &mut engine,
        json!({
            "type": "apply-selection-arrange",
            "command": "align-left"
        }),
    );

    assert_eq!(arranged["changed"], true);
    assert_eq!(arranged["command"]["type"], "apply-selection-arrange");
    let document = document_value(&engine);
    for object_id in selected["output"]["selection"]["textObjects"]
        .as_array()
        .expect("selected text objects")
        .iter()
        .filter_map(Value::as_str)
    {
        let object = find_object(&document, object_id);
        assert_eq!(object["transform"]["translate"][0], 10.0);
    }
}

#[test]
fn select_targets_can_drive_group_selection_without_ids() {
    let mut engine = Engine::new();
    let first = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 10.0, "y": 10.0 },
            "text": "A"
        }),
    );
    let second = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 40.0, "y": 30.0 },
            "text": "B"
        }),
    );
    let object_ids = vec![created_object_id(&first), created_object_id(&second)];
    execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "objects": object_ids }
        }),
    );

    let grouped = execute(&mut engine, json!({ "type": "group-selection" }));

    assert_eq!(grouped["changed"], true);
    assert_eq!(grouped["command"]["type"], "group-selection");
    let document = document_value(&engine);
    let groups = document["entities"]["scene"]
        .as_array()
        .expect("scene entities")
        .iter()
        .filter(|object| object["type"].as_str() == Some("group"))
        .collect::<Vec<_>>();
    assert_eq!(groups.len(), 1);
    let group_id = groups[0]["id"].as_str().expect("group id");
    assert_eq!(
        document["hierarchy"]["children"][group_id]
            .as_array()
            .expect("group children")
            .len(),
        2
    );
}

#[test]
fn select_all_groups_and_ungroups_a_molecule_with_a_graphic() {
    let mut engine = Engine::new();
    let bond = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 20.0, "y": 30.0 },
            "end": { "x": 68.0, "y": 30.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    assert_eq!(bond["changed"], true);
    let molecule_id = document_value(&engine)["entities"]["scene"]
        .as_array()
        .expect("scene entities")
        .iter()
        .find(|object| object["type"].as_str() == Some("molecule"))
        .and_then(|object| object["id"].as_str())
        .expect("molecule id")
        .to_string();
    let arrow = execute(
        &mut engine,
        json!({
            "type": "add-arrow",
            "begin": { "x": 20.0, "y": 70.0 },
            "end": { "x": 80.0, "y": 70.0 },
            "variant": "solid",
            "headSize": "small",
            "curve": "arc270",
            "headStyle": "full",
            "tailStyle": "none",
            "head": true,
            "tail": false,
            "bold": false,
            "noGo": "none"
        }),
    );
    let arrow_id = created_object_id(&arrow);
    execute(&mut engine, json!({ "type": "select-all" }));

    let grouped = execute(&mut engine, json!({ "type": "group-selection" }));

    assert_eq!(grouped["changed"], true);
    let grouped_document = document_value(&engine);
    let group = grouped_document["entities"]["scene"]
        .as_array()
        .expect("scene entities")
        .iter()
        .find(|object| object["type"].as_str() == Some("group"))
        .expect("mixed group");
    let group_id = group["id"].as_str().expect("group id");
    assert_eq!(
        grouped_document["hierarchy"]["children"][group_id],
        json!([molecule_id, arrow_id])
    );

    let ungrouped = execute(&mut engine, json!({ "type": "ungroup-selection" }));

    assert_eq!(ungrouped["changed"], true);
    assert_eq!(engine.state().selection.molecule_objects, vec![molecule_id]);
    assert_eq!(engine.state().selection.arrow_objects, vec![arrow_id]);
    assert_eq!(engine.state().selection.nodes.len(), 2);
    assert_eq!(engine.state().selection.bonds.len(), 1);
    assert!(document_value(&engine)["entities"]["scene"]
        .as_array()
        .expect("scene entities")
        .iter()
        .all(|object| object["type"].as_str() != Some("group")));
}

#[test]
fn unchanged_ungroup_preserves_redo_after_undoing_an_arrow() {
    let mut engine = Engine::new();
    for y in [80.0, 120.0] {
        let arrow = execute(
            &mut engine,
            json!({
                "type": "add-arrow",
                "begin": { "x": 20.0, "y": y },
                "end": { "x": 80.0, "y": y },
                "variant": "solid",
                "headSize": "small",
                "curve": "120",
                "headStyle": "full",
                "tailStyle": "none",
                "head": true,
                "tail": false,
                "bold": false,
                "noGo": "none"
            }),
        );
        assert_eq!(arrow["changed"], true);
    }
    let both_arrows = document_value(&engine);
    assert!(engine.undo());
    assert!(engine.can_redo());
    let one_arrow = document_value(&engine);
    let revision = engine.revision();
    let history = engine.history_json().expect("undo history");
    execute(&mut engine, json!({ "type": "select-all" }));

    let result = execute(&mut engine, json!({ "type": "ungroup-selection" }));

    assert_eq!(result["changed"], false);
    assert_eq!(engine.revision(), revision);
    assert_eq!(document_value(&engine), one_arrow);
    assert_eq!(engine.history_json().expect("undo history"), history);
    assert!(engine.can_redo(), "unchanged ungroup must preserve redo");
    assert!(engine.redo());
    assert_eq!(document_value(&engine), both_arrows);
}

#[test]
fn nested_grouping_uses_outermost_selected_objects() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 20.0, "y": 30.0 },
            "end": { "x": 68.0, "y": 30.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    execute(
        &mut engine,
        json!({
            "type": "add-arrow",
            "begin": { "x": 20.0, "y": 70.0 },
            "end": { "x": 80.0, "y": 70.0 },
            "variant": "solid",
            "headSize": "small",
            "curve": "arc270",
            "headStyle": "full",
            "tailStyle": "none",
            "head": true,
            "tail": false,
            "bold": false,
            "noGo": "none"
        }),
    );
    execute(&mut engine, json!({ "type": "select-all" }));
    assert_eq!(
        execute(&mut engine, json!({ "type": "group-selection" }))["changed"],
        true
    );
    let inner_group_id = engine.state().selection.arrow_objects[0].clone();
    let second_arrow = execute(
        &mut engine,
        json!({
            "type": "add-arrow",
            "begin": { "x": 110.0, "y": 70.0 },
            "end": { "x": 170.0, "y": 70.0 },
            "variant": "solid",
            "headSize": "small",
            "curve": "arc270",
            "headStyle": "full",
            "tailStyle": "none",
            "head": true,
            "tail": false,
            "bold": false,
            "noGo": "none"
        }),
    );
    let second_arrow_id = created_object_id(&second_arrow);
    execute(&mut engine, json!({ "type": "select-all" }));

    let nested = execute(&mut engine, json!({ "type": "group-selection" }));

    assert_eq!(nested["changed"], true);
    let outer_group_id = engine.state().selection.arrow_objects[0].clone();
    let document = document_value(&engine);
    assert_eq!(
        document["hierarchy"]["children"][&outer_group_id],
        json!([inner_group_id, second_arrow_id])
    );
    assert_eq!(
        document["entities"]["scene"]
            .as_array()
            .expect("scene entities")
            .iter()
            .filter(|object| object["type"].as_str() == Some("group"))
            .count(),
        2
    );

    execute(&mut engine, json!({ "type": "select-all" }));
    let ungrouped = execute(&mut engine, json!({ "type": "ungroup-selection" }));

    assert_eq!(ungrouped["changed"], true);
    assert_eq!(engine.state().selection.arrow_objects.len(), 2);
    let document = document_value(&engine);
    assert_eq!(
        document["entities"]["scene"]
            .as_array()
            .expect("scene entities")
            .iter()
            .filter(|object| object["type"].as_str() == Some("group"))
            .count(),
        1
    );
}

#[test]
fn invert_selection_preserves_history_and_complements_mixed_objects() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let text = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "colored"
        }),
    );
    assert_eq!(text["changed"], true);

    let before = document_value(&engine);
    let revision = engine.revision();
    execute(&mut engine, json!({"type":"select-by-type","kind":"molecule"}));
    for (texts, molecules, nodes, bonds) in [(1, 0, 0, 0), (0, 1, 2, 1)] {
        let result = execute(&mut engine, json!({"type":"invert-selection"}));
        assert_eq!(result["changed"], false);
        assert_eq!(result["output"]["selectionChanged"], true);
        let counts = &result["output"]["counts"];
        assert_eq!(counts["textObjects"], texts);
        assert_eq!(counts["moleculeObjects"], molecules);
        assert_eq!(counts["nodes"], nodes);
        assert_eq!(counts["bonds"], bonds);
    }
    execute(&mut engine, json!({"type":"select-all"}));
    let empty = execute(&mut engine, json!({"type":"invert-selection"}));
    assert_eq!(empty["output"]["empty"], true);
    let all = execute(&mut engine, json!({"type":"invert-selection"}));
    assert_eq!(all["output"]["counts"]["textObjects"], 1);
    assert_eq!(all["output"]["counts"]["moleculeObjects"], 1);
    assert_eq!(document_value(&engine), before);
    assert_eq!(engine.revision(), revision);
    assert!(engine.undo());
    let restored = execute(&mut engine, json!({"type":"select-all"}));
    assert_eq!(restored["output"]["counts"]["textObjects"], 0);
    assert_eq!(restored["output"]["counts"]["bonds"], 1);
}

#[test]
fn select_by_type_is_transient_and_targeted() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let text = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "colored"
        }),
    );
    assert_eq!(text["changed"], true);

    let before = document_value(&engine);
    for (kind, texts, nodes, bonds, changed) in [
        ("molecule", 0, 2, 1, true),
        ("molecule", 0, 2, 1, false),
        ("text", 1, 0, 0, true),
        ("line", 1, 0, 0, false),
    ] {
        let result = execute(&mut engine, json!({"type":"select-by-type","kind":kind}));
        assert_eq!(result["changed"], false);
        assert_eq!(result["output"]["selectionChanged"], changed);
        let counts = &result["output"]["counts"];
        assert_eq!(counts["textObjects"], texts);
        assert_eq!(counts["nodes"], nodes);
        assert_eq!(counts["bonds"], bonds);
        assert_eq!(document_value(&engine), before);
    }
}

#[test]
fn select_all_and_clear_selection_report_current_selection() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let text = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "colored"
        }),
    );
    let text_id = created_object_id(&text);

    let selected = execute(&mut engine, json!({ "type": "select-all" }));

    assert_eq!(selected["changed"], false);
    assert_eq!(selected["output"]["selectionChanged"], true);
    assert_eq!(selected["output"]["counts"]["textObjects"], 1);
    assert_eq!(selected["output"]["counts"]["moleculeObjects"], 1);
    assert_eq!(selected["output"]["counts"]["nodes"], 2);
    assert_eq!(selected["output"]["counts"]["bonds"], 1);

    let colored = execute(
        &mut engine,
        json!({
            "type": "apply-selection-color",
            "color": "#336699"
        }),
    );

    assert_eq!(colored["changed"], true);
    let document = document_value(&engine);
    let text_object = find_object(&document, &text_id);
    let style_id = text_object["styleRef"].as_str().expect("text style ref");
    assert_eq!(document["styles"][style_id]["fill"], "#336699");

    let cleared = execute(&mut engine, json!({ "type": "clear-selection" }));
    assert_eq!(cleared["changed"], false);
    assert_eq!(cleared["output"]["selectionChanged"], true);
    assert_eq!(cleared["output"]["empty"], true);
}

#[test]
fn set_arrow_geometry_updates_points_curve_and_endpoint_styles() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-arrow",
            "begin": { "x": 10.0, "y": 20.0 },
            "end": { "x": 50.0, "y": 20.0 },
            "variant": "solid",
            "headSize": "small",
            "curve": "arc270",
            "headStyle": "full",
            "tailStyle": "none",
            "head": true,
            "tail": false,
            "bold": false,
            "noGo": "none"
        }),
    );
    let object_id = created_object_id(&add);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-arrow-geometry",
            "objectId": object_id,
            "begin": { "x": 20.0, "y": 30.0 },
            "end": { "x": 80.0, "y": 30.0 },
            "curve": 90.0,
            "headStyle": "none",
            "tailStyle": "full"
        }),
    );

    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-arrow-geometry");
    let document = document_value(&engine);
    let object = find_object(&document, &object_id);
    assert_eq!(object["payload"]["points"][0], json!([20.0, 30.0]));
    assert_eq!(object["payload"]["points"][1], json!([80.0, 30.0]));
    assert_eq!(object["payload"]["head"], "none");
    assert_eq!(object["payload"]["tail"], "start");
    assert_eq!(object["payload"]["arrowHead"]["curve"], 90.0);
    assert_eq!(object["payload"]["arrowHead"]["head"], "none");
    assert_eq!(object["payload"]["arrowHead"]["tail"], "full");
}

#[test]
fn set_shape_geometry_updates_rect_bounds() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-shape",
            "kind": "rect",
            "style": "solid",
            "color": "#000000",
            "begin": { "x": 10.0, "y": 10.0 },
            "end": { "x": 20.0, "y": 20.0 }
        }),
    );
    let object_id = created_object_id(&add);

    let update = execute(
        &mut engine,
        json!({
            "type": "set-shape-geometry",
            "objectId": object_id,
            "begin": { "x": 30.0, "y": 35.0 },
            "end": { "x": 70.0, "y": 65.0 }
        }),
    );

    assert_eq!(update["changed"], true);
    assert_eq!(update["command"]["type"], "set-shape-geometry");
    let document = document_value(&engine);
    let object = find_object(&document, &object_id);
    assert_eq!(object["transform"]["translate"], json!([30.0, 35.0]));
    assert_eq!(object["payload"]["bbox"], json!([0.0, 0.0, 40.0, 30.0]));
}

#[test]
fn set_shape_geometry_respects_direct_and_ancestor_locks() {
    let mut engine = Engine::new();
    let shape_ids = [10.0, 40.0, 70.0].map(|x| {
        created_object_id(&execute(
            &mut engine,
            json!({
                "type": "add-shape", "kind": "rect", "style": "solid", "color": "#000000",
                "begin": { "x": x, "y": 10.0 }, "end": { "x": x + 20.0, "y": 30.0 },
            }),
        ))
    });
    let select = |engine: &mut Engine, objects: [&str; 2]| {
        execute(
            engine,
            json!({"type": "select-targets", "targets": {"objects": objects}}),
        )
    };
    let lock = |engine: &mut Engine, id: &str, locked| {
        execute(
            engine,
            json!({"type": "set-objects-locked", "objectIds": [id], "locked": locked}),
        )
    };
    select(&mut engine, [&shape_ids[0], &shape_ids[1]]);
    let inner = created_object_id(&execute(&mut engine, json!({"type": "group-selection"})));
    select(&mut engine, [&inner, &shape_ids[2]]);
    let ancestor = created_object_id(&execute(&mut engine, json!({"type": "group-selection"})));
    let geometry = json!({
        "type": "set-shape-geometry", "objectId": shape_ids[0],
        "begin": { "x": 20.0, "y": 25.0 }, "end": { "x": 60.0, "y": 55.0 },
    });

    for protected in [&shape_ids[0], &ancestor] {
        assert_eq!(lock(&mut engine, protected, true)["changed"], true);
        let revision = engine.revision();
        let before = document_value(&engine);
        assert_eq!(execute(&mut engine, geometry.clone())["changed"], false);
        assert_eq!(engine.revision(), revision);
        assert_eq!(document_value(&engine), before);
        assert_eq!(lock(&mut engine, protected, false)["changed"], true);
    }

    let unlocked = document_value(&engine);
    assert_eq!(execute(&mut engine, geometry)["changed"], true);
    assert_ne!(document_value(&engine), unlocked);
    assert!(engine.undo());
    assert_eq!(document_value(&engine), unlocked);
}

#[test]
fn chromatography_mark_drag_previews_then_commits_once_or_cancels() {
    for (kind, mark_path, initial, spot_y) in [
        ("tlc-plate", "/lanes/0/spots/0/rf", 0.15, 153.6),
        (
            "gel-plate",
            "/gelElectrophoresis/lanes/0/bands/0/value",
            0.5,
            120.0,
        ),
    ] {
        let mut engine = Engine::new();
        let id = created_object_id(&execute(
            &mut engine,
            json!({
                "type": "add-shape",
                "kind": kind,
                "style": "solid",
                "color": "#008000",
                "begin": { "x": 60.0, "y": 60.0 },
                "end": { "x": 180.0, "y": 180.0 }
            }),
        ));
        let before = document_value(&engine);
        let payload = &find_object(&before, &id)["payload"];
        let x = if kind == "tlc-plate" {
            let offset = payload["lanes"][0]["offset"].as_f64().unwrap();
            60.0 + 120.0 * offset
        } else {
            let lanes = payload["gelElectrophoresis"]["lanes"].as_array().unwrap();
            60.0 + 120.0 / (lanes.len() + 1) as f64
        };
        let revision = engine.revision();
        let history = engine.history_json().unwrap();
        let from = chemsema_engine::Point::new(x, spot_y);
        let to = chemsema_engine::Point::new(x + 110.0, 20.0);
        let render = |engine: &Engine| {
            serde_json::to_value(engine.render_targets(
                &BTreeSet::new(),
                &BTreeSet::new(),
                &BTreeSet::from([id.clone()]),
            ))
            .unwrap()
        };
        let committed_render = render(&engine);

        assert_eq!(engine.begin_tlc_spot_drag(from).unwrap().lane_index, 0);
        assert_eq!(engine.update_tlc_spot_drag(to).unwrap().rf, 1.0);
        assert_ne!(render(&engine), committed_render);
        assert_eq!(document_value(&engine), before);
        assert_eq!(engine.history_json().unwrap(), history);
        engine.clear_interaction();
        assert!(engine.finish_tlc_spot_drag(to).is_none());
        assert_eq!(render(&engine), committed_render);
        assert_eq!(engine.revision(), revision);
        assert_eq!(document_value(&engine), before);

        engine.begin_tlc_spot_drag(from).unwrap();
        engine.update_tlc_spot_drag(to).unwrap();
        engine.finish_tlc_spot_drag(from).unwrap();
        assert_eq!(engine.history_json().unwrap(), history);
        assert_eq!(engine.revision(), revision);
        assert_eq!(document_value(&engine), before);

        engine.begin_tlc_spot_drag(from).unwrap();
        let hit = engine.finish_tlc_spot_drag(to).unwrap();
        assert_eq!((hit.lane_index, hit.spot_index, hit.rf), (0, 0, 1.0));
        assert_eq!(engine.revision(), revision + 1);
        let committed = document_value(&engine);
        assert_eq!(
            find_object(&committed, &id)["payload"].pointer(mark_path),
            Some(&json!(1.0))
        );
        assert!(engine.undo());
        assert_eq!(
            find_object(&document_value(&engine), &id)["payload"].pointer(mark_path),
            Some(&json!(initial))
        );
        assert!(engine.redo());
        assert_eq!(document_value(&engine), committed);
    }
}

#[test]
fn chromatography_marks_ignore_locked_or_hidden_plates_and_groups() {
    for (kind, first_mark_y) in [("tlc-plate", 153.6), ("gel-plate", 120.0)] {
        let mut engine = Engine::new();
        let id = created_object_id(&execute(
            &mut engine,
            json!({
                "type": "add-shape", "kind": kind, "style": "solid",
                "color": "#008000",
                "begin": { "x": 60.0, "y": 60.0 },
                "end": { "x": 180.0, "y": 180.0 },
            }),
        ));
        let plate = find_object(&document_value(&engine), &id);
        let offset = if kind == "tlc-plate" {
            plate["payload"]["lanes"][0]["offset"].as_f64().unwrap()
        } else {
            let count = plate["payload"]["gelElectrophoresis"]["lanes"]
                .as_array()
                .unwrap()
                .len();
            1.0 / (count + 1) as f64
        };
        let x = 60.0 + 120.0 * offset;
        let mark = chemsema_engine::Point::new(x, first_mark_y);
        let guide = chemsema_engine::Point::new(x, 85.0);
        let dest = chemsema_engine::Point::new(x, 76.0);
        assert_eq!(engine.tlc_spot_hit_test(mark).unwrap().object_id, id);
        assert_eq!(engine.tlc_lane_guide_hit_test(guide).unwrap().object_id, id);
        let ungrouped = document_value(&engine);

        execute(
            &mut engine,
            json!({"type":"add-text","position":{"x":210.0,"y":220.0},"text":"control"}),
        );
        execute(&mut engine, json!({"type":"select-all"}));
        let group = created_object_id(&execute(&mut engine, json!({"type":"group-selection"})));
        assert_eq!(engine.tlc_spot_hit_test(mark).unwrap().object_id, id);
        let grouped = document_value(&engine);

        for (base, protected_id) in [(&ungrouped, &id), (&grouped, &group)] {
            for (property, value) in [("locked", true), ("visible", false)] {
                let mut fixture = base.clone();
                let protected = fixture["entities"]["scene"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|object| object["id"].as_str() == Some(protected_id.as_str()))
                    .unwrap();
                protected[property] = json!(value);
                let mut engine = Engine::new();
                engine.load_document_json(&fixture.to_string()).unwrap();
                let before = document_value(&engine);
                let revision = engine.revision();
                let history = engine.history_json().unwrap();
                assert!(
                    engine.tlc_spot_hit_test(mark).is_none(),
                    "{kind} {property}"
                );
                assert!(
                    engine.tlc_lane_guide_hit_test(guide).is_none(),
                    "{kind} {property}"
                );
                assert!(
                    engine.begin_tlc_spot_drag(mark).is_none(),
                    "{kind} {property}"
                );
                assert!(engine.finish_tlc_spot_drag(dest).is_none());
                assert_eq!(document_value(&engine), before);
                assert_eq!(engine.revision(), revision);
                assert_eq!(engine.history_json().unwrap(), history);
            }
        }
    }
}

#[test]
fn chromatography_hits_use_only_visible_lanes_and_marks() {
    for (kind, marks_key, value_key) in [
        ("tlc-plate", "spots", "rf"),
        ("gel-plate", "bands", "value"),
    ] {
        let mut engine = Engine::new();
        let id = created_object_id(&execute(
            &mut engine,
            json!({
                "type": "add-shape", "kind": kind, "style": "solid", "color": "#008000",
                "begin": { "x": 60.0, "y": 60.0 }, "end": { "x": 180.0, "y": 180.0 },
            }),
        ));
        let mut fixture = document_value(&engine);
        let shape = fixture["entities"]["scene"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|object| object["id"].as_str() == Some(&id))
            .unwrap();
        let payload = &mut shape["payload"];
        let lanes = if kind == "tlc-plate" {
            payload["lanes"].as_array_mut().unwrap()
        } else {
            payload["gelElectrophoresis"]["lanes"]
                .as_array_mut()
                .unwrap()
        };
        let x = |index: usize| {
            let offset = if kind == "tlc-plate" {
                lanes[index]["offset"].as_f64().unwrap()
            } else {
                (index + 1) as f64 / (lanes.len() + 1) as f64
            };
            60.0 + 120.0 * offset
        };
        let (x0, x1) = (x(0), x(1));
        lanes[0]["visible"] = json!(false);
        lanes[1][marks_key][0]["visible"] = json!(false);
        let mut visible = lanes[1][marks_key][0].clone();
        if kind == "gel-plate" {
            visible["id"] = json!("visible_band");
        }
        visible["visible"] = json!(true);
        visible[value_key] = json!(0.8);
        lanes[1][marks_key].as_array_mut().unwrap().push(visible);
        engine.load_document_json(&fixture.to_string()).unwrap();

        let y = |value: f64| {
            if kind == "tlc-plate" {
                168.0 - 96.0 * value
            } else {
                180.0 - 120.0 * value
            }
        };
        let hidden = y(if kind == "tlc-plate" { 0.15 } else { 0.5 });
        let point = chemsema_engine::Point::new;
        assert!(engine.tlc_spot_hit_test(point(x0, hidden)).is_none());
        assert!(engine.tlc_lane_guide_hit_test(point(x0, 85.0)).is_none());
        assert!(engine.begin_tlc_spot_drag(point(x1, hidden)).is_none());
        let visible = engine.tlc_spot_hit_test(point(x1, y(0.8))).unwrap();
        assert_eq!((visible.lane_index, visible.spot_index), (1, 1));
        let guide = engine.tlc_lane_guide_hit_test(point(x1, 134.0)).unwrap();
        assert_eq!(guide.lane_index, 1);
        assert_eq!(guide.rf, 0.8);
    }
}

#[test]
fn chromatography_properties_apply_atomically_and_persist() {
    for kind in ["tlc-plate", "gel-plate"] {
        let mut engine = Engine::new();
        let id = created_object_id(&execute(
            &mut engine,
            json!({
                "type": "add-shape", "kind": kind, "style": "solid", "color": "#008000",
                "begin": { "x": 60.0, "y": 60.0 }, "end": { "x": 180.0, "y": 180.0 },
            }),
        ));
        let initial = document_value(&engine);
        let shape = find_object(&initial, &id);
        let payload = &shape["payload"];
        let (mut properties, invalid_patch) = if kind == "gel-plate" {
            let mut gel = payload["gelElectrophoresis"].clone();
            let original_lane = gel["lanes"][0].clone();
            gel["showScale"] = json!(true);
            gel["endRange"] = json!(2);
            gel["labelText"] = json!("Migration");
            gel["lanes"] = json!([
                original_lane,
                {"id": "", "labelText": "Sample", "bands": [
                    {"id": "", "value": 1.5, "width": 8, "height": 2},
                    {"id": "", "value": 0.2, "showValue": true, "visible": false},
                ]}
            ]);
            (gel, ("endRange", json!(1.0)))
        } else {
            let properties = json!({
                "showOrigin": false, "showSolventFront": true,
                "showBorders": true, "showSideTicks": false,
                "originFraction": 0.2, "solventFrontFraction": 0.1,
                "lanes": [
                    payload["lanes"][0],
                    {"offset": null, "spots": [
                        {"rf": 0.2, "width": 5, "height": 3, "showRf": true},
                        {"rf": 0.8, "visible": false}
                    ]}
                ],
            });
            (properties, ("originFraction", json!(1.0)))
        };
        let command = |properties: Value| {
            json!({
                "type": "set-chromatography-properties", "objectId": id, "properties": properties,
            })
        };
        let marks = if kind == "gel-plate" { "bands" } else { "spots" };
        properties["lanes"][0][marks][0]["alpha"] = json!(0.4);
        properties["lanes"][0][marks][0]["color"] = json!("#3366cc");
        for (key, value) in [
            ("alpha", json!(-0.1)),
            ("alpha", json!(1.01)),
            ("color", json!("#gg0000")),
        ] {
            let mut invalid_style = properties.clone();
            invalid_style["lanes"][0][marks][0][key] = value;
            let revision = engine.revision();
            assert_eq!(execute(&mut engine, command(invalid_style))["changed"], false, "{kind} {key}");
            assert_eq!(engine.revision(), revision);
            assert_eq!(document_value(&engine), initial);
        }
        let mut invalid = properties.clone();
        invalid[invalid_patch.0] = invalid_patch.1;
        let revision = engine.revision();
        assert_eq!(execute(&mut engine, command(invalid))["changed"], false);
        assert_eq!(engine.revision(), revision);
        assert_eq!(document_value(&engine), initial);

        assert_eq!(execute(&mut engine, command(properties))["changed"], true);
        assert_eq!(engine.revision(), revision + 1);
        let edited = document_value(&engine);
        let shape = find_object(&edited, &id);
        let payload = &shape["payload"];
        let plate = if kind == "gel-plate" { &payload["gelElectrophoresis"] } else { payload };
        assert_eq!(plate["lanes"][0][marks][0]["alpha"], 0.4);
        assert_eq!(plate["lanes"][0][marks][0]["color"], "#3366cc");
        if kind == "gel-plate" {
            let data = &payload["gelElectrophoresis"];
            assert_eq!(data["showScale"], true);
            assert_eq!(data["labelText"], "Migration");
            assert_eq!(data["lanes"][1]["labelText"], "Sample");
            let bands = &data["lanes"][1]["bands"];
            assert_ne!(bands[0]["id"], bands[1]["id"]);
            assert_eq!(bands[0]["width"], 8.0);
            assert_eq!(bands[1]["visible"], false);
            assert_eq!(
                execute(&mut engine, command(data.clone()))["changed"],
                false
            );
        } else {
            assert_eq!(payload["showOrigin"], false);
            let lanes = payload["lanes"].as_array().unwrap();
            let first_offset = lanes[0]["offset"].as_f64().unwrap();
            let second_offset = lanes[1]["offset"].as_f64().unwrap();
            assert!((0.0..1.0).contains(&second_offset));
            assert_ne!(first_offset, second_offset);
            assert_eq!(lanes[1]["spots"][0]["height"], 3);
            assert_eq!(lanes[1]["spots"][1]["rf"], 0.8);
        }
        assert_eq!(
            execute(&mut engine, json!({"type": "undo"}))["changed"],
            true
        );
        assert_eq!(document_value(&engine), initial);
        assert_eq!(
            execute(&mut engine, json!({"type": "redo"}))["changed"],
            true
        );
        assert_eq!(document_value(&engine), edited);
        let mut reopened = Engine::new();
        reopened.load_document_json(&edited.to_string()).unwrap();
        assert_eq!(document_value(&reopened), edited);
    }
}

#[test]
fn editor_commands_create_native_tlc_and_gel_plate_models() {
    let mut engine = Engine::new();
    let tlc = execute(
        &mut engine,
        json!({
            "type": "add-shape",
            "kind": "tlc-plate",
            "style": "solid",
            "color": "#008000",
            "begin": { "x": 10.0, "y": 20.0 },
            "end": { "x": 90.0, "y": 140.0 }
        }),
    );
    let tlc_id = created_object_id(&tlc);
    let gel = execute(
        &mut engine,
        json!({
            "type": "add-shape",
            "kind": "gel-plate",
            "style": "solid",
            "color": "#ff0000",
            "begin": { "x": 110.0, "y": 20.0 },
            "end": { "x": 190.0, "y": 140.0 }
        }),
    );
    let gel_id = created_object_id(&gel);
    let document = document_value(&engine);

    let tlc = find_object(&document, &tlc_id);
    assert_eq!(tlc["payload"]["kind"], "tlcPlate");
    assert_eq!(tlc["payload"]["originFraction"], 0.1);
    assert_eq!(tlc["payload"]["solventFrontFraction"], 0.1);
    assert_eq!(tlc["payload"]["showOrigin"], true);
    assert_eq!(tlc["payload"]["showSolventFront"], true);
    assert_eq!(tlc["payload"]["showBorders"], true);
    assert_eq!(tlc["payload"]["showSideTicks"], true);
    let tlc_lanes = tlc["payload"]["lanes"].as_array().expect("TLC lanes");
    assert!((3..=12).contains(&tlc_lanes.len()));
    assert!(tlc_lanes.iter().all(|lane| lane["spots"]
        .as_array()
        .is_some_and(|spots| { spots.len() == 1 && spots[0]["rf"] == 0.15 })));

    let gel = find_object(&document, &gel_id);
    assert_eq!(gel["payload"]["kind"], "gelPlate");
    let gel_data = &gel["payload"]["gelElectrophoresis"];
    let gel_lanes = gel_data["lanes"].as_array().expect("gel lanes");
    assert_eq!(gel_data["color"], "#ff0000");
    assert!((3..=12).contains(&gel_lanes.len()));
    assert!(gel_lanes
        .iter()
        .all(|lane| lane["bands"].as_array().is_some_and(|bands| {
            bands.len() == 1
                && bands[0]["value"] == 0.5
                && bands[0]["color"] == "#ff0000"
                && bands[0]["visible"] == true
        })));

    assert!(engine.select_all());
    assert!(engine.apply_color_to_selection("#0000ff"));
    let recolored = document_value(&engine);
    let tlc = find_object(&recolored, &tlc_id);
    assert!(tlc["payload"]["lanes"]
        .as_array()
        .expect("recolored TLC lanes")
        .iter()
        .all(|lane| {
            lane["spots"]
                .as_array()
                .is_some_and(|spots| spots.iter().all(|spot| spot["color"] == "#0000ff"))
        }));
    let gel = find_object(&recolored, &gel_id);
    assert_eq!(gel["payload"]["gelElectrophoresis"]["color"], "#0000ff");
    assert!(gel["payload"]["gelElectrophoresis"]["lanes"]
        .as_array()
        .expect("recolored gel lanes")
        .iter()
        .all(|lane| lane["bands"]
            .as_array()
            .is_some_and(|bands| { bands.iter().all(|band| band["color"] == "#0000ff") })));
    assert!(
        engine.undo(),
        "batch chromatography color should be one history step"
    );
    let undone = document_value(&engine);
    let tlc = find_object(&undone, &tlc_id);
    assert!(tlc["payload"]["lanes"]
        .as_array()
        .expect("undone TLC lanes")
        .iter()
        .all(|lane| {
            lane["spots"]
                .as_array()
                .is_some_and(|spots| spots.iter().all(|spot| spot.get("color").is_none()))
        }));
    let gel = find_object(&undone, &gel_id);
    assert!(gel["payload"]["gelElectrophoresis"]["lanes"]
        .as_array()
        .expect("undone gel lanes")
        .iter()
        .all(|lane| lane["bands"]
            .as_array()
            .is_some_and(|bands| { bands.iter().all(|band| band["color"] == "#ff0000") })));
    assert!(engine.redo());
    let redone = document_value(&engine);
    assert!(
        find_object(&redone, &gel_id)["payload"]["gelElectrophoresis"]["lanes"]
            .as_array()
            .expect("redone gel lanes")
            .iter()
            .all(|lane| lane["bands"]
                .as_array()
                .is_some_and(|bands| { bands.iter().all(|band| band["color"] == "#0000ff") }))
    );
}

#[test]
fn delete_targets_removes_object_by_id() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "temporary"
        }),
    );
    let object_id = created_object_id(&add);

    let delete = execute(
        &mut engine,
        json!({
            "type": "delete-targets",
            "targets": { "objects": [object_id] }
        }),
    );

    assert_eq!(delete["changed"], true);
    assert_eq!(delete["command"]["type"], "delete-targets");
    assert_eq!(delete["deleted"]["objects"][0], object_id);
}

#[test]
fn export_document_command_returns_requested_format_payloads() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );

    let json_export = execute(
        &mut engine,
        json!({
            "type": "export-document",
            "format": "json"
        }),
    );

    assert_eq!(json_export["changed"], false);
    assert_eq!(json_export["command"]["type"], "export-document");
    assert_eq!(json_export["output"]["format"], "json");
    let exported_document: Value =
        serde_json::from_str(json_export["output"]["content"].as_str().unwrap()).unwrap();
    assert_eq!(document_bond_count(&exported_document), 1);

    let svg_export = execute(
        &mut engine,
        json!({
            "type": "export-document",
            "format": "svg"
        }),
    );
    assert_eq!(svg_export["output"]["format"], "svg");
    assert!(svg_export["output"]["content"]
        .as_str()
        .unwrap()
        .contains("<svg"));
}

#[test]
fn load_document_command_imports_cdxml_and_resets_session_history() {
    let mut source = Engine::new();
    execute(
        &mut source,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let cdxml = source.document_cdxml();

    let mut engine = Engine::new();
    let loaded = execute(
        &mut engine,
        json!({
            "type": "load-document",
            "format": "cdxml",
            "content": cdxml
        }),
    );

    assert_eq!(loaded["changed"], true);
    assert_eq!(loaded["revision"], 0);
    assert_eq!(loaded["canUndo"], false);
    assert_eq!(loaded["command"]["type"], "load-document");
    assert!(loaded["command"].get("content").is_none());
    assert_eq!(loaded["output"]["format"], "cdxml");
    let document = document_value(&engine);
    assert_eq!(document_bond_count(&document), 1);
}

#[test]
fn atom_properties_command_round_trips_through_ccjs_cdxml_and_cdx() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let node_id = created_node_id(&add, 0);
    execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "nodes": [node_id] }
        }),
    );
    for (property, value) in [
        ("isotope", "13"),
        ("isotopic-abundance", "enriched"),
        ("radical", "doublet"),
        ("atom-number", "42"),
        ("stereo", "R"),
        ("element-list", "NOT 7 8"),
        ("generic-list", "R X"),
        ("free-sites", "2"),
        ("show-atom-query", "true"),
        ("ring-bond-count", "simple-ring"),
        ("unsaturated-bonds", "must-be-present"),
        ("substituents-exactly", "3"),
        ("translation", "narrow"),
        ("abnormal-valence", "true"),
        ("reaction-change", "true"),
        ("reaction-stereo", "inversion"),
        ("show-terminal-carbon-label", "true"),
        ("show-non-terminal-carbon-label", "false"),
    ] {
        let result = execute(
            &mut engine,
            json!({
                "type": "set-atom-property-for-selection",
                "property": property,
                "value": value
            }),
        );
        assert_eq!(result["changed"], true, "{property}");
    }

    let document = document_value(&engine);
    let node = find_node(&document, &node_id);
    assert_eq!(node["atomProperties"]["isotopeMass"], 13);
    assert_eq!(node["atomProperties"]["isotopicAbundance"], "enriched");
    assert_eq!(node["atomProperties"]["radical"], "doublet");
    assert_eq!(node["atomProperties"]["atomNumber"], "42");
    assert_eq!(node["atomProperties"]["showAtomNumber"], true);
    assert_eq!(node["atomProperties"]["cipStereo"], "R");
    assert_eq!(node["atomProperties"]["showAtomStereo"], true);
    assert_eq!(node["atomProperties"]["elementList"], json!([7, 8]));
    assert_eq!(node["atomProperties"]["elementListExcluded"], true);
    assert_eq!(node["atomProperties"]["genericList"], json!(["R", "X"]));
    assert_eq!(node["atomProperties"]["freeSites"], 2);
    assert_eq!(node["atomProperties"]["showAtomQuery"], true);
    assert_eq!(node["atomProperties"]["ringBondCount"], "simple-ring");
    assert_eq!(
        node["atomProperties"]["unsaturatedBonds"],
        "must-be-present"
    );
    assert_eq!(node["atomProperties"]["substituentsExactly"], 3);
    assert_eq!(node["atomProperties"]["translation"], "narrow");
    assert_eq!(node["atomProperties"]["abnormalValence"], true);
    assert_eq!(node["atomProperties"]["reactionChange"], true);
    assert_eq!(node["atomProperties"]["reactionStereo"], "inversion");
    let rendered_text = engine
        .render_list()
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Text { text, runs, .. } => {
                if text.is_empty() {
                    Some(runs.iter().map(|run| run.text.as_str()).collect::<String>())
                } else {
                    Some(text.clone())
                }
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    for expected in ["13", "•", "42", "(R)", "X3SRCTLI"] {
        assert!(
            rendered_text.iter().any(|text| text == expected),
            "missing rendered atom decoration {expected}: {rendered_text:?}"
        );
    }

    let cdxml = engine.document_cdxml();
    for attribute in [
        "Isotope=\"13\"",
        "IsotopicAbundance=\"Enriched\"",
        "Radical=\"Doublet\"",
        "AtomNumber=\"42\"",
        "ShowAtomNumber=\"yes\"",
        "ShowAtomStereo=\"yes\"",
        "AS=\"R\"",
        "ElementList=\"NOT 7 8\"",
        "NodeType=\"ElementList\"",
        "GenericList=\"R X\"",
        "FreeSites=\"2\"",
        "ShowAtomQuery=\"yes\"",
        "RingBondCount=\"SimpleRing\"",
        "UnsaturatedBonds=\"MustBePresent\"",
        "SubstituentsExactly=\"3\"",
        "Translation=\"Narrow\"",
        "AbnormalValence=\"yes\"",
        "RxnChange=\"yes\"",
        "RxnStereo=\"Inversion\"",
        "ShowTerminalCarbonLabels=\"yes\"",
        "ShowNonTerminalCarbonLabels=\"no\"",
    ] {
        assert!(cdxml.contains(attribute), "missing {attribute}\n{cdxml}");
    }

    let cdx = engine.document_cdx().expect("CDX export");
    let reopened = chemsema_engine::parse_cdx_document(&cdx, None).expect("CDX import");
    let reopened_json = serde_json::to_value(reopened).expect("document JSON");
    let reopened_node = reopened_json["resources"]
        .as_object()
        .expect("resources")
        .values()
        .find_map(|resource| resource["data"]["nodes"].as_array())
        .and_then(|nodes| nodes.first())
        .cloned()
        .expect("reopened node");
    assert_eq!(reopened_node["atomProperties"]["isotopeMass"], 13);
    assert_eq!(
        reopened_node["atomProperties"]["isotopicAbundance"],
        "enriched"
    );
    assert_eq!(reopened_node["atomProperties"]["radical"], "doublet");
    assert_eq!(reopened_node["atomProperties"]["atomNumber"], "42");
    assert_eq!(reopened_node["atomProperties"]["cipStereo"], "R");
    assert_eq!(
        reopened_node["atomProperties"]["elementList"],
        json!([7, 8])
    );
    assert_eq!(
        reopened_node["atomProperties"]["genericList"],
        json!(["R", "X"])
    );
    assert_eq!(
        reopened_node["atomProperties"]["ringBondCount"],
        "simple-ring"
    );
    assert_eq!(
        reopened_node["atomProperties"]["unsaturatedBonds"],
        "must-be-present"
    );
    assert_eq!(reopened_node["atomProperties"]["translation"], "narrow");
    assert_eq!(reopened_node["atomProperties"]["abnormalValence"], true);
    assert_eq!(reopened_node["atomProperties"]["reactionChange"], true);
    assert_eq!(
        reopened_node["atomProperties"]["reactionStereo"],
        "inversion"
    );
}

#[test]
fn atom_query_value_menus_report_selected_values_and_kill_hard_coded_false_mutants() {
    fn checked_values(menu: &Value, submenu_label: &str) -> Vec<String> {
        menu.as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("label").and_then(Value::as_str) == Some("Atom Query"))
            })
            .and_then(|item| item.get("submenu"))
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("label").and_then(Value::as_str) == Some(submenu_label))
            })
            .and_then(|item| item.get("submenu"))
            .and_then(Value::as_array)
            .expect("Atom Query enum submenu")
            .iter()
            .filter(|item| item.get("checked").and_then(Value::as_bool) == Some(true))
            .filter_map(|item| {
                item.get("value")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect()
    }

    fn atom_menu(engine: &Engine) -> Value {
        serde_json::from_str(&engine.context_menu_json(r#"{"kind":"atom"}"#, false))
            .expect("atom context menu JSON")
    }

    fn checked_atom_query_values(menu: &Value, command: &str) -> Vec<String> {
        menu.as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("label").and_then(Value::as_str) == Some("Atom Query"))
            })
            .and_then(|item| item.get("submenu"))
            .and_then(Value::as_array)
            .expect("Atom Query submenu")
            .iter()
            .filter(|item| item.get("command").and_then(Value::as_str) == Some("atom-property"))
            .filter(|item| item.get("checked").and_then(Value::as_bool) == Some(true))
            .filter_map(|item| item.get("value").and_then(Value::as_str))
            .filter(|value| value.starts_with(command))
            .map(str::to_string)
            .collect()
    }

    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let first = created_node_id(&add, 0);
    execute(
        &mut engine,
        json!({ "type": "select-targets", "targets": { "nodes": [first] } }),
    );

    let defaults = atom_menu(&engine);
    assert_eq!(
        checked_values(&defaults, "Ring Bond Count"),
        ["ring-bond-count:unspecified"]
    );
    assert_eq!(
        checked_values(&defaults, "Unsaturated Bonds"),
        ["unsaturated-bonds:unspecified"]
    );
    assert_eq!(
        checked_values(&defaults, "Translation"),
        ["translation:equal"]
    );
    assert_eq!(
        checked_atom_query_values(&defaults, "abnormal-valence:"),
        ["abnormal-valence:false"]
    );
    assert_eq!(
        checked_atom_query_values(&defaults, "show-terminal-carbon-label:"),
        ["show-terminal-carbon-label:false"]
    );
    assert_eq!(
        checked_atom_query_values(&defaults, "show-non-terminal-carbon-label:"),
        ["show-non-terminal-carbon-label:false"]
    );

    for (property, value) in [
        ("ring-bond-count", "simple-ring"),
        ("unsaturated-bonds", "must-be-present"),
        ("translation", "narrow"),
        ("abnormal-valence", "true"),
        ("show-terminal-carbon-label", "true"),
        ("show-non-terminal-carbon-label", "true"),
    ] {
        assert_eq!(
            execute(
                &mut engine,
                json!({
                    "type": "set-atom-property-for-selection",
                    "property": property,
                    "value": value
                }),
            )["changed"],
            true,
            "{property} should change"
        );
    }
    let updated = atom_menu(&engine);
    assert_eq!(
        checked_values(&updated, "Ring Bond Count"),
        ["ring-bond-count:simple-ring"]
    );
    assert_eq!(
        checked_values(&updated, "Unsaturated Bonds"),
        ["unsaturated-bonds:must-be-present"]
    );
    assert_eq!(
        checked_values(&updated, "Translation"),
        ["translation:narrow"]
    );
    assert_eq!(
        checked_atom_query_values(&updated, "abnormal-valence:"),
        ["abnormal-valence:true"]
    );
    assert_eq!(
        checked_atom_query_values(&updated, "show-terminal-carbon-label:"),
        ["show-terminal-carbon-label:true"]
    );
    assert_eq!(
        checked_atom_query_values(&updated, "show-non-terminal-carbon-label:"),
        ["show-non-terminal-carbon-label:true"]
    );
}

#[test]
fn generated_carbon_display_labels_follow_shared_attachment_direction_layout() {
    let mut engine = Engine::new();
    let first_bond = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let shared_node_id = created_node_id(&first_bond, 1);
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": {
                "nodeId": shared_node_id,
                "x": 148.0,
                "y": 100.0
            },
            "end": { "x": 196.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );

    let document = document_value(&engine);
    let mut nodes: Vec<_> = document["resources"]
        .as_object()
        .expect("resources")
        .values()
        .flat_map(|resource| {
            resource["data"]["nodes"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned()
        })
        .collect();
    nodes.sort_by(|left, right| {
        left["position"][0]
            .as_f64()
            .unwrap()
            .total_cmp(&right["position"][0].as_f64().unwrap())
    });
    let node_ids: Vec<_> = nodes
        .iter()
        .map(|node| node["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(node_ids.len(), 3);
    execute(
        &mut engine,
        json!({ "type": "select-targets", "targets": { "nodes": node_ids } }),
    );
    for property in [
        "show-terminal-carbon-label",
        "show-non-terminal-carbon-label",
    ] {
        assert_eq!(
            execute(
                &mut engine,
                json!({
                    "type": "set-atom-property-for-selection",
                    "property": property,
                    "value": "true"
                }),
            )["changed"],
            true
        );
    }

    let document = document_value(&engine);
    let labels: Vec<_> = node_ids
        .iter()
        .map(|node_id| find_node(&document, node_id)["label"].clone())
        .collect();
    assert_eq!(labels[0]["sourceText"], "CH3");
    assert_eq!(labels[0]["text"], "H3C");
    assert_eq!(labels[0]["attachment"], "node");
    assert_eq!(labels[0]["layout"], "attached-group");

    assert_eq!(labels[1]["sourceText"], "CH2");
    assert_eq!(labels[1]["text"], "H2\nC");
    assert_eq!(labels[1]["lines"], json!(["H2", "C"]));
    assert_eq!(labels[1]["layout"], "attached-group-above");

    assert_eq!(labels[2]["sourceText"], "CH3");
    assert_eq!(labels[2]["text"], "CH3");
    assert_eq!(labels[2]["attachment"], "node");
}

#[test]
fn bond_query_reaction_command_round_trips_through_ccjs_cdxml_and_cdx() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let bond_id = created_bond_id(&add);
    execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "bonds": [bond_id] }
        }),
    );
    for (property, value) in [
        ("query-orders", "single-double"),
        ("topology", "ring"),
        ("reaction-participation", "make-and-change"),
        ("absolute-stereo", "e"),
        ("show-query", "true"),
        ("show-reaction", "true"),
        ("show-stereo", "true"),
    ] {
        let result = execute(
            &mut engine,
            json!({
                "type": "set-bond-property-for-selection",
                "property": property,
                "value": value
            }),
        );
        assert_eq!(result["changed"], true, "{property}");
    }

    let bond = find_bond(&document_value(&engine), &bond_id);
    assert_eq!(
        bond["properties"]["queryOrders"],
        json!(["single", "double"])
    );
    assert_eq!(bond["properties"]["topology"], "ring");
    assert_eq!(
        bond["properties"]["reactionParticipation"],
        "make-and-change"
    );
    assert_eq!(bond["properties"]["absoluteStereo"], "e");
    assert_eq!(bond["properties"]["showQuery"], true);
    assert_eq!(bond["properties"]["showReaction"], true);
    assert_eq!(bond["properties"]["showStereo"], true);

    let rendered_text = engine
        .render_list()
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Text { text, runs, .. } => Some(if text.is_empty() {
                runs.iter().map(|run| run.text.as_str()).collect()
            } else {
                text.clone()
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        rendered_text.iter().any(|text| text == "RngRxnS/D"),
        "{rendered_text:?}"
    );
    assert!(
        rendered_text.iter().any(|text| text == "(E)"),
        "{rendered_text:?}"
    );

    let cdxml = engine.document_cdxml();
    for attribute in [
        "Order=\"1 2\"",
        "Topology=\"Ring\"",
        "RxnParticipation=\"MakeAndChange\"",
        "BS=\"E\"",
        "ShowBondQuery=\"yes\"",
        "ShowBondRxn=\"yes\"",
        "ShowBondStereo=\"yes\"",
    ] {
        assert!(cdxml.contains(attribute), "missing {attribute}\n{cdxml}");
    }

    let cdx = engine.document_cdx().expect("CDX export");
    let reopened = chemsema_engine::parse_cdx_document(&cdx, None).expect("CDX import");
    let reopened = serde_json::to_value(reopened).expect("CCJS");
    let reopened_bond = reopened["resources"]
        .as_object()
        .expect("resources")
        .values()
        .find_map(|resource| resource["data"]["bonds"].as_array())
        .and_then(|bonds| bonds.first())
        .expect("reopened bond");
    assert_eq!(
        reopened_bond["properties"]["queryOrders"],
        json!(["single", "double"])
    );
    assert_eq!(reopened_bond["properties"]["topology"], "ring");
    assert_eq!(
        reopened_bond["properties"]["reactionParticipation"],
        "make-and-change"
    );
    assert_eq!(reopened_bond["properties"]["absoluteStereo"], "e");
    assert_eq!(reopened_bond["properties"]["showQuery"], true);
    assert_eq!(reopened_bond["properties"]["showReaction"], true);
    assert_eq!(reopened_bond["properties"]["showStereo"], true);
}

#[test]
fn bond_derived_annotation_identity_survives_set_undo_and_redo() {
    let mut engine = Engine::new();
    let add = execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let bond_id = created_bond_id(&add);
    execute(
        &mut engine,
        json!({
            "type": "select-targets",
            "targets": { "bonds": [bond_id] }
        }),
    );
    let changed = execute(
        &mut engine,
        json!({
            "type": "set-bond-property-for-selection",
            "property": "reaction-participation",
            "value": "make-and-change"
        }),
    );
    assert_eq!(changed["changed"], true);

    let target_bonds = BTreeSet::from([bond_id.clone()]);
    let rendered = engine.render_targets(&BTreeSet::new(), &target_bonds, &BTreeSet::new());
    let reaction_annotation = rendered.iter().find(|primitive| match primitive {
        RenderPrimitive::Text { text, runs, .. } => {
            text == "Rxn" || runs.iter().map(|run| run.text.as_str()).collect::<String>() == "Rxn"
        }
        _ => false,
    });
    assert!(
        matches!(
            reaction_annotation,
            Some(RenderPrimitive::Text {
                bond_id: Some(annotation_bond_id),
                ..
            }) if annotation_bond_id == &bond_id
        ),
        "derived bond text must carry its owning bond id so incremental DOM replacement can remove it: {rendered:?}"
    );

    let undo = execute(&mut engine, json!({ "type": "undo" }));
    assert_eq!(undo["changed"], true);
    let rendered_after_undo =
        engine.render_targets(&BTreeSet::new(), &target_bonds, &BTreeSet::new());
    assert!(
        !rendered_after_undo.iter().any(|primitive| match primitive {
            RenderPrimitive::Text { text, runs, .. } => {
                text == "Rxn"
                    || runs.iter().map(|run| run.text.as_str()).collect::<String>() == "Rxn"
            }
            _ => false,
        }),
        "undo must remove the derived annotation from the affected target render: {rendered_after_undo:?}"
    );

    let redo = execute(&mut engine, json!({ "type": "redo" }));
    assert_eq!(redo["changed"], true);
    let rendered_after_redo =
        engine.render_targets(&BTreeSet::new(), &target_bonds, &BTreeSet::new());
    assert!(
        rendered_after_redo.iter().any(|primitive| matches!(
            primitive,
            RenderPrimitive::Text {
                bond_id: Some(annotation_bond_id),
                text,
                runs,
                ..
            } if annotation_bond_id == &bond_id
                && (text == "Rxn"
                    || runs.iter().map(|run| run.text.as_str()).collect::<String>() == "Rxn")
        )),
        "redo must restore a target-addressable derived annotation: {rendered_after_redo:?}"
    );
}

#[test]
fn convert_document_command_returns_output_without_replacing_current_document() {
    let mut source = Engine::new();
    execute(
        &mut source,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    let cdxml = source.document_cdxml();

    let mut engine = Engine::new();
    let converted = execute(
        &mut engine,
        json!({
            "type": "convert-document",
            "from": "cdxml",
            "to": "json",
            "content": cdxml
        }),
    );

    assert_eq!(converted["changed"], false);
    assert_eq!(converted["command"]["type"], "convert-document");
    assert!(converted["command"].get("content").is_none());
    assert_eq!(converted["output"]["format"], "json");
    let converted_document: Value =
        serde_json::from_str(converted["output"]["content"].as_str().unwrap()).unwrap();
    assert_eq!(document_bond_count(&converted_document), 1);
    let current_document = document_value(&engine);
    assert_eq!(document_bond_count(&current_document), 0);
}

#[test]
fn inspect_document_command_returns_agent_friendly_summary() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );
    execute(
        &mut engine,
        json!({
            "type": "add-text",
            "position": { "x": 120.0, "y": 80.0 },
            "text": "agent note"
        }),
    );

    let inspected = execute(
        &mut engine,
        json!({
            "type": "inspect-document",
            "include": ["summary", "objects", "molecules", "styles"]
        }),
    );

    assert_eq!(inspected["changed"], false);
    assert_eq!(inspected["command"]["type"], "inspect-document");
    assert_eq!(inspected["output"]["summary"]["counts"]["bonds"], 1);
    assert_eq!(
        inspected["output"]["summary"]["counts"]["objectTypes"]["text"],
        1
    );
    assert_eq!(inspected["output"]["molecules"][0]["nodeCount"], 2);
    assert!(inspected["output"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|object| object["type"] == "text"));
    assert!(!inspected["output"]["styles"].as_array().unwrap().is_empty());
}

#[test]
fn apply_document_style_command_is_available_to_agents() {
    let mut engine = Engine::new();

    let result = execute(
        &mut engine,
        json!({
            "type": "apply-document-style",
            "preset": "acs-document-1996"
        }),
    );

    assert_eq!(result["changed"], true);
    assert_eq!(result["command"]["type"], "apply-document-style");
    let inspected = execute(
        &mut engine,
        json!({
            "type": "inspect-document",
            "include": ["summary"]
        }),
    );
    assert_eq!(
        inspected["output"]["summary"]["documentStylePreset"],
        "acs-document-1996"
    );
}

#[test]
fn style_undo_and_redo_restore_the_next_stroke() {
    let mut engine = Engine::new();
    engine.set_document_style_preset("default");
    let standard = engine.object_settings();
    assert!(engine.set_document_style_preset("acs-document-1996"));
    let acs = engine.object_settings();
    assert_ne!(standard, acs);
    assert!(engine.undo());
    assert_eq!(engine.document_style_preset(), "default");
    assert_eq!(engine.object_settings(), standard);
    assert!(engine.redo());
    assert_eq!(engine.document_style_preset(), "acs-document-1996");
    assert_eq!(engine.object_settings(), acs);
    assert!(engine.set_document_style_preset("default"));
    assert!(engine.undo());
    assert_eq!(engine.object_settings(), acs);
}

#[test]
fn document_json_persists_document_style_defaults_for_later_edits() {
    let mut engine = Engine::new();
    engine.set_document_style_preset("acs-document-1996");

    let saved = engine.document_json().expect("document json");
    let saved_value: serde_json::Value =
        serde_json::from_str(&saved).expect("document should be valid json");
    assert_eq!(saved_value["style"]["preset"], "acs-document-1996");
    assert_eq!(saved_value["style"]["defaults"]["lineWidth"], 0.6);
    assert_eq!(saved_value["style"]["defaults"]["wedgeWidth"], 3.0);

    let mut loaded = Engine::new();
    loaded
        .load_document_json(&saved)
        .expect("styled document should load");
    assert_eq!(loaded.document_style_preset(), "acs-document-1996");

    execute(
        &mut loaded,
        json!({
            "type": "add-bond",
            "begin": { "x": 40.0, "y": 40.0 },
            "end": { "x": 54.4, "y": 40.0 },
            "order": 1,
            "variant": "single"
        }),
    );

    let entry = loaded
        .state()
        .document
        .editable_fragment()
        .expect("fragment should exist");
    let bond = entry.fragment.bonds.last().expect("bond should be added");
    assert_eq!(bond.stroke_width, 0.6);
    assert_eq!(bond.bold_width, Some(2.0));
    assert_eq!(bond.wedge_width, Some(3.0));
    assert_eq!(bond.hash_spacing, Some(2.5));
}

#[test]
fn undo_and_redo_are_revisioned_commands() {
    let mut engine = Engine::new();
    execute(
        &mut engine,
        json!({
            "type": "add-bond",
            "begin": { "x": 100.0, "y": 100.0 },
            "end": { "x": 148.0, "y": 100.0 },
            "order": 1,
            "variant": "single"
        }),
    );

    let undo = execute(&mut engine, json!({ "type": "undo" }));
    assert_eq!(undo["changed"], true);
    assert_eq!(undo["revision"], 2);
    assert_eq!(undo["command"]["type"], "undo");
    assert_eq!(undo["deleted"]["bonds"].as_array().unwrap().len(), 1);
    assert_eq!(undo["canRedo"], true);

    let redo = execute(&mut engine, json!({ "type": "redo" }));
    assert_eq!(redo["changed"], true);
    assert_eq!(redo["revision"], 3);
    assert_eq!(redo["command"]["type"], "redo");
    assert_eq!(redo["created"]["bonds"].as_array().unwrap().len(), 1);
}

#[test]
fn interaction_only_commands_require_active_context() {
    let mut engine = Engine::new();
    let error = engine
        .execute_command_json(r#"{ "type": "move-selection" }"#)
        .expect_err("move-selection needs drag state");
    assert!(error.contains("active interaction context"));
}

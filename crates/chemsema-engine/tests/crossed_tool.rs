use chemsema_engine::Engine;
use serde_json::{json, Value};

fn cmd(e: &mut Engine, c: Value) -> Value {
    serde_json::from_str(&e.execute_command_json(&c.to_string()).unwrap()).unwrap()
}
fn copy(e: &mut Engine) -> String {
    e.select_all();
    cmd(
        e,
        json!({"type":"chemical-analysis","format":"smiles","targets":{}}),
    )["output"]["value"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn change(e: &mut Engine, b: &str, variant: &str) -> bool {
    cmd(
        e,
        json!({"type":"cycle-bond-style","bondId":b,"variant":variant}),
    )["changed"]
        == true
}
#[test]
fn crossed_double_tool_sets_clears_and_undoes_imported_geometry() {
    let xml = r#"<CDXML><page id="1"><fragment id="2">
    <n id="3" p="0 0"/><n id="4" p="26 15"/>
    <n id="5" p="52 0"/><n id="6" p="78 15" Element="9"/>
    <b id="7" B="3" E="4" BS="N"/>
    <b id="8" B="4" E="5" Order="2" BS="E"/>
    <b id="9" B="5" E="6" BS="N"/>
    </fragment></page></CDXML>"#;
    let mut e = Engine::new();
    e.load_cdxml_document(xml).unwrap();
    let known = copy(&mut e);
    assert!(known.contains('/'));
    assert!(change(&mut e, "8", "crossed-double"));
    assert!(!change(&mut e, "8", "crossed-double"));
    assert_eq!(copy(&mut e), "CC=CF");
    assert!(e.document_cdxml().contains("Wavy"));
    assert!(e.undo());
    assert_eq!(copy(&mut e), known);
    assert!(e.redo());
    assert_eq!(copy(&mut e), "CC=CF");
    assert!(change(&mut e, "8", "double"));
    assert!(!e.document_cdxml().contains("Wavy"));
    assert_eq!(copy(&mut e), known);
}
#[test]
fn adjacent_alkene_keeps_its_configuration_after_crossing() {
    let mut e = Engine::new();
    cmd(
        &mut e,
        json!({"type":"paste-smiles","smiles":"C/C=C/C=C/F","x":100,"y":100}),
    );
    let before = copy(&mut e);
    let doc: Value = serde_json::from_str(&e.document_json().unwrap()).unwrap();
    fn first_double(v: &Value) -> Option<&str> {
        if v["order"] == 2 && v.get("begin").is_some() {
            return v["id"].as_str();
        }
        match v {
            Value::Object(o) => o.values().find_map(first_double),
            Value::Array(a) => a.iter().find_map(first_double),
            _ => None,
        }
    }
    let b = first_double(&doc).unwrap();
    assert!(change(&mut e, b, "crossed-double"));
    let after = copy(&mut e);
    assert_eq!(after, "CC=C/C=C/F");
    assert!(e.undo());
    assert_eq!(copy(&mut e), before);
    assert!(e.redo());
    assert!(change(&mut e, b, "double"));
    assert_eq!(copy(&mut e), before);
}

#[test]
fn imported_crossed_bond_stays_plain_after_save_and_reopen() {
    let xml = r#"<CDXML><page id="1"><fragment id="2">
    <n id="3" p="0 0"/><n id="4" p="26 15"/>
    <n id="5" p="52 0"/><n id="6" p="78 15" Element="9"/>
    <b id="7" B="3" E="4" BS="N"/>
    <b id="8" B="4" E="5" Order="2" Display="Wavy" BS="N"/>
    <b id="9" B="5" E="6" BS="N"/>
    </fragment></page></CDXML>"#;
    let mut e = Engine::new();
    e.load_cdxml_document(xml).unwrap();
    assert_eq!(copy(&mut e), "CC=CF");
    assert!(change(&mut e, "8", "double"));
    let known = copy(&mut e);
    assert!(known.contains('/'));
    for binary in [false, true] {
        let mut other = Engine::new();
        if binary {
            other.load_cdx_document(&e.document_cdx().unwrap()).unwrap();
        } else {
            other.load_cdxml_document(&e.document_cdxml()).unwrap();
        }
        assert_eq!(copy(&mut other), known);
        assert!(!other.document_cdxml().contains("Wavy"));
    }
    assert!(e.undo());
    assert!(e.document_cdxml().contains("Wavy"));
    assert!(e.redo());
    assert!(!e.document_cdxml().contains("Wavy"));
}

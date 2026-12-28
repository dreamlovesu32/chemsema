#![cfg(not(target_arch = "wasm32"))]

use chemsema_engine::Engine;
use serde_json::{json, Value};

fn analyze(e: &mut Engine) -> String {
    e.select_all();
    let raw = e
        .execute_command_json(r#"{"type":"chemical-analysis","format":"inchi","targets":{}}"#)
        .unwrap();
    serde_json::from_str::<Value>(&raw).unwrap()["output"]["value"]
        .as_str()
        .unwrap()
        .into()
}

#[test]
fn inchi_does_not_flip_the_adjacent_double_bond() {
    let mut e = Engine::new();
    e.execute_command_json(
        &json!({"type":"paste-smiles","x":80,"y":80,"smiles":r"Cl/C=C\C=C\F"}).to_string(),
    )
    .unwrap();
    let expected = "InChI=1S/C4H4ClF/c5-3-1-2-4-6/h1-4H/b3-1-,4-2+";
    assert_eq!(analyze(&mut e), expected);
    let mut other = Engine::new();
    other.load_cdxml_document(&e.document_cdxml()).unwrap();
    assert_eq!(analyze(&mut other), expected);
}

#[test]
fn inchi_preserves_a_crossed_bond_between_two_defined_bonds() {
    let xml = r#"<CDXML><page id="1"><fragment id="2">
    <n id="3" p="0 0"/><n id="4" p="26 15"/>
    <n id="5" p="52 0"/><n id="6" p="78 15"/>
    <n id="7" p="104 0"/><n id="8" p="130 15"/>
    <n id="9" p="156 0"/><n id="10" p="182 15" Element="9"/>
    <b id="11" B="3" E="4"/><b id="12" B="4" E="5" Order="2" BS="E"/>
    <b id="13" B="5" E="6"/><b id="14" B="6" E="7" Order="2" BS="N" Display="Wavy"/>
    <b id="15" B="7" E="8"/><b id="16" B="8" E="9" Order="2" BS="E"/>
    <b id="17" B="9" E="10"/>
    </fragment></page></CDXML>"#;
    let mut e = Engine::new();
    e.load_cdxml_document(xml).unwrap();
    let expected = "InChI=1S/C7H9F/c1-2-3-4-5-6-7-8/h2-7H,1H3/b3-2+,5-4?,7-6+";
    assert_eq!(analyze(&mut e), expected);
    let mut other = Engine::new();
    other.load_sdf_document(&e.document_sdf().unwrap()).unwrap();
    assert_eq!(analyze(&mut other), expected);
}

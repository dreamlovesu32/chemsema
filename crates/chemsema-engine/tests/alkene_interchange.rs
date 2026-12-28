use chemsema_engine::Engine;

#[test]
fn unknown_alkene_survives_chemdraw_interchange() {
    let mut engine = Engine::new();
    engine
        .execute_command_json(r#"{"type":"paste-smiles","x":100,"y":100,"smiles":"CC=C/C=C/F"}"#)
        .unwrap();
    let sdf = engine.document_sdf().unwrap();
    for from_sdf in [false, true] {
        if from_sdf {
            engine.load_sdf_document(&sdf).unwrap();
        }
        let xml = engine.document_cdxml();
        assert_eq!(xml.matches(r#"Display="Wavy""#).count(), 1, "{xml}");
        assert!(xml
            .split('>')
            .any(|tag| tag.contains(r#"Display="Wavy""#) && tag.contains(r#"BS="N""#)));
        for binary in [false, true] {
            let mut reopened = Engine::new();
            if binary {
                reopened
                    .load_cdx_document(&engine.document_cdx().unwrap())
                    .unwrap();
            } else {
                reopened.load_cdxml_document(&xml).unwrap();
            }
            let mol = reopened.document_sdf().unwrap();
            assert_eq!(mol.matches("  2  3  2  3").count(), 1, "{mol}");
        }
    }
}

#[test]
fn chemdraw_single_bond_bs_n_does_not_suppress_alkene_geometry() {
    let xml = r#"<CDXML><page id="1"><fragment id="2">
        <n id="3" p="0 0"/><n id="4" p="26 15"/>
        <n id="5" p="52 0"/><n id="6" p="78 15" Element="9"/>
        <b id="7" B="3" E="4" BS="N"/>
        <b id="8" B="4" E="5" Order="2" BS="N"/>
        <b id="9" B="5" E="6" BS="N"/>
    </fragment></page></CDXML>"#;
    let known = xml.replace(r#"Order="2" BS="N""#, r#"Order="2" BS="E""#);
    let mut reopened = Engine::new();
    for (text, definite) in [(xml, false), (known.as_str(), true)] {
        reopened.load_cdxml_document(text).unwrap();
        reopened.select_all();
        let raw = reopened
            .execute_command_json(r#"{"type":"chemical-analysis","format":"smiles","targets":{}}"#)
            .unwrap();
        let result: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let smiles = result["output"]["value"].as_str().unwrap();
        assert_eq!(smiles.contains('/'), definite, "{text} {smiles}");
    }
}

use chemsema_engine::{Engine, RenderPrimitive};

#[test]
fn unknown_double_bond_crosses_only_when_marked() {
    for position in ["Center", "Left", "Right"] {
        for unknown in [true, false] {
            let display = if unknown {
                r#"Display="Wavy" BS="N""#
            } else {
                r#"BS="E""#
            };
            let xml = format!(
                r#"<CDXML><page id="1"><fragment id="2">
                <n id="3" p="0 0"/><n id="4" p="15 15"/>
                <n id="5" p="45 15"/><n id="6" p="60 30"/>
                <b id="7" B="3" E="4" BS="N"/>
                <b id="8" B="4" E="5" Order="2" DoublePosition="{position}" {display}/>
                <b id="9" B="5" E="6" BS="N"/>
            </fragment></page></CDXML>"#
            );
            let mut e = Engine::new();
            e.load_cdxml_document(&xml).unwrap();
            let rails: Vec<_> = e
                .render_list()
                .into_iter()
                .filter_map(|p| {
                    if let RenderPrimitive::Polygon {
                        bond_id: Some(id),
                        points,
                        ..
                    } = p
                    {
                        if id == "8" && points.len() == 4 {
                            let a = (points[0].y + points[3].y) * 0.5;
                            let b = (points[1].y + points[2].y) * 0.5;
                            return Some((a, b));
                        }
                    }
                    None
                })
                .collect();
            assert_eq!(rails.len(), 2, "{xml} {}", e.document_svg());
            let product = (rails[0].0 - rails[1].0) * (rails[0].1 - rails[1].1);
            assert_eq!(product < 0.0, unknown, "{xml} {rails:?}");
        }
    }
}

#[test]
fn equivalent_branches_do_not_create_false_unknown_double_bonds() {
    for (s, expected) in [
        ("CC(C)=CF", 0),
        ("CCC(CC)=CF", 0),
        ("C=C=C", 0),
        ("C1=CCCCC1", 0),
        ("CCC(CF)=CF", 1),
        ("CC=CF", 1),
        ("C/C=C/F", 0),
        ("CC=C/C=C/F", 1),
    ] {
        let mut e = Engine::new();
        let command = serde_json::json!({"type":"paste-smiles","smiles":s,"x":100,"y":100});
        let result = e.execute_command_json(&command.to_string()).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&result).unwrap()["changed"],
            true,
            "{s}"
        );
        let xml = e.document_cdxml();
        assert_eq!(
            xml.matches(r#"Display="Wavy""#).count(),
            expected,
            "{s} {xml}"
        );
    }
}

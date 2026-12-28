use chemsema_engine::{
    document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document,
};

fn round_trip(nodes: &str) -> [String; 2] {
    let xml = format!(r#"<CDXML><page id="1"><fragment id="2">{nodes}</fragment></page></CDXML>"#);
    let doc = parse_cdxml_document(&xml, None).unwrap();
    let binary = document_to_cdx(&doc).unwrap();
    let reopened = parse_cdx_document(&binary, None).unwrap();
    [document_to_cdxml(&doc), document_to_cdxml(&reopened)]
}

#[test]
fn isolated_alkali_and_alkaline_earth_atoms_keep_zero_hydrogens() {
    for (z, name) in [
        (3, "Li"),
        (4, "Be"),
        (11, "Na"),
        (12, "Mg"),
        (19, "K"),
        (20, "Ca"),
        (37, "Rb"),
        (38, "Sr"),
        (55, "Cs"),
        (56, "Ba"),
    ] {
        for xml in round_trip(&format!(
            r#"<n id="3" p="20 20" Element="{z}"><t p="20 20"><s>{name}</s></t></n>"#
        )) {
            let node = xml.split_once("<n ").unwrap().1.split('>').next().unwrap();
            assert!(node.contains(&format!(r#"Element="{z}""#)));
            assert!(node.contains(r#"NumHydrogens="0""#), "{name} {node}");
            assert!(!node.contains("Radical=") && !node.contains("Charge="));
        }
    }
}

#[test]
fn preserve_explicit_metal_hydrogen_count_and_skeletal_carbon() {
    for xml in round_trip(r#"<n id="3" p="20 20" Element="12" NumHydrogens="2"/>"#) {
        assert!(xml.contains(r#"NumHydrogens="2""#));
    }
    for xml in round_trip(r#"<n id="3" p="20 20"/><n id="4" p="50 20"/><b id="5" B="3" E="4"/>"#) {
        assert!(!xml.contains(r#"NumHydrogens="0""#));
    }
}

#[test]
fn bonded_magnesium_and_explicit_implicit_hydrogen_policy_are_unchanged() {
    for xml in round_trip(
        r#"<n id="3" p="20 20" Element="12"/><n id="4" p="50 20"/><b id="5" B="3" E="4"/>"#,
    ) {
        let mg = xml
            .split("<n ")
            .skip(1)
            .map(|s| s.split('>').next().unwrap())
            .find(|s| s.contains(r#"Element="12""#))
            .unwrap();
        assert!(!mg.contains("NumHydrogens="), "{mg}");
    }
    let [xml, _] = round_trip(r#"<n id="3" p="20 20" Element="3" ImplicitHydrogens="yes"/>"#);
    assert!(xml.contains(r#"ImplicitHydrogens="yes""#));
    assert!(!xml.contains("NumHydrogens="));
}

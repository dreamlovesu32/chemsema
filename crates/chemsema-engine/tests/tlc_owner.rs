use chemsema_engine::{
    cdxml_to_cdx, document_to_cdx, document_to_cdxml, parse_cdx_document, parse_cdxml_document,
};
use serde_json::json;
const TWO_SPOTS: &str = r#"<CDXML><colortable><color r="1" g="1" b="1"/><color r="0" g="0" b="0"/><color r="1" g="0" b="0"/><color r="0" g="0" b="1"/></colortable><page id="1">
<tlcplate id="2" BoundingBox="10 20 185 204">
<tlclane id="3" Name="lane A">
<tlcspot id="4" Rf="0.15" Name="removed" ShowRf="yes" Visible="no" color="4" Width="327680" Height="327680" CurveType="128"/>
<tlcspot id="5" Rf="0.45" Name="retained" color="5" Width="327680" Height="327680" CurveType="0"/>
</tlclane></tlcplate></page></CDXML>"#;

#[test]
fn deleted_spot_cannot_donate_its_description_or_visibility() {
    for binary in [false, true] {
        let mut doc = if binary {
            parse_cdx_document(&cdxml_to_cdx(TWO_SPOTS).unwrap(), None).unwrap()
        } else {
            parse_cdxml_document(TWO_SPOTS, None).unwrap()
        };
        let spots = doc.objects[0].payload.extra.get_mut("lanes").unwrap()[0]["spots"]
            .as_array_mut()
            .unwrap();
        spots.remove(0);
        spots[0]["rf"] = json!(0.72);
        for xml in [
            document_to_cdxml(&doc),
            document_to_cdxml(&parse_cdx_document(&document_to_cdx(&doc).unwrap(), None).unwrap()),
        ] {
            let tag = xml
                .split_once("<tlcspot ")
                .unwrap()
                .1
                .split('>')
                .next()
                .unwrap();
            eprintln!("binary={binary} {tag}");
            assert!(tag.contains("Name=\"retained\""), "{tag}");
            let reopened = parse_cdxml_document(&xml, None).unwrap();
            let spot = &reopened.objects[0].payload.extra["lanes"][0]["spots"][0];
            assert_eq!(spot["rf"], json!(0.72));
            assert_eq!(spot["showRf"], json!(false));
            assert_eq!(spot["visible"], json!(true));
            assert_eq!(spot["curveType"], json!(0));
            assert_eq!(spot["color"], json!("#0000ff"));
        }
    }
}
#[test]
fn reordering_and_inserting_spots_does_not_move_names_or_revive_flags() {
    for binary in [false, true] {
        let mut doc = if binary {
            parse_cdx_document(&cdxml_to_cdx(TWO_SPOTS).unwrap(), None).unwrap()
        } else {
            parse_cdxml_document(TWO_SPOTS, None).unwrap()
        };
        let spots = doc.objects[0].payload.extra.get_mut("lanes").unwrap()[0]["spots"]
            .as_array_mut()
            .unwrap();
        spots.reverse();
        spots[1]["showRf"] = json!(false);
        spots[1]["visible"] = json!(true);
        spots.insert(
            1,
            json!({"rf":0.33,"visible":true,"width":5,"height":5,"curveType":128}),
        );
        for xml in [
            document_to_cdxml(&doc),
            document_to_cdxml(&parse_cdx_document(&document_to_cdx(&doc).unwrap(), None).unwrap()),
        ] {
            let tags: Vec<_> = xml
                .split("<tlcspot ")
                .skip(1)
                .map(|v| v.split('>').next().unwrap())
                .collect();
            assert_eq!(tags.len(), 3);
            assert!(tags[0].contains("Name=\"retained\""), "{tags:?}");
            assert!(!tags[1].contains("Name="), "{tags:?}");
            assert!(tags[2].contains("Name=\"removed\""), "{tags:?}");
            let reopened = parse_cdxml_document(&xml, None).unwrap();
            let spots = reopened.objects[0].payload.extra["lanes"][0]["spots"]
                .as_array()
                .unwrap();
            for (spot, rf) in spots.iter().zip([0.45, 0.33, 0.15]) {
                assert_eq!(spot["rf"], json!(rf));
                assert_eq!(spot["showRf"], json!(false));
                assert_eq!(spot["visible"], json!(true));
            }
        }
    }
}

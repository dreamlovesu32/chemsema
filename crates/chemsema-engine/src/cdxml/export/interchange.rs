use super::*;

pub(super) fn align_unnumbered_group_ids(
    source: &mut crate::InterchangeObject,
    document: &crate::ChemSemaDocument,
    entity_ids: &BTreeMap<String, String>,
) {
    let groups: BTreeMap<_, _> = document
        .scene_objects()
        .into_iter()
        .filter(|object| {
            object.object_type == "group"
                && object
                    .meta
                    .pointer("/import/cdxml/groupId")
                    .and_then(Value::as_str)
                    == Some("0")
        })
        .filter_map(|object| {
            entity_ids
                .get(&object.id)
                .map(|id| (object.id.as_str(), id.as_str()))
        })
        .collect();
    if !groups.is_empty() {
        align_unnumbered_group_children(source, &groups, &mut 1, false);
    }
}

fn align_unnumbered_group_children(
    source: &mut crate::InterchangeObject,
    generated_ids: &BTreeMap<&str, &str>,
    group_number: &mut usize,
    within_group: bool,
) {
    for child in &mut source.children {
        if child.name == "group" {
            // Match the original traversal used by collect_cdxml_groups and
            // cdxml_group_object. Zero is not a unique source ID, and unrelated
            // groups may have been reordered or deleted in the native document.
            let scene_id = format!("obj_group_{:03}", *group_number);
            *group_number += 1;
            if child.id.as_deref() == Some("0") {
                if let Some(id) = generated_ids.get(scene_id.as_str()) {
                    child.id = Some((*id).to_string());
                }
            }
            align_unnumbered_group_children(child, generated_ids, group_number, true);
        } else if !within_group {
            align_unnumbered_group_children(child, generated_ids, group_number, false);
        }
    }
}

#[derive(Default)]
struct FragmentSources<'a> {
    nodes: BTreeSet<&'a str>,
    bonds: BTreeMap<&'a str, bool>,
}

fn retain_graph_sources(
    source: &mut crate::InterchangeObject,
    graphs: &BTreeMap<&str, FragmentSources<'_>>,
) {
    if let Some(graph) = source
        .id
        .as_deref()
        .filter(|_| source.name == "fragment")
        .and_then(|id| graphs.get(id))
    {
        // Filter before matching renumbered IDs. Otherwise an erased atom's
        // isotope or an erased bond's wedge can attach to a newly drawn one.
        let mut bond_index = 0;
        source.children.retain_mut(|child| match child.name.as_str() {
            "n" => child.id.as_deref().is_none_or(|id| graph.nodes.contains(id)),
            "b" => {
                bond_index += 1;
                let generated;
                let id = match child.id.as_deref().filter(|id| !id.trim().is_empty()) {
                    Some(id) => id,
                    None => {
                        generated = format!("cdxml_bond_{bond_index:03}");
                        &generated
                    }
                };
                let Some(&edited) = graph.bonds.get(id) else {
                    return false;
                };
                if edited {
                    child.properties.remove("Display");
                    child.properties.remove("Display2");
                }
                true
            }
            _ => true,
        });
    }
    for child in &mut source.children {
        retain_graph_sources(child, graphs);
    }
}

pub(crate) fn retain_live_fragment_sources(
    source: &mut crate::InterchangeObject,
    document: &crate::ChemSemaDocument,
) -> BTreeSet<String> {
    let mut regenerated = std::collections::BTreeSet::new();
    let mut empty_fragments = BTreeSet::new();
    let mut live_fragments = BTreeSet::new();
    let mut graphs = BTreeMap::<&str, FragmentSources>::new();
    let regenerated_fragments = document
        .objects
        .iter()
        .flat_map(scene_objects_recursive)
        .filter(|object| object.object_type == "molecule")
        .filter_map(|object| {
            let id = object
                .meta
                .pointer("/import/cdxml/fragmentId")
                .and_then(serde_json::Value::as_str)?;
            let fragment = object
                .payload
                .resource_ref
                .as_ref()
                .and_then(|key| document.resources.get(key))
                .and_then(|resource| resource.data.as_fragment());
            if let Some(fragment) = fragment {
                let graph = graphs.entry(id).or_default();
                graph.nodes.extend(fragment.nodes.iter().map(|n| n.id.as_str()));
                for bond in &fragment.bonds {
                    let source_id = bond
                        .meta
                        .pointer("/import/cdxml/sourceId")
                        .and_then(Value::as_str)
                        .unwrap_or(&bond.id);
                    let edited = bond.meta.pointer("/import/cdxml/styleEdited")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    graph.bonds.insert(source_id, edited);
                }
            }
            if fragment.is_some_and(|f| f.nodes.is_empty() && f.bonds.is_empty()) {
                empty_fragments.insert(id);
            } else {
                live_fragments.insert(id);
            }
            Some(id.to_owned())
        })
        .collect::<std::collections::BTreeSet<_>>();
    retain_graph_sources(source, &graphs);
    // Deleting the last bond can leave an empty editable resource. It emits
    // no XML, so the generic merge would otherwise restore the source graph.
    // Split components may still share the same source fragment.
    for id in empty_fragments.difference(&live_fragments) {
        regenerated.insert(("fragment", (*id).to_owned()));
    }
    if !regenerated.is_empty() {
        remove_regenerated_scene_objects_recursive(
            source,
            &regenerated,
            &BTreeSet::new(),
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
    }
    regenerated_fragments
}

pub(super) fn remove_regenerated_scene_objects(
    source: &mut crate::InterchangeObject,
    document: &crate::ChemSemaDocument,
) {
    let mut regenerated = BTreeSet::new();
    let regenerated_fragments = retain_live_fragment_sources(source, document);
    let mut regenerated_idless_curves = std::collections::BTreeSet::new();
    let mut regenerated_idless_graphics = std::collections::BTreeSet::new();
    for object in document.scene_objects() {
        collect_regenerated_scene_object_ids(
            object,
            &mut regenerated,
            &mut regenerated_idless_curves,
            &mut regenerated_idless_graphics,
        );
    }
    for area_id in document
        .resources
        .values()
        .filter_map(|resource| resource.data.as_fragment())
        .flat_map(|fragment| fragment.colored_areas.iter().map(|area| area.id.clone()))
    {
        regenerated.insert(("ColoredMolecularArea", area_id.clone()));
        regenerated.insert(("coloredmoleculararea", area_id));
    }
    remove_regenerated_scene_objects_recursive(
        source,
        &regenerated,
        &regenerated_fragments,
        &regenerated_idless_curves,
        &regenerated_idless_graphics,
    );
}

fn scene_objects_recursive(object: &crate::SceneObject) -> Vec<&crate::SceneObject> {
    let mut objects = vec![object];
    for child in &object.children {
        objects.extend(scene_objects_recursive(child));
    }
    objects
}

fn collect_regenerated_scene_object_ids(
    object: &crate::SceneObject,
    out: &mut std::collections::BTreeSet<(&'static str, String)>,
    idless_curves: &mut std::collections::BTreeSet<String>,
    idless_graphics: &mut std::collections::BTreeSet<String>,
) {
    for (meta_key, source_tag) in [
        ("curveId", "curve"),
        ("graphicId", "graphic"),
        ("bioShapeId", "bioshape"),
        ("textId", "t"),
    ] {
        if let Some(id) = object
            .meta
            .get(meta_key)
            .and_then(serde_json::Value::as_str)
        {
            let is_arrow = meta_key == "graphicId"
                && object
                    .meta
                    .pointer("/import/cdxml/kind")
                    .and_then(serde_json::Value::as_str)
                    == Some("arrow");
            if is_arrow {
                // CDX/CDXML uses both the legacy Graphic+ArrowType form and
                // the modern Arrow object for the same semantic object. A
                // native arrow replaces either representation; retaining the
                // legacy Graphic while appending the modern Arrow would add
                // one coincident arrow on every save.
                out.insert(("graphic", id.to_string()));
                out.insert(("arrow", id.to_string()));
            } else {
                out.insert((source_tag, id.to_string()));
            }
        }
    }
    if let Some(ids) = object
        .meta
        .get("graphicIds")
        .and_then(serde_json::Value::as_array)
    {
        for id in ids.iter().filter_map(serde_json::Value::as_str) {
            out.insert(("graphic", id.to_string()));
        }
    }
    if object
        .meta
        .get("curveId")
        .is_some_and(serde_json::Value::is_null)
    {
        if let Some(fingerprint) = object
            .meta
            .get("curveFingerprint")
            .and_then(serde_json::Value::as_str)
        {
            idless_curves.insert(fingerprint.to_string());
        }
    }
    if object
        .meta
        .get("graphicId")
        .is_some_and(serde_json::Value::is_null)
    {
        if let Some(fingerprint) = object
            .meta
            .get("graphicFingerprint")
            .and_then(serde_json::Value::as_str)
        {
            idless_graphics.insert(fingerprint.to_string());
        }
    }
}

#[derive(Default)]
struct SceneSources {
    ids: BTreeSet<(&'static str, String)>,
    idless_curves: BTreeSet<String>,
    idless_graphics: BTreeSet<String>,
}

pub(crate) fn discard_deleted_scene_sources(
    document: &mut crate::ChemSemaDocument,
    deleted: &BTreeSet<&str>,
) {
    if deleted.is_empty() || document.interchange.is_empty() {
        return;
    }
    let mut removed_sources = SceneSources::default();
    let mut live_sources = SceneSources::default();
    collect_deletion_sources(
        &document.objects,
        deleted,
        false,
        &mut removed_sources,
        &mut live_sources,
    );
    if removed_sources.ids.is_empty()
        && removed_sources.idless_curves.is_empty()
        && removed_sources.idless_graphics.is_empty()
    {
        return;
    }
    // CDX imports retain both the XML projection and the raw binary
    // objects. Leaving either copy behind resurrects a deleted graphic.
    let ids = &removed_sources.ids - &live_sources.ids;
    let curves = &removed_sources.idless_curves - &live_sources.idless_curves;
    let graphics = &removed_sources.idless_graphics - &live_sources.idless_graphics;
    for format in ["cdxml", "cdx"] {
        if let Some(source) = document.interchange.get_mut(format) {
            remove_regenerated_scene_objects_recursive(
                &mut source.root,
                &ids,
                &BTreeSet::new(),
                &curves,
                &graphics,
            );
        }
    }
}

fn collect_deletion_sources(
    objects: &[crate::SceneObject],
    deleted: &BTreeSet<&str>,
    ancestor_deleted: bool,
    removed_sources: &mut SceneSources,
    live_sources: &mut SceneSources,
) {
    for object in objects {
        let removed = ancestor_deleted || deleted.contains(object.id.as_str());
        let records = if removed {
            &mut *removed_sources
        } else {
            &mut *live_sources
        };
        collect_regenerated_scene_object_ids(
            object,
            &mut records.ids,
            &mut records.idless_curves,
            &mut records.idless_graphics,
        );
        for (key, tag) in [
            ("fragmentId", "fragment"),
            ("tableId", "table"),
            ("spectrumId", "spectrum"),
            ("tlcPlateId", "tlcplate"),
            ("gelPlateId", "gepplate"),
            ("plasmidMapId", "plasmidmap"),
        ] {
            if let Some(id) = object.meta.get(key).and_then(Value::as_str) {
                records.ids.insert((tag, id.to_string()));
            }
        }
        // Keep the original group slots. Their order reconciles repeated or
        // absent source IDs for the groups still present in the scene.
        collect_deletion_sources(
            &object.children,
            deleted,
            removed,
            removed_sources,
            live_sources,
        );
    }
}

fn remove_regenerated_scene_objects_recursive(
    source: &mut crate::InterchangeObject,
    regenerated: &std::collections::BTreeSet<(&'static str, String)>,
    regenerated_fragments: &std::collections::BTreeSet<String>,
    regenerated_idless_curves: &std::collections::BTreeSet<String>,
    regenerated_idless_graphics: &std::collections::BTreeSet<String>,
) {
    let is_embedded_fragment_owner = source.name == "n";
    source.children.retain(|child| {
        let represented_by_id = child.id.as_ref().is_some_and(|id| {
            regenerated
                .iter()
                .any(|(tag, regenerated_id)| *tag == child.name && regenerated_id == id)
        });
        let represented_idless_curve = child.name == "curve"
            && child.id.is_none()
            && child
                .properties
                .get("CurvePoints")
                .is_some_and(|property| regenerated_idless_curves.contains(&property.value));
        let represented_idless_graphic = child.name == "graphic"
            && child.id.is_none()
            && idless_graphic_fingerprint(child)
                .is_some_and(|fingerprint| regenerated_idless_graphics.contains(&fingerprint));
        let regenerated_embedded_fragment = is_embedded_fragment_owner
            && child.name == "fragment"
            && child
                .id
                .as_ref()
                .is_some_and(|id| regenerated_fragments.contains(id));
        !represented_by_id
            && !represented_idless_curve
            && !represented_idless_graphic
            && !regenerated_embedded_fragment
    });
    for child in &mut source.children {
        remove_regenerated_scene_objects_recursive(
            child,
            regenerated,
            regenerated_fragments,
            regenerated_idless_curves,
            regenerated_idless_graphics,
        );
    }
}

fn idless_graphic_fingerprint(source: &crate::InterchangeObject) -> Option<String> {
    let property = |name: &str| {
        source
            .properties
            .get(name)
            .map(|value| value.value.as_str())
    };
    Some(format!(
        "{}|{}|{}",
        property("GraphicType")?,
        property("SymbolType")?,
        property("BoundingBox")?,
    ))
}

pub(super) fn merge_scene_interchange_tree(
    generated: &mut crate::cdxml::xml::XmlNode,
    source: &mut crate::InterchangeObject,
) {
    let mut fragment_parents = BTreeMap::new();
    let mut generated_groups = BTreeSet::new();
    collect_generated_scene_owners(generated, &mut fragment_parents, &mut generated_groups);
    let mut moved_fragments = BTreeMap::new();
    take_moved_fragment_sources(
        source,
        &fragment_parents,
        &generated_groups,
        &mut moved_fragments,
    );
    merge_interchange_tree(generated, source);
    merge_moved_fragment_sources(generated, &mut moved_fragments);
}

type FragmentParents<'a> = BTreeMap<&'a str, (&'a str, Option<&'a str>)>;

fn collect_generated_scene_owners<'a>(
    parent: &'a crate::cdxml::xml::XmlNode,
    fragment_parents: &mut FragmentParents<'a>,
    generated_groups: &mut BTreeSet<&'a str>,
) {
    if parent.name == "group" {
        generated_groups.extend(parent.attr("id"));
    }
    for child in &parent.children {
        if matches!(parent.name.as_str(), "page" | "group") && child.name == "fragment" {
            if let Some(id) = child.attr("id") {
                fragment_parents.insert(id, (parent.name.as_str(), parent.attr("id")));
            }
        }
        collect_generated_scene_owners(child, fragment_parents, generated_groups);
    }
}

fn take_moved_fragment_sources(
    parent: &mut crate::InterchangeObject,
    generated_parents: &FragmentParents<'_>,
    generated_groups: &BTreeSet<&str>,
    moved: &mut BTreeMap<String, crate::InterchangeObject>,
) {
    let current_owner = (parent.name.as_str(), parent.id.as_deref());
    parent.children.retain_mut(|child| {
        if matches!(current_owner.0, "page" | "group") && child.name == "fragment" {
            if let Some(id) = child.id.as_ref() {
                if generated_parents
                    .get(id.as_str())
                    .is_some_and(|owner| *owner != current_owner)
                {
                    moved.entry(id.clone()).or_insert_with(|| child.clone());
                    return false;
                }
            }
        }
        let had_children = !child.children.is_empty();
        take_moved_fragment_sources(child, generated_parents, generated_groups, moved);
        let dissolved_group = child.name == "group"
            && had_children
            && child.children.is_empty()
            && child.text.trim().is_empty()
            && child
                .id
                .as_deref()
                .is_some_and(|id| !generated_groups.contains(id));
        !dissolved_group
    });
}

fn merge_moved_fragment_sources(
    parent: &mut crate::cdxml::xml::XmlNode,
    moved: &mut BTreeMap<String, crate::InterchangeObject>,
) {
    // The regenerated tree owns the current hierarchy. Merge original
    // fragment metadata at that new location after removing its old copy.
    for child in &mut parent.children {
        if matches!(parent.name.as_str(), "page" | "group") && child.name == "fragment" {
            if let Some(source) = child.attr("id").and_then(|id| moved.remove(id)) {
                merge_interchange_tree(child, &source);
            }
        }
        merge_moved_fragment_sources(child, moved);
    }
}

// A fully hidden set of atoms and bonds is the serialized form of a
// hidden molecule. Drop those source flags before merging so a later
// Show command can persist. Preserve partial visibility from other editors.
pub(super) fn remove_inherited_part_visibility(source: &mut crate::InterchangeObject) {
    if source.name == "fragment" {
        let is_part = |item: &crate::InterchangeObject| matches!(item.name.as_str(), "n" | "b");
        let all_hidden = source.children.iter().any(|child| child.name == "n")
            && source.children.iter().filter(|child| is_part(child)).all(|child| {
                child.properties.values().any(|property| {
                    property.name == "Visible"
                        && (property.value == "0"
                            || property.value.eq_ignore_ascii_case("no")
                            || property.value.eq_ignore_ascii_case("false"))
                })
            });
        if all_hidden {
            for child in source.children.iter_mut().filter(|child| is_part(child)) {
                child.properties.retain(|_, property| property.name != "Visible");
            }
        }
        return;
    }
    for child in &mut source.children {
        remove_inherited_part_visibility(child);
    }
}

fn merge_interchange_tree(
    generated: &mut crate::cdxml::xml::XmlNode,
    source: &crate::InterchangeObject,
) {
    for property in source.properties.values() {
        // The writer omits a neutral charge. A saved source attribute
        // must not reintroduce a charge removed by an editor command.
        if (property.name == "Visible"
            && matches!(source.name.as_str(), "fragment" | "group" | "graphic" | "curve" | "arrow" | "t"
                        | "table" | "spectrum" | "embeddedobject" | "stoichiometrygrid"
                        | "geometry" | "constraint"))
            || (source.name == "tlcspot" && matches!(property.name.as_str(), "ShowRf" | "Visible"))
            || (source.name == "n" && property.name == "Charge")
            // The bond writer owns these supported values. After an edit a
            // solid line and unspecified BS are represented by omission.
            // Restoring the source values would silently undo the edit.
            || (source.name == "b"
                && generated.name == "b"
                && matches!(
                    (property.name.as_str(), property.value.as_str()),
                    ("Display", "Wavy") | ("BS", "N" | "E" | "Z")
                ))
            || (source.name == "chemicalproperty"
                && matches!(
                    property.name.as_str(),
                    "ChemicalPropertyType"
                        | "ChemicalPropertyDisplayID"
                        | "ChemicalPropertyIsActive"
                        | "BasisObjects"
                ))
            || (source.name == "geometry"
                && matches!(
                    property.name.as_str(),
                    "GeometricFeature"
                        | "BasisObjects"
                        | "RelationValue"
                        | "PointIsDirected"
                        | "BoundingBox"
                        | "Name"
                        | "Visible"
                        | "Z"
                ))
            || (source.name == "constraint"
                && matches!(
                    property.name.as_str(),
                    "ConstraintType"
                        | "BasisObjects"
                        | "ConstraintMin"
                        | "ConstraintMax"
                        | "IgnoreUnconnectedAtoms"
                        | "DihedralIsChiral"
                        | "PointIsDirected"
                        | "BoundingBox"
                        | "Name"
                        | "Visible"
                        | "Z"
                ))
            || (source.name == "stoichiometrygrid"
                && matches!(
                    property.name.as_str(),
                    "BoundingBox"
                        | "Visible"
                        | "LineWidth"
                        | "BoldWidth"
                        | "MarginWidth"
                        | "color"
                        | "LabelFont"
                        | "LabelSize"
                        | "LabelFace"
                        | "Z"
                ))
            || (source.name == "sgcomponent"
                && matches!(
                    property.name.as_str(),
                    "ComponentIsHeader"
                        | "ComponentIsReactant"
                        | "ComponentReferenceID"
                        | "Visible"
                        | "Width"
                ))
            || (source.name == "sgdatum"
                && matches!(
                    property.name.as_str(),
                    "SGPropertyType"
                        | "SGDataType"
                        | "SGDataValue"
                        | "IsEdited"
                        | "IsHidden"
                        | "IsReadOnly"
                        | "Visible"
                ))
        {
            continue;
        }
        generated
            .attrs
            .entry(property.name.clone())
            .or_insert_with(|| property.value.clone());
    }
    if generated.text.is_empty() && !source.text.is_empty() {
        generated.text = source.text.clone();
    }

    let mut remaining = std::mem::take(&mut generated.children);
    let mut ordered = Vec::with_capacity(remaining.len().max(source.children.len()));
    for source_child in &source.children {
        // A table owns its cell pages. An imported cell retains its page ID
        // when a row moves. Never merge a deleted page into a new empty cell.
        if generated.name == "table" && source_child.name == "page" && source_child.id.is_some() {
            if let Some(cell) = remaining.iter_mut().find(|c| interchange_xml_exact_match(source_child, c)) {
                merge_interchange_tree(cell, source_child);
            }
            continue;
        }
        // Keep the edited order, and attach extension fields only to the lane
        // or mark that owned them before the edit.
        if matches!(
            (generated.name.as_str(), source_child.name.as_str()),
            ("tlcplate", "tlclane")
                | ("tlclane", "tlcspot")
                | ("gepplate", "geplane")
                | ("geplane", "gepband")
        ) {
            if let Some(child) = remaining
                .iter_mut()
                .find(|c| interchange_xml_exact_match(source_child, c))
            {
                merge_interchange_tree(child, source_child);
            }
            continue;
        }
        let exact = remaining
            .iter()
            .position(|child| interchange_xml_exact_match(source_child, child));
        let renumbered_fragment = exact
            .is_none()
            .then(|| unique_renumbered_fragment_match(source_child, &remaining))
            .flatten();
        let match_index = exact.or(renumbered_fragment).or_else(|| {
            if source_child.id.is_some()
                && matches!(source_child.name.as_str(), "fragment" | "group")
            {
                // Fragment and group IDs define ownership boundaries. If an
                // identified source boundary has no exact generated peer, it
                // must never be grafted onto the next nearby boundary.
                //
                // Nodes and bonds are different: CDXML permits their IDs to
                // overlap, while our regenerated tree uses globally unique
                // IDs. They can therefore be renumbered even inside the same
                // matched fragment and must retain ordered matching there.
                None
            } else if matches!(source_child.name.as_str(), "n" | "b") {
                remaining.iter().position(|candidate| {
                    source_child.name == candidate.name
                        && !source
                            .children
                            .iter()
                            .any(|peer| interchange_xml_exact_match(peer, candidate))
                })
            } else if matches!(
                source_child.name.as_str(),
                "page" | "fragment" | "t" | "s" | "group"
            ) {
                remaining
                    .iter()
                    .position(|child| source_child.name == child.name)
            } else if source_child.id.is_none() {
                remaining
                    .iter()
                    .position(|child| source_child.name == child.name && child.attr("id").is_none())
            } else if matches!(
                source_child.name.as_str(),
                "graphic" | "curve" | "arrow" | "bioshape"
            ) {
                None
            } else {
                let mut matches = remaining
                    .iter()
                    .enumerate()
                    .filter(|(_, child)| source_child.name == child.name);
                let first = matches.next().map(|(index, _)| index);
                if matches.next().is_none() {
                    first
                } else {
                    None
                }
            }
        });
        if let Some(index) = match_index {
            let mut child = remaining.remove(index);
            merge_interchange_tree(&mut child, source_child);
            ordered.push(child);
        } else if generated.name == "fragment"
            && matches!(source_child.name.as_str(), "n" | "b")
        {
            // The edited graph owns membership. Retain extensions on matched
            // atoms and bonds, but never reinsert a deleted graph member.
            continue;
        } else if !is_regenerated_table(&source_child.name) {
            ordered.push(xml_from_interchange(source_child));
        }
    }
    ordered.append(&mut remaining);
    // In ChemDraw unit 1 an omitted curve means zero. Retain that spelling
    // only for the original band. Unit 0 instead defaults to curve 128.
    if generated.name == "gepplate" && generated.attr("UnitID") == Some("1") {
        for lane in ordered.iter_mut().filter(|child| child.is("geplane")) {
            let Some(peer) = source
                .children
                .iter()
                .find(|c| interchange_xml_exact_match(c, lane))
            else {
                continue;
            };
            for band in lane.children.iter_mut().filter(|child| child.is("gepband")) {
                if band.attr("CurveType") == Some("0")
                    && peer.children.iter().any(|c| {
                        interchange_xml_exact_match(c, band)
                            && !c.properties.values().any(|p| p.name == "CurveType")
                    })
                {
                    band.attrs.remove("CurveType");
                }
            }
        }
    }
    generated.children = ordered;
}

fn unique_renumbered_fragment_match(
    source: &crate::InterchangeObject,
    generated: &[crate::cdxml::xml::XmlNode],
) -> Option<usize> {
    if source.name != "fragment" || source.id.is_none() {
        return None;
    }
    let source_shape = direct_fragment_graph_shape_from_interchange(source)?;
    let source_centroid = direct_fragment_node_centroid_from_interchange(source);
    let mut matches = generated.iter().enumerate().filter(|(_, candidate)| {
        candidate.name == "fragment"
            && direct_fragment_graph_shape_from_xml(candidate) == Some(source_shape)
            && fragment_centroids_match(
                source_centroid,
                direct_fragment_node_centroid_from_xml(candidate),
            )
    });
    let first = matches.next().map(|(index, _)| index);
    if matches.next().is_none() {
        first
    } else {
        None
    }
}

fn fragment_centroids_match(source: Option<(f64, f64)>, generated: Option<(f64, f64)>) -> bool {
    match (source, generated) {
        (Some((source_x, source_y)), Some((generated_x, generated_y))) => {
            let dx = source_x - generated_x;
            let dy = source_y - generated_y;
            dx * dx + dy * dy <= 0.05_f64.powi(2)
        }
        (None, None) => true,
        _ => false,
    }
}

fn direct_fragment_graph_shape_from_interchange(
    fragment: &crate::InterchangeObject,
) -> Option<(usize, usize)> {
    let shape = (
        fragment
            .children
            .iter()
            .filter(|child| child.name == "n")
            .count(),
        fragment
            .children
            .iter()
            .filter(|child| child.name == "b")
            .count(),
    );
    (shape.0 + shape.1 > 0).then_some(shape)
}

fn direct_fragment_node_centroid_from_interchange(
    fragment: &crate::InterchangeObject,
) -> Option<(f64, f64)> {
    point_centroid(fragment.children.iter().filter_map(|child| {
        (child.name == "n")
            .then(|| child.properties.get("p"))
            .flatten()
            .and_then(|property| parse_cdxml_point(&property.value))
    }))
}

fn direct_fragment_node_centroid_from_xml(
    fragment: &crate::cdxml::xml::XmlNode,
) -> Option<(f64, f64)> {
    point_centroid(
        fragment
            .children
            .iter()
            .filter_map(|child| (child.name == "n").then(|| child.attr("p")).flatten())
            .filter_map(parse_cdxml_point),
    )
}

fn parse_cdxml_point(value: &str) -> Option<(f64, f64)> {
    let mut values = value
        .split_whitespace()
        .filter_map(|part| part.parse().ok());
    Some((values.next()?, values.next()?))
}

fn point_centroid(points: impl Iterator<Item = (f64, f64)>) -> Option<(f64, f64)> {
    let mut count = 0_u32;
    let mut x = 0.0;
    let mut y = 0.0;
    for (point_x, point_y) in points {
        count += 1;
        x += point_x;
        y += point_y;
    }
    (count > 0).then(|| (x / f64::from(count), y / f64::from(count)))
}

fn direct_fragment_graph_shape_from_xml(
    fragment: &crate::cdxml::xml::XmlNode,
) -> Option<(usize, usize)> {
    let shape = (
        fragment
            .children
            .iter()
            .filter(|child| child.name == "n")
            .count(),
        fragment
            .children
            .iter()
            .filter(|child| child.name == "b")
            .count(),
    );
    (shape.0 + shape.1 > 0).then_some(shape)
}

pub(super) fn retain_native_annotations(
    source: &mut crate::InterchangeObject,
    objects: &[crate::SceneObject],
) {
    let allowed_ids = objects
        .iter()
        .flat_map(annotation_objects)
        .filter_map(|object| {
            object
                .meta
                .pointer("/import/cdxml/sourceId")
                .and_then(serde_json::Value::as_str)
        })
        .collect::<std::collections::BTreeSet<_>>();
    retain_native_annotations_recursive(source, &allowed_ids);
}

pub(super) fn retain_native_plasmid_maps(
    source: &mut crate::InterchangeObject,
    objects: &[crate::SceneObject],
) {
    let has_native_map = objects.iter().any(scene_object_contains_native_plasmid);
    if has_native_map {
        remove_plasmid_maps_recursive(source);
    }
}

fn scene_object_contains_native_plasmid(object: &crate::SceneObject) -> bool {
    object.payload.plasmid_map.is_some()
        || object
            .children
            .iter()
            .any(scene_object_contains_native_plasmid)
}

fn remove_plasmid_maps_recursive(source: &mut crate::InterchangeObject) {
    source.children.retain(|child| child.name != "plasmidmap");
    for child in &mut source.children {
        remove_plasmid_maps_recursive(child);
    }
}

fn annotation_objects(object: &crate::SceneObject) -> Vec<&crate::SceneObject> {
    let mut objects = Vec::new();
    if matches!(
        object.kind(),
        crate::SceneObjectKind::Geometry | crate::SceneObjectKind::Constraint
    ) {
        objects.push(object);
    }
    for child in &object.children {
        objects.extend(annotation_objects(child));
    }
    objects
}

fn retain_native_annotations_recursive(
    source: &mut crate::InterchangeObject,
    allowed_ids: &std::collections::BTreeSet<&str>,
) {
    source.children.retain(|child| {
        let native_geometry =
            child.name == "geometry" && child.properties.contains_key("GeometricFeature");
        if !native_geometry && child.name != "constraint" {
            return true;
        }
        child
            .id
            .as_deref()
            .is_some_and(|id| allowed_ids.contains(id))
    });
    for child in &mut source.children {
        retain_native_annotations_recursive(child, allowed_ids);
    }
}

pub(super) fn retain_native_chemical_properties(
    source: &mut crate::InterchangeObject,
    properties: &[crate::ChemicalProperty],
) {
    let allowed_ids = properties
        .iter()
        .filter_map(|property| property.source_id.as_deref())
        .collect::<std::collections::BTreeSet<_>>();
    let mut remaining_without_id = properties
        .iter()
        .filter(|property| property.source_id.is_none())
        .count();
    retain_native_chemical_properties_recursive(source, &allowed_ids, &mut remaining_without_id);
}

fn retain_native_chemical_properties_recursive(
    source: &mut crate::InterchangeObject,
    allowed_ids: &std::collections::BTreeSet<&str>,
    remaining_without_id: &mut usize,
) {
    source.children.retain(|child| {
        if child.name != "chemicalproperty" {
            return true;
        }
        if let Some(id) = child.id.as_deref() {
            return allowed_ids.contains(id);
        }
        if *remaining_without_id == 0 {
            return false;
        }
        *remaining_without_id -= 1;
        true
    });
    for child in &mut source.children {
        retain_native_chemical_properties_recursive(child, allowed_ids, remaining_without_id);
    }
}

pub(super) fn interchange_xml_exact_match(
    source: &crate::InterchangeObject,
    generated: &crate::cdxml::xml::XmlNode,
) -> bool {
    source.name == generated.name
        && match (&source.id, generated.attr("id")) {
            (Some(source_id), Some(generated_id)) => source_id == generated_id,
            (None, None) => true,
            _ => false,
        }
}

pub(super) fn is_regenerated_table(name: &str) -> bool {
    matches!(name, "fonttable" | "colortable")
}

pub(super) fn xml_from_interchange(
    source: &crate::InterchangeObject,
) -> crate::cdxml::xml::XmlNode {
    crate::cdxml::xml::XmlNode {
        name: source.name.clone(),
        attrs: source
            .properties
            .values()
            .map(|property| (property.name.clone(), property.value.clone()))
            .collect(),
        text: source.text.clone(),
        children: source.children.iter().map(xml_from_interchange).collect(),
    }
}

pub(super) fn serialize_cdxml_tree(root: &crate::cdxml::xml::XmlNode) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<!DOCTYPE CDXML SYSTEM \"https://static.chemistry.revvitycloud.com/cdxml/CDXML.dtd\" >\n",
    );
    write_xml_node(root, &mut out, 0);
    out.push('\n');
    out
}

pub(super) fn write_xml_node(node: &crate::cdxml::xml::XmlNode, out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push(' ');
    }
    out.push('<');
    out.push_str(&node.name);
    for (name, value) in &node.attrs {
        write!(out, " {}=\"{}\"", name, xml_escape_attr(value)).expect("write XML attribute");
    }
    if node.children.is_empty() && node.text.is_empty() {
        out.push_str(" />");
        return;
    }
    out.push('>');
    // Molecular XML stores authored text in child t/s elements. Formatting
    // indentation around a collapsed fragment must not grow on each save.
    let is_molecular_indent =
        matches!(node.name.as_str(), "fragment" | "n") && node.text.trim().is_empty();
    if !node.text.is_empty() && !is_molecular_indent {
        out.push_str(&xml_escape_text(&node.text));
    }
    if !node.children.is_empty() {
        out.push('\n');
        for child in &node.children {
            write_xml_node(child, out, indent + 2);
            out.push('\n');
        }
        for _ in 0..indent {
            out.push(' ');
        }
    }
    write!(out, "</{}>", node.name).expect("write XML end tag");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renumbered_fragment_matches_only_by_unique_direct_graph_shape() {
        let source_xml = crate::cdxml::parse_xml_tree(
            r#"<page><fragment id="3" SourceTag="kept">
                <n id="2" p="10 10" SourceNodeTag="kept"/><n id="4" p="20 10"/>
                <n id="6" p="20 20"/><n id="8" p="30 10"/>
                <b id="5" B="2" E="4"/><b id="7" B="4" E="6"/><b id="9" B="4" E="8"/>
            </fragment></page>"#,
        )
        .expect("source XML parses");
        let source = crate::cdxml::interchange_object_from_xml(&source_xml);
        let mut generated = crate::cdxml::parse_xml_tree(
            r#"<page><fragment id="27">
                <n id="28" p="10.01 10"/><n id="29" p="20.01 10"/>
                <n id="30" p="20.01 20"/><n id="31" p="30.01 10"/>
                <b id="32" B="28" E="29"/><b id="33" B="29" E="30"/><b id="34" B="29" E="31"/>
            </fragment><fragment id="35">
                <n id="36" p="110 110"/><n id="37" p="120 110"/>
                <n id="38" p="120 120"/><n id="39" p="130 110"/>
                <b id="40" B="36" E="37"/><b id="41" B="37" E="38"/><b id="42" B="37" E="39"/>
            </fragment></page>"#,
        )
        .expect("generated XML parses");

        merge_interchange_tree(&mut generated, &source);

        let fragments = generated
            .children
            .iter()
            .filter(|child| child.name == "fragment")
            .collect::<Vec<_>>();
        assert_eq!(fragments.len(), 2);
        assert_eq!(fragments[0].attr("id"), Some("27"));
        assert_eq!(fragments[0].attr("SourceTag"), Some("kept"));
        assert_eq!(
            fragments[0]
                .children
                .iter()
                .filter(|child| child.name == "n")
                .count(),
            4
        );
        assert_eq!(
            fragments[0]
                .children
                .iter()
                .find(|child| child.attr("id") == Some("28"))
                .and_then(|child| child.attr("SourceNodeTag")),
            Some("kept")
        );
    }

    #[test]
    fn unmatched_graph_child_cannot_consume_a_later_exact_identity() {
        let source_xml = crate::cdxml::parse_xml_tree(
            r#"<page><fragment id="3">
                <n id="invalid-source-id" SourceNodeTag="unmodeled"/>
                <n id="4" p="20 10" SourceNodeTag="exact"/>
                <b id="invalid-bond-id" B="missing" E="4"/>
                <b id="5" B="4" E="4" SourceBondTag="exact"/>
            </fragment></page>"#,
        )
        .expect("source XML parses");
        let source = crate::cdxml::interchange_object_from_xml(&source_xml);
        let mut generated = crate::cdxml::parse_xml_tree(
            r#"<page><fragment id="3">
                <n id="4" p="20 10"/>
                <b id="5" B="4" E="4"/>
            </fragment></page>"#,
        )
        .expect("generated XML parses");

        merge_interchange_tree(&mut generated, &source);

        let fragment = generated
            .children
            .iter()
            .find(|child| child.attr("id") == Some("3"))
            .expect("fragment remains");
        assert_eq!(
            fragment
                .children
                .iter()
                .filter(|child| child.attr("id") == Some("4"))
                .count(),
            1
        );
        assert_eq!(
            fragment
                .children
                .iter()
                .find(|child| child.attr("id") == Some("4"))
                .and_then(|child| child.attr("SourceNodeTag")),
            Some("exact")
        );
        assert_eq!(
            fragment
                .children
                .iter()
                .filter(|child| child.attr("id") == Some("5"))
                .count(),
            1
        );
        assert_eq!(
            fragment
                .children
                .iter()
                .find(|child| child.attr("id") == Some("5"))
                .and_then(|child| child.attr("SourceBondTag")),
            Some("exact")
        );
    }

    #[test]
    fn structurally_different_fragment_boundary_is_not_grafted() {
        let source_xml = crate::cdxml::parse_xml_tree(
            r#"<page><fragment id="20" SourceTag="wrapper"><n id="21"/></fragment></page>"#,
        )
        .expect("source XML parses");
        let source = crate::cdxml::interchange_object_from_xml(&source_xml);
        let mut generated = crate::cdxml::parse_xml_tree(
            r#"<page><fragment id="30">
                <n id="31"/><n id="32"/><b id="33" B="31" E="32"/>
            </fragment></page>"#,
        )
        .expect("generated XML parses");

        merge_interchange_tree(&mut generated, &source);

        assert_eq!(
            generated
                .children
                .iter()
                .filter(|child| child.name == "fragment")
                .count(),
            2
        );
        let regenerated = generated
            .children
            .iter()
            .find(|child| child.attr("id") == Some("30"))
            .expect("regenerated fragment remains separate");
        assert_eq!(regenerated.attr("SourceTag"), None);
    }
}

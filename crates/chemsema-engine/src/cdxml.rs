use crate::{
    Bond, BondLineStyles, BondLineWeights, BondStereo, ChemSemaDocument, DocumentInfo,
    DocumentLayout, DocumentStyleInfo, DocumentTextStyle, DoubleBond, DrawingSpace, FormatInfo,
    InterchangeDocument, InterchangeObject, InterchangeProperty, LabelRun, MoleculeFragment, Node,
    NodeLabel, ObjectPayload, Page, PaperSize, Resource, ResourceData, SceneObject, Transform,
    EPSILON,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod colors;
mod export;
mod import_bonds;
mod import_chemical_properties;
mod import_defaults;
mod import_fragments;
mod import_geometry_constraints;
mod import_groups;
mod import_logical_objects;
const LONE_PAIR_TAG: &str = "ChemSema.LonePairLink.v1";
const SYMBOL_EFFECT_TAG: &str = "ChemSema.SymbolEffect.v1";
mod import_nodes;
mod import_objects;
mod import_scaling;
mod import_topology;
mod line_spacing;
mod parse_values;
mod template_library;
mod text_runs;
pub(crate) mod xml;

// Oval and orbital axes are absolute in native documents. Convert them
// together with their box when crossing a table page boundary.
fn translate_cell_coordinates(object: &mut SceneObject, dx: f64, dy: f64) {
    let kind = object.payload.extra.get("kind").and_then(Value::as_str);
    if object.object_type == "shape" && matches!(kind, Some("circle" | "ellipse" | "orbital")) {
        for key in ["center", "majorAxisEnd", "minorAxisEnd", "axisStart", "axisEnd"] {
            if let Some(point) = object.payload.extra.get_mut(key).and_then(Value::as_array_mut) {
                for (v, delta) in point.iter_mut().zip([dx, dy]) {
                    if let Some(coord) = v.as_f64() {
                        *v = Value::from(coord + delta);
                    }
                }
            }
        }
        if let Some(bbox) = &mut object.payload.bbox {
            bbox[0] += dx;
            bbox[1] += dy;
        }
    } else {
        object.transform.translate[0] += dx;
        object.transform.translate[1] += dy;
    }
}

pub(crate) fn normalize_tlc_spot_extent(raw: f64) -> f64 {
    if raw.abs() > 1024.0 {
        raw / 65536.0
    } else {
        raw
    }
}

use self::colors::CdxmlColorTable;
pub(crate) use self::export::{discard_deleted_scene_sources, retain_live_fragment_sources};
pub use self::export::document_to_cdxml;
use self::import_bonds::*;
use self::import_chemical_properties::{import_chemical_properties, source_entity_map};
use self::import_defaults::*;
use self::import_fragments::*;
use self::import_geometry_constraints::{
    annotation_basis_links, append_geometry_constraint_objects,
    normalize_imported_annotation_displays,
};
use self::import_groups::*;
use self::import_logical_objects::import_logical_objects;
use self::import_nodes::*;
use self::import_objects::{
    append_bio_shape_objects, append_bracket_objects, append_curve_objects,
    append_embedded_image_objects, append_gel_electrophoresis_objects, append_line_objects,
    append_orbital_shape_objects, append_plasmid_map_objects, append_shape_objects,
    append_spectrum_objects, append_synthesized_enhanced_stereo_text_objects,
    append_table_shape_objects, append_text_objects, append_tlc_plate_shape_objects,
    associate_table_cell_contents, cdxml_bracket_side_anchor_x, cdxml_symbol_kind,
    import_reactions_and_stoichiometry_grids, parse_cdxml_curve_points, validate_bio_shape_nodes,
};
pub(crate) use self::import_scaling::normalize_cdxml_document_for_editing;
use self::import_topology::*;
use self::line_spacing::*;
pub(crate) use self::parse_values::element_symbol;
use self::parse_values::*;
pub use self::template_library::{
    apply_template_library_layout_json, parse_cdxml_template_documents, template_document_icon_svg,
    template_library_layout_dialog_json, template_library_layout_json,
    template_library_palette_json, TemplateGridLayout,
};
use self::text_runs::{label_display_runs_from_source_runs, label_source_run, CdxmlFontRunState};
use self::xml::descendants;
pub(crate) use self::xml::parse_xml_tree;
pub(crate) use self::xml::XmlNode;

#[derive(Debug, Clone, Copy)]
struct CdxmlDefaults {
    bond_length: f64,
    line_width: f64,
    bold_width: f64,
    hash_spacing: f64,
    bond_spacing: f64,
    margin_width: f64,
    label_size: f64,
    caption_size: f64,
    chain_angle: f64,
    label_font: u32,
    caption_font: u32,
    label_face: u32,
    caption_face: u32,
    label_justification: CdxmlJustification,
    caption_justification: CdxmlJustification,
    line_height: Option<CdxmlLineHeight>,
    label_line_height: Option<CdxmlLineHeight>,
    caption_line_height: Option<CdxmlLineHeight>,
    fractional_widths: bool,
    interpret_chemically: Option<bool>,
    show_atom_query: bool,
    show_atom_stereo: bool,
    show_atom_enhanced_stereo: bool,
    show_atom_number: bool,
    show_residue_id: bool,
    show_bond_query: bool,
    show_bond_rxn: bool,
    show_bond_stereo: bool,
    show_terminal_carbon_labels: bool,
    show_non_terminal_carbon_labels: bool,
    hide_implicit_hydrogens: bool,
    print_margins: [f64; 4],
    color: u32,
}

impl Default for CdxmlDefaults {
    fn default() -> Self {
        Self {
            bond_length: crate::DEFAULT_BOND_LENGTH,
            line_width: crate::DEFAULT_BOND_STROKE,
            bold_width: crate::BOLD_BOND_WIDTH_PT.value(),
            hash_spacing: crate::DEFAULT_HASH_SPACING_PT.value(),
            bond_spacing: crate::DEFAULT_BOND_SPACING_PERCENT,
            margin_width: crate::DEFAULT_BOND_MARGIN_WIDTH_PT.value(),
            label_size: crate::DEFAULT_MOLECULE_LABEL_FONT_SIZE_PT,
            caption_size: crate::DEFAULT_TEXT_FONT_SIZE_PT,
            chain_angle: 120.0,
            label_font: 3,
            caption_font: 3,
            // ChemDraw omits a zero-valued LabelFace when it normalizes CDXML.
            // Treat an entirely absent face as regular text; chemical/formula
            // styling must come from an inherited or run-level face value.
            label_face: 0,
            caption_face: 0,
            label_justification: CdxmlJustification::Auto,
            caption_justification: CdxmlJustification::Left,
            line_height: None,
            label_line_height: None,
            caption_line_height: None,
            fractional_widths: true,
            interpret_chemically: None,
            show_atom_query: true,
            show_atom_stereo: false,
            show_atom_enhanced_stereo: true,
            show_atom_number: false,
            show_residue_id: false,
            show_bond_query: true,
            show_bond_rxn: true,
            show_bond_stereo: false,
            show_terminal_carbon_labels: false,
            show_non_terminal_carbon_labels: false,
            hide_implicit_hydrogens: false,
            print_margins: [36.0, 36.0, 36.0, 36.0],
            color: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CdxmlJustification {
    Auto,
    Left,
    Center,
    Right,
    Full,
    Above,
    Below,
    Best,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CdxmlLineHeight {
    Variable,
    Auto,
    Fixed(f64),
}

#[derive(Debug, Clone, PartialEq)]
struct ResolvedCdxmlLineSpacing {
    line_height: f64,
    line_advances: Vec<f64>,
    mode: &'static str,
}

impl CdxmlJustification {
    fn as_cdxml(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
            Self::Full => "Full",
            Self::Above => "Above",
            Self::Below => "Below",
            Self::Best => "Best",
        }
    }
}

fn imported_document_text_style(
    font: u32,
    face: u32,
    size: f64,
    color: u32,
    colors: &CdxmlColorTable,
    fonts: &BTreeMap<String, String>,
    line_height: CdxmlLineHeight,
) -> DocumentTextStyle {
    let font = font.to_string();
    let color = color.to_string();
    let run = label_source_run("", face, &font, &color, size, colors, fonts);
    let (line_height, line_height_mode) = match line_height {
        CdxmlLineHeight::Fixed(value) if value > 1.0 => (value, "fixed"),
        CdxmlLineHeight::Variable => (crate::molecule_label_line_advance(size), "variable"),
        _ => (chemdraw_auto_run_line_height(&run, size), "auto"),
    };
    DocumentTextStyle {
        font_family: run.font_family.unwrap_or_else(|| "Arial".to_string()),
        font_size: run.font_size.unwrap_or(size),
        fill: run.fill.unwrap_or_else(|| "#000000".to_string()),
        font_weight: run.font_weight.unwrap_or(400),
        font_style: run.font_style.unwrap_or_else(|| "normal".to_string()),
        underline: run.underline.unwrap_or(false),
        outline: run.outline.unwrap_or(false),
        shadow: run.shadow.unwrap_or(false),
        script: run.script.unwrap_or_else(|| "normal".to_string()),
        line_height: round2(line_height),
        line_height_mode: line_height_mode.to_string(),
    }
}

fn imported_document_layout(
    root: &XmlNode,
    defaults: CdxmlDefaults,
    mut content_page: Page,
) -> Result<(Page, DocumentLayout), String> {
    let page = root.children.iter().find(|child| child.name == "page");
    let width_pages = page
        .and_then(|page| parse_u32(page.attr("WidthPages")))
        .and_then(|value| u16::try_from(value).ok())
        .filter(|value| *value > 0)
        .unwrap_or(1);
    let height_pages = page
        .and_then(|page| parse_u32(page.attr("HeightPages")))
        .and_then(|value| u16::try_from(value).ok())
        .filter(|value| *value > 0)
        .unwrap_or(1);
    let drawing_space = match page
        .and_then(|page| page.attr("DrawingSpace"))
        .unwrap_or("pages")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "poster" | "1" => DrawingSpace::Poster,
        _ => DrawingSpace::Pages,
    };
    let page_overlap = page
        .and_then(|page| parse_f64(page.attr("PageOverlap")))
        .unwrap_or(0.0)
        .max(0.0);
    let default_paper = PaperSize::default();
    let overlap_for = |pages: u16| match drawing_space {
        DrawingSpace::Pages => 0.0,
        DrawingSpace::Poster => page_overlap * f64::from(pages.saturating_sub(1)),
    };
    let horizontal_overlap = overlap_for(width_pages);
    let vertical_overlap = overlap_for(height_pages);
    let page_bounds = page.and_then(|page| parse_bbox(page.attr("BoundingBox")));
    let total_width = page
        .and_then(|page| parse_f64(page.attr("Width")))
        .or_else(|| page_bounds.map(|bbox| bbox[2] - bbox[0]))
        .unwrap_or(default_paper.width * f64::from(width_pages) - horizontal_overlap)
        .max(1.0);
    let total_height = page
        .and_then(|page| parse_f64(page.attr("Height")))
        .or_else(|| page_bounds.map(|bbox| bbox[3] - bbox[1]))
        .unwrap_or(default_paper.height * f64::from(height_pages) - vertical_overlap)
        .max(1.0);
    let paper_width = ((total_width + horizontal_overlap) / f64::from(width_pages)).max(1.0);
    let paper_height = ((total_height + vertical_overlap) / f64::from(height_pages)).max(1.0);

    let magnification_percent = parse_f64(root.attr("Magnification"))
        .map(|value| value / 10.0)
        .filter(|value| (1.0..=999.0).contains(value))
        .unwrap_or(100.0);
    let legacy_splitter_position_ids = page
        .and_then(|page| page.attr("SplitterPositions"))
        .map(|value| {
            value
                .split_whitespace()
                .filter(|part| !part.is_empty())
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let splitters = page
        .into_iter()
        .flat_map(|page| page.direct_children("splitter"))
        .enumerate()
        .map(|(index, splitter)| {
            Ok(crate::PageSplitter {
                id: splitter
                    .attr("id")
                    .filter(|id| !id.trim().is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("page_splitter_{}", index + 1)),
                position: parse_xy(splitter.attr("p")),
                page_definition: crate::PageDefinition::from_cdxml(
                    splitter.attr("PageDefinition"),
                )?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let layout = DocumentLayout {
        drawing_space,
        paper: PaperSize {
            width: round2(paper_width),
            height: round2(paper_height),
        },
        width_pages,
        height_pages,
        auto_paginate: true,
        page_origin: page_bounds.map(|bounds| [bounds[0], bounds[1]]),
        margins: defaults.print_margins,
        page_overlap: round2(page_overlap),
        print_trim_marks: page
            .and_then(|page| parse_cdxml_bool(page.attr("PrintTrimMarks")))
            .unwrap_or(false),
        header: page
            .and_then(|page| page.attr("Header"))
            .unwrap_or("")
            .to_string(),
        header_position: page
            .and_then(|page| parse_f64(page.attr("HeaderPosition")))
            .unwrap_or(36.0)
            .max(0.0),
        footer: page
            .and_then(|page| page.attr("Footer"))
            .unwrap_or("")
            .to_string(),
        footer_position: page
            .and_then(|page| parse_f64(page.attr("FooterPosition")))
            .unwrap_or(36.0)
            .max(0.0),
        magnification_percent,
        page_definition: crate::PageDefinition::from_cdxml(
            page.and_then(|page| page.attr("PageDefinition")),
        )?,
        splitters,
        legacy_splitter_position_ids,
        fix_in_place_extent: parse_xy(root.attr("FixInPlaceExtent")),
        fix_in_place_gap: parse_xy(root.attr("FixInPlaceGap")),
    };
    content_page.width = content_page.width.max(layout.total_width());
    content_page.height = content_page.height.max(layout.total_height());
    Ok((content_page, layout))
}

// Table contents are associated with their cell page before scene import.
// Give anonymous or reused page IDs a stable identity in both the native
// table and its retained source tree. Never renumber the contents themselves.
fn normalize_table_page_ids(root: &mut XmlNode) -> Result<(), String> {
    fn visit(
        node: &mut XmlNode,
        reserved: &mut BTreeSet<u32>,
        seen: &mut BTreeSet<u32>,
        next: &mut u32,
    ) -> Result<(), String> {
        let table = node.is("table");
        for child in &mut node.children {
            if table && child.is("page") {
                let id = child.attr("id").and_then(|id| id.parse::<u32>().ok());
                if !id.is_some_and(|id| id != 0 && seen.insert(id)) {
                    while !reserved.insert(*next) {
                        *next = next.checked_add(1).ok_or("no free CDXML table page ID")?;
                    }
                    seen.insert(*next);
                    child.attrs.insert("id".into(), next.to_string());
                }
            }
            if !child.children.is_empty() {
                visit(child, reserved, seen, next)?;
            }
        }
        Ok(())
    }
    let nodes = descendants(root);
    if !nodes.iter().any(|node| node.is("table")) {
        return Ok(());
    }
    let mut reserved = nodes.into_iter()
        .filter_map(|node| node.attr("id")?.parse::<u32>().ok())
        .collect();
    visit(root, &mut reserved, &mut BTreeSet::new(), &mut 1)
}

pub fn parse_cdxml_document(cdxml: &str, title: Option<&str>) -> Result<ChemSemaDocument, String> {
    let mut root = parse_xml_tree(cdxml)?;
    normalize_table_page_ids(&mut root)?;
    normalize_repeated_text_objects(&mut root)?;
    validate_external_connection_values(&root)?;
    validate_bio_shape_nodes(&root)?;
    let source_tree = interchange_object_from_xml(&root);
    let defaults = cdxml_defaults(&root);
    let colors = CdxmlColorTable::from_cdxml(&root);
    let fonts = cdxml_font_table(&root);
    let mut represented_atom_attributes = BTreeMap::<String, BTreeSet<String>>::new();
    for owner in descendants(&root) {
        let chemistry = owner
            .attr("SymbolType")
            .and_then(cdxml_symbol_kind)
            .and_then(crate::electron_symbol_chemistry);
        for reference in owner.direct_children("represent") {
            let (Some(object_id), Some(attribute)) =
                (reference.attr("object"), reference.attr("attribute"))
            else {
                continue;
            };
            let attribute = attribute.trim().to_ascii_lowercase();
            if !matches!(attribute.as_str(), "charge" | "radical") {
                continue;
            }
            let represented = represented_atom_attributes
                .entry(object_id.to_string())
                .or_default();
            // A compound electron symbol can visually represent both fields
            // through one CDXML link. Use the shared symbol chemistry before
            // deciding whether an additional automatic atom label is needed.
            for candidate in ["charge", "radical"] {
                if attribute == candidate
                    || chemistry
                        .is_some_and(|value| value.represents_attribute(&attribute, candidate))
                {
                    represented.insert(candidate.to_string());
                }
            }
        }
    }
    let mut styles = default_cdxml_styles(defaults);
    let mut resources = BTreeMap::new();
    let mut objects = Vec::new();

    // Keep an inherited hide on the parent when the original group is intact.
    // After a ChemDraw round trip the only surviving flags can be on n and b.
    fn collect_inherited_hides<'a>(
        node: &'a XmlNode,
        hidden: bool,
        inherited: &mut BTreeSet<&'a str>,
    ) {
        if node.is("fragment") {
            if let Some(id) = node.attr("id").filter(|_| hidden) {
                inherited.insert(id);
            }
            return;
        }
        let hidden = hidden || (node.is("group") && !cdxml_object_visible(node));
        for child in &node.children {
            collect_inherited_hides(child, hidden, inherited);
        }
    }
    let mut inherited_hides = BTreeSet::new();
    collect_inherited_hides(&root, false, &mut inherited_hides);
    let fragments = display_fragments(&root);
    let collapsed_wrapper_positions =
        cdxml_collapsed_wrapper_position_overrides(&root, defaults.bond_length)?;
    let display_fragment_ids: BTreeSet<String> = fragments
        .iter()
        .filter_map(|fragment| fragment.attr("id").map(ToString::to_string))
        .collect();
    let bonded_node_ids = cdxml_bonded_node_ids(&root);
    let mut molecule_index = 1usize;
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    let mut pending_labels = 0;
    for fragment in &fragments {
        let mut node_positions = cdxml_fragment_node_positions(fragment, defaults.bond_length)?;
        if let Some(fragment_id) = fragment.attr("id") {
            for node in fragment.direct_children("n") {
                let Some(node_id) = node.attr("id") else {
                    continue;
                };
                if let Some(position) =
                    collapsed_wrapper_positions.get(&(fragment_id.to_string(), node_id.to_string()))
                {
                    node_positions.insert(node_id.to_string(), *position);
                }
            }
        }
        let Some(bbox) = cdxml_fragment_bbox(fragment, defaults.bond_length, &node_positions)
        else {
            continue;
        };
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        crate::glyph_kernel::prepare_label_heap(
            &mut pending_labels,
            fragment
                .direct_children("n")
                .filter(|node| node.direct_children("t").next().is_some())
                .count(),
        );
        let Some(resource) = normalize_fragment(
            fragment,
            bbox,
            &node_positions,
            defaults,
            &colors,
            &fonts,
            &represented_atom_attributes,
        )?
        else {
            continue;
        };
        let parts_hidden = fragment.direct_children("n").next().is_some()
            && fragment.direct_children("n").chain(fragment.direct_children("b"))
                .all(|part| !cdxml_object_visible(part));
        let inherited = fragment.attr("id").is_some_and(|id| inherited_hides.contains(id));
        let fragment_visible = cdxml_object_visible(fragment) && (inherited || !parts_hidden);
        for component in split_cdxml_fragment_components(resource, bbox) {
            let resource_id = format!("mol_{:03}", molecule_index);
            // Preserve the authored origin even when an invalid coordinate
            // was read as zero. Hit testing must still include those nodes.
            let mut left = 0.0_f64;
            let mut top = 0.0_f64;
            let mut right = component.bbox_abs[2] - component.bbox_abs[0];
            let mut bottom = component.bbox_abs[3] - component.bbox_abs[1];
            for node in &component.fragment.nodes {
                let point = node.point();
                left = left.min(point.x);
                top = top.min(point.y);
                right = right.max(point.x);
                bottom = bottom.max(point.y);
            }
            let component_meta = cdxml_fragment_component_meta(
                fragment.attr("id"),
                component.component_index,
                component.component_count,
            );
            resources.insert(
                resource_id.clone(),
                Resource {
                    resource_type: "molecule_fragment2d".to_string(),
                    encoding: "chemsema.molecule.fragment2d".to_string(),
                    data: ResourceData::fragment(component.fragment),
                    meta: component_meta.clone(),
                },
            );
            objects.push(SceneObject {
                id: format!("obj_mol_{:03}", molecule_index),
                object_type: "molecule".to_string(),
                name: format!("molecule {}", molecule_index),
                visible: fragment_visible,
                locked: false,
                z_index: parse_i32(fragment.attr("Z")).unwrap_or(10),
                transform: Transform {
                    translate: [round2(component.bbox_abs[0]), round2(component.bbox_abs[1])],
                    rotate: 0.0,
                    scale: [1.0, 1.0],
                },
                style_ref: Some("style_molecule_default".to_string()),
                link_policy: Default::default(),
                meta: component_meta,
                payload: ObjectPayload {
                    resource_ref: Some(resource_id),
                    bbox: Some([
                        round2(left),
                        round2(top),
                        round2(right - left),
                        round2(bottom - top),
                    ]),
                    spectrum: None,
                    geometry: None,
                    constraint: None,
                    table: None,
                    stoichiometry_grid: None,
                    gel_electrophoresis: None,
                    plasmid_map: None,
                    bio_shape: None,
                    extra: BTreeMap::new(),
                },
                children: Vec::new(),
            });
            molecule_index += 1;
        }
    }
    let generic_root = generic_scene_import_root(&root);
    append_line_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_curve_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_shape_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_orbital_shape_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_table_shape_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_tlc_plate_shape_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_gel_electrophoresis_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_bio_shape_objects(&generic_root, &mut objects, &mut styles, defaults, &colors);
    append_plasmid_map_objects(&root, &mut objects, &mut styles, defaults, &colors);
    append_spectrum_objects(
        &generic_root,
        &mut objects,
        &mut styles,
        defaults,
        &colors,
        &fonts,
    )?;
    append_embedded_image_objects(&generic_root, &mut objects, &mut resources);
    append_bracket_objects(&generic_root, &mut objects, defaults, &colors, &fonts);
    append_text_objects(
        &generic_root,
        &mut objects,
        &mut styles,
        defaults,
        &colors,
        &fonts,
        &display_fragment_ids,
        &bonded_node_ids,
    );
    append_synthesized_enhanced_stereo_text_objects(
        &generic_root,
        &mut objects,
        &mut styles,
        defaults,
        &colors,
        &fonts,
        &display_fragment_ids,
    );
    associate_table_cell_contents(&generic_root, &mut objects);
    append_geometry_constraint_objects(
        &generic_root,
        &mut objects,
        &resources,
        &mut styles,
        defaults,
        &colors,
        &fonts,
    );
    let reaction_schemes =
        import_reactions_and_stoichiometry_grids(&root, &mut objects, defaults, &colors, &fonts);
    let (chemical_properties, chemical_property_links) =
        import_chemical_properties(&root, &objects, &resources);
    let mut logical_objects =
        import_logical_objects(&root, &objects, &resources, &reaction_schemes, &colors);
    import_logical_objects::restore_lone_pair_links(
        &root,
        &mut logical_objects,
        &mut objects,
        &resources,
    );
    import_logical_objects::restore_symbol_effects(&mut logical_objects, &objects, &mut resources);
    apply_cdxml_groups(&root, &mut objects);
    let label_style = imported_document_text_style(
        defaults.label_font,
        defaults.label_face,
        defaults.label_size,
        defaults.color,
        &colors,
        &fonts,
        defaults
            .label_line_height
            .or(defaults.line_height)
            .unwrap_or(CdxmlLineHeight::Variable),
    );
    let caption_style = imported_document_text_style(
        defaults.caption_font,
        defaults.caption_face,
        defaults.caption_size,
        defaults.color,
        &colors,
        &fonts,
        defaults
            .caption_line_height
            .or(defaults.line_height)
            .unwrap_or(CdxmlLineHeight::Auto),
    );
    let content_page = page_from_objects(&objects, colors.background());
    let (page, layout) = imported_document_layout(&root, defaults, content_page)?;
    let mut document = ChemSemaDocument {
        format: FormatInfo {
            name: "chemsema".to_string(),
            version: "0.2".to_string(),
            unit: "pt".to_string(),
        },
        document: DocumentInfo {
            id: "doc_cdxml_import".to_string(),
            title: title.unwrap_or("Imported CDXML").to_string(),
            page,
            layout,
            meta: json!({
                "createdBy": "chemsema",
                "sourceFormat": "cdxml",
                "nativeImport": true,
                "import": {
                    "cdxml": {
                        "defaults": {
                            "bondLength": defaults.bond_length,
                            "lineWidth": defaults.line_width,
                            "boldWidth": defaults.bold_width,
                            "hashSpacing": defaults.hash_spacing,
                            "bondSpacing": defaults.bond_spacing,
                            "marginWidth": defaults.margin_width,
                            "chainAngle": defaults.chain_angle,
                            "labelStyle": label_style,
                            "captionStyle": caption_style,
                            "labelJustification": defaults.label_justification.as_cdxml(),
                            "captionJustification": defaults.caption_justification.as_cdxml(),
                            "lineHeight": empty_as_null(root.attr("LineHeight")),
                            "labelLineHeight": empty_as_null(root.attr("LabelLineHeight")),
                            "captionLineHeight": empty_as_null(root.attr("CaptionLineHeight")),
                            "fractionalWidths": defaults.fractional_widths,
                            "interpretChemically": defaults.interpret_chemically,
                            "showAtomQuery": defaults.show_atom_query,
                            "showAtomStereo": defaults.show_atom_stereo,
                            "showAtomEnhancedStereo": defaults.show_atom_enhanced_stereo,
                            "showAtomNumber": defaults.show_atom_number,
                            "showResidueID": defaults.show_residue_id,
                            "showBondQuery": defaults.show_bond_query,
                            "showBondRxn": defaults.show_bond_rxn,
                            "showBondStereo": defaults.show_bond_stereo,
                            "showTerminalCarbonLabels": defaults.show_terminal_carbon_labels,
                            "showNonTerminalCarbonLabels": defaults.show_non_terminal_carbon_labels,
                            "hideImplicitHydrogens": defaults.hide_implicit_hydrogens,
                            "printMargins": defaults.print_margins,
                            "foregroundColor": colors.foreground(),
                        }
                    }
                },
            }),
        },
        style: DocumentStyleInfo {
            preset: "default".to_string(),
            defaults: BTreeMap::from([
                ("bondLength".to_string(), defaults.bond_length),
                ("chainAngle".to_string(), defaults.chain_angle),
                ("lineWidth".to_string(), defaults.line_width),
                ("boldWidth".to_string(), defaults.bold_width),
                (
                    "wedgeWidth".to_string(),
                    cdxml_import_wedge_width(defaults.line_width, defaults.bold_width),
                ),
                ("hashSpacing".to_string(), defaults.hash_spacing),
                ("bondSpacing".to_string(), defaults.bond_spacing),
                ("marginWidth".to_string(), defaults.margin_width),
                ("graphicLineWidth".to_string(), defaults.line_width),
            ]),
            label_style,
            caption_style,
        },
        styles,
        objects,
        links: Vec::new(),
        orders: Default::default(),
        logical_objects,
        reaction_schemes,
        chemical_properties,
        resources,
        interchange: BTreeMap::from([(
            "cdxml".to_string(),
            InterchangeDocument {
                format: "cdxml".to_string(),
                version: root.attr("ChemDrawVersion").map(ToString::to_string),
                root: source_tree,
            },
        )]),
    };
    document
        .links
        .extend(annotation_basis_links(&document.objects));
    normalize_imported_annotation_displays(&mut document);
    document.links.extend(chemical_property_links);
    let linked_scene_ids = document
        .links
        .iter()
        .filter(|relation| relation.kind == "chemical-property-display")
        .flat_map(|relation| relation.endpoints.iter())
        .map(|endpoint| endpoint.entity_id.clone())
        .collect::<BTreeSet<_>>();
    for entity_id in linked_scene_ids {
        if let Some(object) = document.find_scene_object_mut(&entity_id) {
            object.link_policy = crate::LinkPolicy::Linked;
        }
    }
    crate::normalize_text_object_payloads(&mut document);
    crate::normalize_shape_object_payloads(&mut document);
    crate::normalize_arrow_object_payloads(&mut document);
    crate::normalize_fragment_label_payloads(&mut document);
    restore_authored_multiline_character_attachment_geometry(&mut document);
    infer_nmr_assignment_nucleus(&mut document);
    Ok(document)
}

fn infer_nmr_assignment_nucleus(document: &mut ChemSemaDocument) {
    let text = document
        .scene_objects()
        .into_iter()
        .filter(|object| object.object_type == "text")
        .filter_map(|object| object.payload.extra.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n");
    let nucleus = if text.contains("ChemNMR 13C Estimation")
        || text.contains("Protocol of the C-13 NMR Prediction")
    {
        crate::NmrNucleus::Carbon13
    } else if text.contains("ChemNMR 1H Estimation")
        || text.contains("Protocol of the H-1 NMR Prediction")
    {
        crate::NmrNucleus::Hydrogen1
    } else {
        return;
    };
    for resource in document.resources.values_mut() {
        let Some(fragment) = resource.data.as_fragment_mut() else {
            continue;
        };
        for assignment in fragment
            .nodes
            .iter_mut()
            .flat_map(|node| node.nmr_assignments.iter_mut())
        {
            if assignment.nucleus == crate::NmrNucleus::Unknown {
                assignment.nucleus = nucleus;
            }
        }
    }
}

fn restore_authored_multiline_character_attachment_geometry(document: &mut ChemSemaDocument) {
    fn collect_resource_origins(
        objects: &[SceneObject],
        parent: [f64; 2],
        origins: &mut BTreeMap<String, [f64; 2]>,
    ) {
        for object in objects {
            let origin = [
                parent[0] + object.transform.translate[0],
                parent[1] + object.transform.translate[1],
            ];
            if let Some(resource_ref) = object.payload.resource_ref.as_ref() {
                origins.insert(resource_ref.clone(), origin);
            }
            collect_resource_origins(&object.children, origin, origins);
        }
    }

    let mut origins = BTreeMap::new();
    collect_resource_origins(&document.objects, [0.0, 0.0], &mut origins);
    for (resource_id, resource) in &mut document.resources {
        let Some(origin) = origins.get(resource_id).copied() else {
            continue;
        };
        let Some(fragment) = resource.data.as_fragment_mut() else {
            continue;
        };
        for node in &mut fragment.nodes {
            let has_character_attachment = fragment.bonds.iter().any(|bond| {
                (bond.begin == node.id
                    && bond
                        .meta
                        .pointer("/endpointAttachments/begin/characterIndex")
                        .is_some())
                    || (bond.end == node.id
                        && bond
                            .meta
                            .pointer("/endpointAttachments/end/characterIndex")
                            .is_some())
            });
            let Some(label) = node.label.as_mut().filter(|label| {
                has_character_attachment
                    && label
                        .source_text
                        .as_deref()
                        .unwrap_or(&label.text)
                        .contains('\n')
            }) else {
                continue;
            };
            let imported = label.meta.pointer("/import/cdxml");
            let text_position = imported
                .and_then(|value| value.get("textPosition"))
                .and_then(Value::as_array)
                .filter(|values| values.len() >= 2)
                .and_then(|values| Some([values[0].as_f64()?, values[1].as_f64()?]));
            let imported_bbox = imported
                .and_then(|value| value.get("boundingBox"))
                .and_then(Value::as_array)
                .filter(|values| values.len() >= 4)
                .and_then(|values| {
                    Some([
                        values[0].as_f64()?,
                        values[1].as_f64()?,
                        values[2].as_f64()?,
                        values[3].as_f64()?,
                    ])
                });
            if let (Some(current), Some(authored)) = (label.position, text_position) {
                let target = [
                    round2(authored[0] - origin[0]),
                    round2(authored[1] - origin[1]),
                ];
                crate::translate_node_label_geometry(
                    label,
                    target[0] - current[0],
                    target[1] - current[1],
                );
                label.position = Some(target);
            }
            if let Some([x1, y1, x2, y2]) = imported_bbox {
                let bbox = [
                    round2(x1 - origin[0]),
                    round2(y1 - origin[1]),
                    round2(x2 - origin[0]),
                    round2(y2 - origin[1]),
                ];
                label.box_field = Some(bbox);
                label.box_value = Some(bbox);
            }
            let font_size = label
                .font_size
                .unwrap_or(crate::DEFAULT_MOLECULE_LABEL_FONT_SIZE_PT);
            let margin_width = label
                .meta
                .pointer("/import/cdxml/marginWidth")
                .and_then(Value::as_f64)
                .unwrap_or(crate::DEFAULT_BOND_MARGIN_WIDTH_PT.value());
            let mut glyph_start = label.position.unwrap_or(node.position);
            if matches!(label.align.as_deref(), Some("right" | "center")) {
                if let Some(bbox) = label.bbox() {
                    glyph_start[0] = bbox[0];
                }
            }
            let geometry = crate::glyph_kernel::build_label_glyph_geometry_with_profile(
                if label.line_runs.is_empty() {
                    &label.runs
                } else {
                    &[]
                },
                &label.line_runs,
                glyph_start,
                label.bbox(),
                font_size,
                label
                    .line_height
                    .unwrap_or_else(|| crate::molecule_label_line_advance(font_size)),
                &label.line_advances,
                node.position,
                crate::GlyphClipProfile::from_margin_width(margin_width),
            );
            label.glyph_polygons = geometry.glyph_polygons;
            label.glyph_clip_polygons = geometry.clip_polygons.into();
            label.glyph_clip_polygon_owners = geometry.clip_polygon_owners;
            label.glyph_axis_contact_count = geometry.axis_contact_count;
        }
    }
}

const CDXML_EDITING_OUTPUT_SCALE: f64 = 1.0;

/// Resolve the position of a parent node from its embedded connection table.
/// CDXML permits nodes that own an embedded fragment to omit `p`: their
/// attachment position is then the external connection point of that fragment.
/// When that point also omits `p`, its incident bond continues the direction of
/// the adjacent, positioned bond by one document bond length.
///
#[derive(Debug)]
struct CdxmlFragmentComponent {
    fragment: MoleculeFragment,
    bbox_abs: [f64; 4],
    component_index: usize,
    component_count: usize,
}

fn generic_scene_import_root(root: &XmlNode) -> XmlNode {
    let mut copy = root.clone();
    remove_specialized_scene_children(&mut copy);
    copy
}

fn remove_specialized_scene_children(node: &mut XmlNode) {
    let gel_owner = node.is("gepplate") || node.is("gepband");
    node.children.retain(|child| {
        // ChemDraw stores gel-band labels and leaders as generated caches beside
        // the editable lane and band parameters. The gel renderer draws the
        // visible label and leader from those parameters.
        let generated_gel_marker = gel_owner
            && child.is("marker")
            && child
                .attr("Name")
                .is_some_and(|name| name.eq_ignore_ascii_case("marker"))
            && child
                .attr("TagType")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("unknown"))
            && child
                .children
                .iter()
                .all(|part| part.is("t") || part.is("arrow"));
        !child.is("plasmidmap") && !generated_gel_marker
    });
    for child in &mut node.children {
        remove_specialized_scene_children(child);
    }
}

#[cfg(test)]
mod interchange_tests {
    use super::*;

    #[test]
    fn legacy_page_reopens_with_the_same_on_paper_positions() {
        let source = r#"<CDXML CreationProgram="ChemSema" BondLength="30"
          BoundingBox="-300 -400 295.276 441.89">
          <page id="1" BoundingBox="-300 -400 295.276 441.89"
            Width="595.276" Height="841.89" WidthPages="1" HeightPages="1">
            <fragment id="2"><n id="3" p="-100 -80" Element="8"/>
              <n id="4" p="-70 -80"/><b id="5" B="3" E="4"/></fragment>
            <arrow id="6" Tail3D="-60 -50 0" Head3D="20 -50 0" ArrowheadHead="Full"/>
          </page></CDXML>"#;
        let doc = parse_cdxml_document(source, None).unwrap();
        let original = serde_json::to_string(&doc).unwrap();
        for xml in [
            document_to_cdxml(&doc),
            crate::cdx_to_cdxml(&crate::document_to_cdx(&doc).unwrap()).unwrap(),
        ] {
            let reopened = parse_cdxml_document(&xml, None).unwrap();
            assert_eq!(reopened.document.layout.page_origin, Some([0.0, 0.0]));
            let entry = reopened.editable_fragment().unwrap();
            let node = entry
                .fragment
                .nodes
                .iter()
                .find(|n| n.atomic_number == 8)
                .unwrap();
            assert_eq!(
                entry.world_point_for_node(node),
                crate::Point::new(200.0, 320.0)
            );
            assert!(xml.contains(r#"Tail3D="240 350 0""#), "{xml}");
            assert!(xml.contains(r#"Head3D="320 350 0""#), "{xml}");
        }
        assert_eq!(serde_json::to_string(&doc).unwrap(), original);
    }


    #[test]
    fn carbon_labels_follow_explicit_valence_and_atom_annotation_rules() {
        let source = r#"<CDXML BondLength="30" LabelFont="3" LabelSize="10"
          ShowTerminalCarbonLabels="no" ShowNonTerminalCarbonLabels="no">
          <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
          <page id="1"><fragment id="10">
            <n id="1" p="40 40" Element="6" NumHydrogens="0"/>
            <n id="2" p="70 40"/><n id="3" p="25 14.019"/><n id="4" p="25 65.981"/>
            <b id="101" B="1" E="2"/><b id="102" B="1" E="3"/><b id="103" B="1" E="4"/>
          </fragment><fragment id="20">
            <n id="10" p="140 40" Element="6" NumHydrogens="1"/>
            <n id="11" p="170 40"/><n id="12" p="125 14.019"/><n id="13" p="125 65.981"/>
            <b id="111" B="10" E="11"/><b id="112" B="10" E="12"/><b id="113" B="10" E="13"/>
          </fragment><fragment id="30">
            <n id="20" p="40 120" Element="6" Charge="1"/>
            <n id="21" p="70 120"/><n id="22" p="25 94.019"/>
            <b id="121" B="20" E="21"/><b id="122" B="20" E="22"/>
          </fragment><fragment id="40">
            <n id="30" p="140 120" Element="6" Isotope="13"/>
            <n id="31" p="170 120"/><n id="32" p="125 94.019"/>
            <b id="131" B="30" E="31"/><b id="132" B="30" E="32"/>
          </fragment><fragment id="50">
            <n id="40" p="240 120" Element="6" Radical="Doublet"/>
            <n id="41" p="270 120"/><n id="42" p="225 94.019"/>
            <b id="141" B="40" E="41"/><b id="142" B="40" E="42"/>
          </fragment><fragment id="60">
            <n id="50" p="340 120" Element="6" NumHydrogens="2"/>
            <n id="51" p="370 120"/><n id="52" p="325 94.019"/>
            <n id="53" p="325 145.981" Element="62"/>
            <b id="151" B="50" E="51"/><b id="152" B="50" E="52"/>
            <b id="153" B="50" E="53"/>
          </fragment><fragment id="70">
            <n id="60" p="440 120" Element="6" Charge="1"/>
            <n id="61" p="470 120"/><n id="62" p="425 94.019"/>
            <b id="161" B="60" E="61"/><b id="162" B="60" E="62"/>
          </fragment><graphic id="201" GraphicType="Symbol" SymbolType="Plus"
            BoundingBox="438 106 446 114"><represent attribute="Charge" object="60"/></graphic>
          <fragment id="80">
            <n id="70" p="540 120" Element="6" Radical="Doublet"/>
            <n id="71" p="570 120"/><n id="72" p="525 94.019"/>
            <b id="171" B="70" E="71"/><b id="172" B="70" E="72"/>
          </fragment><graphic id="202" GraphicType="Symbol" SymbolType="Electron"
            BoundingBox="538 106 546 114"><represent attribute="Radical" object="70"/></graphic>
          </page></CDXML>"#;
        let document = parse_cdxml_document(source, Some("automatic carbon labels"))
            .expect("automatic carbon labels import");
        let nodes = document
            .resources
            .values()
            .filter_map(|resource| resource.data.as_fragment())
            .flat_map(|fragment| fragment.nodes.iter())
            .map(|node| (node.id.as_str(), node))
            .collect::<BTreeMap<_, _>>();
        let source_text = |id: &str| {
            let label = nodes[id].label.as_ref().expect("generated carbon label");
            assert_eq!(
                label
                    .meta
                    .pointer("/carbonValenceLabel/source")
                    .and_then(Value::as_str),
                Some("cdxml-generated")
            );
            label
                .source_text
                .as_deref()
                .unwrap_or(label.text.as_str())
                .to_string()
        };
        assert_eq!(source_text("1"), "C");
        assert!(nodes["10"].label.is_none());
        assert_eq!(source_text("20"), "CH+");
        assert_eq!(source_text("30"), "13CH2");
        assert_eq!(source_text("40"), "CH•");
        assert!(nodes["50"].label.is_none());
        assert!(nodes["60"].label.is_none());
        assert!(nodes["70"].label.is_none());
        let svg = crate::document_to_svg(&document);
        assert_eq!(
            svg.matches('•').count(),
            2,
            "each direct or represented radical must render exactly once: {svg}"
        );

        let saved = document_to_cdxml(&document);
        assert!(!saved.contains("carbonValenceLabel"));
        assert!(
            !saved.contains("<t"),
            "automatic display labels must not alter interchange: {saved}"
        );
    }

    #[test]
    fn repeated_text_id_parts_merge_once_and_empty_parts_are_no_ops() {
        let source = r#"<CDXML BondLength="14.4">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1">
    <t id="50" p="10 20" Justification="Left" InterpretChemically="no">
      <s font="3" size="10" face="0">first</s>
    </t>
    <t id="50" p="10 20" Justification="Left" InterpretChemically="no">
      <s font="3" size="10" face="2"> second</s>
    </t>
    <t id="50" p="10 20" Justification="Left" InterpretChemically="no"/>
  </page>
</CDXML>"#;
        let document = parse_cdxml_document(source, Some("repeated text"))
            .expect("compatible repeated text parts normalize");
        let texts = document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Text)
            .collect::<Vec<_>>();
        assert_eq!(texts.len(), 1);
        assert_eq!(
            texts[0].payload.extra.get("text").and_then(Value::as_str),
            Some("first second")
        );
        assert_eq!(
            texts[0]
                .payload
                .extra
                .get("runs")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );

        let saved = document_to_cdxml(&document);
        let saved_root = parse_xml_tree(&saved).expect("exported CDXML parses");
        let saved_parts = descendants(&saved_root)
            .into_iter()
            .filter(|node| node.is("t") && node.attr("id") == Some("50"))
            .collect::<Vec<_>>();
        assert_eq!(saved_parts.len(), 1, "{saved}");
        assert_eq!(saved_parts[0].full_text().trim(), "first second");
        let reopened =
            parse_cdxml_document(&saved, Some("reopened")).expect("normalized export reopens");
        assert_eq!(
            reopened
                .scene_objects()
                .into_iter()
                .filter(|object| object.kind() == crate::SceneObjectKind::Text)
                .count(),
            1
        );
    }

    #[test]
    fn repeated_text_id_with_conflicting_object_geometry_is_rejected() {
        let source = r#"<CDXML><page id="1">
          <t id="50" p="10 20"><s>first</s></t>
          <t id="50" p="30 40"><s>second</s></t>
        </page></CDXML>"#;
        let error = parse_cdxml_document(source, Some("conflict"))
            .expect_err("one object id cannot identify two text geometries");
        assert!(error.contains("text id '50'"));
        assert!(error.contains("conflicting 'p' values"));
    }

    #[test]
    fn native_text_replaces_same_identity_text_inside_transparent_fragment() {
        let source = r#"<CDXML><page id="1">
          <fragment id="4"><t id="5" p="20 30"><s>X2</s></t></fragment>
        </page></CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("wrapped text")).expect("wrapped text imports");
        assert_eq!(
            document
                .scene_objects()
                .into_iter()
                .filter(|object| object.kind() == crate::SceneObjectKind::Text)
                .count(),
            1
        );

        let saved = document_to_cdxml(&document);
        let root = parse_xml_tree(&saved).expect("saved CDXML parses");
        assert_eq!(
            descendants(&root)
                .into_iter()
                .filter(|node| node.is("t") && node.attr("id") == Some("5"))
                .count(),
            1,
            "{saved}"
        );
        let reopened =
            parse_cdxml_document(&saved, Some("wrapped text reopened")).expect("text reopens");
        assert_eq!(
            reopened
                .scene_objects()
                .into_iter()
                .filter(|object| object.kind() == crate::SceneObjectKind::Text)
                .count(),
            1
        );
    }

    #[test]
    fn synthesized_enhanced_stereo_display_is_not_an_independent_text_object() {
        let source = r#"<CDXML ShowAtomEnhancedStereo="yes"><page id="1">
          <fragment id="4">
            <n id="5" p="20 30" EnhancedStereoType="Absolute"/>
          </fragment>
        </page></CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("derived stereo")).expect("stereo imports");
        assert_eq!(
            document
                .scene_objects()
                .into_iter()
                .filter(|object| {
                    object.meta.get("synthetic").and_then(Value::as_bool) == Some(true)
                })
                .count(),
            1
        );

        let saved = document_to_cdxml(&document);
        assert!(saved.contains("EnhancedStereoType=\"Absolute\""), "{saved}");
        assert!(!saved.contains(">abs</s>"), "{saved}");
        let reopened =
            parse_cdxml_document(&saved, Some("derived stereo reopened")).expect("stereo reopens");
        assert_eq!(
            reopened
                .scene_objects()
                .into_iter()
                .filter(|object| {
                    object.meta.get("synthetic").and_then(Value::as_bool) == Some(true)
                })
                .count(),
            1
        );
    }

    #[test]
    fn singleton_placeholder_fragment_stays_a_molecule_for_every_producer() {
        let source = r#"<CDXML CreationProgram="ChemDraw 23" BondLength="14.4">
          <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
          <page id="1">
            <fragment id="20" BoundingBox="10 10 25 20">
              <n id="21" p="12 15" NodeType="Unspecified" Warning="Parentheses don't match.">
                <t p="10 18" BoundingBox="10 10 25 20"><s font="3" size="10">(</s></t>
              </n>
            </fragment>
          </page>
        </CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("singleton")).expect("singleton fragment imports");
        assert_eq!(
            document
                .scene_objects()
                .iter()
                .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
                .count(),
            1
        );
        assert!(!document
            .scene_objects()
            .iter()
            .any(|object| object.kind() == crate::SceneObjectKind::Text));
        let fragment = document.resources["mol_001"]
            .data
            .as_fragment()
            .expect("molecule resource");
        assert_eq!(fragment.nodes.len(), 1);
        assert_eq!(
            fragment.nodes[0]
                .label
                .as_ref()
                .map(|label| label.text.as_str()),
            Some("(")
        );

        let saved = document_to_cdxml(&document);
        let reopened =
            parse_cdxml_document(&saved, Some("reopened")).expect("singleton export reopens");
        assert_eq!(
            reopened
                .scene_objects()
                .iter()
                .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
                .count(),
            1
        );
        assert!(!reopened
            .scene_objects()
            .iter()
            .any(|object| object.kind() == crate::SceneObjectKind::Text));
    }

    #[test]
    fn unpositioned_fragment_wrapper_displays_its_collapsed_node_not_its_definition() {
        let source = r#"<CDXML BondLength="14.4"><page id="1">
            <fragment id="20">
              <n id="21" NodeType="Fragment">
              <fragment id="30">
                <n id="31" p="10 10"/>
                <n id="32" p="24.4 10"/>
                <b id="33" B="31" E="32"/>
              </fragment>
              <t><s>Et</s></t>
            </n>
          </fragment>
        </page></CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("wrapper")).expect("embedded fragment imports");
        let molecules = document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
            .collect::<Vec<_>>();
        assert_eq!(molecules.len(), 1);
        assert_eq!(
            molecules[0].meta.get("fragmentId").and_then(Value::as_str),
            Some("20")
        );
        let fragment = molecules[0]
            .payload
            .resource_ref
            .as_ref()
            .and_then(|id| document.resources.get(id))
            .and_then(|resource| resource.data.as_fragment())
            .expect("collapsed wrapper resource");
        assert_eq!(fragment.nodes.len(), 1);
        assert_eq!(fragment.bonds.len(), 0);
        assert_eq!(fragment.nodes[0].id, "21");
        assert_eq!(
            fragment.nodes[0]
                .label
                .as_ref()
                .map(|label| label.text.as_str()),
            Some("Et")
        );

        let saved = document_to_cdxml(&document);
        assert_eq!(
            saved.matches("id=\"30\"").count(),
            1,
            "the node-owned definition remains nested exactly once: {saved}"
        );
        assert!(
            saved.contains("id=\"20\"") && saved.contains(">Et</s>"),
            "the displayed collapsed wrapper and its label remain available: {saved}"
        );
        let reopened =
            parse_cdxml_document(&saved, Some("reopened wrapper")).expect("saved CDXML reopens");
        let reopened_molecules = reopened
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
            .collect::<Vec<_>>();
        assert_eq!(reopened_molecules.len(), 1);
        let reopened_fragment = reopened_molecules[0]
            .payload
            .resource_ref
            .as_ref()
            .and_then(|id| reopened.resources.get(id))
            .and_then(|resource| resource.data.as_fragment())
            .expect("reopened collapsed wrapper resource");
        assert_eq!(reopened_fragment.nodes.len(), 1);
        assert_eq!(reopened_fragment.bonds.len(), 0);
        let saved_again = document_to_cdxml(&reopened);
        assert_eq!(saved_again.matches("id=\"30\"").count(), 1);
    }

    #[test]
    fn unpositioned_collapsed_wrappers_use_chemdraw_page_grid() {
        let source = r#"<CDXML BondLength="30"><page id="1">
            <fragment id="20"><n id="21" NodeType="Fragment"><fragment id="22">
              <n id="23" p="100 100"/><n id="24" p="130 100"/><b id="25" B="23" E="24"/>
            </fragment><t><s>A</s></t></n></fragment>
            <fragment id="30"><n id="31" NodeType="Fragment"><fragment id="32">
              <n id="33" p="200 100"/><n id="34" p="230 100"/><b id="35" B="33" E="34"/>
            </fragment><t><s>B</s></t></n></fragment>
            <fragment id="40"><n id="41" NodeType="Fragment"><fragment id="42">
              <n id="43" p="300 100"/><n id="44" p="330 100"/><b id="45" B="43" E="44"/>
            </fragment><t><s>C</s></t></n></fragment>
            <fragment id="50"><n id="51" NodeType="Fragment"><fragment id="52">
              <n id="53" p="400 100"/><n id="54" p="430 100"/><b id="55" B="53" E="54"/>
            </fragment><t><s>D</s></t></n></fragment>
          </page></CDXML>"#;
        let document = parse_cdxml_document(source, Some("collapsed grid")).expect("CDXML");
        let positions = document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
            .map(|object| {
                let fragment = object
                    .payload
                    .resource_ref
                    .as_ref()
                    .and_then(|id| document.resources.get(id))
                    .and_then(|resource| resource.data.as_fragment())
                    .expect("fragment");
                [
                    round2(object.transform.translate[0] + fragment.nodes[0].position[0]),
                    round2(object.transform.translate[1] + fragment.nodes[0].position[1]),
                ]
            })
            .collect::<Vec<_>>();
        assert_eq!(
            positions,
            vec![[0.0, 0.0], [0.0, 30.0], [0.0, 60.0], [30.0, 45.0]]
        );
    }

    #[test]
    fn single_collapsed_pair_uses_direct_node_order_not_nested_or_bond_direction() {
        let wrapper_first = r#"<CDXML BondLength="30"><page id="1"><fragment id="20">
          <n id="21" NodeType="Fragment"><fragment id="22">
            <n id="23" p="312.47 307.2"/><n id="24" NodeType="ExternalConnectionPoint"/>
            <b id="25" B="24" E="23"/>
          </fragment><t><s>R</s></t></n>
          <n id="28" p="300 300" NodeType="GenericNickname"><t p="300 300"><s>M</s></t></n>
          <b id="29" B="21" E="28"/>
        </fragment></page></CDXML>"#;
        let positioned_first = r#"<CDXML BondLength="30"><page id="1"><fragment id="20">
          <n id="28" p="300 300" NodeType="GenericNickname"><t p="300 300"><s>M</s></t></n>
          <n id="21" NodeType="Fragment"><fragment id="22">
            <n id="23" p="287.53 292.8"/><n id="24" NodeType="ExternalConnectionPoint"/>
            <b id="25" B="24" E="23"/>
          </fragment><t><s>R</s></t></n>
          <b id="29" B="28" E="21"/>
        </fragment></page></CDXML>"#;

        for (source, expected) in [
            (wrapper_first, [("21", [0.0, 0.0]), ("28", [30.0, 0.0])]),
            (
                positioned_first,
                [("21", [330.0, 300.0]), ("28", [300.0, 300.0])],
            ),
        ] {
            let document = parse_cdxml_document(source, Some("single collapsed pair"))
                .expect("single pair CDXML");
            let object = document
                .scene_objects()
                .into_iter()
                .find(|object| object.kind() == crate::SceneObjectKind::Molecule)
                .expect("molecule");
            let fragment = object
                .payload
                .resource_ref
                .as_ref()
                .and_then(|id| document.resources.get(id))
                .and_then(|resource| resource.data.as_fragment())
                .expect("fragment");
            let actual = fragment
                .nodes
                .iter()
                .map(|node| {
                    (
                        node.id.as_str(),
                        [
                            round2(object.transform.translate[0] + node.position[0]),
                            round2(object.transform.translate[1] + node.position[1]),
                        ],
                    )
                })
                .collect::<BTreeMap<_, _>>();
            for (node_id, point) in expected {
                assert_eq!(actual[node_id], point, "node {node_id}");
            }
        }
    }

    #[test]
    fn unedited_generated_collapsed_position_stays_automatic_on_export() {
        let source = r#"<CDXML BondLength="30"><page id="1"><fragment id="20">
          <n id="21" NodeType="Fragment"><fragment id="22"><n id="23" p="40 50"/></fragment>
            <t><s>R</s></t>
          </n>
        </fragment></page></CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("automatic collapsed position")).expect("CDXML");
        let saved = document_to_cdxml(&document);
        let root = parse_xml_tree(&saved).expect("saved XML");
        let wrapper = descendants(&root)
            .into_iter()
            .find(|node| node.is("n") && node.attr("id") == Some("21"))
            .expect("wrapper node");
        assert_eq!(wrapper.attr("p"), None);
    }

    #[test]
    fn moved_generated_collapsed_position_becomes_explicit_on_export() {
        let source = r#"<CDXML BondLength="30"><page id="1"><fragment id="20">
          <n id="21" NodeType="Fragment"><fragment id="22"><n id="23" p="40 50"/></fragment>
            <t><s>R</s></t>
          </n>
        </fragment></page></CDXML>"#;
        let mut document =
            parse_cdxml_document(source, Some("moved collapsed position")).expect("CDXML");
        let resource_id = document
            .scene_objects()
            .into_iter()
            .find(|object| object.kind() == crate::SceneObjectKind::Molecule)
            .and_then(|object| object.payload.resource_ref.clone())
            .expect("molecule resource");
        let fragment = document
            .resources
            .get_mut(&resource_id)
            .and_then(|resource| resource.data.as_fragment_mut())
            .expect("fragment");
        fragment
            .nodes
            .iter_mut()
            .find(|node| node.id == "21")
            .expect("wrapper node")
            .position[0] += 5.0;

        let saved = document_to_cdxml(&document);
        let root = parse_xml_tree(&saved).expect("saved XML");
        let wrapper = descendants(&root)
            .into_iter()
            .find(|node| node.is("n") && node.attr("id") == Some("21"))
            .expect("wrapper node");
        assert!(wrapper.attr("p").is_some());
    }

    #[test]
    fn collapsed_wrapper_grid_uses_a_single_parent_bond_anchor() {
        let source = r#"<CDXML BondLength="30"><page id="1">
            <fragment id="20"><n id="21" NodeType="Fragment"><fragment id="22">
              <n id="23" p="10 10"/>
            </fragment><t><s>A</s></t></n></fragment>
            <fragment id="30">
              <n id="31" NodeType="Fragment"><fragment id="32"><n id="33" p="20 20"/></fragment>
                <t><s>Anchor</s></t>
              </n>
              <n id="38" p="100 100"/>
              <b id="39" B="38" E="31"/>
            </fragment>
            <fragment id="40"><n id="41" NodeType="Fragment"><fragment id="42">
              <n id="43" p="30 30"/>
            </fragment><t><s>C</s></t></n></fragment>
          </page></CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("anchored collapsed grid")).expect("CDXML");
        let mut positions = BTreeMap::new();
        for object in document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
        {
            let fragment_id = object
                .meta
                .get("fragmentId")
                .and_then(Value::as_str)
                .expect("fragment id")
                .to_string();
            let fragment = object
                .payload
                .resource_ref
                .as_ref()
                .and_then(|id| document.resources.get(id))
                .and_then(|resource| resource.data.as_fragment())
                .expect("fragment");
            for node in &fragment.nodes {
                positions.insert(
                    (fragment_id.clone(), node.id.clone()),
                    [
                        round2(object.transform.translate[0] + node.position[0]),
                        round2(object.transform.translate[1] + node.position[1]),
                    ],
                );
            }
        }
        assert_eq!(
            positions[&("20".to_string(), "21".to_string())],
            [100.0, 130.0]
        );
        assert_eq!(
            positions[&("30".to_string(), "31".to_string())],
            [130.0, 100.0]
        );
        assert_eq!(
            positions[&("40".to_string(), "41".to_string())],
            [130.0, 130.0]
        );
    }

    #[test]
    fn collapsed_wrapper_grid_moves_a_last_anchor_to_chemdraw_origin() {
        let source = r#"<CDXML BondLength="30"><page id="1">
            <fragment id="20"><n id="21" NodeType="Fragment"><fragment id="22">
              <n id="23" p="10 10"/>
            </fragment><t><s>A</s></t></n></fragment>
            <fragment id="30">
              <n id="31" NodeType="Fragment"><fragment id="32"><n id="33" p="20 20"/></fragment>
                <t><s>Anchor</s></t>
              </n>
              <n id="38" p="100 100"/>
              <b id="39" B="38" E="31"/>
            </fragment>
          </page></CDXML>"#;
        let document =
            parse_cdxml_document(source, Some("last anchored collapsed grid")).expect("CDXML");
        let mut positions = BTreeMap::new();
        for object in document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Molecule)
        {
            let fragment_id = object
                .meta
                .get("fragmentId")
                .and_then(Value::as_str)
                .expect("fragment id")
                .to_string();
            let fragment = object
                .payload
                .resource_ref
                .as_ref()
                .and_then(|id| document.resources.get(id))
                .and_then(|resource| resource.data.as_fragment())
                .expect("fragment");
            for node in &fragment.nodes {
                positions.insert(
                    (fragment_id.clone(), node.id.clone()),
                    [
                        round2(object.transform.translate[0] + node.position[0]),
                        round2(object.transform.translate[1] + node.position[1]),
                    ],
                );
            }
        }
        assert_eq!(
            positions[&("20".to_string(), "21".to_string())],
            [60.0, 0.0]
        );
        assert_eq!(positions[&("30".to_string(), "31".to_string())], [0.0, 0.0]);
    }

    #[test]
    fn cdxml_unmodeled_official_fields_and_objects_roundtrip_through_ccjs() {
        let source = r#"<CDXML CreationProgram="ChemDraw 23" CreationDate="20260723090000" BoundingBox="0 0 120 80">
  <page id="1" BoundingBox="0 0 120 80" Width="120" Height="80">
    <annotation id="2" Keyword="source" Content="confidential" />
  </page>
</CDXML>"#;
        let mut document = parse_cdxml_document(source, Some("fields")).expect("CDXML parses");
        let tree = document
            .interchange
            .get_mut("cdxml")
            .expect("source tree is stored");
        assert_eq!(tree.root.properties["CreationDate"].value, "20260723090000");
        tree.root.properties.get_mut("CreationDate").unwrap().value = "20260723100000".to_string();

        let saved = document_to_cdxml(&document);
        assert!(saved.contains("CreationDate=\"20260723100000\""));
        assert!(saved.contains("<annotation"));
        assert!(saved.contains("Keyword=\"source\""));
        assert!(saved.contains("Content=\"confidential\""));
    }

    #[test]
    fn native_constraint_imports_as_one_live_annotation_and_roundtrips_through_cdx() {
        let source = r#"<CDXML BondLength="14.4" LineWidth="0.6" HashSpacing="2.5">
  <colortable><color r="1" g="1" b="1"/><color r="0" g="0" b="0"/></colortable>
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1">
    <fragment id="10"><n id="101" p="40 40"/><n id="102" p="60 40"/><b id="103" B="101" E="102"/></fragment>
    <constraint id="201" ConstraintType="Distance" ConstraintMin="0" ConstraintMax="0" BasisObjects="101 102">
      <objecttag TagType="Unknown" Name="distance"><t p="44.37 37.23"><s font="3" size="7.5" color="0">0 Å</s></t></objecttag>
    </constraint>
  </page>
</CDXML>"#;
        let document = parse_cdxml_document(source, Some("distance")).expect("constraint parses");
        let constraints = document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Constraint)
            .collect::<Vec<_>>();
        assert_eq!(constraints.len(), 1);
        assert!(
            constraints[0]
                .payload
                .constraint
                .as_ref()
                .expect("constraint payload")
                .display
                .auto_value
        );
        assert_eq!(
            constraints[0]
                .payload
                .constraint
                .as_ref()
                .expect("constraint payload")
                .display
                .positioning_type,
            crate::AnnotationPositioningType::Auto
        );
        assert!(!document
            .scene_objects()
            .iter()
            .any(|object| object.kind() == crate::SceneObjectKind::Text));
        let saved = document_to_cdxml(&document);
        assert!(saved.contains("<constraint"));
        assert!(saved.contains(">0 Å</s>"));
        assert!(!saved.contains("PositioningType=\"auto\""));

        let cdx = crate::document_to_cdx(&document).expect("constraint exports to CDX");
        let reopened = crate::parse_cdx_document(&cdx, Some("distance")).expect("CDX reopens");
        let reopened_constraint = reopened
            .scene_objects()
            .into_iter()
            .find(|object| object.kind() == crate::SceneObjectKind::Constraint)
            .expect("constraint survives CDX");
        assert_eq!(
            reopened_constraint
                .payload
                .constraint
                .as_ref()
                .expect("constraint payload")
                .basis_entity_ids
                .len(),
            2
        );
    }

    #[test]
    fn edited_constraint_text_imports_as_an_explicit_non_updating_value() {
        let source = r#"<CDXML BondLength="14.4"><page id="1">
          <fragment id="10"><n id="101" p="40 40"/><n id="102" p="60 40"/></fragment>
          <constraint id="201" ConstraintType="Distance" ConstraintMin="0" ConstraintMax="0" BasisObjects="101 102">
            <objecttag TagType="Unknown" Name="distance"><t p="50 35"><s>custom</s></t></objecttag>
          </constraint>
        </page></CDXML>"#;
        let document = parse_cdxml_document(source, Some("edited")).expect("constraint parses");
        let constraint = document
            .scene_objects()
            .into_iter()
            .find_map(|object| object.payload.constraint.as_ref())
            .expect("constraint payload");
        assert!(!constraint.display.auto_value);
        assert_eq!(constraint.display.text_override.as_deref(), Some("custom"));
        let saved = document_to_cdxml(&document);
        assert!(saved.contains(">custom</s>"), "{saved}");
    }

    #[test]
    fn caption_chemical_counts_keep_context_across_styled_runs() {
        // Locally checked against ChemDraw: closing groups and an element
        // before a chemical run trigger a count; whitespace and digits do not.
        for (prefix, expected) in [
            ("N", "subscript"),
            ("(OH)", "subscript"),
            ("[Fe(CN)6]", "subscript"),
            ("{CH2}", "subscript"),
            ("word ", "normal"),
            ("123", "normal"),
        ] {
            let source = format!(
                r#"<CDXML><fonttable><font id="3" name="Arial"/></fonttable><page id="1"><t id="2" p="20 20"><s font="3" size="10" face="0">{prefix}</s><s size="10" face="97">2</s><s size="10" face="0">X</s></t></page></CDXML>"#
            );
            let document = parse_cdxml_document(&source, None).expect("caption parses");
            let caption = document
                .scene_objects()
                .into_iter()
                .find(|object| object.kind() == crate::SceneObjectKind::Text)
                .expect("caption");
            let runs: Vec<LabelRun> =
                serde_json::from_value(caption.payload.extra["runs"].clone()).unwrap();
            assert_eq!(runs.len(), 3, "{prefix}");
            assert_eq!(runs[0].text, prefix);
            assert_eq!(runs[0].script.as_deref(), Some("normal"));
            assert_eq!(runs[1].text, "2");
            assert_eq!(runs[1].script.as_deref(), Some(expected), "{prefix}");
            assert_eq!(runs[1].font_weight, Some(700));
            assert_eq!(runs[1].font_family.as_deref(), Some("Arial"));
            assert_eq!(runs[2].text, "X");
            assert_eq!(runs[2].script.as_deref(), Some("normal"));
        }
    }

    #[test]
    fn doublet_carbon_label_keeps_one_radical_mark_in_chemdraw_text() {
        for (label, radical, expected) in [
            ("CH2", "Doublet", "CH2•"),
            ("CH2•", "Doublet", "CH2•"),
            ("CH2", "None", "CH2"),
        ] {
            let source = format!(
                r#"<CDXML><page id="1"><fragment id="2">
                <n id="3" p="0 0"/><n id="4" p="30 0" NumHydrogens="2" Radical="{radical}">
                <t p="30 0"><s font="3" size="10" face="96">{label}</s></t></n>
                <b id="5" B="3" E="4"/></fragment></page></CDXML>"#
            );
            let mut document = parse_cdxml_document(&source, None).unwrap();
            for _ in 0..2 {
                let saved = document_to_cdxml(&document);
                assert!(saved.contains(&format!("UTF8Text=\"{expected}\"")), "{saved}");
                assert_eq!(saved.matches('•').count(), 2 * expected.matches('•').count());
                document = parse_cdxml_document(&saved, None).unwrap();
            }
        }
    }

    #[test]
    fn attached_electron_already_represents_the_doublet_label() {
        let source = r#"<CDXML><page id="1"><fragment id="2">
            <n id="3" p="0 0"/><n id="4" p="30 0" NumHydrogens="2" Radical="Doublet">
            <t p="30 0"><s font="3" size="10" face="96">CH2</s></t></n>
            <b id="5" B="3" E="4"/></fragment>
            <graphic id="6" GraphicType="Symbol" SymbolType="Electron" BoundingBox="34 0 38 0">
            <represent object="4" attribute="Radical"/></graphic></page></CDXML>"#;
        let document = parse_cdxml_document(source, None).unwrap();
        let saved = document_to_cdxml(&document);
        assert!(saved.contains("SymbolType=\"Electron\""), "{saved}");
        assert!(!saved.contains('•'), "{saved}");
    }

    #[test]
    fn compound_electron_symbols_do_not_duplicate_an_automatic_carbon_label() {
        for (symbol, charge) in [("RadicalCation", 1), ("RadicalAnion", -1)] {
            for attribute in ["Charge", "Radical"] {
                let source = format!(
                    r#"<CDXML><page id="1"><fragment id="2"><n id="3" p="20 20" Charge="{charge}" Radical="Doublet"/><n id="4" p="40 20"/><b id="5" B="3" E="4"/></fragment><graphic id="6" GraphicType="Symbol" SymbolType="{symbol}" BoundingBox="22 20 26 20"><represent object="3" attribute="{attribute}"/></graphic></page></CDXML>"#
                );
                let document = parse_cdxml_document(&source, None).unwrap();
                let node = document
                    .resources
                    .values()
                    .filter_map(|resource| resource.data.as_fragment())
                    .flat_map(|fragment| &fragment.nodes)
                    .find(|node| node.id == "3")
                    .unwrap();
                assert!(
                    node.label.is_none(),
                    "{symbol}/{attribute}: {:?}",
                    node.label
                );
                assert_eq!(node.charge, charge);
                assert_eq!(crate::node_radical_count(node), 1);
            }
        }
        // A charge-only symbol does not represent the separate radical.
        let source = r#"<CDXML><page id="1"><fragment id="2"><n id="3" p="20 20" Charge="1" Radical="Doublet"/><n id="4" p="40 20"/><b id="5" B="3" E="4"/></fragment><graphic id="6" GraphicType="Symbol" SymbolType="Plus" BoundingBox="22 20 26 20"><represent object="3" attribute="Charge"/></graphic></page></CDXML>"#;
        let document = parse_cdxml_document(source, None).unwrap();
        let node = document
            .resources
            .values()
            .filter_map(|resource| resource.data.as_fragment())
            .flat_map(|fragment| &fragment.nodes)
            .find(|node| node.id == "3")
            .unwrap();
        assert!(node
            .label
            .as_ref()
            .is_some_and(|label| label.text.contains('•')));
    }

    #[test]
    fn independent_captions_inside_fragments_survive_without_duplicating_atom_labels() {
        let source = r#"<CDXML><page id="1"><fragment id="2"><n id="3" p="20 20" Element="8"><t id="4" p="16 24"><s>O</s></t></n><n id="5" p="40 20"/><b id="6" B="3" E="5"/><t id="7" p="50 24"><s>+</s></t><group id="8"><t id="9" p="60 24"><s>caption</s></t></group></fragment></page></CDXML>"#;
        let document = parse_cdxml_document(source, None).unwrap();
        let texts = document
            .scene_objects()
            .into_iter()
            .filter(|object| object.kind() == crate::SceneObjectKind::Text)
            .map(|object| object.payload.extra["text"].as_str().unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["+", "caption"]);
        let exported = document_to_cdxml(&document);
        let tree = parse_xml_tree(&exported).unwrap();
        for expected in ["O", "+", "caption"] {
            assert_eq!(
                descendants(&tree)
                    .into_iter()
                    .filter(|node| node.is("t")
                        && node
                            .direct_children("s")
                            .map(|run| run.full_text())
                            .collect::<String>()
                            == expected)
                    .count(),
                1,
                "{expected}: {exported}"
            );
        }
        let reopened = parse_cdxml_document(&exported, None).unwrap();
        assert_eq!(
            reopened
                .scene_objects()
                .into_iter()
                .filter(|object| object.kind() == crate::SceneObjectKind::Text)
                .count(),
            2
        );
    }
}

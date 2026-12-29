mod v3000;
use crate::{
    Bond, BondProperties, BondQueryOrder, BondStereo, BondTopology, ChemSemaDocument, DocumentInfo,
    DocumentLayout, DocumentStyleInfo, RingBondCount,
    DoubleBond, DoubleBondPlacement, FormatInfo, MoleculeFragment, Node, ObjectPayload, Page,
    Resource, ResourceData, SceneObject, Transform,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

const DEFAULT_SDF_BOND_LENGTH_PT: f64 = 54.0;
const SDF_RECORD_SEPARATOR: &str = "$$$$";

#[derive(Debug, Clone)]
struct SdfRecord {
    molblock: String,
    data: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
struct MolAtom {
    x: f64,
    y: f64,
    symbol: String,
    charge: i32,
    properties: crate::AtomProperties,
    valence: Option<i16>,
}

#[derive(Debug, Clone)]
struct MolBond {
    begin: usize,
    end: usize,
    order: u8,
    stereo: u8,
    properties: BondProperties,
}

fn ring_count(code: i16) -> Result<RingBondCount, String> {
    Ok(match code {
        0 => RingBondCount::Unspecified,
        -1 => RingBondCount::NoRingBonds,
        -2 => RingBondCount::AsDrawn,
        2 => RingBondCount::SimpleRing,
        3 => RingBondCount::Fusion,
        4 => RingBondCount::SpiroOrHigher,
        _ => return Err(format!("Unsupported ring bond count: {code}")),
    })
}

fn ring_count_code(count: RingBondCount) -> Option<i16> {
    Some(match count {
        RingBondCount::Unspecified => return None,
        RingBondCount::NoRingBonds => -1,
        RingBondCount::AsDrawn => -2,
        RingBondCount::SimpleRing => 2,
        RingBondCount::Fusion => 3,
        RingBondCount::SpiroOrHigher => 4,
    })
}

fn bond_properties(kind: u8, topology: u8) -> Result<BondProperties, String> {
    use BondQueryOrder::*;
    Ok(BondProperties {
        query_orders: match kind {
            5 => vec![Single, Double],
            6 => vec![Single, Aromatic],
            7 => vec![Double, Aromatic],
            _ => Vec::new(),
        },
        topology: match topology {
            0 => BondTopology::Unspecified,
            1 => BondTopology::Ring,
            2 => BondTopology::Chain,
            _ => return Err(format!("Unsupported bond topology: {topology}")),
        },
        ..Default::default()
    })
}

fn bond_codes(bond: &Bond) -> Result<(u8, u8), String> {
    use BondQueryOrder::*;
    let kind = match bond.properties.query_orders.as_slice() {
        [] => bond.order.clamp(1, 3),
        [Single, Double] | [Double, Single] => 5,
        [Single, Aromatic] | [Aromatic, Single] => 6,
        [Double, Aromatic] | [Aromatic, Double] => 7,
        _ => return Err("Unsupported SDF bond query combination.".into()),
    };
    let topology = match bond.properties.topology {
        BondTopology::Ring => 1,
        BondTopology::Chain => 2,
        BondTopology::Unspecified | BondTopology::RingOrChain => 0,
    };
    Ok((kind, topology))
}

#[derive(Debug, Clone)]
struct Molfile {
    chiral_flag: Option<u8>,
    title: String,
    atoms: Vec<MolAtom>,
    bonds: Vec<MolBond>,
}

pub fn parse_sdf_document(sdf: &str, title: Option<&str>) -> Result<ChemSemaDocument, String> {
    let records = parse_sdf_records(sdf)?;
    if records.is_empty() {
        return Err("SDF contains no molecule records.".to_string());
    }

    let mut resources = BTreeMap::new();
    let mut objects = Vec::new();
    let mut cursor_x = 36.0;
    let mut cursor_y = 36.0;
    let mut row_height: f64 = 0.0;
    let max_row_width = 720.0;

    // Editor targets are document-wide, whereas a mol block numbers atoms locally.
    let (mut node_offset, mut bond_offset) = (0, 0);
    for (index, record) in records.iter().enumerate() {
        let molfile = parse_molfile(&record.molblock)
            .map_err(|error| format!("Record {}: {error}", index + 1))?;
        let (fragment, width, height) =
            molfile_to_fragment(&molfile, record, node_offset, bond_offset);
        node_offset += fragment.nodes.len();
        bond_offset += fragment.bonds.len();
        let resource_id = format!("sdf_mol_{:03}", index + 1);
        if cursor_x > 36.0 && cursor_x + width > max_row_width {
            cursor_x = 36.0;
            cursor_y += row_height + 36.0;
            row_height = 0.0;
        }
        let object_id = format!("obj_sdf_mol_{:03}", index + 1);
        resources.insert(
            resource_id.clone(),
            Resource {
                resource_type: "molecule_fragment2d".to_string(),
                encoding: "chemsema.molecule.fragment2d".to_string(),
                data: ResourceData::fragment(fragment),
                meta: json!({
                    "import": {
                        "sdf": {
                            "recordIndex": index + 1,
                            "title": empty_string_as_null(&molfile.title),
                            "data": record.data,
                        }
                    }
                }),
            },
        );
        objects.push(SceneObject {
            id: object_id,
            object_type: "molecule".to_string(),
            name: if molfile.title.trim().is_empty() {
                format!("molecule {}", index + 1)
            } else {
                molfile.title.trim().to_string()
            },
            visible: true,
            locked: false,
            z_index: 10 + index as i32,
            transform: Transform {
                translate: [round2(cursor_x), round2(cursor_y)],
                rotate: 0.0,
                scale: [1.0, 1.0],
            },
            style_ref: Some("style_molecule_default".to_string()),
            link_policy: Default::default(),
            meta: json!({
                "source": "sdf",
                "recordIndex": index + 1,
                "preserveDisconnectedComponents": true,
            }),
            payload: ObjectPayload {
                resource_ref: Some(resource_id),
                bbox: Some([0.0, 0.0, round2(width), round2(height)]),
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
        cursor_x += width + 36.0;
        row_height = row_height.max(height);
    }

    let page_width = (max_row_width + 36.0).max(cursor_x + 36.0);
    let page_height = (cursor_y + row_height + 36.0).max(360.0);
    Ok(ChemSemaDocument {
        format: FormatInfo {
            name: "chemsema".to_string(),
            version: "0.2".to_string(),
            unit: "pt".to_string(),
        },
        document: DocumentInfo {
            id: "doc_sdf_import".to_string(),
            title: title
                .filter(|value| !value.trim().is_empty())
                .unwrap_or("Imported SDF")
                .to_string(),
            page: Page {
                width: round2(page_width),
                height: round2(page_height),
                background: "#ffffff".to_string(),
            },
            layout: DocumentLayout::default(),
            meta: json!({
                "import": {
                    "sdf": {
                        "recordCount": records.len(),
                    }
                }
            }),
        },
        style: DocumentStyleInfo::default(),
        styles: default_sdf_styles(),
        objects,
        links: Vec::new(),
        orders: Default::default(),
        logical_objects: Default::default(),
        reaction_schemes: Vec::new(),
        chemical_properties: Vec::new(),
        resources,
        interchange: BTreeMap::new(),
    })
}

/// MOL holds one connection table, with no SDfile data fields or separator.
pub fn document_to_mol(document: &ChemSemaDocument) -> Result<String, String> {
    let mut selected = None;
    for object in flatten_visible_objects(&document.objects) {
        if object.object_type != "molecule" {
            continue;
        }
        let Some(resource) = object.payload.resource_ref.as_ref().and_then(|id| document.resources.get(id)) else {
            return Err("Missing MOL structure resource.".into());
        };
        let Some(fragment) = resource.data.as_fragment() else {
            return Err("Invalid MOL structure resource.".into());
        };
        if fragment.nodes.is_empty() {
            continue;
        }
        if selected.is_some() {
            return Err("MOL holds one structure. Use SDF to save multiple records.".into());
        }
        selected = Some((object, resource, fragment));
    }
    let (object, resource, fragment) = selected.ok_or("No molecule available for MOL export.")?;
    let mut block = fragment_to_sdf_record(document, object, resource, fragment)?;
    let end = block.find("\nM  END\n").ok_or("Missing MOL terminator.")?;
    block.truncate(end + "\nM  END\n".len());
    Ok(block)
}

pub fn document_to_sdf(document: &ChemSemaDocument) -> Result<String, String> {
    let mut records = Vec::new();
    for object in flatten_visible_objects(&document.objects) {
        if object.object_type != "molecule" {
            continue;
        }
        let Some(resource_ref) = object.payload.resource_ref.as_deref() else {
            continue;
        };
        let Some(resource) = document.resources.get(resource_ref) else {
            continue;
        };
        let ResourceData::Fragment(fragment) = &resource.data else {
            continue;
        };
        if fragment.nodes.is_empty() {
            continue;
        }
        records.push(fragment_to_sdf_record(
            document, object, resource, fragment,
        )?);
    }

    if records.is_empty() {
        return Err("No molecule objects are available for SDF export.".to_string());
    }

    let mut out = String::new();
    for record in records {
        out.push_str(&record);
        if !record.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(SDF_RECORD_SEPARATOR);
        out.push('\n');
    }
    Ok(out)
}

fn parse_sdf_records(sdf: &str) -> Result<Vec<SdfRecord>, String> {
    let normalized = sdf.replace("\r\n", "\n").replace('\r', "\n");
    let mut records = Vec::new();
    // A blank title is a header line. Only a standalone separator ends a record.
    let mut record = String::new();
    for line in normalized.trim_start_matches('\u{feff}').lines() {
        if line.trim_end() == SDF_RECORD_SEPARATOR {
            if !record.trim().is_empty() {
                records.push(parse_sdf_record(&record)?);
            }
            record.clear();
        } else {
            record.push_str(line);
            record.push('\n');
        }
    }
    if !record.trim().is_empty() {
        records.push(parse_sdf_record(&record)?);
    }
    Ok(records)
}

fn parse_sdf_record(record: &str) -> Result<SdfRecord, String> {
    let end = record
        .find("\nM  END")
        .map(|index| index + "\nM  END".len())
        .or_else(|| {
            record
                .trim_end()
                .ends_with("M  END")
                .then_some(record.len())
        })
        .ok_or_else(|| "SDF record is missing M  END.".to_string())?;
    let molblock = record[..end].to_string();
    let data_block = record[end..].trim_matches('\n');
    Ok(SdfRecord {
        molblock,
        data: parse_sdf_data_fields(data_block),
    })
}

fn parse_sdf_data_fields(data_block: &str) -> BTreeMap<String, Vec<String>> {
    let mut fields = BTreeMap::new();
    let mut current_name: Option<String> = None;
    let mut current_lines = Vec::new();

    for line in data_block.lines() {
        if line.starts_with(">") {
            if let Some(name) = current_name.take() {
                fields.insert(name, trim_trailing_empty_lines(current_lines));
                current_lines = Vec::new();
            }
            current_name = sdf_field_name(line);
            continue;
        }
        if current_name.is_some() {
            current_lines.push(line.to_string());
        }
    }

    if let Some(name) = current_name {
        fields.insert(name, trim_trailing_empty_lines(current_lines));
    }
    fields
}

fn sdf_field_name(line: &str) -> Option<String> {
    let start = line.find('<')?;
    let end = line[start + 1..].find('>')? + start + 1;
    let name = line[start + 1..end].trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn trim_trailing_empty_lines(mut lines: Vec<String>) -> Vec<String> {
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines
}

fn parse_molfile(molblock: &str) -> Result<Molfile, String> {
    let normalized = molblock.replace('\r', "");
    let lines: Vec<&str> = normalized.lines().collect();
    if lines.len() < 4 {
        return Err("Molfile is too short.".to_string());
    }
    let counts_line = lines[3];
    if counts_line.contains("V3000") {
        return v3000::parse(&lines);
    }
    let atom_count = parse_usize(slice_ascii(counts_line, 0, 3))
        .ok_or_else(|| "Invalid atom count in V2000 counts line.".to_string())?;
    let bond_count = parse_usize(slice_ascii(counts_line, 3, 6))
        .ok_or_else(|| "Invalid bond count in V2000 counts line.".to_string())?;
    if lines.len() < 4 + atom_count + bond_count {
        return Err("Molfile ended before atom and bond blocks completed.".to_string());
    }

    let properties = &lines[4 + atom_count + bond_count..];
    let has_charge_records = properties.iter().any(|l| l.starts_with("M  CHG") || l.starts_with("M  RAD"));
    let mut atoms = Vec::with_capacity(atom_count);
    for index in 0..atom_count {
        let line = lines[4 + index];
        let symbol = slice_ascii(line, 31, 34).trim();
        let code = if has_charge_records {
            0
        } else {
            parse_u8(slice_ascii(line, 36, 39)).unwrap_or(0)
        };
        let mut atom_properties = crate::AtomProperties::default();
        let charge = match code {
            0 => 0,
            4 => {
                atom_properties.radical = crate::AtomRadical::Doublet;
                0
            }
            1..=3 | 5..=7 => 4 - i32::from(code),
            _ => return Err("Invalid V2000 charge code.".into()),
        };
        atoms.push(MolAtom {
            x: parse_f64(slice_ascii(line, 0, 10)).unwrap_or(0.0),
            y: parse_f64(slice_ascii(line, 10, 20)).unwrap_or(0.0),
            symbol: if symbol.is_empty() {
                "C".to_string()
            } else {
                normalize_element_symbol(symbol)
            },
            charge,
            properties: atom_properties,
            valence: None,
        });
    }

    let mut bonds = Vec::with_capacity(bond_count);
    for index in 0..bond_count {
        let line = lines[4 + atom_count + index];
        let begin = parse_usize(slice_ascii(line, 0, 3))
            .unwrap_or(1)
            .saturating_sub(1);
        let end = parse_usize(slice_ascii(line, 3, 6))
            .unwrap_or(1)
            .saturating_sub(1);
        if begin >= atom_count || end >= atom_count || begin == end {
            continue;
        }
        let kind = parse_u8(slice_ascii(line, 6, 9)).unwrap_or(1).max(1);
        bonds.push(MolBond {
            begin,
            end,
            order: if (5..=7).contains(&kind) { 1 } else { kind },
            properties: bond_properties(kind, parse_u8(slice_ascii(line, 15, 18)).unwrap_or(0))?,
            stereo: parse_u8(slice_ascii(line, 9, 12)).unwrap_or(0),
        });
    }

    for line in properties {
        let parts = line.split_whitespace().collect::<Vec<_>>();
        let ["M", key @ ("CHG" | "ISO" | "RAD" | "RBC"), count, pairs @ ..] = parts.as_slice() else {
            continue;
        };
        let count = parse_usize(count).filter(|n| (1..=8).contains(n))
            .ok_or_else(|| format!("Invalid V2000 {key} count."))?;
        if pairs.len() != 2 * count {
            return Err(format!("Incomplete V2000 {key} properties."));
        }
        for pair in pairs.chunks_exact(2) {
            let atom = parse_usize(pair[0]).and_then(|i| i.checked_sub(1))
                .and_then(|i| atoms.get_mut(i))
                .ok_or_else(|| format!("Invalid V2000 {key} atom index."))?;
            let value = pair[1].parse::<i16>().map_err(|_| format!("Invalid V2000 {key} value."))?;
            match (*key, value) {
                ("CHG", -15..=15) => atom.charge = value.into(),
                ("RBC", _) => atom.properties.ring_bond_count = ring_count(value)?,
                ("ISO", 1..=999) => atom.properties.isotope_mass = Some(value),
                ("ISO", 0) => atom.properties.isotope_mass = None,
                ("RAD", 0) => atom.properties.radical = crate::AtomRadical::None,
                ("RAD", 1) => atom.properties.radical = crate::AtomRadical::Singlet,
                ("RAD", 2) => atom.properties.radical = crate::AtomRadical::Doublet,
                ("RAD", 3) => atom.properties.radical = crate::AtomRadical::Triplet,
                _ => return Err(format!("Unsupported V2000 {key} value: {value}")),
            }
        }
    }

    if atoms.is_empty() {
        return Err("Molfile contains no atoms.".to_string());
    }

    Ok(Molfile {
        chiral_flag: None,
        title: lines[0].trim().to_string(),
        atoms,
        bonds,
    })
}

fn molfile_to_fragment(
    molfile: &Molfile,
    record: &SdfRecord,
    node_offset: usize,
    bond_offset: usize,
) -> (MoleculeFragment, f64, f64) {
    let min_x = molfile
        .atoms
        .iter()
        .map(|atom| atom.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = molfile
        .atoms
        .iter()
        .map(|atom| atom.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = molfile
        .atoms
        .iter()
        .map(|atom| atom.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = molfile
        .atoms
        .iter()
        .map(|atom| atom.y)
        .fold(f64::NEG_INFINITY, f64::max);
    let bond_length = median_mol_bond_length(molfile).unwrap_or(1.5).max(0.1);
    let scale = DEFAULT_SDF_BOND_LENGTH_PT / bond_length;
    let padding = 18.0;
    let width = ((max_x - min_x).abs() * scale + padding * 2.0).max(72.0);
    let height = ((max_y - min_y).abs() * scale + padding * 2.0).max(72.0);

    let mut bond_orders = vec![0u32; molfile.atoms.len()];
    for bond in &molfile.bonds {
        bond_orders[bond.begin] += u32::from(bond.order);
        bond_orders[bond.end] += u32::from(bond.order);
    }
    let mut nodes = Vec::with_capacity(molfile.atoms.len());
    for (index, atom) in molfile.atoms.iter().enumerate() {
        let atomic_number = atomic_number_for_symbol(&atom.symbol);
        let mut source = json!({"atomIndex": index + 1});
        if let Some(valence) = atom.valence {
            source["valence"] = json!(valence);
            source["valenceContext"] = json!([
                atom.symbol, atom.charge, atom.properties.radical, bond_orders[index]
            ]);
        }
        nodes.push(Node {
            id: format!("n{}", node_offset + index + 1),
            element: atom.symbol.clone(),
            atomic_number,
            position: [
                round2((atom.x - min_x) * scale + padding),
                round2((max_y - atom.y) * scale + padding),
            ],
            charge: atom.charge,
            num_hydrogens: 0,
            highlight_color: None,
            external_connection: None,
            is_placeholder: atomic_number == 0,
            label: None,
            atom_properties: atom.properties.clone(),
            nmr_assignments: Vec::new(),
            meta: json!({
                "import": {
                    "sdf": source
                }
            }),
        });
    }

    let bonds = molfile
        .bonds
        .iter()
        .enumerate()
        .map(|(index, bond)| {
            let order = match bond.order {
                1..=3 => bond.order,
                _ => 1,
            };
            Bond {
                id: format!("b{}", bond_offset + index + 1),
                begin: format!("n{}", node_offset + bond.begin + 1),
                end: format!("n{}", node_offset + bond.end + 1),
                order,
                highlight_color: None,
                properties: bond.properties.clone(),
                double: (order == 2).then_some(DoubleBond {
                    placement: DoubleBondPlacement::Center,
                    center_exit_side: None,
                    frozen: false,
                }),
                stereo: sdf_bond_stereo(bond),
                stroke_width: crate::DEFAULT_BOND_STROKE,
                stroke: None,
                bold_width: Some(crate::BOLD_BOND_WIDTH_PT.value()),
                wedge_width: Some(crate::SOLID_WEDGE_WIDTH_PT.value()),
                label_clip_margin: None,
                hash_spacing: Some(crate::DEFAULT_HASH_SPACING_PT.value()),
                bond_spacing: Some(crate::DEFAULT_BOND_SPACING_PERCENT),
                bond_spacing_absolute: None,
                margin_width: Some(crate::DEFAULT_BOND_MARGIN_WIDTH_PT.value()),
                line_styles: Default::default(),
                line_weights: Default::default(),
                meta: json!({
                    "import": {
                        "sdf": {
                            "bondIndex": index + 1,
                            "stereo": bond.stereo,
                        }
                    }
                }),
            }
        })
        .collect();

    let mut source = json!({
        "title": empty_string_as_null(&molfile.title),
        "data": record.data,
    });
    if let Some(flag) = molfile.chiral_flag {
        source["v3000Chiral"] = json!(flag);
    }
    let mut fragment = MoleculeFragment {
        schema: "chemsema.molecule.fragment2d".to_string(),
        bbox: [0.0, 0.0, round2(width), round2(height)],
        nodes,
        bonds,
        colored_areas: Vec::new(),
        stereo: Vec::new(),
        interactions: Vec::new(),
        meta: json!({
            "import": {
                "sdf": source
            }
        }),
    };
    crate::engine::materialize_structure_labels(&mut fragment);
    (fragment, width, height)
}

fn sdf_bond_stereo(bond: &MolBond) -> Option<BondStereo> {
    match bond.stereo {
        1 => Some(BondStereo {
            kind: "solid-wedge".to_string(),
            wide_end: "end".to_string(),
        }),
        6 => Some(BondStereo {
            kind: "hashed-wedge".to_string(),
            wide_end: "end".to_string(),
        }),
        _ => None,
    }
}

fn median_mol_bond_length(molfile: &Molfile) -> Option<f64> {
    let mut lengths = molfile
        .bonds
        .iter()
        .filter_map(|bond| {
            let a = molfile.atoms.get(bond.begin)?;
            let b = molfile.atoms.get(bond.end)?;
            Some((b.x - a.x).hypot(b.y - a.y))
        })
        .filter(|value| *value > 1.0e-6)
        .collect::<Vec<_>>();
    if lengths.is_empty() {
        return None;
    }
    lengths.sort_by(f64::total_cmp);
    Some(lengths[lengths.len() / 2])
}

fn fragment_to_sdf_record(
    document: &ChemSemaDocument,
    object: &SceneObject,
    resource: &Resource,
    fragment: &MoleculeFragment,
) -> Result<String, String> {
    let title = export_record_title(document, object, resource, fragment);
    let mut export_fragment = fragment.clone();
    let options = crate::engine::editor_options_from_document(document);
    crate::engine::expand_complete_labels_in_fragment(&mut export_fragment, &options);
    let fragment = &export_fragment;
    let mut out = String::new();
    writeln!(out, "{title}").unwrap();
    writeln!(out, "  ChemSema").unwrap();
    writeln!(out).unwrap();
    if v3000::needed(fragment) {
        v3000::write(&mut out, fragment, object)?;
    } else {
        write_v2000(&mut out, fragment, object)?;
    }
    out.push_str("M  END\n");

    for (name, values) in export_sdf_data_fields(resource, fragment) {
        writeln!(out, ">  <{}>", sanitize_sdf_field_name(&name)).unwrap();
        for line in values {
            writeln!(out, "{line}").unwrap();
        }
        writeln!(out).unwrap();
    }
    Ok(out)
}

fn write_v2000(out: &mut String, fragment: &MoleculeFragment, object: &SceneObject) -> Result<(), String> {
    writeln!(
        out,
        "{:>3}{:>3}  0  0  0  0            999 V2000",
        fragment.nodes.len(),
        fragment.bonds.len()
    )
    .unwrap();

    let positions = export_mol_positions(fragment, object);
    for node in &fragment.nodes {
        let (x, y) = positions
            .get(node.id.as_str())
            .copied()
            .unwrap_or((0.0, 0.0));
        writeln!(
            out,
            "{:>10.4}{:>10.4}{:>10.4} {:<3} 0  0  0  0  0  0  0  0  0  0  0  0",
            x,
            y,
            0.0,
            export_node_symbol(node)
        )
        .unwrap();
    }

    let node_index = fragment
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.as_str(), index + 1))
        .collect::<HashMap<_, _>>();
    for bond in &fragment.bonds {
        let begin = *node_index
            .get(bond.begin.as_str())
            .ok_or_else(|| format!("Bond {} references missing begin node.", bond.id))?;
        let end = *node_index
            .get(bond.end.as_str())
            .ok_or_else(|| format!("Bond {} references missing end node.", bond.id))?;
        let (begin, end, stereo) = export_bond_direction(bond, begin, end);
        let (kind, topology) = bond_codes(bond)?;
        writeln!(
            out,
            "{begin:>3}{end:>3}{kind:>3}{stereo:>3}  0{topology:>3}  0"
        )
        .unwrap();
    }

    let ring_counts = fragment
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            ring_count_code(node.atom_properties.ring_bond_count).map(|code| (i + 1, i32::from(code)))
        })
        .collect::<Vec<_>>();
    let charges = fragment
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| (node.charge != 0).then_some((index + 1, node.charge)))
        .collect::<Vec<_>>();
    for (key, pairs) in [("CHG", charges), ("RBC", ring_counts)] {
        for chunk in pairs.chunks(8) {
            write!(out, "M  {key}{:>3}", chunk.len()).unwrap();
            for (atom_index, value) in chunk {
                write!(out, "{atom_index:>4}{value:>4}").unwrap();
            }
            out.push('\n');
        }
    }
    Ok(())
}

fn export_record_title(
    document: &ChemSemaDocument,
    object: &SceneObject,
    resource: &Resource,
    fragment: &MoleculeFragment,
) -> String {
    fragment
        .meta
        .pointer("/import/sdf/title")
        .and_then(Value::as_str)
        .or_else(|| {
            resource
                .meta
                .pointer("/import/sdf/title")
                .and_then(Value::as_str)
        })
        .filter(|value| !value.trim().is_empty())
        .or_else(|| (!object.name.trim().is_empty()).then_some(object.name.as_str()))
        .or(Some(document.document.title.as_str()))
        .unwrap_or("ChemSema Molecule")
        .trim()
        .chars()
        .take(80)
        .collect()
}

fn export_mol_positions<'a>(
    fragment: &'a MoleculeFragment,
    object: &SceneObject,
) -> HashMap<&'a str, (f64, f64)> {
    let mut lengths = Vec::new();
    let points = fragment
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), (node.position[0], node.position[1])))
        .collect::<HashMap<_, _>>();
    for bond in &fragment.bonds {
        let Some(a) = points.get(bond.begin.as_str()) else {
            continue;
        };
        let Some(b) = points.get(bond.end.as_str()) else {
            continue;
        };
        let dx = (b.0 - a.0) * object.transform.scale[0];
        let dy = (b.1 - a.1) * object.transform.scale[1];
        let length = dx.hypot(dy);
        if length > 1.0e-6 {
            lengths.push(length);
        }
    }
    lengths.sort_by(f64::total_cmp);
    let median = lengths
        .get(lengths.len().saturating_sub(1) / 2)
        .copied()
        .unwrap_or(DEFAULT_SDF_BOND_LENGTH_PT)
        .max(1.0);
    let scale = 1.5 / median;
    fragment
        .nodes
        .iter()
        .map(|node| {
            let x = (node.position[0] * object.transform.scale[0]) * scale;
            let y = -(node.position[1] * object.transform.scale[1]) * scale;
            (node.id.as_str(), (x, y))
        })
        .collect()
}

fn export_node_symbol(node: &Node) -> String {
    if node.is_placeholder || node.atomic_number == 0 || node.element.trim().is_empty() {
        "*".to_string()
    } else {
        normalize_element_symbol(&node.element)
    }
}

fn export_bond_direction(bond: &Bond, begin: usize, end: usize) -> (usize, usize, u8) {
    if bond.has_unknown_alkene_stereo() {
        return (begin, end, 3);
    }
    let Some(stereo) = bond.stereo.as_ref() else {
        return (begin, end, 0);
    };
    let code = match stereo.kind.as_str() {
        "wedge" | "solid-wedge" => 1,
        "hashed" | "hashed-wedge" => 6,
        _ => return (begin, end, 0),
    };
    if stereo.wide_end == "begin" || stereo.wide_end == bond.begin {
        (end, begin, code)
    } else {
        (begin, end, code)
    }
}

fn export_sdf_data_fields(
    resource: &Resource,
    fragment: &MoleculeFragment,
) -> BTreeMap<String, Vec<String>> {
    let mut fields = BTreeMap::new();
    merge_sdf_data_fields(&mut fields, resource.meta.pointer("/import/sdf/data"));
    merge_sdf_data_fields(&mut fields, fragment.meta.pointer("/import/sdf/data"));
    fields
}

fn merge_sdf_data_fields(fields: &mut BTreeMap<String, Vec<String>>, value: Option<&Value>) {
    let Some(Value::Object(map)) = value else {
        return;
    };
    for (name, value) in map {
        if name.trim().is_empty() {
            continue;
        }
        let lines = match value {
            Value::Array(items) => items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            Value::String(text) => text.lines().map(ToString::to_string).collect(),
            _ => continue,
        };
        fields.insert(name.clone(), lines);
    }
}

fn sanitize_sdf_field_name(name: &str) -> String {
    name.chars()
        .filter(|ch| *ch != '<' && *ch != '>' && *ch != '\n' && *ch != '\r')
        .collect::<String>()
        .trim()
        .to_string()
}

fn flatten_visible_objects(objects: &[SceneObject]) -> Vec<&SceneObject> {
    let mut out = Vec::new();
    for object in objects {
        if !object.visible {
            continue;
        }
        out.push(object);
        out.extend(flatten_visible_objects(&object.children));
    }
    out
}

fn default_sdf_styles() -> BTreeMap<String, Value> {
    let mut styles = BTreeMap::new();
    styles.insert(
        "style_molecule_default".to_string(),
        json!({
            "kind": "molecule",
            "stroke": "#000000",
            "strokeWidth": crate::DEFAULT_BOND_STROKE,
            "fontFamily": "Arial",
            "fontSize": crate::DEFAULT_MOLECULE_LABEL_FONT_SIZE_PT,
        }),
    );
    styles
}

fn empty_string_as_null(value: &str) -> Value {
    if value.trim().is_empty() {
        Value::Null
    } else {
        json!(value)
    }
}

fn normalize_element_symbol(symbol: &str) -> String {
    let trimmed = symbol.trim();
    if trimmed.is_empty() {
        return "C".to_string();
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return "C".to_string();
    };
    let mut out = String::new();
    out.extend(first.to_uppercase());
    for ch in chars {
        out.extend(ch.to_lowercase());
    }
    out
}

fn atomic_number_for_symbol(symbol: &str) -> u8 {
    ELEMENT_SYMBOLS
        .iter()
        .position(|candidate| candidate.eq_ignore_ascii_case(symbol.trim()))
        .unwrap_or(0) as u8
}

fn slice_ascii(input: &str, start: usize, end: usize) -> &str {
    input.get(start..end).unwrap_or_default()
}

fn parse_usize(value: &str) -> Option<usize> {
    value.trim().parse().ok()
}

fn parse_u8(value: &str) -> Option<u8> {
    value.trim().parse().ok()
}

fn parse_f64(value: &str) -> Option<f64> {
    value.trim().parse().ok()
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

const ELEMENT_SYMBOLS: [&str; 119] = [
    "", "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S",
    "Cl", "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge",
    "As", "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd",
    "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm", "Sm", "Eu", "Gd",
    "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os", "Ir", "Pt", "Au", "Hg",
    "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa", "U", "Np", "Pu", "Am", "Cm",
    "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg", "Bh", "Hs", "Mt", "Ds", "Rg", "Cn",
    "Nh", "Fl", "Mc", "Lv", "Ts", "Og",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sdf_record_into_editable_fragment() {
        let sdf = concat!(
            "Ethanol\n",
            "  ChemSema\n",
            "\n",
            "  3  2  0  0  0  0            999 V2000\n",
            "    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n",
            "    1.5000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n",
            "    3.0000    0.0000    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n",
            "  1  2  1  0  0  0  0\n",
            "  2  3  1  0  0  0  0\n",
            "M  END\n",
            ">  <NOTE>\n",
            "kept\n",
            "\n",
            "$$$$\n",
        );
        let document = parse_sdf_document(sdf, Some("sample.sdf")).expect("sdf should parse");
        assert_eq!(document.objects.len(), 1);
        let resource_ref = document.objects[0].payload.resource_ref.as_ref().unwrap();
        let fragment = document.resources[resource_ref].data.as_fragment().unwrap();
        assert_eq!(fragment.nodes.len(), 3);
        assert_eq!(fragment.bonds.len(), 2);
        assert_eq!(fragment.nodes[2].element, "O");
    }

    #[test]
    fn exports_sdf_records_with_data_fields() {
        let document = parse_sdf_document(
            concat!(
                "Water\n",
                "  ChemSema\n",
                "\n",
                "  1  0  0  0  0  0            999 V2000\n",
                "    0.0000    0.0000    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n",
                "M  END\n",
                ">  <ID>\n",
                "w1\n",
                "\n",
                "$$$$\n",
            ),
            Some("water.sdf"),
        )
        .unwrap();
        let sdf = document_to_sdf(&document).expect("sdf should export");
        assert!(sdf.contains("M  END\n"));
        assert!(sdf.contains(">  <ID>\n"));
        assert!(sdf.contains("w1\n"));
        assert!(sdf.ends_with("$$$$\n"));
    }

    #[test]
    fn sdf_stereo_uses_canonical_wedge_kinds_and_preserves_wide_end() {
        let mut document = parse_sdf_document(
            concat!(
                "Stereo\n",
                "  ChemSema\n",
                "\n",
                "  2  1  0  0  0  0            999 V2000\n",
                "    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n",
                "    1.5000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n",
                "  1  2  1  1  0  0  0\n",
                "M  END\n",
                "$$$$\n",
            ),
            Some("stereo.sdf"),
        )
        .unwrap();
        let resource_ref = document.objects[0]
            .payload
            .resource_ref
            .as_ref()
            .unwrap()
            .clone();
        let fragment = document.resources[&resource_ref]
            .data
            .as_fragment()
            .unwrap();
        assert_eq!(
            fragment.bonds[0].stereo.as_ref().unwrap().kind,
            "solid-wedge"
        );
        assert_eq!(fragment.bonds[0].stereo.as_ref().unwrap().wide_end, "end");

        let round_trip = document_to_sdf(&document).unwrap();
        assert!(round_trip
            .lines()
            .any(|line| line.starts_with("  1  2  1  1")));

        let fragment = document
            .resources
            .get_mut(&resource_ref)
            .unwrap()
            .data
            .as_fragment_mut()
            .unwrap();
        let stereo = fragment.bonds[0].stereo.as_mut().unwrap();
        stereo.kind = "hashed-wedge".to_string();
        stereo.wide_end = "begin".to_string();
        let reversed = document_to_sdf(&document).unwrap();
        assert!(reversed
            .lines()
            .any(|line| line.starts_with("  2  1  1  6")));
    }

    #[test]
    fn sdf_export_expands_complete_recognized_labels() {
        let mut document = parse_sdf_document(
            concat!(
                "Abbreviation\n",
                "  ChemSema\n",
                "\n",
                "  2  1  0  0  0  0            999 V2000\n",
                "    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n",
                "    1.5000    0.0000    0.0000 *   0  0  0  0  0  0  0  0  0  0  0  0\n",
                "  1  2  1  0  0  0  0\n",
                "M  END\n",
                "$$$$\n",
            ),
            Some("abbreviation.sdf"),
        )
        .unwrap();
        let resource_ref = document.objects[0]
            .payload
            .resource_ref
            .as_ref()
            .unwrap()
            .clone();
        let fragment = document
            .resources
            .get_mut(&resource_ref)
            .unwrap()
            .data
            .as_fragment_mut()
            .unwrap();
        let node = &mut fragment.nodes[1];
        node.element = "*".to_string();
        node.atomic_number = 0;
        node.is_placeholder = true;
        node.meta = json!({
            "labelRecognition": {
                "status": "recognized",
                "expansion": {
                    "complete": true,
                    "atoms": [
                        {"id": "c1", "element": "C"},
                        {"id": "f1", "element": "F"},
                        {"id": "f2", "element": "F"},
                        {"id": "f3", "element": "F"}
                    ],
                    "bonds": [
                        {"begin": "c1", "end": "f1", "order": 1},
                        {"begin": "c1", "end": "f2", "order": 1},
                        {"begin": "c1", "end": "f3", "order": 1}
                    ],
                    "attachments": [{"role": "external", "atomId": "c1"}]
                }
            }
        });

        let sdf = document_to_sdf(&document).unwrap();
        assert!(sdf.lines().nth(3).unwrap().starts_with("  5  4"));
        assert!(!sdf.lines().any(|line| line.get(31..34) == Some("*  ")));
    }
}

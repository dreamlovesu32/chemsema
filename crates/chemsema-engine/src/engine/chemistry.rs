use super::{ChemicalAnalysisFormat, CommandTargetSet, Engine, PendingSelectTarget};
use crate::{
    Bond, BondLineStyles, BondLineWeights, BondStereo, DoubleBond, DoubleBondPlacement,
    MoleculeFragment, Node, Point, SelectionState, Tool,
};
use chemsema_chemistry::{
    layout_2d, molecular_properties, sanitize, write_canonical_smiles, write_smiles,
    Atom as ChemicalAtom, Bond as ChemicalBond, BondDirection as ChemicalBondDirection,
    BondKind as ChemicalBondKind, ChiralLigand as ChemicalChiralLigand,
    Chirality as ChemicalChirality, LayoutOptions, Molecule,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct IdentifierDrawing {
    points: Vec<chemsema_chemistry::Point2>,
    crossed: BTreeSet<usize>,
    bond_offset: usize,
    next_x: f64,
}

impl Engine {
    /// Validate every non-empty editable molecule resource with the shared chemistry
    /// sanitizer. This is intentionally separate from document-shape loading:
    /// a structurally valid drawing may still contain invalid valence,
    /// aromaticity, or stereochemistry.
    pub fn chemical_validation_json(&self) -> Result<String, String> {
        let molecule_ids = self
            .state
            .document
            .editable_fragments()
            .into_iter()
            .filter(|entry| !entry.fragment.nodes.is_empty() || !entry.fragment.bonds.is_empty())
            .map(|entry| entry.object.id.clone())
            .collect::<Vec<_>>();
        let mut molecules = Vec::with_capacity(molecule_ids.len());
        let mut issues = Vec::new();
        for object_id in molecule_ids {
            let mut targets = CommandTargetSet::default();
            targets.objects.push(object_id.clone());
            match self.chemical_molecule_for_targets_mode(&targets, false) {
                Ok(molecule) => match sanitize(&molecule) {
                    Ok(sanitization) => {
                        let properties =
                            molecular_properties(&molecule).map_err(|error| error.to_string())?;
                        molecules.push(json!({
                            "objectId": object_id,
                            "ok": true,
                            "atomCount": molecule.atoms.len(),
                            "bondCount": molecule.bonds.len(),
                            "componentCount": molecule.components().len(),
                            "implicitHydrogens": sanitization.implicit_hydrogens,
                            "doubleBondStereo": sanitization.double_bond_stereo,
                            "tetrahedralCenters": sanitization.tetrahedral_centers,
                            "properties": properties,
                        }));
                    }
                    Err(error) => {
                        issues.push(json!({
                            "objectId": object_id,
                            "kind": error.kind,
                            "message": error.message,
                            "atomIndex": error.atom_index,
                            "bondIndex": error.bond_index,
                        }));
                        molecules.push(json!({
                            "objectId": object_id,
                            "ok": false,
                            "atomCount": molecule.atoms.len(),
                            "bondCount": molecule.bonds.len(),
                            "componentCount": molecule.components().len(),
                        }));
                    }
                },
                Err(message) => {
                    issues.push(json!({
                        "objectId": object_id,
                        "kind": "conversion",
                        "message": message,
                    }));
                    molecules.push(json!({"objectId": object_id, "ok": false}));
                }
            }
        }
        serde_json::to_string(&json!({
            "ok": issues.is_empty(),
            "schema": "chemsema.chemical-validation.v1",
            "moleculeCount": molecules.len(),
            "molecules": molecules,
            "issues": issues,
        }))
        .map_err(|error| error.to_string())
    }

    pub(super) fn insert_smiles_untracked(
        &mut self,
        molecule: &Molecule,
        source_smiles: &str,
        anchor: Point,
        avoid_overlap: bool,
    ) -> bool {
        if molecule.atoms.is_empty() {
            return false;
        }
        if molecule
            .atoms
            .iter()
            .any(|atom| atom.isotope.is_some_and(|mass| mass > i16::MAX as u16))
        {
            return false;
        }
        let occupied = avoid_overlap.then(|| self.structure_occupied_bounds());
        let points = layout_2d(molecule, LayoutOptions::default());
        let min_x = points
            .iter()
            .map(|point| point.x)
            .fold(f64::INFINITY, f64::min);
        let min_y = points
            .iter()
            .map(|point| point.y)
            .fold(f64::INFINITY, f64::min);
        let node_ids = (0..molecule.atoms.len())
            .map(|_| self.next_id("n"))
            .collect::<Vec<_>>();
        let bond_ids = (0..molecule.bonds.len())
            .map(|_| self.next_id("b"))
            .collect::<Vec<_>>();
        let import_id = self.next_id("smiles");

        let sanitization = match sanitize(molecule) {
            Ok(value) => value,
            Err(_) => return false,
        };
        // Coordinates generated from unspecified SMILES are not evidence
        // of configuration. Preserve unknown geometry for both C=C and C=N.
        let mut adjacency = vec![Vec::new(); molecule.atoms.len()];
        for (index, edge) in molecule.bonds.iter().enumerate() {
            adjacency[edge.begin].push((index, edge.end));
            adjacency[edge.end].push((index, edge.begin));
        }
        let unspecified_alkene = |index: usize| {
            let bond = &molecule.bonds[index];
            let (a, b) = (bond.begin, bond.end);
            if bond.kind != ChemicalBondKind::Double
                || !supports_geometric_stereo([a, b].map(|n| {
                    let atom = &molecule.atoms[n];
                    (atom.atomic_number, atom.charge, adjacency[n].len())
                }))
                || sanitization.double_bond_stereo.iter().any(|st| st.bond_index == index)
            {
                return false;
            }
            for center in [a, b] {
                let mut first = None;
                for &(edge, other) in &adjacency[center] {
                    if edge == index {
                        continue;
                    }
                    let atom = &molecule.atoms[other];
                    if molecule.bonds[edge].kind != ChemicalBondKind::Single
                        || (adjacency[center].len() == 2
                            && atom.atomic_number == 1
                            && atom.isotope.is_none())
                    {
                        return false;
                    }
                    if let Some(previous) = first {
                        if equivalent_alkene_branches(
                            center, previous, other, &adjacency, &molecule.bonds, |i| {
                                let atom = &molecule.atoms[i];
                                (atom.atomic_number, atom.isotope, atom.charge)
                            },
                        ) {
                            return false;
                        }
                    }
                    first = Some(other);
                }
            }
            let mut stack = vec![a];
            let mut seen = BTreeSet::from([a]);
            while let Some(v) = stack.pop() {
                for &(_, other) in &adjacency[v] {
                    if v == a && other == b {
                        continue;
                    }
                    if other == b {
                        return false;
                    }
                    if seen.insert(other) {
                        stack.push(other);
                    }
                }
            }
            true
        };
        let aromatic_double = sanitization
            .aromatic_double_bonds
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        let aromatic_bond_counts = (0..molecule.atoms.len())
            .map(|atom_index| {
                molecule
                    .bonds
                    .iter()
                    .filter(|bond| {
                        bond.kind == ChemicalBondKind::Aromatic
                            && (bond.begin == atom_index || bond.end == atom_index)
                    })
                    .count()
            })
            .collect::<Vec<_>>();
        let display_stereo_centers = display_stereobond_centers(molecule);
        let mut nodes = molecule
            .atoms
            .iter()
            .enumerate()
            .map(|(index, atom)| Node {
                id: node_ids[index].clone(),
                element: atom.symbol.clone(),
                atomic_number: atom.atomic_number,
                position: [
                    crate::round2(anchor.x + points[index].x - min_x),
                    crate::round2(anchor.y + points[index].y - min_y),
                ],
                charge: atom.charge,
                num_hydrogens: atom
                    .explicit_hydrogens
                    .saturating_add(sanitization.implicit_hydrogens[index]),
                highlight_color: None,
                external_connection: (atom.atomic_number == 0)
                    .then(crate::ExternalConnection::default),
                is_placeholder: atom.atomic_number == 0,
                label: None,
                atom_properties: crate::AtomProperties {
                    isotope_mass: atom.isotope.map(|mass| mass as i16),
                    radical: smiles_radical(atom, sanitization.valence_twice[index]),
                    ..Default::default()
                },
                nmr_assignments: Vec::new(),
                meta: json!({
                    "chemistry": {
                        "smiles": {
                            "importId": import_id,
                            "source": source_smiles,
                            "atomIndex": index,
                            "sourceAtomicNumber": atom.atomic_number,
                            "sourceSymbol": atom.symbol,
                            "sourceCharge": atom.charge,
                            "isotope": atom.isotope,
                            "aromatic": atom.aromatic,
                            "aromaticBondCount": aromatic_bond_counts[index],
                            "chirality": chirality_name(atom.chirality),
                            "chiralOrder": atom.chiral_order,
                            "atomMap": atom.atom_map,
                            "explicitHydrogens": atom.explicit_hydrogens,
                            "implicitHydrogens": sanitization.implicit_hydrogens[index],
                            "noImplicit": atom.no_implicit,
                        }
                    }
                }),
            })
            .collect::<Vec<_>>();
        let bonds = molecule
            .bonds
            .iter()
            .enumerate()
            .map(|(index, bond)| {
                let order = display_bond_order(bond.kind, aromatic_double.contains(&index));
                let center = display_stereo_centers.get(&index).copied();
                let stereo = center.map(|(center, parity)| BondStereo {
                    kind: display_wedge_kind(molecule, &points, center, index, parity),
                    wide_end: if bond.begin == center { "end" } else { "begin" }.to_string(),
                });
                let stereo_kind = stereo.as_ref().map(|value| value.kind.clone());
                let stereo_wide_end = stereo.as_ref().map(|value| value.wide_end.clone());
                Bond {
                    id: bond_ids[index].clone(),
                    begin: node_ids[bond.begin].clone(),
                    end: node_ids[bond.end].clone(),
                    order,
                    highlight_color: None,
                    properties: Default::default(),
                    double: (order == 2).then_some(DoubleBond {
                        placement: DoubleBondPlacement::Center,
                        center_exit_side: None,
                        frozen: false,
                    }),
                    stereo,
                    stroke_width: crate::DEFAULT_BOND_STROKE,
                    stroke: None,
                    bold_width: Some(crate::BOLD_BOND_WIDTH_PT.value()),
                    wedge_width: Some(crate::SOLID_WEDGE_WIDTH_PT.value()),
                    label_clip_margin: None,
                    hash_spacing: Some(crate::DEFAULT_HASH_SPACING_PT.value()),
                    bond_spacing: Some(crate::DEFAULT_BOND_SPACING_PERCENT),
                    bond_spacing_absolute: None,
                    margin_width: Some(crate::DEFAULT_BOND_MARGIN_WIDTH_PT.value()),
                    line_styles: BondLineStyles::default(),
                    line_weights: BondLineWeights::default(),
                    meta: json!({
                        "chemistry": {
                            "smiles": {
                                "importId": import_id,
                                "bondIndex": index,
                                "kind": bond_kind_name(bond.kind),
                                "displayOrder": order,
                                "unspecifiedAlkene": unspecified_alkene(index),
                                "direction": bond_direction_name(bond.direction),
                                "stereoKind": stereo_kind,
                                "stereoWideEnd": stereo_wide_end,
                                "stereoCenterNode": center.map(|(center, _)| node_ids[center].as_str()),
                                "dativeDonorNode": if bond.kind == ChemicalBondKind::Dative {
                                    Some(node_ids[bond.begin].as_str())
                                } else {
                                    None
                                },
                            }
                        }
                    }),
                }
            })
            .collect::<Vec<_>>();

        self.push_undo_snapshot();
        // A SMILES string is one independent record, including disconnected
        // counterions. Reuse the initial empty canvas only when it is writable.
        let mut target = self.free_molecule_target(anchor);
        if self
            .state
            .document
            .insertion_fragments()
            .any(|entry| entry.object.id == target && !entry.fragment.nodes.is_empty())
        {
            target = self.state.document.create_insert_molecule();
        }
        let mut entry = self
            .state
            .document
            .editable_fragment_mut_for_object(&target)
            .expect("free molecule target must be editable");
        let [tx, ty] = entry.object.transform.translate;
        for node in &mut nodes {
            node.position[0] = crate::round2(node.position[0] - tx);
            node.position[1] = crate::round2(node.position[1] - ty);
        }
        if molecule.components().len() > 1 {
            if !entry.object.meta.is_object() {
                entry.object.meta = json!({});
            }
            entry.object.meta["preserveDisconnectedComponents"] = Value::Bool(true);
        }
        entry.fragment.nodes.extend(nodes);
        entry.fragment.bonds.extend(bonds);
        crate::engine::materialize_structure_labels(entry.fragment);
        entry.update_bounds();
        self.refresh_symbol_chemistry();

        // Anchor the final rendered selection box, not merely the first atom,
        // at the context-click point.
        let previous_selection = self.state.selection.clone();
        self.state.selection = SelectionState {
            nodes: node_ids.clone(),
            bonds: bond_ids.clone(),
            ..SelectionState::default()
        };
        if let Some(bounds) = self.selection_bounds() {
            let anchor = occupied.as_ref().map_or(anchor, |rects| {
                self.free_structure_origin(rects, anchor, bounds[2] - bounds[0], bounds[3] - bounds[1])
            });
            let dx = anchor.x - bounds[0];
            let dy = anchor.y - bounds[1];
            if let Some(mut entry) = self
                .state
                .document
                .editable_fragment_mut_for_object(&target)
            {
                let selected = node_ids.iter().map(String::as_str).collect::<BTreeSet<_>>();
                for node in &mut entry.fragment.nodes {
                    if selected.contains(node.id.as_str()) {
                        node.position[0] = crate::round2(node.position[0] + dx);
                        node.position[1] = crate::round2(node.position[1] + dy);
                    }
                }
                crate::engine::text_edit::refresh_attached_node_label_geometry_for_all_nodes(
                    entry.fragment,
                    entry.object.transform.translate,
                    self.options.bond_stroke_world_pt().value(),
                );
                entry.update_bounds();
            }
            self.refresh_symbol_chemistry();
        }
        self.state.selection = previous_selection;
        if self.state.tool.active_tool == Tool::Select {
            self.state.selection = SelectionState {
                nodes: node_ids,
                bonds: bond_ids,
                ..SelectionState::default()
            };
            self.pending_select_target = None;
        } else {
            self.pending_select_target = Some(PendingSelectTarget::MoleculeSelection {
                nodes: node_ids,
                bonds: bond_ids,
            });
        }
        true
    }

    pub(super) fn chemical_analysis_output(
        &self,
        format: ChemicalAnalysisFormat,
        targets: &CommandTargetSet,
    ) -> Result<Value, String> {
        let mut drawing = IdentifierDrawing::default();
        let molecule = if matches!(format, ChemicalAnalysisFormat::Inchi | ChemicalAnalysisFormat::InchiKey) {
            self.collect_target_molecule(targets, true, Some(&mut drawing))?
        } else {
            self.chemical_molecule_for_targets(targets)?
        };
        let properties = molecular_properties(&molecule).map_err(|error| error.to_string())?;
        match format {
            ChemicalAnalysisFormat::ChemicalGraphV2 => {
                let (_, graph, _) = self.chemical_graph_v2_for_targets(targets)?;
                Ok(json!({
                    "format": "chemical-graph-v2",
                    "value": graph.normalized()?,
                    "provider": "chemsema-chemical-graph",
                }))
            }
            ChemicalAnalysisFormat::Smiles => {
                let (value, canonical, canonical_reason) = match write_canonical_smiles(&molecule) {
                    Ok(value) => (value, true, None),
                    Err(canonical_error) => (
                        write_smiles(&molecule).map_err(|error| error.to_string())?,
                        false,
                        Some(canonical_error.to_string()),
                    ),
                };
                let sanitization = sanitize(&molecule).map_err(|error| error.to_string())?;
                Ok(json!({
                    "format": "smiles",
                    "value": value,
                    "canonical": canonical,
                    "canonicalReason": canonical_reason,
                    "isomeric": true,
                    "provider": "chemsema-chemistry",
                    "implicitHydrogens": sanitization.implicit_hydrogens,
                    "doubleBondStereo": sanitization.double_bond_stereo,
                    "tetrahedralCenters": sanitization.tetrahedral_centers,
                    "properties": properties,
                }))
            }
            ChemicalAnalysisFormat::Inchi | ChemicalAnalysisFormat::InchiKey => {
                let molfile = if drawing.crossed.is_empty() {
                    chemsema_chemistry::write_molfile_v2000(&molecule)?
                } else {
                    chemsema_chemistry::write_drawn_molfile_v2000(
                        &molecule, &drawing.points, &drawing.crossed,
                    )?
                };
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let result = chemsema_inchi::from_molfile(&molfile)?;
                    let (name, value) = match format {
                        ChemicalAnalysisFormat::Inchi => ("inchi", result.inchi),
                        ChemicalAnalysisFormat::InchiKey => ("inchi-key", result.inchikey),
                        ChemicalAnalysisFormat::Smiles
                        | ChemicalAnalysisFormat::ChemicalGraphV2 => unreachable!(),
                    };
                    Ok(json!({
                        "format": name,
                        "value": value,
                        "provider": "IUPAC InChI",
                        "providerVersion": "1.07.5",
                        "standard": true,
                        "properties": properties,
                    }))
                }
                #[cfg(target_arch = "wasm32")]
                {
                    Ok(json!({
                        "format": match format {
                            ChemicalAnalysisFormat::Inchi => "inchi",
                            ChemicalAnalysisFormat::InchiKey => "inchi-key",
                            ChemicalAnalysisFormat::Smiles
                            | ChemicalAnalysisFormat::ChemicalGraphV2 => unreachable!(),
                        },
                        "molfile": molfile,
                        "provider": "IUPAC InChI WebAssembly",
                        "providerVersion": "1.07.5",
                        "requiresBrowserHost": true,
                        "properties": properties,
                    }))
                }
            }
        }
    }

    /// Minimal chemistry analysis used by ChemicalGraph export.
    ///
    /// Graph construction needs resolved stereo, but it must not pay for or
    /// depend on canonical SMILES generation. Highly symmetric coordination
    /// drawings can make canonical linearization disproportionately expensive
    /// even though their native graph is already determined.
    pub(super) fn chemical_graph_stereo_analysis(
        &self,
        targets: &CommandTargetSet,
    ) -> Result<Value, String> {
        let molecule = self.chemical_molecule_for_targets(targets)?;
        let sanitization = sanitize(&molecule).map_err(|error| error.to_string())?;
        Ok(json!({
            "implicitHydrogens": sanitization.implicit_hydrogens,
            "doubleBondStereo": sanitization.double_bond_stereo,
            "tetrahedralCenters": sanitization.tetrahedral_centers,
        }))
    }

    pub(super) fn selection_supports_component_smiles(&self) -> bool {
        let selection = &self.state.selection;
        selection.text_objects.is_empty()
            && selection.arrow_objects.is_empty()
            && (!selection.nodes.is_empty() || !selection.molecule_objects.is_empty())
            && self
                .chemical_molecule_for_targets_mode(&CommandTargetSet::default(), false)
                .is_ok_and(|molecule| molecule.components().len() > 1)
    }

    fn chemical_molecule_for_targets(
        &self,
        targets: &CommandTargetSet,
    ) -> Result<Molecule, String> {
        self.chemical_molecule_for_targets_mode(targets, true)
    }

    fn chemical_molecule_for_targets_mode(
        &self,
        targets: &CommandTargetSet,
        strict_wedge_stereo: bool,
    ) -> Result<Molecule, String> {
        self.collect_target_molecule(targets, strict_wedge_stereo, None)
    }

    fn collect_target_molecule(
        &self,
        targets: &CommandTargetSet,
        strict_wedge_stereo: bool,
        mut drawing: Option<&mut IdentifierDrawing>,
    ) -> Result<Molecule, String> {
        let entries = self.state.document.editable_fragments();
        // A salt can be stored as several editable fragments in CDXML/CDX.
        // Resolve the selection per object before combining connected components.
        let explicit = !targets.nodes.is_empty() || !targets.objects.is_empty();
        let nodes = if explicit {
            targets.nodes.iter().collect::<BTreeSet<_>>()
        } else {
            self.state.selection.nodes.iter().collect()
        };
        let objects = if explicit {
            targets.objects.iter().collect::<BTreeSet<_>>()
        } else {
            self.state.selection.molecule_objects.iter().collect()
        };
        let mut remaining = nodes.clone();
        let mut unresolved_objects = objects.clone();
        let mut combined = Molecule {
            atoms: Vec::new(),
            bonds: Vec::new(),
        };
        for entry in entries {
            let whole = unresolved_objects.remove(&entry.object.id);
            if explicit && !objects.is_empty() && !whole {
                continue;
            }
            let mut target_nodes = BTreeSet::new();
            for node in &entry.fragment.nodes {
                if nodes.contains(&node.id) {
                    if !remaining.remove(&node.id) {
                        return Err("ambiguous selected atom across molecules".to_string());
                    }
                    target_nodes.insert(node.id.clone());
                } else if whole && nodes.is_empty() {
                    target_nodes.insert(node.id.clone());
                }
            }
            if target_nodes.is_empty() {
                continue;
            }
            let mut part = Self::selected_fragment_molecule(
                entry.fragment,
                target_nodes,
                strict_wedge_stereo,
                drawing.as_deref_mut(),
            )?;
            let offset = combined.atoms.len();
            for atom in &mut part.atoms {
                for ligand in &mut atom.chiral_order {
                    if let ChemicalChiralLigand::Atom(index) = ligand {
                        *index += offset;
                    }
                }
            }
            for bond in &mut part.bonds {
                bond.begin += offset;
                bond.end += offset;
            }
            combined.atoms.extend(part.atoms);
            combined.bonds.extend(part.bonds);
        }
        if !remaining.is_empty() {
            return Err("selection contains an unknown atom".to_string());
        }
        if !unresolved_objects.is_empty() {
            return Err("selection contains an unknown molecule".to_string());
        }
        if combined.atoms.is_empty() {
            return Err("select one complete molecule before chemical analysis".to_string());
        }
        Ok(combined)
    }

    fn selected_fragment_molecule(
        fragment: &MoleculeFragment,
        target_nodes: BTreeSet<String>,
        strict_wedge_stereo: bool,
        drawing: Option<&mut IdentifierDrawing>,
    ) -> Result<Molecule, String> {
        if let Some(bond) = fragment
            .bonds
            .iter()
            .find(|bond| target_nodes.contains(&bond.begin) != target_nodes.contains(&bond.end))
        {
            return Err(format!(
                "selection is not a complete molecule; bond '{}' crosses its boundary",
                bond.id
            ));
        }
        let selected_nodes = fragment
            .nodes
            .iter()
            .filter(|node| target_nodes.contains(&node.id))
            .collect::<Vec<_>>();
        if selected_nodes.len() != target_nodes.len() {
            return Err("selection contains an unknown atom".to_string());
        }
        let index_by_id = selected_nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.id.as_str(), index))
            .collect::<BTreeMap<_, _>>();
        let selected_index_by_source = selected_nodes
            .iter()
            .enumerate()
            .filter_map(|(selected, node)| {
                meta_u32(&node.meta, "/chemistry/smiles/atomIndex")
                    .map(|source| (source as usize, selected))
            })
            .collect::<BTreeMap<_, _>>();
        let aromatic_semantics_current = selected_nodes.iter().all(|node| {
            let Some(expected) = meta_u32(&node.meta, "/chemistry/smiles/aromaticBondCount") else {
                return true;
            };
            let current = fragment
                .bonds
                .iter()
                .filter(|bond| {
                    (bond.begin == node.id || bond.end == node.id)
                        && meta_str(&bond.meta, "/chemistry/smiles/kind") == Some("aromatic")
                        && meta_u8(&bond.meta, "/chemistry/smiles/displayOrder") == Some(bond.order)
                })
                .count() as u32;
            current == expected
        });
        let stereo_semantics_current = selected_nodes
            .iter()
            .map(|node| {
                let has_source_chirality =
                    meta_str(&node.meta, "/chemistry/smiles/chirality").is_some();
                let current = !has_source_chirality
                    || fragment.bonds.iter().any(|bond| {
                        meta_str(&bond.meta, "/chemistry/smiles/stereoCenterNode")
                            == Some(node.id.as_str())
                            && bond.stereo.as_ref().is_some_and(|stereo| {
                                meta_str(&bond.meta, "/chemistry/smiles/stereoKind")
                                    == Some(stereo.kind.as_str())
                                    && meta_str(&bond.meta, "/chemistry/smiles/stereoWideEnd")
                                        == Some(stereo.wide_end.as_str())
                            })
                    });
                (node.id.as_str(), current)
            })
            .collect::<BTreeMap<_, _>>();
        let mut atoms = selected_nodes
            .iter()
            .map(|node| {
                let source_matches = node_smiles_source_matches(node);
                let chirality_source_matches = source_matches
                    && stereo_semantics_current
                        .get(node.id.as_str())
                        .copied()
                        .unwrap_or(true);
                // Bracket SMILES do not infer hydrogens. Preserve resolved counts
                // for imported ions, isotopes and open-valence atoms.
                let isotope = node
                    .atom_properties
                    .isotope_mass
                    .and_then(|mass| u16::try_from(mass).ok())
                    .filter(|mass| *mass > 0);
                // ChemDraw may retain a CH2 label and NumHydrogens while dropping
                // Radical on save. Respect the open valence without guessing spin.
                let open_carbon = node.atomic_number == 6
                    && node.label.is_some()
                    && meta_u8(&node.meta, "/import/cdxml/explicitNumHydrogens")
                        == Some(node.num_hydrogens)
                    && node.num_hydrogens
                        < super::carbon_valence_hydrogen_count_for_node(fragment, &node.id);
                let bracket_hydrogens = open_carbon
                    || node.atom_properties.radical != crate::AtomRadical::None
                    || node.charge != 0
                    || isotope.is_some();
                ChemicalAtom {
                    atomic_number: node.atomic_number,
                    symbol: node.element.clone(),
                    isotope,
                    charge: node.charge,
                    // Older native drawings stored zero display H on skeletal
                    // isotope sites. Resolve those without rewriting the snapshot.
                    explicit_hydrogens: if isotope.is_some()
                        && node.atomic_number == 6
                        && node.label.is_none()
                        && node.num_hydrogens == 0
                        && !node.atom_properties.abnormal_valence
                        && node.meta.pointer("/import/sdf/valence").is_none()
                    {
                        super::formula_hydrogen_count_for_node(fragment, &node.id)
                    } else if bracket_hydrogens {
                        node.num_hydrogens
                    } else if source_matches {
                        meta_u8(&node.meta, "/chemistry/smiles/explicitHydrogens").unwrap_or(0)
                    } else {
                        0
                    },
                    aromatic: source_matches
                        && aromatic_semantics_current
                        && meta_bool(&node.meta, "/chemistry/smiles/aromatic").unwrap_or(false),
                    chirality: if chirality_source_matches {
                        match meta_str(&node.meta, "/chemistry/smiles/chirality") {
                            Some("clockwise") => Some(ChemicalChirality::Clockwise),
                            Some("anticlockwise") => Some(ChemicalChirality::Anticlockwise),
                            _ => None,
                        }
                    } else {
                        None
                    },
                    chiral_order: if chirality_source_matches {
                        node.meta
                            .pointer("/chemistry/smiles/chiralOrder")
                            .cloned()
                            .and_then(|value| {
                                serde_json::from_value::<Vec<ChemicalChiralLigand>>(value).ok()
                            })
                            .map(|order| {
                                order
                                    .into_iter()
                                    .filter_map(|ligand| match ligand {
                                        ChemicalChiralLigand::Hydrogen => {
                                            Some(ChemicalChiralLigand::Hydrogen)
                                        }
                                        ChemicalChiralLigand::Atom(source) => {
                                            selected_index_by_source
                                                .get(&source)
                                                .copied()
                                                .map(ChemicalChiralLigand::Atom)
                                        }
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    },
                    atom_map: meta_u32(&node.meta, "/chemistry/smiles/atomMap"),
                    no_implicit: bracket_hydrogens
                        || (source_matches
                            && meta_bool(&node.meta, "/chemistry/smiles/noImplicit")
                                .unwrap_or(false)),
                }
            })
            .collect::<Vec<_>>();
        let display = fragment
            .bonds
            .iter()
            .filter(|bond| target_nodes.contains(&bond.begin) && target_nodes.contains(&bond.end))
            .collect::<Vec<_>>();
        let bonds = display
            .iter()
            .copied()
            .map(|bond| {
                let semantic_kind = (meta_u8(&bond.meta, "/chemistry/smiles/displayOrder")
                    == Some(bond.order))
                .then(|| meta_str(&bond.meta, "/chemistry/smiles/kind"))
                .flatten();
                let kind = match semantic_kind {
                    Some("aromatic") if aromatic_semantics_current => ChemicalBondKind::Aromatic,
                    Some("aromatic") => match bond.order {
                        2 => ChemicalBondKind::Double,
                        3 => ChemicalBondKind::Triple,
                        4 => ChemicalBondKind::Quadruple,
                        _ => ChemicalBondKind::Single,
                    },
                    Some("dative") => ChemicalBondKind::Dative,
                    Some("quadruple") => ChemicalBondKind::Quadruple,
                    Some("triple") => ChemicalBondKind::Triple,
                    Some("double") => ChemicalBondKind::Double,
                    Some("single") => ChemicalBondKind::Single,
                    _ => match bond.order {
                        2 => ChemicalBondKind::Double,
                        3 => ChemicalBondKind::Triple,
                        4 => ChemicalBondKind::Quadruple,
                        _ => ChemicalBondKind::Single,
                    },
                };
                let mut begin = index_by_id[bond.begin.as_str()];
                let mut end = index_by_id[bond.end.as_str()];
                if kind == ChemicalBondKind::Dative
                    && meta_str(&bond.meta, "/chemistry/smiles/dativeDonorNode")
                        == Some(bond.end.as_str())
                {
                    std::mem::swap(&mut begin, &mut end);
                }
                ChemicalBond {
                    begin,
                    end,
                    kind,
                    direction: match meta_str(&bond.meta, "/chemistry/smiles/direction") {
                        Some("up") => Some(ChemicalBondDirection::Up),
                        Some("down") => Some(ChemicalBondDirection::Down),
                        _ => None,
                    },
                }
            })
            .collect::<Vec<_>>();
        let mut descriptors = infer_imported_alkenes(&selected_nodes, &display, &bonds);
        infer_wedge_chirality(
            fragment,
            &target_nodes,
            &index_by_id,
            &mut atoms,
            &bonds,
            strict_wedge_stereo,
        )?;
        let mut molecule = Molecule { atoms, bonds };
        if let Some(drawing) = drawing {
            let mut crossed = false;
            for (i, bond) in display.iter().enumerate() {
                if bond.has_unknown_alkene_stereo() {
                    drawing.crossed.insert(drawing.bond_offset + i);
                    crossed = true;
                }
            }
            drawing.bond_offset += display.len();
            let min_x = selected_nodes.iter().map(|n| n.position[0]).fold(f64::INFINITY, f64::min);
            let min_y = selected_nodes.iter().map(|n| n.position[1]).fold(f64::INFINITY, f64::min);
            let origin = drawing.next_x;
            let mut lengths = molecule.bonds.iter().filter_map(|b| {
                let [x, y] = selected_nodes[b.begin].position;
                let [u, v] = selected_nodes[b.end].position;
                let d = (x-u).hypot(y-v);
                (d > 1e-8).then_some(d)
            }).collect::<Vec<_>>();
            lengths.sort_by(f64::total_cmp);
            let scale = 1.5 / lengths.get(lengths.len()/2).copied().unwrap_or(1.5);
            for node in &selected_nodes {
                let x = origin + (node.position[0] - min_x) * scale;
                let y = (node.position[1] - min_y) * scale;
                drawing.points.push(chemsema_chemistry::Point2 { x, y });
                drawing.next_x = drawing.next_x.max(x + 3.0);
            }
            if crossed {
                // V2000 has a distinct unknown-double code. Avoid assigning
                // direction marks shared with its neighbors in a conjugated chain.
                for bond in &mut molecule.bonds {
                    bond.direction = None;
                }
                return Ok(molecule);
            }
        }
        // Adjacent SMILES direction marks may be shared by conjugated bonds.
        // Reassign them together, keeping the descriptors of untouched bonds.
        if display.iter().any(|b| b.meta.get("alkeneStyleEdited").is_some())
            && molecule.bonds.iter().any(|b| b.direction.is_some())
        {
            let original = sanitize(&molecule).map_err(|err| err.to_string())?;
            descriptors.extend(original.double_bond_stereo.into_iter().filter(|d| {
                display[d.bond_index].meta.get("alkeneStyleEdited").is_none()
            }));
            for bond in &mut molecule.bonds {
                bond.direction = None;
            }
        }
        chemsema_chemistry::apply_double_bond_stereo(&mut molecule, &descriptors)
            .map_err(|error| error.to_string())?;
        Ok(molecule)
    }
}

// A neutral imine N has one substituent and a lone pair. Use the same
// eligibility rule when marking unspecified input and reading coordinates.
fn supports_geometric_stereo(ends: [(u8, i32, usize); 2]) -> bool {
    ends.iter().any(|e| e.0 == 6)
        && ends.into_iter().all(|end| matches!(end, (6, _, 2..=3) | (7, 0, 2)))
}

// Compare successive shells. A tie is inconclusive, so do not assign E/Z
// or draw a crossed bond solely from the position of equivalent branches.
fn equivalent_alkene_branches<T: Ord>(
    center: usize,
    a: usize,
    b: usize,
    neighbors: &[Vec<(usize, usize)>],
    bonds: &[ChemicalBond],
    identity: impl Fn(usize) -> T,
) -> bool {
    let branch = |root: usize| {
        let mut seen = BTreeSet::from([center, root]);
        let mut layer = vec![root];
        let mut result = Vec::new();
        while !layer.is_empty() {
            let mut signature = Vec::new();
            let mut next = Vec::new();
            for atom in layer {
                let mut edges = Vec::new();
                for &(index, neighbor) in &neighbors[atom] {
                    edges.push((bond_kind_name(bonds[index].kind), identity(neighbor)));
                    if seen.insert(neighbor) {
                        next.push(neighbor);
                    }
                }
                edges.sort_unstable();
                signature.push((identity(atom), edges));
            }
            signature.sort_unstable();
            result.push(signature);
            layer = next;
        }
        result
    };
    branch(a) == branch(b)
}

// Do not assign geometry to unspecified SMILES merely because it was laid out.
fn infer_imported_alkenes(
    nodes: &[&Node],
    display: &[&Bond],
    bonds: &[ChemicalBond],
) -> Vec<chemsema_chemistry::DoubleBondStereo> {
    use chemsema_chemistry::{DoubleBondConfiguration, DoubleBondStereo};
    let mut descriptors = Vec::new();
    use crate::{BondAbsoluteStereo, BondLinePattern};
    let definite = |bond: &Bond, endpoint: Option<&str>| {
        // A wedge from a neighboring tetrahedral center still has a
        // well-defined in-plane direction at its wide end.
        let wedge = bond.stereo.as_ref().is_some_and(|stereo| {
            matches!(stereo.kind.as_str(), "solid-wedge" | "hashed-wedge" | "hollow-wedge")
                && endpoint == Some(stereo.wide_end.as_str())
        });
        (bond.stereo.is_none() || wedge)
            && bond.properties.query_orders.is_empty()
            // ChemDraw also writes BS=N on the single bonds flanking E/Z bonds.
            && (bond.order == 1 || bond.properties.absolute_stereo != BondAbsoluteStereo::None)
            && ![
                bond.line_styles.main,
                bond.line_styles.left,
                bond.line_styles.right,
            ]
            .contains(&BondLinePattern::Wavy)
            && matches!((wedge, bond
                .meta
                .pointer("/import/sdf/stereo")
                .and_then(Value::as_i64)
                .unwrap_or(0)), (_, 0) | (true, 1 | 6))
    };
    let mut neighbors = vec![Vec::new(); nodes.len()];
    for (i, bond) in bonds.iter().enumerate() {
        neighbors[bond.begin].push((i, bond.end));
        neighbors[bond.end].push((i, bond.begin));
    }
    for (i, &source) in display.iter().enumerate() {
        if bonds[i].kind != ChemicalBondKind::Double
            || !definite(source, None)
            || !(source.meta.pointer("/import/sdf").is_some()
                || source.meta.pointer("/import/cdxml").is_some()
                || source.meta.get("alkeneStyleEdited").is_some())
        {
            continue;
        }
        let (a, b) = (bonds[i].begin, bonds[i].end);
        if !supports_geometric_stereo([a, b].map(|v| {
            (nodes[v].atomic_number, nodes[v].charge, neighbors[v].len())
        }))
        {
            continue;
        }
        // An alternative path means a ring, including Kekule aromatic bonds.
        let mut stack = vec![a];
        let mut seen = BTreeSet::from([a]);
        while let Some(v) = stack.pop() {
            for &(edge, other) in &neighbors[v] {
                if edge != i && seen.insert(other) {
                    stack.push(other);
                }
            }
        }
        if seen.contains(&b) {
            continue;
        }
        let [x, y] = nodes[a].position;
        let dx = nodes[b].position[0] - x;
        let dy = nodes[b].position[1] - y;
        let equivalent = |center, a, b| {
            equivalent_alkene_branches(center, a, b, &neighbors, bonds, |atom| {
                let n = nodes[atom];
                (n.atomic_number, n.atom_properties.isotope_mass, n.charge)
            })
        };
        let reference = |center: usize| -> Option<(usize, bool)> {
            let [cx, cy] = nodes[center].position;
            let mut first = None;
            let mut first_neighbor = None::<usize>;
            for &(edge, other) in &neighbors[center] {
                if edge == i {
                    continue;
                }
                let neighbor = nodes[other];
                if bonds[edge].kind != ChemicalBondKind::Single
                    || !definite(display[edge], Some(if bonds[edge].begin == center {
                        "begin"
                    } else {
                        "end"
                    }))
                    || (neighbors[center].len() == 2
                        && neighbor.atomic_number == 1
                        && neighbor.atom_properties.isotope_mass.is_none())
                {
                    return None;
                }
                if let Some(previous) = first_neighbor {
                    if nodes[previous].atomic_number == neighbor.atomic_number
                        && equivalent(center, previous, other)
                    {
                        return None;
                    }
                } else {
                    first_neighbor = Some(other);
                }
                let vx = neighbor.position[0] - cx;
                let vy = neighbor.position[1] - cy;
                let cross = dx * vy - dy * vx;
                if !cross.is_finite() || cross.abs() <= 0.05 * dx.hypot(dy) * vx.hypot(vy) {
                    return None;
                }
                let side = cross > 0.0;
                if let Some((_, previous)) = first {
                    if previous == side {
                        return None;
                    }
                } else {
                    first = Some((edge, side));
                }
            }
            first
        };
        let (Some((left, l)), Some((right, r))) = (reference(a), reference(b)) else {
            continue;
        };
        descriptors.push(DoubleBondStereo {
            bond_index: i,
            begin_reference_bond: left,
            end_reference_bond: right,
            configuration: if l == r {
                DoubleBondConfiguration::Z
            } else {
                DoubleBondConfiguration::E
            },
        });
    }
    descriptors
}

fn display_bond_order(kind: ChemicalBondKind, aromatic_double: bool) -> u8 {
    match kind {
        ChemicalBondKind::Double => 2,
        ChemicalBondKind::Triple => 3,
        ChemicalBondKind::Quadruple => 4,
        ChemicalBondKind::Aromatic if aromatic_double => 2,
        _ => 1,
    }
}

// Bracketed, neutral main-group atoms explicitly suppress additional H.
// Preserve their open valences when the document is later written as MOL.
fn smiles_radical(atom: &ChemicalAtom, bond_valence_twice: u16) -> crate::AtomRadical {
    use crate::AtomRadical;
    if !atom.no_implicit || atom.charge != 0 || atom.aromatic {
        return AtomRadical::None;
    }
    let normal = match atom.atomic_number {
        1 | 9 | 17 | 35 | 53 => 1,
        6 => 4,
        7 => 3,
        8 => 2,
        _ => return AtomRadical::None,
    };
    let used = bond_valence_twice + u16::from(atom.explicit_hydrogens) * 2;
    match (normal * 2u16).checked_sub(used) {
        Some(2) => AtomRadical::Doublet,
        Some(4) => AtomRadical::Triplet,
        _ => AtomRadical::None,
    }
}

fn display_stereobond_centers(molecule: &Molecule) -> BTreeMap<usize, (usize, ChemicalChirality)> {
    let mut result = BTreeMap::new();
    let mut used = BTreeSet::new();
    for (center, atom) in molecule.atoms.iter().enumerate() {
        let Some(parity) = atom.chirality else {
            continue;
        };
        let chosen = atom.chiral_order.iter().find_map(|ligand| {
            let ChemicalChiralLigand::Atom(neighbor) = ligand else {
                return None;
            };
            molecule
                .bonds
                .iter()
                .enumerate()
                .find_map(|(bond_index, bond)| {
                    (bond.kind == ChemicalBondKind::Single
                        && !used.contains(&bond_index)
                        && ((bond.begin == center && bond.end == *neighbor)
                            || (bond.end == center && bond.begin == *neighbor)))
                        .then_some(bond_index)
                })
        });
        if let Some(bond_index) = chosen {
            used.insert(bond_index);
            result.insert(bond_index, (center, parity));
        }
    }
    result
}

fn display_wedge_kind(
    molecule: &Molecule,
    points: &[chemsema_chemistry::Point2],
    center: usize,
    chosen_bond: usize,
    desired: ChemicalChirality,
) -> String {
    // SMILES parity follows encounter order, including ring-opening slots
    // and the position of a bracket hydrogen, not sorted atom indices.
    let order = &molecule.atoms[center].chiral_order;
    let chosen = if molecule.bonds[chosen_bond].begin == center {
        molecule.bonds[chosen_bond].end
    } else {
        molecule.bonds[chosen_bond].begin
    };
    let mut vectors = order
        .iter()
        .map(|ligand| match ligand {
            ChemicalChiralLigand::Atom(neighbor) => [
                points[*neighbor].x - points[center].x,
                -(points[*neighbor].y - points[center].y),
                f64::from(*neighbor == chosen),
            ],
            ChemicalChiralLigand::Hydrogen => [0.0; 3],
        })
        .collect::<Vec<_>>();
    if let Some(slot) = order
        .iter()
        .position(|ligand| *ligand == ChemicalChiralLigand::Hydrogen)
    {
        let sum = vectors.iter().fold([0.0; 3], |mut sum, value| {
            for axis in 0..3 {
                sum[axis] += value[axis];
            }
            sum
        });
        vectors[slot] = [-sum[0], -sum[1], -sum[2]];
    }
    let solid_matches = if vectors.len() == 4 {
        let a = subtract3(vectors[1], vectors[0]);
        let b = subtract3(vectors[2], vectors[0]);
        let c = subtract3(vectors[3], vectors[0]);
        (dot3(a, cross3(b, c)) < 0.0) == (desired == ChemicalChirality::Anticlockwise)
    } else {
        desired == ChemicalChirality::Anticlockwise
    };
    if solid_matches {
        "solid-wedge".to_string()
    } else {
        "hashed-wedge".to_string()
    }
}

fn chirality_name(value: Option<ChemicalChirality>) -> Option<&'static str> {
    match value {
        Some(ChemicalChirality::Clockwise) => Some("clockwise"),
        Some(ChemicalChirality::Anticlockwise) => Some("anticlockwise"),
        None => None,
    }
}

fn bond_kind_name(value: ChemicalBondKind) -> &'static str {
    match value {
        ChemicalBondKind::Single => "single",
        ChemicalBondKind::Double => "double",
        ChemicalBondKind::Triple => "triple",
        ChemicalBondKind::Quadruple => "quadruple",
        ChemicalBondKind::Aromatic => "aromatic",
        ChemicalBondKind::Dative => "dative",
    }
}

fn bond_direction_name(value: Option<ChemicalBondDirection>) -> Option<&'static str> {
    match value {
        Some(ChemicalBondDirection::Up) => Some("up"),
        Some(ChemicalBondDirection::Down) => Some("down"),
        None => None,
    }
}

fn infer_wedge_chirality(
    fragment: &MoleculeFragment,
    target_nodes: &BTreeSet<String>,
    index_by_id: &BTreeMap<&str, usize>,
    atoms: &mut [ChemicalAtom],
    bonds: &[ChemicalBond],
    strict: bool,
) -> Result<(), String> {
    for display_bond in fragment
        .bonds
        .iter()
        .filter(|bond| target_nodes.contains(&bond.begin) && target_nodes.contains(&bond.end))
    {
        let Some(stereo) = display_bond.stereo.as_ref() else {
            continue;
        };
        if !matches!(
            stereo.kind.as_str(),
            "solid-wedge" | "hashed-wedge" | "hollow-wedge"
        ) {
            continue;
        }
        let center_id = match stereo.wide_end.as_str() {
            "end" => display_bond.begin.as_str(),
            "begin" => display_bond.end.as_str(),
            _ => continue,
        };
        let center = index_by_id[center_id];
        if atoms[center].chirality.is_some() {
            continue;
        }
        let mut neighbors = bonds
            .iter()
            .filter_map(|bond| {
                if bond.kind != ChemicalBondKind::Single {
                    return None;
                }
                if bond.begin == center {
                    Some(bond.end)
                } else if bond.end == center {
                    Some(bond.begin)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        neighbors.sort_unstable();
        neighbors.dedup();
        if !(3..=4).contains(&neighbors.len()) {
            if strict {
                return Err(format!(
                    "wedge at atom '{}' does not describe a tetrahedral center",
                    center_id
                ));
            }
            continue;
        }
        let center_node = fragment
            .nodes
            .iter()
            .find(|node| node.id == center_id)
            .unwrap();
        if let Some(source_order) = center_node
            .meta
            .pointer("/import/cdxml/bondOrdering")
            .and_then(Value::as_str)
        {
            let ordered = source_order
                .split_whitespace()
                .filter_map(|bond_id| {
                    let bond = fragment.bonds.iter().find(|bond| bond.id == bond_id)?;
                    let other = if bond.begin == center_id {
                        bond.end.as_str()
                    } else if bond.end == center_id {
                        bond.begin.as_str()
                    } else {
                        return None;
                    };
                    index_by_id.get(other).copied()
                })
                .collect::<Vec<_>>();
            if ordered.len() == neighbors.len()
                && ordered.iter().copied().collect::<BTreeSet<_>>().len() == neighbors.len()
                && ordered.iter().all(|neighbor| neighbors.contains(neighbor))
            {
                neighbors = ordered;
            }
        }
        let elevated_id = if center_id == display_bond.begin {
            display_bond.end.as_str()
        } else {
            display_bond.begin.as_str()
        };
        let elevated = index_by_id[elevated_id];
        let z = if stereo.kind == "hashed-wedge" {
            -1.0
        } else {
            1.0
        };
        let mut vectors = neighbors
            .iter()
            .map(|neighbor| {
                let node_id = index_by_id
                    .iter()
                    .find_map(|(id, index)| (*index == *neighbor).then_some(*id))
                    .unwrap();
                let node = fragment
                    .nodes
                    .iter()
                    .find(|node| node.id == node_id)
                    .unwrap();
                [
                    node.position[0] - center_node.position[0],
                    -(node.position[1] - center_node.position[1]),
                    if *neighbor == elevated { z } else { 0.0 },
                ]
            })
            .collect::<Vec<_>>();
        let mut order = neighbors
            .iter()
            .copied()
            .map(ChemicalChiralLigand::Atom)
            .collect::<Vec<_>>();
        if neighbors.len() == 3 {
            let sum = vectors.iter().fold([0.0; 3], |mut sum, value| {
                for axis in 0..3 {
                    sum[axis] += value[axis];
                }
                sum
            });
            vectors.push([-sum[0], -sum[1], -sum[2]]);
            order.push(ChemicalChiralLigand::Hydrogen);
            atoms[center].explicit_hydrogens = 1;
            atoms[center].no_implicit = true;
        }
        let a = subtract3(vectors[1], vectors[0]);
        let b = subtract3(vectors[2], vectors[0]);
        let c = subtract3(vectors[3], vectors[0]);
        let volume = dot3(a, cross3(b, c));
        if volume.abs() < 1e-8 {
            if strict {
                return Err(format!(
                    "wedge at atom '{}' has degenerate geometry",
                    center_id
                ));
            }
            continue;
        }
        atoms[center].chirality = Some(if volume < 0.0 {
            ChemicalChirality::Anticlockwise
        } else {
            ChemicalChirality::Clockwise
        });
        atoms[center].chiral_order = order;
    }
    Ok(())
}

fn subtract3(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn cross3(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn dot3(left: [f64; 3], right: [f64; 3]) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn meta_str<'a>(meta: &'a Value, pointer: &str) -> Option<&'a str> {
    meta.pointer(pointer).and_then(Value::as_str)
}

fn meta_bool(meta: &Value, pointer: &str) -> Option<bool> {
    meta.pointer(pointer).and_then(Value::as_bool)
}

fn meta_u32(meta: &Value, pointer: &str) -> Option<u32> {
    meta.pointer(pointer)
        .and_then(Value::as_u64)
        .and_then(|value| value.try_into().ok())
}

fn meta_u8(meta: &Value, pointer: &str) -> Option<u8> {
    meta.pointer(pointer)
        .and_then(Value::as_u64)
        .and_then(|value| value.try_into().ok())
}

fn node_smiles_source_matches(node: &Node) -> bool {
    meta_u8(&node.meta, "/chemistry/smiles/sourceAtomicNumber")
        .is_none_or(|value| value == node.atomic_number)
        && meta_str(&node.meta, "/chemistry/smiles/sourceSymbol")
            .is_none_or(|value| value == node.element)
        && node
            .meta
            .pointer("/chemistry/smiles/sourceCharge")
            .and_then(Value::as_i64)
            .is_none_or(|value| value == i64::from(node.charge))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EditorCommand;

    #[test]
    fn chemical_validation_skips_the_empty_editor_fragment() {
        let engine = Engine::new();
        let report: Value =
            serde_json::from_str(&engine.chemical_validation_json().unwrap()).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report["moleculeCount"], 0);
        assert_eq!(report["issues"], json!([]));
    }

    #[test]
    fn chemical_validation_still_reports_invalid_valence_in_a_drawn_fragment() {
        let mut engine = Engine::new();
        let mut shared_node = None;
        for (x, y) in [(60, 100), (140, 100), (100, 60), (100, 140), (70, 70)] {
            let command = serde_json::from_value(json!({
                "type": "add-bond",
                "begin": {"nodeId": shared_node, "x": 100, "y": 100},
                "end": {"x": x, "y": y},
                "order": 1,
                "variant": "single"
            }))
            .unwrap();
            assert!(engine.execute_command(command).unwrap().changed);
            if shared_node.is_none() {
                let editable = engine.state().document.editable_fragment().unwrap();
                shared_node = Some(editable.fragment.nodes[0].id.clone());
            }
        }

        let report: Value =
            serde_json::from_str(&engine.chemical_validation_json().unwrap()).unwrap();
        assert_eq!(report["ok"], false, "{report}");
        assert_eq!(report["moleculeCount"], 1);
        assert_eq!(report["molecules"][0]["atomCount"], 6);
        assert_eq!(report["molecules"][0]["bondCount"], 5);
        assert_ne!(report["issues"][0]["kind"], "conversion");
    }

    #[test]
    fn smiles_insert_is_one_undo_step_and_switch_selects_all_components() {
        let mut engine = Engine::new();
        let result = engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "c1ccccc1.CC".to_string(),
                x: 120.0,
                y: 80.0,
            })
            .unwrap();
        assert!(result.changed);
        assert_eq!(result.undo_depth, 1);
        assert_eq!(
            engine
                .state()
                .document
                .editable_fragment()
                .unwrap()
                .fragment
                .nodes
                .len(),
            8
        );
        let mut tool = engine.state().tool.clone();
        tool.active_tool = Tool::Select;
        engine.set_tool_state(tool);
        assert_eq!(engine.state().selection.nodes.len(), 8);
        assert_eq!(engine.state().selection.bonds.len(), 7);
        assert!(engine.undo());
        assert!(engine
            .state()
            .document
            .editable_fragment()
            .unwrap()
            .fragment
            .nodes
            .is_empty());
    }

    #[test]
    fn invalid_smiles_does_not_mutate_or_create_history() {
        let mut engine = Engine::new();
        let before = engine.document_json().unwrap();
        let error = engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "C1CC".to_string(),
                x: 0.0,
                y: 0.0,
            })
            .unwrap_err();
        assert!(error.contains("ring 1"));
        assert_eq!(engine.document_json().unwrap(), before);
        assert!(!engine.can_undo());
    }

    #[test]
    fn skeletal_isotope_analysis_distinguishes_display_zero_from_explicit_zero() {
        let mut engine = Engine::new();
        engine.execute_command(EditorCommand::InsertSmiles {
            smiles: "CC".into(),
            x: 10.0,
            y: 10.0,
        }).unwrap();
        engine.select_all();
        for (override_count, expected) in [(None, 3), (Some(0), 0), (Some(2), 2)] {
            let entry = engine.state.document.editable_fragment_mut().unwrap();
            let node = &mut entry.fragment.nodes[0];
            node.meta = Value::Null;
            node.atom_properties.isotope_mass = Some(13);
            node.num_hydrogens = 0;
            node.label = None;
            crate::set_node_user_num_hydrogens_override(node, override_count);
            let before = engine.document_json().unwrap();
            let output = engine.chemical_analysis_output(
                ChemicalAnalysisFormat::Smiles,
                &CommandTargetSet::default(),
            ).unwrap();
            let parsed = chemsema_chemistry::parse_smiles(output["value"].as_str().unwrap()).unwrap();
            let tagged = parsed.atoms.iter().find(|a| a.isotope == Some(13)).unwrap();
            assert_eq!(tagged.explicit_hydrogens, expected);
            assert_eq!(engine.document_json().unwrap(), before);
        }
    }

    #[test]
    fn analysis_uses_current_isotope_even_after_edit_or_import() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "[13CH3]F".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        for mass in [Some(14_i16), None, Some(13)] {
            let entry = engine.state.document.editable_fragment_mut().unwrap();
            let node = &mut entry.fragment.nodes[0];
            node.atom_properties.isotope_mass = mass;
            if mass == Some(13) {
                node.meta = Value::Null;
            }
            let object = entry.object.id.clone();
            let output = engine
                .chemical_analysis_output(
                    ChemicalAnalysisFormat::Smiles,
                    &CommandTargetSet {
                        objects: vec![object],
                        ..CommandTargetSet::default()
                    },
                )
                .unwrap();
            let parsed =
                chemsema_chemistry::parse_smiles(output["value"].as_str().unwrap()).unwrap();
            let carbon = parsed
                .atoms
                .iter()
                .find(|atom| atom.atomic_number == 6)
                .unwrap();
            assert_eq!(carbon.isotope, mass.map(|value| value as u16));
        }
    }

    #[test]
    fn cdxml_labeled_open_carbon_respects_hydrogens_without_radical_attribute() {
        for (count, expected) in [(2, "C[CH2]"), (3, "CC")] {
            let mut engine = Engine::new();
            engine
                .load_cdxml_document(&format!(
                    r#"<CDXML><page id="1"><fragment id="2">
                    <n id="3" p="0 0"/><n id="4" p="30 0" NumHydrogens="{count}">
                    <t><s face="96">CH{count}</s></t></n>
                    <b id="5" B="3" E="4"/></fragment></page></CDXML>"#
                ))
                .unwrap();
            let object = engine
                .state
                .document
                .editable_fragment()
                .unwrap()
                .object
                .id
                .clone();
            let mol = engine
                .chemical_molecule_for_targets(&CommandTargetSet {
                    objects: vec![object],
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(
                write_canonical_smiles(&mol).unwrap(),
                write_canonical_smiles(&chemsema_chemistry::parse_smiles(expected).unwrap())
                    .unwrap()
            );
        }
    }

    #[test]
    fn analysis_preserves_bracket_hydrogens_without_smiles_metadata() {
        for smiles in ["[CH3]", "[OH]", "[O]", "[NH4+]", "[13CH3]F", "[18OH2]"] {
            let mut engine = Engine::new();
            engine
                .execute_command(EditorCommand::InsertSmiles {
                    smiles: smiles.to_string(),
                    x: 10.0,
                    y: 10.0,
                })
                .unwrap();
            let entry = engine.state.document.editable_fragment_mut().unwrap();
            for node in &mut entry.fragment.nodes {
                node.meta = Value::Null;
            }
            let object = entry.object.id.clone();
            let output = engine
                .chemical_analysis_output(
                    ChemicalAnalysisFormat::Smiles,
                    &CommandTargetSet {
                        objects: vec![object],
                        ..Default::default()
                    },
                )
                .unwrap();
            let mol = chemsema_chemistry::parse_smiles(smiles).unwrap();
            assert_eq!(
                output["value"],
                write_canonical_smiles(&mol).unwrap(),
                "{smiles}"
            );
        }
    }

    #[test]
    fn imported_salt_analysis_respects_fragment_selection_and_bond_boundaries() {
        let mut engine = Engine::new();
        engine
            .load_cdxml_document(
                r#"<CDXML><page id="1">
                <fragment id="2"><n id="3" p="0 0" Element="11" Charge="1"/></fragment>
                <fragment id="4"><n id="5" p="40 0" Element="8" Charge="-1"/>
                <n id="6" p="60 0" Element="6"/><b id="7" B="5" E="6" Order="1"/></fragment>
                </page></CDXML>"#,
            )
            .unwrap();
        let entries = engine.state.document.editable_fragments();
        let objects = entries
            .iter()
            .filter(|entry| !entry.fragment.nodes.is_empty())
            .map(|entry| entry.object.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(objects.len(), 2);
        let nodes = entries
            .iter()
            .flat_map(|entry| entry.fragment.nodes.iter())
            .map(|node| node.id.clone())
            .collect::<Vec<_>>();
        let together = engine
            .chemical_molecule_for_targets(&CommandTargetSet {
                nodes: nodes.clone(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(together.components().len(), 2);
        assert_eq!(together.atoms.len(), 3);
        let separate = engine
            .chemical_molecule_for_targets(&CommandTargetSet {
                objects: vec![objects[1].clone()],
                ..Default::default()
            })
            .unwrap();
        assert_eq!(separate.atoms.len(), 2);
        let error = engine
            .chemical_molecule_for_targets(&CommandTargetSet {
                nodes: nodes[..2].to_vec(),
                ..Default::default()
            })
            .unwrap_err();
        assert!(error.contains("crosses its boundary"));
    }

    #[test]
    fn imported_alkene_geometry_requires_clear_distinct_substituents() {
        fn copy(y: i32, extra: &str, wavy: bool) -> String {
            let mut engine = Engine::new();
            let xml = format!(
                r#"<CDXML><page id="1"><fragment id="2">
                <n id="3" p="0 10" Element="9"/><n id="4" p="15 0" Element="6"/>
                <n id="5" p="35 0" Element="6"/><n id="6" p="50 {y}" Element="9"/>
                <b id="7" B="3" E="4" Order="1"/><b id="8" B="4" E="5" Order="2"/>
                <b id="9" B="5" E="6" Order="1"/>{extra}</fragment></page></CDXML>"#
            );
            engine.load_cdxml_document(&xml).unwrap();
            let entry = engine.state.document.editable_fragment_mut().unwrap();
            if wavy {
                entry.fragment.bonds[0].line_styles.main = crate::BondLinePattern::Wavy;
            }
            let object = entry.object.id.clone();
            let molecule = engine
                .chemical_molecule_for_targets(&CommandTargetSet {
                    objects: vec![object],
                    ..Default::default()
                })
                .unwrap();
            write_canonical_smiles(&molecule).unwrap()
        }
        let same = copy(10, "", false);
        let opposite = copy(-10, "", false);
        let marked = |s: &str| s.contains('/') || s.contains('\\');
        assert!(marked(&same) && marked(&opposite));
        assert_ne!(same, opposite);
        assert!(!marked(&copy(0, "", false)));
        assert!(!marked(&copy(10, "", true)));
        let symmetric = r#"<n id="10" p="0 -10" Element="9"/><b id="11" B="10" E="4" Order="1"/>"#;
        assert!(!marked(&copy(10, symmetric, false)));
    }

    #[test]
    fn sdf_alkene_substituents_can_differ_beyond_the_first_shell() {
        for text in [
            "C/C=C/[C@H](O)C",
            r"C/C=C\[C@H](O)C",
            "C/C=N/O",
            r"C/C=N\O",
            "C/C(=N/O)C(C)C",
            r"C/C(=N\O)C(C)C",
            "CC=NO",
            "F/C=C(/C=C/F)C=C",
            "F/C=C(/C=C/F)C=C/Br",
            r"C(/Br)(Cl)=C(I)\C=C\F",
            r"C(=C(C=C/C(Cl)=C\F)/Br)/I",
            r"I/C=C(C=C/C(Cl)=C\F)\Br",
        ] {
            let mut engine = Engine::new();
            engine.execute_command(EditorCommand::PasteSmiles {
                smiles: text.into(),
                x: 100.0,
                y: 100.0,
            }).unwrap();
            let sdf = crate::sdf::document_to_sdf(&engine.state.document).unwrap();
            let mut other = Engine::new();
            other.load_sdf_document(&sdf).unwrap();
            other.select_all();
            let result = other.chemical_analysis_output(
                ChemicalAnalysisFormat::Smiles,
                &CommandTargetSet::default(),
            ).unwrap();
            let expected = write_canonical_smiles(&chemsema_chemistry::parse_smiles(text).unwrap()).unwrap();
            assert_eq!(result["value"], expected, "{text}");
        }
    }

    #[test]
    fn sdf_preserves_unspecified_alkene_beside_a_specified_one() {
        for (smiles, v3000) in [("CC=C/C=C/F", false), ("[13CH3]C=C/C=C/F", true)] {
            let mut engine = Engine::new();
            engine.execute_command(EditorCommand::PasteSmiles {
                smiles: smiles.into(),
                x: 100.0,
                y: 100.0,
            }).unwrap();
            let sdf = crate::sdf::document_to_sdf(&engine.state.document).unwrap();
            let marker = if v3000 { " CFG=2" } else { "  2  3  2  3" };
            assert_eq!(sdf.matches(marker).count(), 1, "{sdf}");
            let reopened = crate::sdf::parse_sdf_document(&sdf, None).unwrap();
            let saved = crate::sdf::document_to_sdf(&reopened).unwrap();
            assert_eq!(saved.matches(marker).count(), 1, "{saved}");
        }
    }

    #[test]
    fn repeated_smiles_paste_avoids_existing_structure_and_undo_restores_it() {
        let mut engine = Engine::new();
        let paste = EditorCommand::PasteSmiles {
            smiles: "F/C(Cl)=C(/Br)I".to_string(),
            x: 60.0,
            y: 60.0,
        };
        engine.execute_command(paste.clone()).unwrap();
        let before = engine.state.document.clone();
        let first = engine.structure_occupied_bounds();
        assert_eq!(first.len(), 1);
        engine.execute_command(paste).unwrap();
        let mut both = engine.structure_occupied_bounds();
        assert_eq!(both.len(), 2);
        both.sort_by(|a,b| a[0].total_cmp(&b[0]));
        assert!(both[0][2] < both[1][0] || both[0][3] < both[1][1]);
        assert!(engine.undo());
        assert_eq!(engine.state.document, before);
        assert!(engine.redo());
        assert_eq!(engine.structure_occupied_bounds(), both);
    }

    #[test]
    fn selected_import_round_trips_to_smiles() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "[13C@@H:7](F)(Cl)[NH3+]".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let mut tool = engine.state().tool.clone();
        tool.active_tool = Tool::Select;
        engine.set_tool_state(tool);
        let output = engine
            .chemical_analysis_output(ChemicalAnalysisFormat::Smiles, &CommandTargetSet::default())
            .unwrap();
        let reparsed = chemsema_chemistry::parse_smiles(output["value"].as_str().unwrap()).unwrap();
        assert_eq!(reparsed.atoms.len(), 4);
        assert!(reparsed.atoms.iter().any(|atom| atom.charge == 1));
        assert_eq!(output["canonical"], true);
        assert!(output["canonicalReason"].is_null());
        assert_eq!(output["tetrahedralCenters"][0]["cip"], "R");
    }

    #[test]
    fn imported_smiles_uses_sanitized_hydrogen_semantics_and_canonical_output() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "CCO".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let entry = engine.state().document.editable_fragment().unwrap();
        let oxygen = entry
            .fragment
            .nodes
            .iter()
            .find(|node| node.element == "O")
            .unwrap();
        assert_eq!(oxygen.num_hydrogens, 1);
        let targets = CommandTargetSet {
            objects: vec![entry.object.id.clone()],
            ..CommandTargetSet::default()
        };
        let output = engine
            .chemical_analysis_output(ChemicalAnalysisFormat::Smiles, &targets)
            .unwrap();
        assert_eq!(output["canonical"], true);
        assert_eq!(output["implicitHydrogens"].as_array().unwrap().len(), 3);
        assert_eq!(output["properties"]["formula"], "C2H6O");

        let mut bracketed = Engine::new();
        bracketed
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "[O]".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        assert_eq!(
            bracketed
                .state()
                .document
                .editable_fragment()
                .unwrap()
                .fragment
                .nodes[0]
                .num_hydrogens,
            0
        );
    }

    #[test]
    fn inchi_respects_atoms_without_implicit_hydrogens() {
        for (smiles, expected) in [
            ("[CH3]", "InChI=1S/CH3/h1H3"),
            ("[13CH3]", "InChI=1S/CH3/h1H3/i1+1"),
            ("[O]", "InChI=1S/O"),
            ("[H]", "InChI=1S/H"),
            ("[OH]", "InChI=1S/HO/h1H"),
            ("C[CH2]", "InChI=1S/C2H5/c1-2/h1H2,2H3"),
            ("[CH3][C@H](F)[CH2]", "InChI=1S/C3H6F/c1-3(2)4/h3H,1H2,2H3/t3-/m1/s1"),
            ("C", "InChI=1S/CH4/h1H4"),
            ("O", "InChI=1S/H2O/h1H2"),
        ] {
            let mut engine = Engine::new();
            engine.execute_command(EditorCommand::InsertSmiles {
                smiles: smiles.into(),
                x: 10.0,
                y: 10.0,
            }).unwrap();
            engine.select_all();
            let output = engine.chemical_analysis_output(
                ChemicalAnalysisFormat::Inchi,
                &CommandTargetSet::default(),
            ).unwrap();
            assert_eq!(output["value"], expected, "{smiles}");
        }
    }

    #[test]
    fn tetrahedral_import_has_one_wedge_and_official_inchi_stereo() {
        fn analyze(smiles: &str) -> (String, String) {
            let mut engine = Engine::new();
            engine
                .execute_command(EditorCommand::InsertSmiles {
                    smiles: smiles.to_string(),
                    x: 10.0,
                    y: 10.0,
                })
                .unwrap();
            let entry = engine.state().document.editable_fragment().unwrap();
            assert_eq!(
                entry
                    .fragment
                    .bonds
                    .iter()
                    .filter(|bond| bond.stereo.is_some())
                    .count(),
                1
            );
            let targets = CommandTargetSet {
                objects: vec![entry.object.id.clone()],
                ..CommandTargetSet::default()
            };
            let smiles_output = engine
                .chemical_analysis_output(ChemicalAnalysisFormat::Smiles, &targets)
                .unwrap();
            let inchi_output = engine
                .chemical_analysis_output(ChemicalAnalysisFormat::Inchi, &targets)
                .unwrap();
            (
                smiles_output["tetrahedralCenters"][0]["cip"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                inchi_output["value"].as_str().unwrap().to_string(),
            )
        }

        let l = analyze("N[C@@H](C)C(=O)O");
        let d = analyze("N[C@H](C)C(=O)O");
        assert_eq!(l.0, "S");
        assert_eq!(d.0, "R");
        assert_eq!(
            l.1,
            "InChI=1S/C3H7NO2/c1-2(4)3(5)6/h2H,4H2,1H3,(H,5,6)/t2-/m0/s1"
        );
        assert_ne!(l.1, d.1);
        assert!(d.1.contains("/t2-/m1/s1"), "{}", d.1);
    }

    #[test]
    fn displayed_wedge_can_reconstruct_tetrahedral_smiles_without_source_parity() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "N[C@@H](C)C(=O)O".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let entry = engine.state.document.editable_fragment_mut().unwrap();
        for node in &mut entry.fragment.nodes {
            if node
                .meta
                .pointer("/chemistry/smiles/chirality")
                .is_some_and(|value| !value.is_null())
            {
                node.meta["chemistry"]["smiles"]["chirality"] = Value::Null;
                node.meta["chemistry"]["smiles"]["chiralOrder"] = Value::Null;
            }
        }
        let object = entry.object.id.clone();
        let output = engine
            .chemical_analysis_output(
                ChemicalAnalysisFormat::Smiles,
                &CommandTargetSet {
                    objects: vec![object],
                    ..CommandTargetSet::default()
                },
            )
            .unwrap();
        assert_eq!(output["tetrahedralCenters"][0]["cip"], "S");
    }

    #[test]
    fn editing_imported_wedge_invalidates_source_chirality() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "N[C@@H](C)C(=O)O".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let entry = engine.state.document.editable_fragment_mut().unwrap();
        let wedge = entry
            .fragment
            .bonds
            .iter_mut()
            .find(|bond| bond.stereo.is_some())
            .unwrap();
        let stereo = wedge.stereo.as_mut().unwrap();
        stereo.kind = if stereo.kind == "solid-wedge" {
            "hashed-wedge".to_string()
        } else {
            "solid-wedge".to_string()
        };
        let object = entry.object.id.clone();
        let output = engine
            .chemical_analysis_output(
                ChemicalAnalysisFormat::Smiles,
                &CommandTargetSet {
                    objects: vec![object],
                    ..CommandTargetSet::default()
                },
            )
            .unwrap();
        assert_eq!(output["tetrahedralCenters"][0]["cip"], "R");
    }

    #[test]
    fn adjacent_tetrahedral_centers_receive_distinct_display_wedges() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "N[C@@H](Cl)[C@@H](Cl)C".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let entry = engine.state().document.editable_fragment().unwrap();
        assert_eq!(
            entry
                .fragment
                .bonds
                .iter()
                .filter(|bond| bond.stereo.is_some())
                .count(),
            2
        );
    }

    #[test]
    fn disconnected_import_stays_one_record_after_save_and_reload() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "c1ccccc1.CC".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let saved = engine.document_json().unwrap();
        let mut reopened = Engine::new();
        reopened.load_document_json(&saved).unwrap();
        assert_eq!(reopened.state().document.editable_fragments().len(), 1);
        let entry = reopened.state().document.editable_fragment().unwrap();
        assert_eq!(entry.fragment.nodes.len(), 8);
        assert_eq!(entry.fragment.bonds.len(), 7);
    }

    #[test]
    fn edited_aromatic_display_bond_invalidates_imported_aromatic_authority() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "c1ccccc1".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let object_id = engine
            .state()
            .document
            .editable_fragment()
            .unwrap()
            .object
            .id
            .clone();
        let entry = engine.state.document.editable_fragment_mut().unwrap();
        entry
            .fragment
            .bonds
            .iter_mut()
            .find(|bond| bond.order == 2)
            .unwrap()
            .order = 1;
        let output = engine
            .chemical_analysis_output(
                ChemicalAnalysisFormat::Smiles,
                &CommandTargetSet {
                    objects: vec![object_id],
                    ..CommandTargetSet::default()
                },
            )
            .unwrap();
        assert!(!output["value"].as_str().unwrap().contains(':'));
        assert_eq!(output["properties"]["formula"], "C6H8");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn official_inchi_backend_analyzes_selected_molecule() {
        let mut engine = Engine::new();
        engine
            .execute_command(EditorCommand::InsertSmiles {
                smiles: "CCO".to_string(),
                x: 10.0,
                y: 10.0,
            })
            .unwrap();
        let targets = CommandTargetSet {
            objects: vec![engine
                .state()
                .document
                .editable_fragment()
                .unwrap()
                .object
                .id
                .clone()],
            ..CommandTargetSet::default()
        };
        let inchi = engine
            .chemical_analysis_output(ChemicalAnalysisFormat::Inchi, &targets)
            .unwrap();
        let key = engine
            .chemical_analysis_output(ChemicalAnalysisFormat::InchiKey, &targets)
            .unwrap();
        assert_eq!(inchi["value"], "InChI=1S/C2H6O/c1-2-3/h3H,2H2,1H3");
        assert_eq!(key["value"], "LFQSCWFLJHTTHZ-UHFFFAOYSA-N");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn official_inchi_backend_preserves_e_z_stereo() {
        let analyze = |smiles: &str| {
            let mut engine = Engine::new();
            engine
                .execute_command(EditorCommand::InsertSmiles {
                    smiles: smiles.to_string(),
                    x: 10.0,
                    y: 10.0,
                })
                .unwrap();
            let object = engine
                .state()
                .document
                .editable_fragment()
                .unwrap()
                .object
                .id
                .clone();
            engine
                .chemical_analysis_output(
                    ChemicalAnalysisFormat::Inchi,
                    &CommandTargetSet {
                        objects: vec![object],
                        ..CommandTargetSet::default()
                    },
                )
                .unwrap()["value"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let e = analyze("F/C=C/F");
        let z = analyze("F/C=C\\F");
        // PubChem CID 5365501 (trans/E) and CID 5462921 (cis/Z).
        assert_eq!(e, "InChI=1S/C2H2F2/c3-1-2-4/h1-2H/b2-1+");
        assert_eq!(z, "InChI=1S/C2H2F2/c3-1-2-4/h1-2H/b2-1-");
    }
}

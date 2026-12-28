use crate::{Bond, BondKind, ChemistryError, ChemistryErrorKind, Molecule};
use std::collections::BTreeMap;

const MAX_CANONICAL_SEARCH_STATES: usize = 200_000;

#[cfg(test)]
fn canonical_ranks(molecule: &Molecule) -> Result<Vec<usize>, ChemistryError> {
    ranks_with_stereo(molecule, &crate::sanitize(molecule)?.double_bond_stereo)
}

pub(crate) fn ranks_with_stereo(
    molecule: &Molecule,
    stereo: &[crate::DoubleBondStereo],
) -> Result<Vec<usize>, ChemistryError> {
    let mut components = Vec::new();
    let mut budget = MAX_CANONICAL_SEARCH_STATES;
    for atoms in molecule.components() {
        let (code, order) = canonical_component(molecule, stereo, &atoms, &mut budget)?;
        components.push((code, order));
    }
    components.sort_by(|left, right| left.0.cmp(&right.0));
    let mut ranks = vec![0; molecule.atoms.len()];
    let mut next_rank = 0;
    for (_, order) in components {
        for atom in order {
            ranks[atom] = next_rank;
            next_rank += 1;
        }
    }
    Ok(ranks)
}

fn canonical_component(
    molecule: &Molecule,
    stereo: &[crate::DoubleBondStereo],
    atoms: &[usize],
    budget: &mut usize,
) -> Result<(String, Vec<usize>), ChemistryError> {
    let initial_signatures = atoms
        .iter()
        .map(|atom| atom_invariant(molecule, *atom))
        .collect::<Vec<_>>();
    let colors = rank_signatures(&initial_signatures);
    let mut best = None;
    search(molecule, stereo, atoms, colors, budget, &mut best)?;
    best.ok_or_else(|| ChemistryError {
        kind: ChemistryErrorKind::Unsupported,
        message: "canonical atom ranking did not produce a labeling".to_string(),
        atom_index: None,
        bond_index: None,
    })
}

fn search(
    molecule: &Molecule,
    stereo: &[crate::DoubleBondStereo],
    atoms: &[usize],
    colors: Vec<usize>,
    budget: &mut usize,
    best: &mut Option<(String, Vec<usize>)>,
) -> Result<(), ChemistryError> {
    if *budget == 0 {
        return Err(ChemistryError {
            kind: ChemistryErrorKind::Unsupported,
            message: format!(
                "canonical atom ranking exceeded {} symmetry-search states",
                MAX_CANONICAL_SEARCH_STATES
            ),
            atom_index: None,
            bond_index: None,
        });
    }
    *budget -= 1;
    let colors = refine(molecule, atoms, colors);
    let classes = color_classes(atoms, &colors);
    let tied = classes
        .iter()
        .filter(|(_, members)| members.len() > 1)
        .min_by_key(|(color, members)| (members.len(), **color));
    let Some((_, members)) = tied else {
        let mut order = atoms.to_vec();
        order.sort_by_key(|atom| colors[position_of(atoms, *atom)]);
        let code = component_code(molecule, &order, stereo);
        if best.as_ref().is_none_or(|(best_code, _)| code < *best_code) {
            *best = Some((code, order));
        }
        return Ok(());
    };

    let next_color = colors.iter().copied().max().unwrap_or(0) + 1;
    for atom in members {
        let mut individualized = colors.clone();
        individualized[position_of(atoms, *atom)] = next_color;
        search(molecule, stereo, atoms, individualized, budget, best)?;
    }
    Ok(())
}

fn refine(molecule: &Molecule, atoms: &[usize], mut colors: Vec<usize>) -> Vec<usize> {
    loop {
        let signatures = atoms
            .iter()
            .enumerate()
            .map(|(position, atom)| {
                let mut neighbors = molecule
                    .bonds
                    .iter()
                    .filter_map(|bond| {
                        let neighbor = if bond.begin == *atom {
                            Some(bond.end)
                        } else if bond.end == *atom {
                            Some(bond.begin)
                        } else {
                            None
                        }?;
                        atoms
                            .iter()
                            .position(|candidate| *candidate == neighbor)
                            .map(|neighbor_position| {
                                (bond_invariant(bond, *atom), colors[neighbor_position])
                            })
                    })
                    .collect::<Vec<_>>();
                neighbors.sort();
                // Refine each existing class in place. A string prefix sorts
                // class 10 before 2 and can repeatedly relabel a stable partition.
                // The initial classes already encode each atom's invariant.
                (colors[position], neighbors)
            })
            .collect::<Vec<_>>();
        let refined = rank_signatures(&signatures);
        if refined == colors {
            return colors;
        }
        colors = refined;
    }
}

fn rank_signatures<T: Ord + Clone>(signatures: &[T]) -> Vec<usize> {
    let mut unique = signatures.to_vec();
    unique.sort();
    unique.dedup();
    signatures
        .iter()
        .map(|signature| unique.binary_search(signature).unwrap())
        .collect()
}

fn color_classes(atoms: &[usize], colors: &[usize]) -> BTreeMap<usize, Vec<usize>> {
    let mut classes = BTreeMap::<usize, Vec<usize>>::new();
    for (position, atom) in atoms.iter().enumerate() {
        classes.entry(colors[position]).or_default().push(*atom);
    }
    classes
}

#[cfg(test)]
fn canonical_code(molecule: &Molecule, order: &[usize]) -> String {
    component_code(molecule, order, &[])
}

fn component_code(
    molecule: &Molecule,
    order: &[usize],
    stereo: &[crate::DoubleBondStereo],
) -> String {
    let positions = order
        .iter()
        .enumerate()
        .map(|(position, atom)| (*atom, position))
        .collect::<BTreeMap<_, _>>();
    let atoms = order
        .iter()
        .map(|atom| atom_invariant(molecule, *atom))
        .collect::<Vec<_>>()
        .join(";");
    let mut bonds = molecule
        .bonds
        .iter()
        .filter_map(|bond| {
            let left = positions.get(&bond.begin).copied()?;
            let right = positions.get(&bond.end).copied()?;
            let (first, second, from) = if left <= right {
                (left, right, bond.begin)
            } else {
                (right, left, bond.end)
            };
            Some(format!("{first}-{second}:{}", bond_invariant(bond, from)))
        })
        .collect::<Vec<_>>();
    bonds.sort();
    let mut code = format!("{atoms}|{}", bonds.join(";"));
    // Break constitutional ties with the configuration relative to this
    // candidate order. Input slash orientation is traversal-dependent.
    if !stereo.is_empty() {
        let mut labels = Vec::new();
        for descriptor in stereo {
            let double = &molecule.bonds[descriptor.bond_index];
            let Some(&left) = positions.get(&double.begin) else {
                continue;
            };
            let right = positions[&double.end];
            let swapped = |center: usize, reference: usize| {
                let bond = &molecule.bonds[reference];
                let neighbor = if bond.begin == center {
                    bond.end
                } else {
                    bond.begin
                };
                molecule.bonds.iter().any(|other| {
                    if other.kind != BondKind::Single {
                        return false;
                    }
                    let atom = if other.begin == center {
                        other.end
                    } else if other.end == center {
                        other.begin
                    } else {
                        return false;
                    };
                    positions[&atom] < positions[&neighbor]
                })
            };
            let together = (descriptor.configuration == crate::DoubleBondConfiguration::Z)
                ^ swapped(double.begin, descriptor.begin_reference_bond)
                ^ swapped(double.end, descriptor.end_reference_bond);
            labels.push((left.min(right), left.max(right), together));
        }
        labels.sort_unstable();
        code.push_str(&format!("|{labels:?}"));
    }
    code
}

fn atom_invariant(molecule: &Molecule, atom: usize) -> String {
    let value = &molecule.atoms[atom];
    let degree = molecule
        .bonds
        .iter()
        .filter(|bond| bond.begin == atom || bond.end == atom)
        .count();
    format!(
        "{:03}:{:05}:{:+04}:{}:{}:{}:{}:{}:{}",
        value.atomic_number,
        value.isotope.unwrap_or(0),
        value.charge,
        value.explicit_hydrogens,
        u8::from(value.aromatic),
        u8::from(value.chirality.is_some()),
        value.atom_map.unwrap_or(0),
        u8::from(value.no_implicit),
        degree
    )
}

fn bond_invariant(bond: &Bond, from: usize) -> String {
    let kind = match bond.kind {
        BondKind::Single => 1,
        BondKind::Double => 2,
        BondKind::Triple => 3,
        BondKind::Quadruple => 4,
        BondKind::Aromatic => 5,
        BondKind::Dative => 6,
    };
    // Slash direction and @/@@ are traversal-relative. Absolute stereo is
    // normalized by the SMILES writer after constitutional ranking.
    let direction = 0;
    let dative = usize::from(bond.kind == BondKind::Dative && bond.begin != from);
    format!("{kind}:{direction}:{dative}")
}

fn position_of(atoms: &[usize], atom: usize) -> usize {
    atoms
        .iter()
        .position(|candidate| *candidate == atom)
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_smiles;

    #[test]
    fn ranks_are_invariant_to_input_atom_order() {
        let first = parse_smiles("CC(O)C(=O)N").unwrap();
        let second = parse_smiles("NC(=O)C(O)C").unwrap();
        let first_ranks = canonical_ranks(&first).unwrap();
        let second_ranks = canonical_ranks(&second).unwrap();
        assert_eq!(
            canonical_code(&first, &order_from_ranks(&first_ranks)),
            canonical_code(&second, &order_from_ranks(&second_ranks))
        );
    }

    #[test]
    fn two_digit_classes_keep_numeric_order_and_reach_a_fixed_point() {
        let first = parse_smiles("CCCCCCCCCCO").unwrap();
        let second = parse_smiles("OCCCCCCCCCC").unwrap();
        let atoms = (0..11).collect::<Vec<_>>();
        assert_eq!(refine(&first, &atoms, atoms.clone()), atoms);
        let code =
            |m: &Molecule| canonical_code(m, &order_from_ranks(&canonical_ranks(m).unwrap()));
        assert_eq!(code(&first), code(&second));
        for s in ["Cn1c(=O)c2c(ncn2C)n(C)c1=O", "CC(=O)Oc1ccccc1C(=O)O"] {
            let m = parse_smiles(s).unwrap();
            assert_eq!(canonical_ranks(&m).unwrap().len(), m.atoms.len());
        }
    }

    fn order_from_ranks(ranks: &[usize]) -> Vec<usize> {
        let mut order = (0..ranks.len()).collect::<Vec<_>>();
        order.sort_by_key(|atom| ranks[*atom]);
        order
    }
}

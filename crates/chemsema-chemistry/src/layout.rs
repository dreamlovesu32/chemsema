use crate::{BondKind, Molecule};
use std::f64::consts::{FRAC_PI_3, PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOptions {
    pub bond_length: f64,
    pub component_gap: f64,
    pub relaxation_steps: usize,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            bond_length: 54.0,
            component_gap: 108.0,
            relaxation_steps: 120,
        }
    }
}

/// Generates deterministic initial coordinates. The API is intentionally
/// separate so a fuller RDKit-derived depiction port can replace this stage.
pub fn layout_2d(molecule: &Molecule, options: LayoutOptions) -> Vec<Point2> {
    if molecule.atoms.is_empty() {
        return Vec::new();
    }
    let adjacency = adjacency(molecule);
    let mut linear = vec![false; molecule.atoms.len()];
    let mut doubles = vec![0usize; molecule.atoms.len()];
    for bond in &molecule.bonds {
        for atom in [bond.begin, bond.end] {
            match bond.kind {
                BondKind::Triple => linear[atom] = true,
                BondKind::Double => doubles[atom] += 1,
                _ => {}
            }
        }
    }
    let stereo = if molecule.bonds.iter().any(|bond| bond.direction.is_some()) {
        crate::sanitize::analyze_double_bond_stereo(molecule).unwrap_or_default()
    } else {
        Vec::new()
    };
    let components = molecule.components();
    let mut points = vec![Point2 { x: 0.0, y: 0.0 }; molecule.atoms.len()];
    let mut placed = vec![false; molecule.atoms.len()];
    let mut component_offset = 0.0;
    for component in components {
        let cycle = single_cycle(&adjacency, &component);
        let root = component
            .iter()
            .copied()
            .find(|&i| adjacency[i].len() == 1)
            .unwrap_or(component[0]);
        let mut stack = Vec::new();
        let rings = polygon_rings(&adjacency, &component);
        let bridged = rings.is_empty()
            && cycle.is_empty()
            && place_bridged_core(&adjacency, &component, &mut points, options.bond_length);
        if bridged {
            for &i in &component {
                placed[i] = true;
            }
        } else if !rings.is_empty() {
            let start = rings[0][0];
            points[start] = Point2 { x: 0., y: 0. };
            placed[start] = true;
            place_ring_block(
                &rings,
                start,
                0.,
                options.bond_length,
                &mut points,
                &mut placed,
                &mut stack,
            );
        } else if cycle.is_empty() {
            points[root] = Point2 {
                x: component_offset,
                y: 0.0,
            };
            placed[root] = true;
            stack.push((root, 0.0, 1.0));
        } else {
            let step = TAU / cycle.len() as f64;
            let radius = options.bond_length / (2.0 * (step / 2.0).sin());
            for (side, &i) in cycle.iter().enumerate() {
                let angle = PI + step * side as f64;
                points[i] = Point2 {
                    x: component_offset + radius * angle.cos(),
                    y: radius * angle.sin(),
                };
                placed[i] = true;
                if adjacency[i].len() > 2 {
                    stack.push((i, angle, 1.0));
                }
            }
        }
        while let Some((atom, incoming, turn)) = stack.pop() {
            let unplaced = adjacency[atom]
                .iter()
                .copied()
                .filter(|neighbor| !placed[*neighbor])
                .collect::<Vec<_>>();
            let count = unplaced.len();
            for (index, neighbor) in unplaced.into_iter().enumerate() {
                // Incoming points forward. Reserve the reverse direction for the parent.
                let angle = if cycle.contains(&atom) || rings.iter().any(|r| r.contains(&atom)) {
                    incoming + (index as f64 - (count - 1) as f64 / 2.0) * FRAC_PI_3
                } else if atom == root {
                    if count == 1
                        && component.len() > 2
                        && !linear[neighbor]
                        && doubles[neighbor] != 2
                    {
                        FRAC_PI_3 / 2.0
                    } else {
                        TAU * index as f64 / count as f64
                    }
                } else if count == 1 {
                    if linear[atom] || doubles[atom] == 2 {
                        incoming
                    } else {
                        incoming + turn * FRAC_PI_3
                    }
                } else {
                    incoming - PI + TAU * (index + 1) as f64 / (count + 1) as f64
                };
                points[neighbor] = Point2 {
                    x: points[atom].x + options.bond_length * angle.cos(),
                    y: points[atom].y + options.bond_length * angle.sin(),
                };
                placed[neighbor] = true;
                if rings.iter().any(|ring| ring.contains(&neighbor)) {
                    place_ring_block(
                        &rings,
                        neighbor,
                        angle,
                        options.bond_length,
                        &mut points,
                        &mut placed,
                        &mut stack,
                    );
                    continue;
                }
                stack.push((
                    neighbor,
                    angle,
                    if angle > incoming {
                        -1.0
                    } else if angle < incoming {
                        1.0
                    } else {
                        turn
                    },
                ));
            }
        }
        if !bridged
            && rings.is_empty()
            && cycle.is_empty()
            && component.iter().any(|&i| adjacency[i].len() > 2)
        {
            relax_component(molecule, &component, &mut points, options);
        }
        for config in &stereo {
            if component.contains(&molecule.bonds[config.bond_index].begin) {
                orient_double_bond(molecule, &adjacency, config, &mut points);
            }
        }
        let (min_x, max_x) = component
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |range, atom| {
                (range.0.min(points[*atom].x), range.1.max(points[*atom].x))
            });
        let shift = component_offset - min_x;
        for atom in &component {
            points[*atom].x += shift;
        }
        component_offset += max_x - min_x + options.component_gap;
    }
    points
}

// Draw a bridged bicyclic skeleton as a perimeter and the shortest
// bridge inside it. Four trivalent junctions connected pairwise form
// a tetrahedral cage; project one junction into the triangular face.
fn place_bridged_core(
    adj: &[Vec<usize>],
    component: &[usize],
    points: &mut [Point2],
    length: f64,
) -> bool {
    if component.iter().any(|&i| !matches!(adj[i].len(), 2 | 3)) {
        return false;
    }
    let junctions: Vec<_> = component
        .iter()
        .copied()
        .filter(|&i| adj[i].len() == 3)
        .collect();
    if !matches!(junctions.len(), 2 | 4) {
        return false;
    }
    let mut paths = std::collections::BTreeMap::new();
    for &a in &junctions {
        for &start in &adj[a] {
            let (mut prev, mut i) = (a, start);
            let mut path = Vec::new();
            while adj[i].len() == 2 {
                path.push(i);
                let next = if adj[i][0] == prev {
                    adj[i][1]
                } else {
                    adj[i][0]
                };
                prev = i;
                i = next;
            }
            if i == a {
                return false;
            }
            paths.entry((a, i)).or_insert_with(Vec::new).push(path);
        }
    }
    if let [a, b] = junctions.as_slice() {
        let Some(bridges) = paths.get_mut(&(*a, *b)) else {
            return false;
        };
        bridges.sort_by_key(Vec::len);
        if bridges.len() != 3 || bridges[0].is_empty() {
            return false;
        }
        let mut rim = vec![*a];
        rim.extend(bridges[1].iter().copied());
        rim.push(*b);
        rim.extend(bridges[2].iter().rev().copied());
        let step = TAU / rim.len() as f64;
        let radius = length / (2. * (step / 2.).sin());
        for (index, &i) in rim.iter().enumerate() {
            let theta = index as f64 * step;
            points[i] = Point2 {
                x: radius * theta.cos(),
                y: radius * theta.sin(),
            };
        }
        for (k, &i) in bridges[0].iter().enumerate() {
            let t = (k + 1) as f64 / (bridges[0].len() + 1) as f64;
            points[i] = Point2 {
                x: (1. - t) * points[*a].x + t * points[*b].x,
                y: (1. - t) * points[*a].y + t * points[*b].y,
            };
        }
        return true;
    }
    if paths.len() != 12 || paths.values().any(|p| p.len() != 1 || p[0].len() != 1) {
        return false;
    }
    let center = junctions[3];
    points[center] = Point2 { x: 0., y: 0. };
    for (k, &i) in junctions[..3].iter().enumerate() {
        let angle = k as f64 * TAU / 3.;
        let j = junctions[(k + 1) % 3];
        for (id, r, t) in [
            (i, 1.5, angle),
            (paths[&(i, center)][0][0], 0.75, angle),
            (paths[&(i, j)][0][0], 1.5, angle + FRAC_PI_3),
        ] {
            points[id] = Point2 {
                x: r * length * t.cos(),
                y: r * length * t.sin(),
            };
        }
    }
    true
}

// For multi-ring components, find the shortest cycle through each edge.
// Only use this construction when all independent rings can be placed
// as regular polygons sharing at most a vertex or one edge.
fn polygon_rings(adj: &[Vec<usize>], component: &[usize]) -> Vec<Vec<usize>> {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    let edges = component.iter().map(|&i| adj[i].len()).sum::<usize>() / 2;
    if edges <= component.len() || component.len() > 256 {
        return Vec::new();
    }
    let mut rings = Vec::<Vec<usize>>::new();
    let mut known = BTreeSet::new();
    for &a in component {
        for &b in &adj[a] {
            if b <= a {
                continue;
            }
            let mut prev = BTreeMap::from([(a, a)]);
            let mut queue = VecDeque::from([a]);
            while let Some(i) = queue.pop_front() {
                if i == b {
                    break;
                }
                for &j in &adj[i] {
                    if (i == a && j == b) || prev.contains_key(&j) {
                        continue;
                    }
                    prev.insert(j, i);
                    queue.push_back(j);
                }
            }
            if !prev.contains_key(&b) {
                continue;
            }
            let mut path = vec![b];
            let mut i = b;
            while i != a {
                i = prev[&i];
                path.push(i);
            }
            let mut key = path.clone();
            key.sort_unstable();
            if !known.insert(key) {
                continue;
            }
            for ring in &rings {
                let shared = path
                    .iter()
                    .copied()
                    .filter(|v| ring.contains(v))
                    .collect::<Vec<_>>();
                if shared.len() > 2 || (shared.len() == 2 && !adj[shared[0]].contains(&shared[1])) {
                    return Vec::new();
                }
            }
            rings.push(path);
        }
    }
    if rings.len() != edges + 1 - component.len() {
        return Vec::new();
    }
    rings.sort_by_key(|ring| std::cmp::Reverse(ring.len()));
    rings
}

fn place_ring_block(
    rings: &[Vec<usize>],
    start: usize,
    incoming: f64,
    length: f64,
    points: &mut [Point2],
    placed: &mut [bool],
    stack: &mut Vec<(usize, f64, f64)>,
) {
    let mut outward = std::collections::BTreeMap::from([(start, incoming)]);
    loop {
        let mut changed = false;
        for ring in rings {
            let shared = ring
                .iter()
                .enumerate()
                .filter_map(|(k, &i)| placed[i].then_some(k))
                .collect::<Vec<_>>();
            if shared.is_empty() || shared.len() == ring.len() || shared.len() > 2 {
                continue;
            }
            let step = TAU / ring.len() as f64;
            let radius = length / (2. * (step / 2.).sin());
            let mut first = shared[0];
            let mut sign = 1.;
            let center = if shared.len() == 1 {
                let idx = ring[first];
                let Some(&angle) = outward.get(&idx) else {
                    continue;
                };
                Point2 {
                    x: points[idx].x + radius * angle.cos(),
                    y: points[idx].y + radius * angle.sin(),
                }
            } else {
                if shared[1] != first + 1 {
                    first = shared[1];
                }
                let a = ring[first];
                let b = ring[(first + 1) % ring.len()];
                if !placed[b] {
                    continue;
                }
                let Some(&angle) = outward.get(&a) else {
                    continue;
                };
                let dx = points[b].x - points[a].x;
                let dy = points[b].y - points[a].y;
                if dx * angle.sin() - dy * angle.cos() < 0. {
                    sign = -1.;
                }
                let h = sign * 0.5 / (step / 2.).tan();
                Point2 {
                    x: (points[a].x + points[b].x) * 0.5 - h * dy,
                    y: (points[a].y + points[b].y) * 0.5 + h * dx,
                }
            };
            let p = points[ring[first]];
            let initial = (p.y - center.y).atan2(p.x - center.x);
            for k in 0..ring.len() {
                let i = ring[(first + k) % ring.len()];
                let angle = initial + sign * step * k as f64;
                if !placed[i] {
                    points[i] = Point2 {
                        x: center.x + radius * angle.cos(),
                        y: center.y + radius * angle.sin(),
                    };
                    placed[i] = true;
                }
                outward.insert(i, angle);
            }
            changed = true;
        }
        if !changed {
            break;
        }
    }
    for (i, angle) in outward {
        stack.push((i, angle, 1.));
    }
}

// Peel branches from a unicyclic graph, then follow the remaining ring in bond order.
fn single_cycle(adjacency: &[Vec<usize>], component: &[usize]) -> Vec<usize> {
    if component.len() < 3
        || component.iter().map(|&i| adjacency[i].len()).sum::<usize>() != 2 * component.len()
    {
        return Vec::new();
    }
    let mut degree: std::collections::BTreeMap<_, _> =
        component.iter().map(|&i| (i, adjacency[i].len())).collect();
    let mut leaves: Vec<_> = component
        .iter()
        .copied()
        .filter(|&i| degree[&i] == 1)
        .collect();
    while let Some(i) = leaves.pop() {
        degree.remove(&i);
        for j in &adjacency[i] {
            if let Some(d) = degree.get_mut(j) {
                *d -= 1;
                if *d == 1 {
                    leaves.push(*j);
                }
            }
        }
    }
    let Some(&first) = degree.keys().next() else {
        return Vec::new();
    };
    let mut cycle = vec![first];
    degree.remove(&first);
    while let Some(&i) = cycle.last() {
        let Some(&j) = adjacency[i].iter().find(|j| degree.contains_key(*j)) else {
            break;
        };
        degree.remove(&j);
        cycle.push(j);
    }
    cycle
}

// Reflect the entire substituent side, preserving bond lengths and any
// downstream E/Z configurations. Ring bonds cannot be split this way.
fn orient_double_bond(
    molecule: &Molecule,
    adjacency: &[Vec<usize>],
    stereo: &crate::DoubleBondStereo,
    points: &mut [Point2],
) {
    let bond = &molecule.bonds[stereo.bond_index];
    let origin = points[bond.begin];
    let dx = points[bond.end].x - origin.x;
    let dy = points[bond.end].y - origin.y;
    let length = dx.hypot(dy);
    if length <= f64::EPSILON {
        return;
    }
    let nx = -dy / length;
    let ny = dx / length;
    let height = |p: Point2| nx * (p.x - origin.x) + ny * (p.y - origin.y);
    let side = |index: usize, center: usize| {
        let other = &molecule.bonds[index];
        height(
            points[if other.begin == center {
                other.end
            } else {
                other.begin
            }],
        )
    };
    let product =
        side(stereo.begin_reference_bond, bond.begin) * side(stereo.end_reference_bond, bond.end);
    if product.abs() <= f64::EPSILON
        || (product > 0.0) == (stereo.configuration == crate::DoubleBondConfiguration::Z)
    {
        return;
    }
    let mut pending = vec![bond.end];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(i) = pending.pop() {
        if !seen.insert(i) {
            continue;
        }
        for &j in &adjacency[i] {
            if j == bond.begin {
                if i != bond.end {
                    return;
                }
            } else if !seen.contains(&j) {
                pending.push(j);
            }
        }
    }
    for i in seen {
        let d = height(points[i]);
        points[i].x -= 2.0 * d * nx;
        points[i].y -= 2.0 * d * ny;
    }
}

fn adjacency(molecule: &Molecule) -> Vec<Vec<usize>> {
    let mut result = vec![Vec::new(); molecule.atoms.len()];
    for bond in &molecule.bonds {
        result[bond.begin].push(bond.end);
        result[bond.end].push(bond.begin);
    }
    for neighbors in &mut result {
        neighbors.sort_unstable();
        neighbors.dedup();
    }
    result
}

fn relax_component(
    molecule: &Molecule,
    component: &[usize],
    points: &mut [Point2],
    options: LayoutOptions,
) {
    if component.len() < 3 {
        return;
    }
    let member = component
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let mut forces = vec![Point2 { x: 0.0, y: 0.0 }; points.len()];
    for step in 0..options.relaxation_steps {
        for atom in component {
            forces[*atom] = Point2 { x: 0.0, y: 0.0 };
        }
        for bond in &molecule.bonds {
            if !member.contains(&bond.begin) {
                continue;
            }
            let dx = points[bond.end].x - points[bond.begin].x;
            let dy = points[bond.end].y - points[bond.begin].y;
            let distance = (dx * dx + dy * dy).sqrt().max(0.001);
            let strength = (distance - options.bond_length) * 0.08;
            let (fx, fy) = (strength * dx / distance, strength * dy / distance);
            forces[bond.begin].x += fx;
            forces[bond.begin].y += fy;
            forces[bond.end].x -= fx;
            forces[bond.end].y -= fy;
        }
        for (position, a) in component.iter().enumerate() {
            for b in component.iter().skip(position + 1) {
                let dx = points[*b].x - points[*a].x;
                let dy = points[*b].y - points[*a].y;
                let distance2 = (dx * dx + dy * dy).max(16.0);
                let distance = distance2.sqrt();
                let strength = options.bond_length * options.bond_length * 0.035 / distance2;
                let (fx, fy) = (strength * dx / distance, strength * dy / distance);
                forces[*a].x -= fx;
                forces[*a].y -= fy;
                forces[*b].x += fx;
                forces[*b].y += fy;
            }
        }
        let cooling = 1.0 - step as f64 / options.relaxation_steps.max(1) as f64;
        for atom in component.iter().skip(1) {
            points[*atom].x += forces[*atom].x.clamp(-4.0, 4.0) * cooling;
            points[*atom].y += forces[*atom].y.clamp(-4.0, 4.0) * cooling;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_smiles;

    #[test]
    fn chains_and_simple_rings_preserve_lengths_and_clearance() {
        for sm in [
            "CCF",
            "CCCCCCCCCC",
            "CC#N",
            "O=C=O",
            "C1CC1",
            "C1CCCC1",
            "c1ccccc1",
            "C1CCCCC1",
            "CCF.CN",
            "Cc1ccccc1",
            "Cc1ccc2ccccc2c1",
            "c1ccc2cc3ccccc3cc2c1",
            "C1CCC2(CC1)CCCC2",
            "c1ccccc1/C=C/c1ccccc1",
            "c1ccc2ccccc2c1",
            "C1CCC2CCCC2C1",
            "OCc1ccccc1",
            "CCOc1ccc(Cl)cc1",
        ] {
            let m = parse_smiles(sm).unwrap();
            let p = layout_2d(&m, LayoutOptions::default());
            let distance = |a: usize, b: usize| (p[a].x - p[b].x).hypot(p[a].y - p[b].y);
            for bond in &m.bonds {
                assert!((distance(bond.begin, bond.end) - 54.).abs() < 1e-7, "{sm}");
            }
            for i in 0..p.len() {
                for j in 0..i {
                    assert!(distance(i, j) > 53.999, "{sm} {i} {j}");
                }
            }
            if matches!(sm, "CC#N" | "O=C=O") {
                assert!((distance(0, 2) - 108.).abs() < 1e-7);
            }
            if sm == "CCF" {
                assert!((distance(0, 2) - 54. * 3f64.sqrt()).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn bridged_cycles_leave_room_between_atoms() {
        for smiles in ["C1CC2CCC1C2", "C1C2CC3CC1CC(C2)C3"] {
            let m = parse_smiles(smiles).unwrap();
            let p = layout_2d(&m, LayoutOptions::default());
            for i in 0..p.len() {
                for j in 0..i {
                    assert!((p[i].x - p[j].x).hypot(p[i].y - p[j].y) > 35.);
                }
            }
        }
    }

    #[test]
    fn layout_distinguishes_cis_and_trans_substituents() {
        for (sm, same) in [
            (r"F/C=C/F", false),
            (r"F/C=C\F", true),
            (r"Cl/C=C\Br", true),
        ] {
            let m = parse_smiles(sm).unwrap();
            let p = layout_2d(&m, LayoutOptions::default());
            let side = |i: usize| {
                (p[2].x - p[1].x) * (p[i].y - p[1].y) - (p[2].y - p[1].y) * (p[i].x - p[1].x)
            };
            assert!(side(0).abs() > 1.0 && side(3).abs() > 1.0);
            assert_eq!(side(0) * side(3) > 0.0, same);
        }
    }

    #[test]
    fn layout_is_finite_and_separates_components() {
        let molecule = parse_smiles("c1ccccc1.CC").unwrap();
        let points = layout_2d(&molecule, LayoutOptions::default());
        assert_eq!(points.len(), molecule.atoms.len());
        assert!(points
            .iter()
            .all(|point| point.x.is_finite() && point.y.is_finite()));
        let mut linear = vec![false; molecule.atoms.len()];
        let mut doubles = vec![0usize; molecule.atoms.len()];
        for bond in &molecule.bonds {
            for atom in [bond.begin, bond.end] {
                match bond.kind {
                    BondKind::Triple => linear[atom] = true,
                    BondKind::Double => doubles[atom] += 1,
                    _ => {}
                }
            }
        }
        let components = molecule.components();
        let first_max = components[0]
            .iter()
            .map(|atom| points[*atom].x)
            .fold(f64::NEG_INFINITY, f64::max);
        let second_min = components[1]
            .iter()
            .map(|atom| points[*atom].x)
            .fold(f64::INFINITY, f64::min);
        assert!(second_min > first_max);
    }
}

use super::*;
use crate::AtomRadical;
use std::collections::HashSet;

fn positive(s: &str) -> Result<usize, String> {
    s.parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("Invalid V3000 index: {s}"))
}

fn coordinate(s: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 1e9)
        .ok_or_else(|| format!("Invalid V3000 coordinate: {s}"))
}

fn atom(fields: &[&str]) -> Result<MolAtom, String> {
    if fields.len() < 6 || atomic_number_for_symbol(fields[1]) == 0 || !fields[1].is_ascii() {
        return Err("Unsupported V3000 query, atom type or incomplete atom.".into());
    }
    if coordinate(fields[4])? != 0.0 || fields[5] != "0" {
        return Err("V3000 3D coordinates or reaction atom maps cannot be preserved.".into());
    }
    let mut atom = MolAtom {
        x: coordinate(fields[2])?,
        y: coordinate(fields[3])?,
        symbol: normalize_element_symbol(fields[1]),
        charge: 0,
        properties: Default::default(),
        valence: None,
    };
    let mut seen = HashSet::new();
    for attr in &fields[6..] {
        let (key, value) = attr
            .split_once('=')
            .ok_or_else(|| format!("Invalid V3000 atom property: {attr}"))?;
        if !seen.insert(key) {
            return Err(format!("Repeated V3000 atom property: {key}"));
        }
        let n = value
            .parse::<i16>()
            .map_err(|_| format!("Unsupported V3000 atom property: {attr}"))?;
        match (key, n) {
            ("CHG", -15..=15) => atom.charge = n.into(),
            ("RBCNT", _) => atom.properties.ring_bond_count = ring_count(n)?,
            ("MASS", 1..=999) => atom.properties.isotope_mass = Some(n),
            ("VAL", -1 | 1..=15) => atom.valence = Some(n),
            ("RAD", 1) => atom.properties.radical = AtomRadical::Singlet,
            ("RAD", 2) => atom.properties.radical = AtomRadical::Doublet,
            ("RAD", 3) => atom.properties.radical = AtomRadical::Triplet,
            ("RAD" | "VAL" | "CFG", 0) => {}
            _ => return Err(format!("Unsupported V3000 atom property: {attr}")),
        }
    }
    Ok(atom)
}

pub(super) fn parse(lines: &[&str]) -> Result<Molfile, String> {
    let mut records = Vec::new();
    let mut current = String::new();
    let mut continuation = false;
    for line in &lines[4..] {
        if *line == "M  END" && !continuation {
            break;
        }
        let text = line
            .strip_prefix("M  V30 ")
            .ok_or("Expected V3000 line prefix.")?
            .trim_end();
        continuation = text.ends_with('-');
        current.push_str(text.strip_suffix('-').unwrap_or(text));
        if !continuation {
            records.push(std::mem::take(&mut current));
        }
    }
    if continuation {
        return Err("Unfinished V3000 continuation.".into());
    }
    let mut it = records.iter().map(|s| s.trim()).peekable();
    if it.next() != Some("BEGIN CTAB") {
        return Err("Missing V3000 CTAB.".into());
    }
    let counts: Vec<_> = it.next().unwrap_or("").split_whitespace().collect();
    let ["COUNTS", na, nb, "0", "0", flag] = counts.as_slice() else {
        return Err("Invalid V3000 counts or unsupported S-groups/constraints.".into());
    };
    let na = positive(na)?;
    let nb = nb
        .parse::<usize>()
        .map_err(|_| "Invalid V3000 bond count.")?;
    let flag = match *flag {
        "0" => 0,
        "1" => 1,
        _ => return Err("Invalid V3000 chiral flag.".into()),
    };
    if na > records.len() || nb > records.len() || it.next() != Some("BEGIN ATOM") {
        return Err("Invalid V3000 atom block or counts.".into());
    }
    let mut ids = HashMap::new();
    let mut atoms = Vec::new();
    for i in 0..na {
        let fields: Vec<_> = it.next().unwrap_or("").split_whitespace().collect();
        let id = positive(fields.first().copied().unwrap_or(""))?;
        if ids.insert(id, i).is_some() {
            return Err("Duplicate V3000 atom index.".into());
        }
        atoms.push(atom(&fields)?);
    }
    if it.next() != Some("END ATOM") {
        return Err("V3000 atom count mismatch.".into());
    }
    let mut bonds = Vec::new();
    let mut bond_ids = HashSet::new();
    let mut pairs = HashSet::new();
    if nb > 0 || it.peek() == Some(&"BEGIN BOND") {
        if it.next() != Some("BEGIN BOND") {
            return Err("Missing V3000 bond block.".into());
        }
        for _ in 0..nb {
            let fields: Vec<_> = it.next().unwrap_or("").split_whitespace().collect();
            let [id, kind, a, b, attrs @ ..] = fields.as_slice() else {
                return Err("Invalid V3000 bond.".into());
            };
            let kind = kind
                .parse::<u8>()
                .ok()
                .filter(|o| matches!(o, 1..=3 | 5..=7))
                .ok_or("Unsupported V3000 bond order or query.")?;
            let order = if kind >= 5 { 1 } else { kind };
            let begin = *ids.get(&positive(a)?).ok_or("Unknown V3000 begin atom.")?;
            let end = *ids.get(&positive(b)?).ok_or("Unknown V3000 end atom.")?;
            if begin == end
                || !bond_ids.insert(positive(id)?)
                || !pairs.insert((begin.min(end), begin.max(end)))
            {
                return Err("Duplicate or self-referencing V3000 bond.".into());
            }
            let mut topology = None;
            let mut stereo = None;
            for attr in attrs {
                match *attr {
                    "CFG=0" if stereo.is_none() => stereo = Some(0),
                    "CFG=1" if stereo.is_none() && order == 1 => stereo = Some(1),
                    "CFG=2" if stereo.is_none() && order == 2 => stereo = Some(3),
                    "CFG=3" if stereo.is_none() && order == 1 => stereo = Some(6),
                    value if value.starts_with("TOPO=") && topology.is_none() => {
                        topology = Some(value[5..].parse().map_err(|_| "Invalid V3000 topology.")?);
                    }
                    _ => return Err(format!("Unsupported V3000 bond property: {attr}")),
                }
            }
            bonds.push(MolBond {
                begin,
                end,
                order,
                stereo: stereo.unwrap_or(0),
                properties: bond_properties(kind, topology.unwrap_or(0))?,
            });
        }
        if it.next() != Some("END BOND") {
            return Err("V3000 bond count mismatch.".into());
        }
    }
    if it.next() != Some("END CTAB") || it.next().is_some() {
        return Err(
            "Incomplete V3000 CTAB or unsupported enhanced stereo, group or query block.".into(),
        );
    }
    Ok(Molfile {
        title: lines[0].trim().into(),
        atoms,
        bonds,
        chiral_flag: Some(flag),
    })
}

pub(super) fn needed(f: &MoleculeFragment) -> bool {
    f.nodes.len() > 999
        || f.bonds.len() > 999
        || f.meta
            .pointer("/import/sdf/v3000Chiral")
            .is_some_and(Value::is_number)
        || f.nodes.iter().any(|n| {
            n.atom_properties.isotope_mass.is_some()
                || n.atom_properties.radical != AtomRadical::None
        })
}

// V3000 physical lines are limited to 80 characters including the prefix.
fn record(out: &mut String, mut text: &str) {
    while text.len() > 73 {
        writeln!(out, "M  V30 {}-", &text[..72]).unwrap();
        text = &text[72..];
    }
    writeln!(out, "M  V30 {text}").unwrap();
}

pub(super) fn write(
    out: &mut String,
    f: &MoleculeFragment,
    object: &SceneObject,
) -> Result<(), String> {
    let chiral = f
        .meta
        .pointer("/import/sdf/v3000Chiral")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(1);
    out.push_str("  0  0  0     0  0            999 V3000\nM  V30 BEGIN CTAB\n");
    writeln!(
        out,
        "M  V30 COUNTS {} {} 0 0 {chiral}",
        f.nodes.len(),
        f.bonds.len()
    )
    .unwrap();
    out.push_str("M  V30 BEGIN ATOM\n");
    let positions = export_mol_positions(f, object);
    let mut bond_orders = HashMap::<&str, u32>::new();
    for b in &f.bonds {
        for id in [&b.begin, &b.end] {
            *bond_orders.entry(id.as_str()).or_default() += u32::from(b.order);
        }
    }
    let mut ids = HashMap::new();
    for (i, node) in f.nodes.iter().enumerate() {
        let symbol = export_node_symbol(node);
        if atomic_number_for_symbol(&symbol) == 0
            || !symbol.is_ascii()
            || !node.atom_properties.element_list.is_empty()
            || !node.atom_properties.generic_list.is_empty()
        {
            return Err("Cannot export V3000 query or placeholder atom.".into());
        }
        if ids.insert(node.id.as_str(), i + 1).is_some() {
            return Err("Duplicate V3000 atom ID.".into());
        }
        let (x, y) = positions[node.id.as_str()];
        if !x.is_finite() || !y.is_finite() || !(-15..=15).contains(&node.charge) {
            return Err("Invalid V3000 atom coordinates or charge.".into());
        }
        let mut line = format!("{} {symbol} {x:.6} {y:.6} 0 0", i + 1);
        if node.charge != 0 {
            write!(line, " CHG={}", node.charge).unwrap()
        }
        if let Some(code) = ring_count_code(node.atom_properties.ring_bond_count) {
            write!(line, " RBCNT={code}").unwrap();
        }
        if let Some(m) = node.atom_properties.isotope_mass {
            if !(1..=999).contains(&m) {
                return Err("Invalid V3000 isotope.".into());
            }
            write!(line, " MASS={m}").unwrap()
        }
        match node.atom_properties.radical {
            AtomRadical::None => {}
            AtomRadical::Singlet => line.push_str(" RAD=1"),
            AtomRadical::Doublet => line.push_str(" RAD=2"),
            AtomRadical::Triplet => line.push_str(" RAD=3"),
        }
        if let Some(v) = node
            .meta
            .pointer("/import/sdf/valence")
            .and_then(Value::as_i64)
        {
            // Explicit valence describes the imported atom, not a replacement
            // element or an atom whose charge, radical or bond order changed.
            let context = json!([
                symbol,
                node.charge,
                node.atom_properties.radical,
                bond_orders
                    .get(node.id.as_str())
                    .copied()
                    .unwrap_or_default()
            ]);
            if node.meta.pointer("/import/sdf/valenceContext") == Some(&context) {
                write!(line, " VAL={v}").unwrap()
            }
        }
        record(out, &line);
    }
    out.push_str("M  V30 END ATOM\n");
    if !f.bonds.is_empty() {
        out.push_str("M  V30 BEGIN BOND\n");
        for (i, bond) in f.bonds.iter().enumerate() {
            let begin = *ids
                .get(bond.begin.as_str())
                .ok_or("Unknown V3000 bond start.")?;
            let end = *ids
                .get(bond.end.as_str())
                .ok_or("Unknown V3000 bond end.")?;
            let (a, b, stereo) = export_bond_direction(bond, begin, end);
            let cfg = match stereo {
                0 if bond.stereo.is_none() => "",
                1 => " CFG=1",
                3 if bond.order == 2 => " CFG=2",
                6 => " CFG=3",
                _ => return Err("Unsupported V3000 stereobond.".into()),
            };
            if !(1..=3).contains(&bond.order) || (stereo != 0 && stereo != 3 && bond.order != 1) {
                return Err("Unsupported V3000 bond order.".into());
            }
            let (kind, topology) = bond_codes(bond)?;
            write!(out, "M  V30 {} {kind} {a} {b}{cfg}", i + 1).unwrap();
            if topology != 0 {
                write!(out, " TOPO={topology}").unwrap();
            }
            out.push('\n');
        }
        out.push_str("M  V30 END BOND\n");
    }
    out.push_str("M  V30 END CTAB\n");
    Ok(())
}

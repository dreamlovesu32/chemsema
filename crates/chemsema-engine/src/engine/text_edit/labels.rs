use super::*;

#[derive(Clone, Copy)]
pub(super) enum NodeLabelReplacement<'a> {
    Carbon,
    Element { element: &'a str, atomic_number: u8 },
    Abbreviation,
}

pub(super) fn classify_node_label_replacement_for_connection_count(
    label: &str,
    connection_count: usize,
) -> Option<NodeLabelReplacement<'_>> {
    if label_prefers_abbreviation_over_element(label, connection_count) {
        return Some(NodeLabelReplacement::Abbreviation);
    }
    parse_element_hydrogen_label(label)
        .and_then(|parsed| element_label_replacement(parsed.element))
        .or_else(|| element_label_replacement(label))
        .or_else(|| {
            crate::recognize_abbreviation_label_for_connection_count(label, connection_count)
                .map(|_| NodeLabelReplacement::Abbreviation)
        })
}

#[derive(Clone, Copy)]
pub(super) struct ParsedElementHydrogenLabel<'a> {
    element: &'a str,
}

pub(super) fn parse_element_hydrogen_label(label: &str) -> Option<ParsedElementHydrogenLabel<'_>> {
    let element = ELEMENT_REPLACEMENTS
        .iter()
        .map(|(element, _)| *element)
        .filter(|element| *element != "C" && *element != "H" && label.starts_with(element))
        .max_by_key(|element| element.len())?;
    let rest = &label[element.len()..];
    if rest.is_empty() {
        return Some(ParsedElementHydrogenLabel { element });
    }
    let hydrogen_suffix = rest.strip_prefix('H')?;
    if hydrogen_suffix.is_empty()
        || hydrogen_suffix
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return Some(ParsedElementHydrogenLabel { element });
    }
    None
}

pub(crate) fn element_symbol_info(label: &str) -> Option<(&'static str, u8)> {
    ELEMENT_REPLACEMENTS
        .iter()
        .find(|(element, _)| *element == label)
        .copied()
}

pub(super) fn element_label_replacement(label: &str) -> Option<NodeLabelReplacement<'_>> {
    element_symbol_info(label).map(|(element, atomic_number)| {
        if element == "C" {
            NodeLabelReplacement::Carbon
        } else {
            NodeLabelReplacement::Element {
                element,
                atomic_number,
            }
        }
    })
}

const ELEMENT_REPLACEMENTS: &[(&str, u8)] = &[
    ("H", 1),
    ("He", 2),
    ("Li", 3),
    ("Be", 4),
    ("B", 5),
    ("C", 6),
    ("N", 7),
    ("O", 8),
    ("F", 9),
    ("Ne", 10),
    ("Na", 11),
    ("Mg", 12),
    ("Al", 13),
    ("Si", 14),
    ("P", 15),
    ("S", 16),
    ("Cl", 17),
    ("Ar", 18),
    ("K", 19),
    ("Ca", 20),
    ("Sc", 21),
    ("Ti", 22),
    ("V", 23),
    ("Cr", 24),
    ("Mn", 25),
    ("Fe", 26),
    ("Co", 27),
    ("Ni", 28),
    ("Cu", 29),
    ("Zn", 30),
    ("Ga", 31),
    ("Ge", 32),
    ("As", 33),
    ("Se", 34),
    ("Br", 35),
    ("Kr", 36),
    ("Rb", 37),
    ("Sr", 38),
    ("Y", 39),
    ("Zr", 40),
    ("Nb", 41),
    ("Mo", 42),
    ("Tc", 43),
    ("Ru", 44),
    ("Rh", 45),
    ("Pd", 46),
    ("Ag", 47),
    ("Cd", 48),
    ("In", 49),
    ("Sn", 50),
    ("Sb", 51),
    ("Te", 52),
    ("I", 53),
    ("Xe", 54),
    ("Cs", 55),
    ("Ba", 56),
    ("La", 57),
    ("Ce", 58),
    ("Pr", 59),
    ("Nd", 60),
    ("Pm", 61),
    ("Sm", 62),
    ("Eu", 63),
    ("Gd", 64),
    ("Tb", 65),
    ("Dy", 66),
    ("Ho", 67),
    ("Er", 68),
    ("Tm", 69),
    ("Yb", 70),
    ("Lu", 71),
    ("Hf", 72),
    ("Ta", 73),
    ("W", 74),
    ("Re", 75),
    ("Os", 76),
    ("Ir", 77),
    ("Pt", 78),
    ("Au", 79),
    ("Hg", 80),
    ("Tl", 81),
    ("Pb", 82),
    ("Bi", 83),
    ("Po", 84),
    ("At", 85),
    ("Rn", 86),
    ("Fr", 87),
    ("Ra", 88),
    ("Ac", 89),
    ("Th", 90),
    ("Pa", 91),
    ("U", 92),
    ("Np", 93),
    ("Pu", 94),
    ("Am", 95),
    ("Cm", 96),
    ("Bk", 97),
    ("Cf", 98),
    ("Es", 99),
    ("Fm", 100),
    ("Md", 101),
    ("No", 102),
    ("Lr", 103),
    ("Rf", 104),
    ("Db", 105),
    ("Sg", 106),
    ("Bh", 107),
    ("Hs", 108),
    ("Mt", 109),
    ("Ds", 110),
    ("Rg", 111),
    ("Cn", 112),
    ("Nh", 113),
    ("Fl", 114),
    ("Mc", 115),
    ("Lv", 116),
    ("Ts", 117),
    ("Og", 118),
    ("D", 1),
];

pub(crate) fn standalone_element_hydrogen_count(atomic_number: u8) -> u8 {
    match atomic_number {
        // An explicit hydrogen atom does not carry an implicit hydrogen.
        1 => 0,
        5 => 3,
        6 => 4,
        7 => 3,
        8 => 2,
        9 => 1,
        _ => third_period_main_group_valence_series(atomic_number)
            .map(|(base_valence, _)| base_valence as u8)
            .unwrap_or(0),
    }
}

fn third_period_main_group_valence_series(atomic_number: u8) -> Option<(i32, i32)> {
    match atomic_number {
        13 | 31 | 49 | 81 | 113 => Some((3, 3)),
        14 | 32 | 50 | 82 | 114 => Some((4, 4)),
        15 | 33 | 51 | 83 | 115 => Some((3, 5)),
        16 | 34 | 52 | 84 | 116 => Some((2, 6)),
        17 | 35 | 53 | 85 | 117 => Some((1, 7)),
        _ => None,
    }
}

fn third_period_main_group_target_valence(atomic_number: u8, used_valence: i32) -> Option<i32> {
    let (base_valence, max_valence) = third_period_main_group_valence_series(atomic_number)?;
    if used_valence >= max_valence {
        return Some(max_valence);
    }
    let mut target = base_valence;
    while target < used_valence {
        target += 2;
    }
    Some(target.min(max_valence))
}

fn implicit_hydrogen_charge_penalty(atomic_number: u8, charge: i32) -> i32 {
    if third_period_main_group_valence_series(atomic_number).is_some() {
        charge.abs()
    } else if charge > 0 {
        0
    } else {
        charge.abs()
    }
}

pub(super) fn make_centered_node_label(
    text: &str,
    position: [f64; 2],
    glyph_clip_profile: GlyphClipProfile,
) -> crate::NodeLabel {
    let font_size = DEFAULT_CENTERED_LABEL_FONT_SIZE;
    let (label_position, label_box) = estimated_centered_label_geometry(text, position, font_size);
    let runs = vec![crate::LabelRun {
        text: text.to_string(),
        font_family: Some("Arial".to_string()),
        font_size: Some(font_size),
        fill: Some("#000000".to_string()),
        font_weight: Some(700),
        font_style: Some("normal".to_string()),
        underline: Some(false),
        outline: Some(false),
        shadow: Some(false),
        script: Some("normal".to_string()),
    }];
    let geometry = build_label_glyph_geometry_with_profile(
        &runs,
        &[],
        [label_box[0], label_position[1]],
        Some(label_box),
        font_size,
        crate::molecule_label_line_advance(font_size),
        &[],
        position,
        glyph_clip_profile,
    );
    crate::NodeLabel {
        text: text.to_string(),
        source_text: Some(text.to_string()),
        position: Some(label_position),
        box_field: Some(label_box),
        runs,
        line_runs: Vec::new(),
        lines: Vec::new(),
        align: Some("center".to_string()),
        layout: None,
        attachment: None,
        anchor: Some("middle".to_string()),
        font_family: Some("Arial".to_string()),
        fill: Some("#000000".to_string()),
        font_size: Some(font_size),
        line_height: Some(crate::molecule_label_line_advance(font_size)),
        line_height_mode: "variable".to_string(),
        line_advances: Vec::new(),
        glyph_polygons: geometry.glyph_polygons,
        glyph_clip_polygons: geometry.clip_polygons.into(),
        glyph_clip_polygon_owners: geometry.clip_polygon_owners,
        glyph_axis_contact_count: geometry.axis_contact_count,
        box_value: Some(label_box),
        meta: serde_json::Value::Null,
    }
}

pub(super) fn endpoint_session_box_size(session: &TextEditSession) -> Option<(f64, f64)> {
    let [x1, y1, x2, y2] = session.box_value?;
    let width = (x2 - x1).abs();
    let height = (y2 - y1).abs();
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        Some((width, height))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn make_centered_node_label_from_runs(
    text: &str,
    position: [f64; 2],
    source_runs: Vec<LabelRun>,
    display_runs: Vec<LabelRun>,
    font_family: &str,
    font_size: f64,
    fill: &str,
    connection_angles: &[f64],
    session: &TextEditSession,
    preserve_measured_box: bool,
    treat_as_literal_text_mode: bool,
    force_grouped_attached_layout: bool,
    use_face_text_advance: bool,
    forced_decision: Option<crate::LabelLayoutDecision>,
    glyph_clip_profile: GlyphClipProfile,
    defer_clip_polygons: bool,
) -> crate::NodeLabel {
    let mut decision = label_layout_decision_for_text_mode(
        text,
        connection_angles,
        if treat_as_literal_text_mode {
            false
        } else {
            source_runs_are_chemical(&source_runs) || force_grouped_attached_layout
        },
    );
    if let Some(forced_decision) = forced_decision {
        decision = forced_decision;
    }
    let layout = layout_label_text(text, &decision);
    let (lines, line_runs) = layout_display_runs(&display_runs, &decision);
    let rendered_text = if lines.is_empty() {
        layout.rendered_text.clone()
    } else {
        lines.join("\n")
    };
    let anchor_char = label_anchor_char_for_layout(&line_runs, &layout);
    // ChemDraw uses the selected face's text advance when a collapsed label is
    // attached as one whole text unit. Chemical group anchoring is different:
    // an element/group inside the formula owns the attachment, and script runs
    // participate in that chemical layout rather than ordinary text advance.
    // Keeping the two metric domains explicit prevents labels such as F3C from
    // widening their active box when its 3 is displayed as a subscript.
    // A bare element attaches by the advance cell of its anchor character.
    // Side bearings belong to placement, while clipping still uses the ink.
    // Keep formulae, scripts and multiline chemical groups on their own layout.
    let bare_element = element_symbol_info(&rendered_text).is_some()
        && line_runs.len() == 1
        && line_runs[0]
            .iter()
            .all(|run| matches!(run.script.as_deref(), None | Some("normal" | "baseline")));
    let use_face_text_advance =
        bare_element || uses_face_text_advance(use_face_text_advance, &line_runs);
    let line_height = session
        .line_height
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or_else(|| crate::molecule_label_line_advance(font_size));
    let estimated_width = lines
        .iter()
        .zip(line_runs.iter())
        .map(|(_, runs)| estimate_line_runs_width(runs, font_size, use_face_text_advance))
        .fold(font_size * 0.6, f64::max);
    let estimated_height = round2((line_height * lines.len().max(1) as f64).max(line_height));
    let anchor_prefix_width = line_runs
        .get(layout.anchor_line)
        .map(|runs| estimate_prefix_width(runs, anchor_char, font_size, use_face_text_advance))
        .unwrap_or(0.0);
    let anchor_char_width = line_runs
        .get(layout.anchor_line)
        .and_then(|runs| {
            estimate_anchor_char_width(runs, anchor_char, font_size, use_face_text_advance)
        })
        .unwrap_or(font_size * 0.62);
    let anchor_center_x = anchor_prefix_width + anchor_char_width * 0.5;
    let can_preserve_imported_single_line_box =
        preserve_measured_box && lines.len() == 1 && layout.anchor_line == 0;
    let can_use_measured_geometry = (matches!(decision.flow, LabelFlow::Forward)
        || can_preserve_imported_single_line_box)
        && lines.len() == 1
        && layout.anchor_line == 0;
    let measured_anchor = session
        .anchor_offset_world_pt()
        .map(|value| (value[0].value(), value[1].value()));
    let measured_box_size = endpoint_session_box_size(session);
    let computed_geometry = || {
        let x1 = round2(position[0] - anchor_center_x);
        let y1 = round2(position[1] - font_size * 0.42 - layout.anchor_line as f64 * line_height);
        let baseline_y = round2(y1 + layout.anchor_line as f64 * line_height + font_size * 0.82);
        (estimated_width, estimated_height, x1, y1, baseline_y)
    };
    let (width, height, mut x1, mut y1, mut baseline_y) = if can_use_measured_geometry {
        if let (Some((anchor_offset_x, anchor_offset_y)), Some((measured_width, measured_height))) =
            (measured_anchor, measured_box_size)
        {
            const MAX_MEASURED_SIZE_RATIO: f64 = 8.0;
            let max_width = estimated_width.max(font_size) * MAX_MEASURED_SIZE_RATIO;
            let max_height = estimated_height.max(font_size) * MAX_MEASURED_SIZE_RATIO;
            let valid_anchor_x = anchor_offset_x.is_finite()
                && anchor_offset_x >= -estimated_width * 0.25
                && anchor_offset_x <= max_width;
            let valid_anchor_y = anchor_offset_y.is_finite()
                && anchor_offset_y >= -estimated_height * 0.25
                && anchor_offset_y <= max_height;
            let valid_size = measured_width.is_finite()
                && measured_height.is_finite()
                && measured_width > 0.0
                && measured_height > 0.0
                && measured_width <= max_width
                && measured_height <= max_height;
            if valid_anchor_x && valid_anchor_y && valid_size {
                let x1 = round2(position[0] - anchor_offset_x);
                let y1 = round2(position[1] - anchor_offset_y);
                let width = round2(if preserve_measured_box {
                    measured_width
                } else {
                    measured_width.max(estimated_width)
                });
                let height = round2(if preserve_measured_box {
                    measured_height
                } else {
                    measured_height.max(estimated_height)
                });
                let baseline_y = round2(y1 + font_size * 0.82);
                (width, height, x1, y1, baseline_y)
            } else {
                computed_geometry()
            }
        } else {
            computed_geometry()
        }
    } else {
        computed_geometry()
    };
    let mut x2 = round2(x1 + width);
    let mut y2 = round2(y1 + height);
    let mut meta = serde_json::Map::new();
    meta.insert(
        "sourceRuns".to_string(),
        serde_json::to_value(source_runs).unwrap_or(Value::Array(Vec::new())),
    );
    let glyph_position = session
        .text_position
        .map(|position| [round2(position[0]), round2(position[1])])
        .unwrap_or([x1, baseline_y]);
    let mut glyph_geometry = crate::glyph_kernel::build_label_glyph_geometry_for_layout(
        if line_runs.len() == 1 {
            line_runs.first().map(Vec::as_slice).unwrap_or(&[])
        } else {
            &[]
        },
        if line_runs.len() > 1 { &line_runs } else { &[] },
        glyph_position,
        Some([x1, y1, x2, y2]),
        font_size,
        line_height,
        &[],
        position,
        glyph_clip_profile,
        // Import still needs precise ink hulls and prime anchors. Normalization
        // rebuilds the full clip contours after final placement and scaling.
        !defer_clip_polygons,
    );
    let glyph_polygons = &mut glyph_geometry.glyph_polygons;
    if !preserve_measured_box {
        let anchor_run = label_run_at(&line_runs, layout.anchor_line, anchor_char);
        let anchor_font_family = anchor_run
            .and_then(|run| run.font_family.as_deref())
            .unwrap_or(font_family);
        let anchor_font_size = anchor_run
            .and_then(|run| run.font_size)
            .unwrap_or(font_size);
        let anchor_font_weight = anchor_run.and_then(|run| run.font_weight).unwrap_or(400);
        let anchor_italic = anchor_run
            .and_then(|run| run.font_style.as_deref())
            .is_some_and(|style| {
                matches!(
                    style.trim().to_ascii_lowercase().as_str(),
                    "italic" | "oblique"
                )
            });
        let anchor_baseline_offset = crate::chemdraw_molecule_label_baseline_offset(
            Some(anchor_font_family),
            anchor_font_size,
            anchor_font_weight,
            anchor_italic,
        );
        let mut dx = 0.0;
        let dy = round2(position[1] - (baseline_y - anchor_baseline_offset));

        // ChemDraw anchors labels selected by the node policy at the center of
        // the selected face's GDI advance cell. That policy includes ordinary
        // whole-text labels, explicit scripted free endpoints and explicit
        // zero-hydrogen divalent boron. Script scaling changes the cell but
        // does not switch the anchor to the ink outline. Glyph outlines remain
        // authoritative for bond retreat only.
        // Prime suffixes are the measured exception and attach at their visible
        // right edge in both metric domains.
        if label_char_at(&line_runs, layout.anchor_line, anchor_char)
            .is_some_and(crate::is_prime_anchor_suffix)
        {
            if let Some(current_anchor) =
                label_anchor_polygon_index(&line_runs, layout.anchor_line, anchor_char)
                    .and_then(|anchor_polygon_index| glyph_polygons.get(anchor_polygon_index))
                    .and_then(|polygon| {
                        let points: Vec<_> = polygon
                            .iter()
                            .map(|point| Point::new(point[0], point[1]))
                            .collect();
                        prime_suffix_anchor_point(
                            glyph_clip_profile,
                            baseline_y,
                            anchor_baseline_offset,
                            &points,
                        )
                    })
            {
                dx = round2(position[0] - current_anchor.x);
            }
        } else if !use_face_text_advance {
            if let Some(current_anchor_x) =
                label_anchor_polygon_index(&line_runs, layout.anchor_line, anchor_char)
                    .and_then(|anchor_polygon_index| glyph_polygons.get(anchor_polygon_index))
                    .and_then(|polygon| {
                        let points: Vec<_> = polygon
                            .iter()
                            .map(|point| Point::new(point[0], point[1]))
                            .collect();
                        crate::polygon_anchor_point(&points)
                    })
                    .map(|point| point.x)
            {
                dx = round2(position[0] - current_anchor_x);
            }
        }
        if dx.abs() > crate::EPSILON || dy.abs() > crate::EPSILON {
            x1 = round2(x1 + dx);
            y1 = round2(y1 + dy);
            x2 = round2(x2 + dx);
            y2 = round2(y2 + dy);
            baseline_y = round2(baseline_y + dy);
            for polygon in glyph_polygons.iter_mut() {
                for point in polygon {
                    point[0] = round2(point[0] + dx);
                    point[1] = round2(point[1] + dy);
                }
            }
            for polygon in &mut glyph_geometry.clip_polygons {
                for point in polygon {
                    point[0] = round2(point[0] + dx);
                    point[1] = round2(point[1] + dy);
                }
            }
        }
    }
    let label_position = session
        .text_position
        .map(|position| [round2(position[0]), round2(position[1])])
        .unwrap_or([x1, baseline_y]);
    crate::NodeLabel {
        text: rendered_text,
        source_text: Some(text.to_string()),
        position: Some(label_position),
        box_field: Some([x1, y1, x2, y2]),
        runs: if line_runs.len() == 1 {
            line_runs.first().cloned().unwrap_or_default()
        } else {
            Vec::new()
        },
        line_runs: if line_runs.len() > 1 {
            line_runs
        } else {
            Vec::new()
        },
        lines: if lines.len() > 1 {
            lines.clone()
        } else {
            Vec::new()
        },
        align: Some("left".to_string()),
        layout: Some(match decision.flow {
            LabelFlow::StackAbove => "attached-group-above".to_string(),
            LabelFlow::StackBelow => "attached-group-below".to_string(),
            _ => "attached-group".to_string(),
        }),
        attachment: Some("node".to_string()),
        anchor: Some("start".to_string()),
        font_family: Some(font_family.to_string()),
        fill: Some(fill.to_string()),
        font_size: Some(font_size),
        line_height: Some(line_height),
        line_height_mode: "fixed".to_string(),
        line_advances: Vec::new(),
        glyph_polygons: glyph_geometry.glyph_polygons,
        glyph_clip_polygons: glyph_geometry.clip_polygons.into(),
        glyph_clip_polygon_owners: glyph_geometry.clip_polygon_owners,
        glyph_axis_contact_count: glyph_geometry.axis_contact_count,
        box_value: Some([x1, y1, x2, y2]),
        meta: Value::Object(meta),
    }
}

fn label_anchor_polygon_index(
    line_runs: &[Vec<LabelRun>],
    anchor_line: usize,
    anchor_char: usize,
) -> Option<usize> {
    let mut index = 0usize;
    for (line_index, runs) in line_runs.iter().enumerate() {
        if line_index == anchor_line {
            let mut visible_index = 0usize;
            for run in runs {
                for ch in run.text.chars() {
                    if visible_index == anchor_char {
                        return (!ch.is_whitespace()).then_some(index);
                    }
                    if !ch.is_whitespace() {
                        index += 1;
                    }
                    visible_index += 1;
                }
            }
            return None;
        }
        index += runs
            .iter()
            .flat_map(|run| run.text.chars())
            .filter(|ch| !ch.is_whitespace())
            .count();
    }
    None
}

fn prime_suffix_anchor_point(
    glyph_clip_profile: GlyphClipProfile,
    baseline_y: f64,
    anchor_baseline_offset: f64,
    polygon: &[Point],
) -> Option<Point> {
    let bounds = crate::polygon_bounds(polygon)?;
    let anchor_y = baseline_y - anchor_baseline_offset;
    Some(Point::new(
        bounds[2] - glyph_clip_profile.natural_outset_pt,
        anchor_y,
    ))
}

fn label_char_at(
    line_runs: &[Vec<LabelRun>],
    anchor_line: usize,
    anchor_char: usize,
) -> Option<char> {
    line_runs
        .get(anchor_line)?
        .iter()
        .flat_map(|run| run.text.chars())
        .nth(anchor_char)
}

fn label_run_at(
    line_runs: &[Vec<LabelRun>],
    anchor_line: usize,
    anchor_char: usize,
) -> Option<&LabelRun> {
    let mut index = 0usize;
    for run in line_runs.get(anchor_line)? {
        let next = index + run.text.chars().count();
        if anchor_char < next {
            return Some(run);
        }
        index = next;
    }
    None
}

pub(super) fn label_layout_decision_for_text_mode(
    text: &str,
    connection_angles: &[f64],
    is_chemical_label: bool,
) -> crate::LabelLayoutDecision {
    let mut decision = decide_label_layout(connection_angles, false, false);
    if !is_chemical_label {
        decision.anchor = crate::LabelAnchorPolicy::WholeLabel;
        return decision;
    }
    if label_should_render_as_whole_group(text, connection_angles.len()) {
        decision.anchor = crate::LabelAnchorPolicy::WholeLabel;
    } else if matches!(decision.flow, LabelFlow::Reverse) {
        decision.anchor = crate::LabelAnchorPolicy::OriginalFirstGroup;
    }
    decision
}

pub(super) fn label_should_render_as_whole_group(text: &str, connection_count: usize) -> bool {
    crate::label_text_uses_whole_label_layout(text.trim(), connection_count)
}

#[cfg(test)]
mod label_layout_tests {
    use super::*;

    #[test]
    fn invalid_labels_do_not_force_whole_label_layout() {
        assert!(!label_should_render_as_whole_group("NMe4", 1));
        assert!(!label_should_render_as_whole_group("OXYZ", 1));
        assert!(label_should_render_as_whole_group("tBu", 1));
        assert!(label_should_render_as_whole_group("t-Bu", 1));
        assert!(label_should_render_as_whole_group("2-Np", 1));
        assert!(!label_should_render_as_whole_group("CF3", 1));
    }

    #[test]
    fn metal_leading_chemical_text_requires_an_element_token_boundary() {
        assert!(label_starts_with_metal_element("Cu(NO3)2"));
        assert!(label_starts_with_metal_element("NoCl2"));
        assert!(!label_starts_with_metal_element("NotAGroup"));
        assert!(!label_starts_with_metal_element("Acetic"));
    }

    #[test]
    fn face_text_advance_follows_the_resolved_node_policy() {
        let plain = vec![vec![LabelRun {
            text: "HCO".to_string(),
            script: Some("normal".to_string()),
            ..LabelRun::default()
        }]];
        assert!(uses_face_text_advance(true, &plain));
        assert!(!uses_face_text_advance(false, &plain));

        let scripted = vec![vec![
            LabelRun {
                text: "F".to_string(),
                script: Some("normal".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: "3".to_string(),
                script: Some("subscript".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: "C".to_string(),
                script: Some("normal".to_string()),
                ..LabelRun::default()
            },
        ]];
        assert!(uses_face_text_advance(true, &scripted));
        assert!(!uses_face_text_advance(false, &scripted));
    }

    #[test]
    fn explicit_free_endpoints_and_divalent_boron_use_face_advance() {
        let mut element = crate::Node::carbon("element".to_string(), Point::new(0.0, 0.0));
        element.element = "B".to_string();
        element.atomic_number = 5;
        assert!(!node_uses_plain_face_text_advance(&element, "B", &[], 2));
        assert!(!node_uses_plain_face_text_advance(&element, "Cl", &[], 2));
        element.meta = serde_json::json!({
            "import": { "cdxml": {
                "explicitNumHydrogens": 0,
                "labelDisplay": "Right"
            } }
        });
        assert!(node_uses_plain_face_text_advance(&element, "B", &[], 2));
        assert!(!node_uses_plain_face_text_advance(&element, "B", &[], 4));
        assert!(!node_uses_plain_face_text_advance(&element, "Cl", &[], 2));

        let mut placeholder = crate::Node::carbon("placeholder".to_string(), Point::new(0.0, 0.0));
        placeholder.is_placeholder = true;
        let scripted = vec![LabelRun {
            text: "m".to_string(),
            script: Some("subscript".to_string()),
            ..LabelRun::default()
        }];
        assert!(!node_uses_plain_face_text_advance(
            &placeholder,
            "(Aax)m",
            &scripted,
            1,
        ));
        placeholder.meta = serde_json::json!({
            "import": { "cdxml": {
                "labelDisplay": "Right",
                "nodeType": "Unspecified"
            } },
            "labelRecognition": { "status": "invalid" }
        });
        assert!(node_uses_plain_face_text_advance(
            &placeholder,
            "(Aax)m",
            &scripted,
            1,
        ));
    }

    #[test]
    fn face_aware_attachment_uses_the_same_face_for_box_and_anchor_advance() {
        let runs = vec![LabelRun {
            text: "ItBu".to_string(),
            font_family: Some("Times New Roman".to_string()),
            font_size: Some(10.0),
            font_weight: Some(400),
            font_style: Some("normal".to_string()),
            script: Some("normal".to_string()),
            ..LabelRun::default()
        }];
        let expected_face_width = runs[0]
            .text
            .chars()
            .map(|character| estimated_run_char_width(&runs[0], character, 10.0, true))
            .sum::<f64>();
        assert!(
            (estimate_line_runs_width(&runs, 10.0, true) - expected_face_width).abs()
                < crate::EPSILON
        );

        let generic_anchor =
            estimate_anchor_char_width(&runs, 0, 10.0, false).expect("generic anchor advance");
        let face_anchor =
            estimate_anchor_char_width(&runs, 0, 10.0, true).expect("face anchor advance");
        assert!((generic_anchor - face_anchor).abs() > crate::EPSILON);
    }

    #[test]
    fn authored_edge_anchors_include_subscripts_but_exclude_superscripts() {
        let runs = vec![
            LabelRun {
                text: "(Aax)".to_string(),
                script: Some("normal".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: "n".to_string(),
                script: Some("subscript".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: "+".to_string(),
                script: Some("superscript".to_string()),
                ..LabelRun::default()
            },
        ];

        assert_eq!(
            label_anchor_char_for_runs(&runs, 6, &crate::LabelAnchorPolicy::AuthoredLastGlyph),
            5,
            "the final non-superscript glyph is the fixed right attachment"
        );
        assert_eq!(
            label_anchor_char_for_runs(&runs, 6, &crate::LabelAnchorPolicy::LastGlyph),
            4,
            "automatic chemical layouts continue to ignore both script kinds"
        );
    }

    #[test]
    fn authored_left_edge_can_anchor_a_leading_subscript() {
        let runs = vec![
            LabelRun {
                text: "+".to_string(),
                script: Some("superscript".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: "3".to_string(),
                script: Some("subscript".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: "(Aax)".to_string(),
                script: Some("normal".to_string()),
                ..LabelRun::default()
            },
        ];

        assert_eq!(
            label_anchor_char_for_runs(&runs, 0, &crate::LabelAnchorPolicy::AuthoredFirstGlyph),
            1
        );
    }

    #[test]
    fn styled_isotope_mass_stays_with_its_element_group() {
        let groups = split_styled_groups(
            &[
                LabelRun {
                    text: "13".to_string(),
                    script: Some("superscript".to_string()),
                    ..LabelRun::default()
                },
                LabelRun {
                    text: "CH".to_string(),
                    script: Some("normal".to_string()),
                    ..LabelRun::default()
                },
                LabelRun {
                    text: "2".to_string(),
                    script: Some("subscript".to_string()),
                    ..LabelRun::default()
                },
            ],
            false,
        );

        assert_eq!(
            groups
                .iter()
                .map(|group| group.iter().map(|glyph| glyph.ch).collect::<String>())
                .collect::<Vec<_>>(),
            vec!["13C", "H2"]
        );
        assert_eq!(groups[0][0].run.script.as_deref(), Some("superscript"));
        assert_eq!(groups[0][2].run.script.as_deref(), Some("normal"));
        assert_eq!(groups[1][1].run.script.as_deref(), Some("subscript"));
    }
}

#[derive(Clone)]
pub(super) struct StyledGlyph {
    ch: char,
    run: LabelRun,
}

pub(super) fn layout_display_runs(
    display_runs: &[LabelRun],
    decision: &crate::LabelLayoutDecision,
) -> (Vec<String>, Vec<Vec<LabelRun>>) {
    let groups = split_styled_groups(
        display_runs,
        decision.anchor == crate::LabelAnchorPolicy::WholeLabel,
    );
    if groups.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let lines = match decision.flow {
        LabelFlow::Forward => vec![groups.concat()],
        LabelFlow::Reverse => vec![groups
            .into_iter()
            .rev()
            .flat_map(reverse_styled_group_for_display)
            .collect()],
        LabelFlow::Preserve => preserve_styled_lines(display_runs),
        LabelFlow::StackAbove => {
            if groups.len() > 1 {
                vec![groups[1..].concat(), groups[0].clone()]
            } else {
                vec![groups[0].clone()]
            }
        }
        LabelFlow::StackBelow => {
            if groups.len() > 1 {
                vec![groups[0].clone(), groups[1..].concat()]
            } else {
                vec![groups[0].clone()]
            }
        }
    };
    let line_texts = lines
        .iter()
        .map(|line| line.iter().map(|glyph| glyph.ch).collect::<String>())
        .collect::<Vec<_>>();
    let line_runs = lines
        .iter()
        .map(|line| merge_styled_glyph_runs(line))
        .collect();
    (line_texts, line_runs)
}

fn preserve_styled_lines(display_runs: &[LabelRun]) -> Vec<Vec<StyledGlyph>> {
    let mut lines = vec![Vec::new()];
    for run in display_runs {
        for ch in run.text.chars() {
            if ch == '\n' {
                lines.push(Vec::new());
                continue;
            }
            lines
                .last_mut()
                .expect("a text line exists")
                .push(StyledGlyph {
                    ch,
                    run: LabelRun {
                        text: ch.to_string(),
                        font_family: run.font_family.clone(),
                        font_size: run.font_size,
                        fill: run.fill.clone(),
                        font_weight: run.font_weight,
                        font_style: run.font_style.clone(),
                        underline: run.underline,
                        outline: run.outline,
                        shadow: run.shadow,
                        script: run.script.clone(),
                    },
                });
        }
    }
    lines
}

pub(super) fn split_styled_groups(
    display_runs: &[LabelRun],
    whole_label: bool,
) -> Vec<Vec<StyledGlyph>> {
    let mut glyphs = Vec::new();
    for run in display_runs {
        for ch in run.text.chars() {
            glyphs.push(StyledGlyph {
                ch,
                run: LabelRun {
                    text: ch.to_string(),
                    font_family: run.font_family.clone(),
                    font_size: run.font_size,
                    fill: run.fill.clone(),
                    font_weight: run.font_weight,
                    font_style: run.font_style.clone(),
                    underline: run.underline,
                    outline: run.outline,
                    shadow: run.shadow,
                    script: run.script.clone(),
                },
            });
        }
    }
    if glyphs.is_empty() {
        return Vec::new();
    }
    if whole_label {
        return vec![glyphs];
    }
    if !glyphs.iter().any(|glyph| glyph.ch.is_whitespace()) {
        return split_styled_glyph_groups(&glyphs, false);
    }

    let mut groups = Vec::new();
    let mut span = Vec::<StyledGlyph>::new();
    for glyph in glyphs {
        if glyph.ch.is_whitespace() {
            if !span.is_empty() {
                groups.push(std::mem::take(&mut span));
            }
            if let Some(previous) = groups
                .last_mut()
                .filter(|group| group.iter().all(|item| item.ch.is_whitespace()))
            {
                previous.push(glyph);
            } else {
                groups.push(vec![glyph]);
            }
        } else {
            span.push(glyph);
        }
    }
    if !span.is_empty() {
        groups.push(span);
    }
    groups
}

fn split_styled_glyph_groups(glyphs: &[StyledGlyph], whole_label: bool) -> Vec<Vec<StyledGlyph>> {
    if whole_label {
        if glyphs.is_empty() {
            return Vec::new();
        }
        return vec![glyphs.to_vec()];
    }
    let compact_text = glyphs.iter().map(|glyph| glyph.ch).collect::<String>();
    let mut glyph_index = 0usize;
    crate::split_label_groups(&compact_text)
        .into_iter()
        .map(|group| {
            let group_len = group.chars().count();
            let end = glyph_index + group_len;
            let styled_group = glyphs[glyph_index..end].to_vec();
            glyph_index = end;
            styled_group
        })
        .collect()
}

fn reverse_styled_group_for_display(group: Vec<StyledGlyph>) -> Vec<StyledGlyph> {
    let Some(close_index) = parenthesized_styled_group_close_index(&group) else {
        return group;
    };
    if !group[close_index + 1..]
        .iter()
        .all(|glyph| glyph.ch.is_ascii_digit())
    {
        return group;
    }
    let mut out = Vec::with_capacity(group.len());
    out.push(group[0].clone());
    out.extend(reverse_styled_glyph_sequence(&group[1..close_index]));
    out.push(group[close_index].clone());
    out.extend(group[close_index + 1..].iter().cloned());
    out
}

fn reverse_styled_glyph_sequence(glyphs: &[StyledGlyph]) -> Vec<StyledGlyph> {
    split_styled_glyph_groups(glyphs, false)
        .into_iter()
        .rev()
        .flat_map(reverse_styled_group_for_display)
        .collect()
}

fn parenthesized_styled_group_close_index(glyphs: &[StyledGlyph]) -> Option<usize> {
    if glyphs.first().is_none_or(|glyph| glyph.ch != '(') {
        return None;
    }
    let mut depth = 0usize;
    for (index, glyph) in glyphs.iter().enumerate() {
        match glyph.ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn merge_styled_glyph_runs(line: &[StyledGlyph]) -> Vec<LabelRun> {
    let mut runs: Vec<LabelRun> = Vec::new();
    for glyph in line {
        if let Some(previous) = runs.last_mut() {
            if previous.font_family == glyph.run.font_family
                && previous.font_size == glyph.run.font_size
                && previous.fill == glyph.run.fill
                && previous.font_weight == glyph.run.font_weight
                && previous.font_style == glyph.run.font_style
                && previous.underline == glyph.run.underline
                && previous.outline == glyph.run.outline
                && previous.shadow == glyph.run.shadow
                && previous.script == glyph.run.script
            {
                previous.text.push(glyph.ch);
                continue;
            }
        }
        let mut next = glyph.run.clone();
        next.text = glyph.ch.to_string();
        runs.push(next);
    }
    runs
}

pub(super) fn label_anchor_index_for_layout(
    line_runs: &[Vec<LabelRun>],
    layout: &crate::LabelLayout,
) -> usize {
    let local_anchor = label_anchor_char_for_layout(line_runs, layout);
    line_runs
        .iter()
        .take(layout.anchor_line)
        .map(|line| {
            line.iter()
                .map(|run| run.text.chars().count())
                .sum::<usize>()
        })
        .sum::<usize>()
        + local_anchor
}

fn label_anchor_char_for_layout(line_runs: &[Vec<LabelRun>], layout: &crate::LabelLayout) -> usize {
    line_runs
        .get(layout.anchor_line)
        .map(|runs| label_anchor_char_for_runs(runs, layout.anchor_char, &layout.anchor))
        .unwrap_or(layout.anchor_char)
}

fn label_anchor_char_for_runs(
    runs: &[LabelRun],
    default_index: usize,
    policy: &crate::LabelAnchorPolicy,
) -> usize {
    let authored_edge = matches!(
        policy,
        crate::LabelAnchorPolicy::AuthoredFirstGlyph | crate::LabelAnchorPolicy::AuthoredLastGlyph
    );
    let mut shifted = Vec::new();
    let mut chars = Vec::new();
    for run in runs {
        // ChemDraw treats a subscript at an explicitly fixed left/right edge
        // as an attachment glyph. Superscripts remain outside the bond axis.
        // Automatic chemical layouts still ignore both kinds of script.
        let is_shifted = match run.script.as_deref() {
            Some("superscript") => true,
            Some("subscript") => !authored_edge,
            _ => false,
        };
        for ch in run.text.chars() {
            chars.push(ch);
            shifted.push(is_shifted);
        }
    }
    if chars.is_empty() {
        return default_index;
    }

    let nonspace_indices = chars
        .iter()
        .enumerate()
        .filter_map(|(index, ch)| (!ch.is_whitespace()).then_some(index))
        .collect::<Vec<_>>();
    if nonspace_indices.is_empty() {
        return default_index.min(chars.len() - 1);
    }

    let default_index = nonspace_indices[default_index.min(nonspace_indices.len() - 1)];
    if !shifted[default_index] {
        return default_index;
    }
    (0..=default_index)
        .rev()
        .find(|index| !shifted[*index] && !chars[*index].is_whitespace())
        .or_else(|| {
            (default_index + 1..shifted.len())
                .find(|index| !shifted[*index] && !chars[*index].is_whitespace())
        })
        .unwrap_or(default_index)
}

pub(super) fn estimate_line_runs_width(
    runs: &[LabelRun],
    default_font_size: f64,
    use_face_text_advance: bool,
) -> f64 {
    runs.iter().fold(0.0, |width, run| {
        let run_font_size = run.font_size.unwrap_or(default_font_size)
            * crate::glyph_kernel::shared_script_scale_factor(run.script.as_deref());
        width
            + run
                .text
                .chars()
                .map(|ch| estimated_run_char_width(run, ch, run_font_size, use_face_text_advance))
                .sum::<f64>()
    })
}

fn uses_face_text_advance(use_face_advance: bool, _line_runs: &[Vec<LabelRun>]) -> bool {
    use_face_advance
}

fn node_uses_plain_face_text_advance(
    node: &crate::Node,
    label_text: &str,
    runs: &[LabelRun],
    connection_count: usize,
) -> bool {
    let has_shifted_script = runs.iter().any(|run| {
        run.script
            .as_deref()
            .is_some_and(|script| !matches!(script, "normal" | "baseline"))
    });
    let whole_text_node = node.is_placeholder
        || !node.atom_properties.element_list.is_empty()
        || !node.atom_properties.generic_list.is_empty();
    let node_type = node
        .meta
        .pointer("/import/cdxml/nodeType")
        .and_then(Value::as_str);
    let invalid_label = node
        .meta
        .pointer("/labelRecognition/status")
        .and_then(Value::as_str)
        == Some("invalid");
    let display_is_horizontal_edge = node
        .meta
        .pointer("/import/cdxml/labelDisplay")
        .and_then(Value::as_str)
        .is_some_and(|display| matches!(display, "Left" | "Right"));
    let scripted_free_endpoint = has_shifted_script
        && connection_count == 1
        && node_type == Some("Unspecified")
        && invalid_label
        && display_is_horizontal_edge;
    let explicit_divalent_boron = node.atomic_number == 5
        && connection_count == 2
        && node
            .meta
            .pointer("/import/cdxml/explicitNumHydrogens")
            .and_then(Value::as_i64)
            == Some(0)
        && display_is_horizontal_edge;
    (whole_text_node && (!has_shifted_script || scripted_free_endpoint))
        || (label_text.trim().chars().count() == 1 && explicit_divalent_boron)
}

fn estimated_run_char_width(
    run: &LabelRun,
    character: char,
    font_size: f64,
    use_face_text_advance: bool,
) -> f64 {
    if use_face_text_advance {
        crate::glyph_kernel::shared_estimated_char_width_for_face(
            character,
            font_size,
            run.font_family
                .as_deref()
                .unwrap_or(DEFAULT_TEXT_FONT_FAMILY),
            run.font_weight.unwrap_or(400),
            run.font_style.as_deref(),
        )
    } else {
        estimated_char_width(character, font_size)
    }
}

pub(super) fn estimate_prefix_width(
    runs: &[LabelRun],
    char_count: usize,
    default_font_size: f64,
    use_face_text_advance: bool,
) -> f64 {
    let mut remaining = char_count;
    let mut width = 0.0;
    for run in runs {
        if remaining == 0 {
            break;
        }
        let run_font_size = run.font_size.unwrap_or(default_font_size)
            * crate::glyph_kernel::shared_script_scale_factor(run.script.as_deref());
        for ch in run.text.chars() {
            if remaining == 0 {
                break;
            }
            width += estimated_run_char_width(run, ch, run_font_size, use_face_text_advance);
            remaining -= 1;
        }
    }
    width
}

pub(super) fn estimate_anchor_char_width(
    runs: &[LabelRun],
    char_index: usize,
    default_font_size: f64,
    use_face_text_advance: bool,
) -> Option<f64> {
    let mut current_index = 0usize;
    for run in runs {
        let run_font_size = run.font_size.unwrap_or(default_font_size)
            * crate::glyph_kernel::shared_script_scale_factor(run.script.as_deref());
        for ch in run.text.chars() {
            if current_index == char_index {
                return Some(estimated_run_char_width(
                    run,
                    ch,
                    run_font_size,
                    use_face_text_advance,
                ));
            }
            current_index += 1;
        }
    }
    None
}

pub(super) fn adjacent_angles_for_fragment_node(
    fragment: &crate::MoleculeFragment,
    node_id: &str,
) -> Vec<f64> {
    let Some(node) = fragment.nodes.iter().find(|node| node.id == node_id) else {
        return Vec::new();
    };
    let point = Point::new(node.position[0], node.position[1]);
    let mut out = Vec::new();
    for bond in &fragment.bonds {
        if bond.begin != node_id && bond.end != node_id {
            continue;
        }
        let other_id = if bond.begin == node_id {
            &bond.end
        } else {
            &bond.begin
        };
        let Some(other) = fragment.nodes.iter().find(|node| &node.id == other_id) else {
            continue;
        };
        out.push(crate::angle_between(
            point,
            Point::new(other.position[0], other.position[1]),
        ));
    }
    out
}

fn single_incident_stereobond_angle(
    fragment: &crate::MoleculeFragment,
    node_id: &str,
) -> Option<f64> {
    let node = fragment.nodes.iter().find(|node| node.id == node_id)?;
    let node_point = Point::new(node.position[0], node.position[1]);
    let mut axes = fragment.bonds.iter().filter_map(|bond| {
        if bond.begin != node_id && bond.end != node_id {
            return None;
        }
        let stereo = bond.stereo.as_ref()?;
        if !matches!(
            stereo.kind.as_str(),
            "solid-wedge" | "hashed-wedge" | "hollow-wedge"
        ) {
            return None;
        }
        let other_id = if bond.begin == node_id {
            &bond.end
        } else {
            &bond.begin
        };
        let other = fragment.nodes.iter().find(|node| &node.id == other_id)?;
        Some(crate::angle_between(
            node_point,
            Point::new(other.position[0], other.position[1]),
        ))
    });
    let axis = axes.next()?;
    axes.next().is_none().then_some(axis)
}

fn label_text_matches_node_implicit_hydrogen_formula(text: &str, node: &crate::Node) -> bool {
    if node.num_hydrogens == 0 || node.is_placeholder {
        return false;
    }
    let compact = crate::compact_label_text(text);
    let expected = implicit_hydrogen_label_text_for_count(&node.element, node.num_hydrogens);
    if compact == expected {
        return true;
    }
    let charge_suffix = node_charge_label_suffix(node.charge);
    !charge_suffix.is_empty() && compact == format!("{expected}{charge_suffix}")
}

pub(super) fn same_node_label(
    current: Option<&crate::NodeLabel>,
    next: Option<&crate::NodeLabel>,
) -> bool {
    match (current, next) {
        (None, None) => true,
        (Some(current), Some(next)) => {
            current.text == next.text
                && current.align == next.align
                && current.runs == next.runs
                && current.font_family == next.font_family
                && current.font_size == next.font_size
                && current.fill == next.fill
                && current.meta == next.meta
        }
        _ => false,
    }
}

pub(super) fn label_recognition_meta_from_node(node: &crate::Node) -> Option<Value> {
    node.meta.get("labelRecognition").cloned()
}

pub(super) fn label_source_text(label: &crate::NodeLabel) -> String {
    let source_runs = source_runs_from_node_label(label);
    if !source_runs.is_empty() {
        runs_text(&source_runs)
    } else {
        label
            .source_text
            .clone()
            .unwrap_or_else(|| label.text.clone())
    }
}

pub(super) fn label_recognition_meta_for_text(
    text: &str,
    connection_count: usize,
) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(meta) = element_oxidation_state_label_meta(trimmed) {
        return Some(meta);
    }
    if let Some(meta) = metal_containing_chemical_text_label_meta(trimmed) {
        return Some(meta);
    }
    if label_prefers_abbreviation_over_element(trimmed, connection_count) {
        return crate::recognized_abbreviation_meta_for_connection_count(trimmed, connection_count);
    }
    if parse_element_hydrogen_label(trimmed)
        .and_then(|parsed| element_label_replacement(parsed.element))
        .or_else(|| element_label_replacement(trimmed))
        .is_some()
    {
        return None;
    }
    crate::recognized_abbreviation_meta_for_connection_count(trimmed, connection_count)
        .or_else(|| Some(crate::invalid_abbreviation_meta(trimmed)))
}

pub(super) fn label_recognition_meta_for_node_text(
    fragment: &crate::MoleculeFragment,
    node_id: &str,
    text: &str,
) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let connection_count = fragment
        .bonds
        .iter()
        .filter(|bond| bond.begin == node_id || bond.end == node_id)
        .count();
    let Some(node) = fragment.nodes.iter().find(|node| node.id == node_id) else {
        return label_recognition_meta_for_text(trimmed, connection_count);
    };
    if is_bullet_carbon_atom_label(trimmed, node) {
        return None;
    }
    if let Some(formula) = trimmed.strip_suffix('•') {
        if node.atomic_number == 6
            && node.charge == 0
            && node.atom_properties.radical == crate::AtomRadical::Doublet
        {
            let expected = carbon_valence_hydrogen_count_for_node(fragment, node_id);
            return (formula != implicit_hydrogen_label_text_for_count("C", expected)
                || !element_hydrogen_label_is_valid_for_node(formula, fragment, node))
            .then(|| crate::invalid_abbreviation_meta(trimmed));
        }
    }
    if let Some(meta) = element_oxidation_state_label_meta_for_node(trimmed, node) {
        return Some(meta);
    }
    if let Some(meta) = metal_containing_chemical_text_label_meta(trimmed) {
        return Some(meta);
    }
    if label_text_matches_node_element(element_label_without_matching_isotope(trimmed, node), node)
    {
        return if element_hydrogen_label_is_valid_for_node(trimmed, fragment, node) {
            None
        } else {
            Some(crate::invalid_abbreviation_meta(trimmed))
        };
    }
    if label_prefers_abbreviation_over_element(trimmed, connection_count) {
        return crate::recognized_abbreviation_meta_for_connection_count(trimmed, connection_count);
    }
    if parse_element_hydrogen_label(trimmed)
        .and_then(|parsed| element_label_replacement(parsed.element).map(|_| parsed))
        .is_some()
        || element_label_replacement(trimmed).is_some()
    {
        return if element_hydrogen_label_is_valid_for_node(trimmed, fragment, node) {
            None
        } else {
            Some(crate::invalid_abbreviation_meta(trimmed))
        };
    }
    if connection_count == 0 {
        return Some(crate::invalid_abbreviation_meta(trimmed));
    }
    crate::recognized_abbreviation_meta_for_connection_count(trimmed, connection_count)
        .or_else(|| Some(crate::invalid_abbreviation_meta(trimmed)))
}

fn element_oxidation_state_label_meta_for_node(text: &str, node: &crate::Node) -> Option<Value> {
    let (element, _) = parse_element_oxidation_state_label(text)?;
    (node.element == element && node.atomic_number != 0)
        .then(|| element_oxidation_state_meta(text, element))
}

fn element_oxidation_state_label_meta(text: &str) -> Option<Value> {
    let (element, _) = parse_element_oxidation_state_label(text)?;
    Some(element_oxidation_state_meta(text, element))
}

fn element_oxidation_state_meta(text: &str, element: &str) -> Value {
    json!({
        "kind": "functional-group",
        "status": "recognized",
        "label": text.trim(),
        "canonicalLabel": text.trim(),
        "groupKind": "chemical-text",
        "formula": text.trim(),
        "anchorAtom": element,
        "components": [],
        "source": "element-oxidation-state-label",
    })
}

fn metal_containing_chemical_text_label_meta(text: &str) -> Option<Value> {
    label_starts_with_metal_element(text).then(|| {
        json!({
            "kind": "functional-group",
            "status": "recognized",
            "label": text.trim(),
            "canonicalLabel": text.trim(),
            "groupKind": "chemical-text",
            "formula": text.trim(),
            "anchorAtom": "",
            "components": [],
            "source": "metal-containing-chemical-text",
        })
    })
}

fn label_starts_with_metal_element(text: &str) -> bool {
    let trimmed = text.trim();
    ELEMENT_REPLACEMENTS
        .iter()
        .copied()
        .filter(|(element, _)| {
            trimmed.strip_prefix(*element).is_some_and(|suffix| {
                suffix
                    .chars()
                    .next()
                    .is_none_or(|character| !character.is_ascii_lowercase())
            })
        })
        .max_by_key(|(element, _)| element.len())
        .is_some_and(|(_, atomic_number)| is_metal_atomic_number(atomic_number))
}

fn parse_element_oxidation_state_label(text: &str) -> Option<(&'static str, &'_ str)> {
    let trimmed = text.trim();
    let (element, _) = ELEMENT_REPLACEMENTS
        .iter()
        .copied()
        .filter(|(element, _)| trimmed.starts_with(*element))
        .max_by_key(|(element, _)| element.len())?;
    let state = trimmed
        .strip_prefix(element)?
        .strip_prefix('(')?
        .strip_suffix(')')?;
    (!state.is_empty()
        && state.len() <= 8
        && state
            .chars()
            .all(|character| matches!(character, 'I' | 'V' | 'X')))
    .then_some((element, state))
}

fn recognized_placeholder_label(node: &crate::Node, text: &str, connection_count: usize) -> bool {
    node.is_placeholder
        && node
            .label
            .as_ref()
            .is_some_and(is_cdxml_imported_attached_label)
        && crate::recognize_abbreviation_label_for_connection_count(text.trim(), connection_count)
            .is_some()
}

fn label_prefers_abbreviation_over_element(label: &str, connection_count: usize) -> bool {
    let trimmed = label.trim();
    trimmed == "Ar"
        && connection_count > 0
        && crate::recognize_abbreviation_label_for_connection_count(trimmed, connection_count)
            .is_some_and(|recognition| recognition.canonical_label == "Ar")
}

fn is_bullet_carbon_atom_label(text: &str, node: &crate::Node) -> bool {
    text == "•" && node.element == "C" && node.atomic_number == 6
}

pub(super) fn element_hydrogen_label_is_valid_for_node(
    text: &str,
    fragment: &crate::MoleculeFragment,
    node: &crate::Node,
) -> bool {
    if node.is_placeholder {
        return false;
    }
    let trimmed = element_label_without_matching_isotope(text.trim(), node);
    if trimmed == "C" {
        return node.element == "C"
            && node.atomic_number == 6
            && element_valence_is_valid_for_node(fragment, node);
    }
    if !label_text_matches_node_element(trimmed, node) {
        return false;
    }
    if !element_valence_is_valid_for_node(fragment, node) {
        return false;
    }
    let expected_hydrogens = formula_hydrogen_count_for_node(fragment, node.id.as_str());
    let formula = implicit_hydrogen_label_text_for_count(&node.element, expected_hydrogens);
    let charge_suffix = node_charge_label_suffix(node.charge);
    trimmed == formula
        || (!charge_suffix.is_empty()
            && trimmed.strip_suffix(&charge_suffix) == Some(formula.as_str()))
}

pub(super) fn element_valence_is_valid_for_node(
    fragment: &crate::MoleculeFragment,
    node: &crate::Node,
) -> bool {
    if node.is_placeholder || node.atomic_number == 1 || node.atom_properties.abnormal_valence {
        return true;
    }
    if node.atomic_number == 6 {
        let connection_order = implicit_hydrogen_valence_usage(fragment, node);
        let radical_count = crate::node_radical_count(node);
        let abs_charge = node.charge.abs();
        return connection_order + radical_count + abs_charge <= 4;
    }
    let connection_order = implicit_hydrogen_valence_usage(fragment, node);
    let radical_count = crate::node_radical_count(node);
    let charge = node.charge;
    let abs_charge = charge.abs();
    let Some(valence) = typical_valence_for_implicit_hydrogen(
        node.atomic_number,
        charge,
        connection_order,
        radical_count,
        abs_charge,
    ) else {
        return true;
    };
    if third_period_main_group_valence_series(node.atomic_number).is_some() {
        connection_order + radical_count + abs_charge <= valence
    } else {
        connection_order <= valence
    }
}

pub(super) fn set_node_label_recognition_meta(node: &mut crate::Node, meta: Option<Value>) {
    set_meta_object_field(&mut node.meta, "labelRecognition", meta);
}

pub(super) fn set_label_recognition_meta(label: &mut crate::NodeLabel, meta: Option<Value>) {
    set_meta_object_field(&mut label.meta, "labelRecognition", meta);
}

pub(super) fn implicit_hydrogen_label_meta(label: &crate::NodeLabel) -> Option<&Value> {
    label.meta.get(IMPLICIT_HYDROGEN_LABEL_META_KEY)
}

pub(super) fn implicit_hydrogen_label_meta_value(source: &str, user_edited: bool) -> Value {
    json!({
        "source": source,
        "userEdited": user_edited,
    })
}

pub(super) fn implicit_hydrogen_label_source(meta: &Value) -> Option<&str> {
    meta.get("source").and_then(Value::as_str)
}

pub(super) fn implicit_hydrogen_label_user_edited(meta: &Value) -> bool {
    meta.get("userEdited")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn implicit_hydrogen_label_is_user_edited(label: &crate::NodeLabel) -> bool {
    implicit_hydrogen_label_meta(label).is_some_and(implicit_hydrogen_label_user_edited)
}

pub(super) fn set_node_implicit_hydrogen_label_meta(node: &mut crate::Node, meta: Option<Value>) {
    set_meta_object_field(&mut node.meta, IMPLICIT_HYDROGEN_LABEL_META_KEY, meta);
}

pub(super) fn set_label_implicit_hydrogen_label_meta(
    label: &mut crate::NodeLabel,
    meta: Option<Value>,
) {
    set_meta_object_field(&mut label.meta, IMPLICIT_HYDROGEN_LABEL_META_KEY, meta);
}

/// Structure-only imports carry atom semantics without drawing labels.
/// Use the same valence, typography and attachment paths as editor-created atoms.
pub(crate) fn materialize_structure_labels(fragment: &mut crate::MoleculeFragment) {
    let connected: std::collections::HashSet<_> = fragment
        .bonds
        .iter()
        .flat_map(|bond| [bond.begin.as_str(), bond.end.as_str()])
        .collect();
    let plans: Vec<_> = fragment.nodes.iter().enumerate().filter_map(|(index, node)| {
        if node.label.is_some() || (node.atomic_number == 6
            && node.charge == 0
            && node.atom_properties.isotope_mass.is_none()
            && node.atom_properties.radical == crate::AtomRadical::None
            && connected.contains(node.id.as_str()))
        {
            return None;
        }
        Some((index, formula_hydrogen_count_for_node(fragment, &node.id)))
    }).collect();
    if plans.is_empty() {
        return;
    }
    for (index, count) in plans {
        let node = &mut fragment.nodes[index];
        node.num_hydrogens = count;
        let mut text = implicit_hydrogen_label_text_for_count(&node.element, count);
        text.push_str(&node_charge_label_suffix(node.charge));
        let mut label = super::make_periodic_element_node_label(&text, node.position);
        let mut meta = implicit_hydrogen_label_meta_value("structure", false);
        meta["showOnChargedElement"] = json!(true);
        set_node_implicit_hydrogen_label_meta(node, Some(meta.clone()));
        set_label_implicit_hydrogen_label_meta(&mut label, Some(meta));
        node.label = Some(label);
    }
    refresh_attached_node_label_geometry_for_all_nodes(fragment, [0.0, 0.0], crate::DEFAULT_BOND_STROKE);
}

pub(crate) fn mark_shortcut_implicit_hydrogen_label(node: &mut crate::Node, label: &str) {
    if label.trim() == implicit_hydrogen_label_text_for_count(&node.element, node.num_hydrogens) {
        let meta = implicit_hydrogen_label_meta_value("shortcut", false);
        set_node_implicit_hydrogen_label_meta(node, Some(meta.clone()));
        if let Some(label) = node.label.as_mut() {
            set_label_implicit_hydrogen_label_meta(label, Some(meta));
        }
    } else {
        set_node_implicit_hydrogen_label_meta(node, None);
        if let Some(label) = node.label.as_mut() {
            set_label_implicit_hydrogen_label_meta(label, None);
        }
    }
}

pub(super) fn mark_user_edited_implicit_hydrogen_label(node: &mut crate::Node) -> bool {
    let Some(label) = node.label.as_ref() else {
        return false;
    };
    let source_text = label_source_text(label);
    if parse_element_hydrogen_label(source_text.trim())
        .is_none_or(|parsed| parsed.element != node.element)
    {
        return false;
    }
    let meta = implicit_hydrogen_label_meta_value("command", true);
    let previous_node_meta = node.meta.clone();
    let previous_label_meta = label.meta.clone();
    set_node_implicit_hydrogen_label_meta(node, Some(meta.clone()));
    if let Some(label) = node.label.as_mut() {
        set_label_implicit_hydrogen_label_meta(label, Some(meta));
        previous_node_meta != node.meta || previous_label_meta != label.meta
    } else {
        previous_node_meta != node.meta
    }
}

pub(super) fn set_meta_object_field(meta_value: &mut Value, key: &str, value: Option<Value>) {
    if !meta_value.is_object() {
        *meta_value = Value::Object(serde_json::Map::new());
    }
    let Some(object) = meta_value.as_object_mut() else {
        return;
    };
    match value {
        Some(value) => {
            object.insert(key.to_string(), value);
        }
        None => {
            object.remove(key);
        }
    }
    if object.is_empty() {
        *meta_value = Value::Null;
    }
}

pub(super) fn estimated_centered_label_geometry(
    text: &str,
    center: [f64; 2],
    font_size: f64,
) -> ([f64; 2], [f64; 4]) {
    let width = text
        .chars()
        .map(|ch| estimated_char_width(ch, font_size))
        .sum::<f64>()
        .max(crate::glyph_kernel::shared_estimated_char_width(
            'C', font_size,
        ));
    let height = (font_size * 0.84).max(crate::px_to_pt(8.0));
    let half_width = width * 0.5;
    let half_height = height * 0.5;
    let x1 = center[0] - half_width;
    let y1 = center[1] - half_height;
    let x2 = center[0] + half_width;
    let y2 = center[1] + half_height;
    ([center[0], y2], [x1, y1, x2, y2])
}

pub(crate) fn refresh_attached_node_label_geometry_for_all_nodes(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    stroke_width: f64,
) {
    refresh_attached_node_label_geometry_for_all_nodes_with_profile(
        fragment,
        object_translate,
        stroke_width,
        None,
        false,
    );
}

pub(crate) fn refresh_attached_node_label_geometry_for_all_nodes_with_profile(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    stroke_width: f64,
    glyph_clip_profile: Option<GlyphClipProfile>,
    defer_clip_polygons: bool,
) {
    refresh_implicit_hydrogens(fragment);
    let node_ids: Vec<_> = fragment.nodes.iter().map(|node| node.id.clone()).collect();
    for node_id in node_ids {
        refresh_attached_node_label_geometry_for_node_inner(
            fragment,
            object_translate,
            &node_id,
            stroke_width,
            glyph_clip_profile,
            defer_clip_polygons,
        );
    }
}

pub(crate) fn refresh_attached_node_label_geometry_for_node(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    node_id: &str,
    stroke_width: f64,
) {
    refresh_attached_node_label_geometry_for_node_with_profile(
        fragment,
        object_translate,
        node_id,
        stroke_width,
        None,
    );
}

pub(crate) fn refresh_attached_node_label_geometry_for_node_with_profile(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    node_id: &str,
    stroke_width: f64,
    glyph_clip_profile: Option<GlyphClipProfile>,
) {
    refresh_implicit_hydrogens(fragment);
    refresh_attached_node_label_geometry_for_node_inner(
        fragment,
        object_translate,
        node_id,
        stroke_width,
        glyph_clip_profile,
        false,
    );
}

pub(crate) fn refresh_node_label_layout_before_polygon_rebuild(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    node_id: &str,
    stroke_width: f64,
    glyph_clip_profile: Option<GlyphClipProfile>,
) {
    refresh_attached_node_label_geometry_for_node_inner(
        fragment,
        object_translate,
        node_id,
        stroke_width,
        glyph_clip_profile,
        true,
    );
}

pub(super) fn refresh_attached_node_label_geometry_for_node_inner(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    node_id: &str,
    stroke_width: f64,
    glyph_clip_profile: Option<GlyphClipProfile>,
    defer_clip_polygons: bool,
) {
    let Some(node_index) = fragment.nodes.iter().position(|node| node.id == node_id) else {
        return;
    };
    refresh_label_recognition_for_node(fragment, node_id);
    let Some(next_label) = refreshed_attached_node_label(
        fragment,
        node_id,
        object_translate,
        stroke_width,
        glyph_clip_profile,
        defer_clip_polygons,
    ) else {
        return;
    };
    fragment.nodes[node_index].label = Some(next_label);
    refresh_label_recognition_for_node(fragment, node_id);
}

pub(crate) fn refresh_label_recognition_for_node(
    fragment: &mut crate::MoleculeFragment,
    node_id: &str,
) {
    let Some(node_index) = fragment.nodes.iter().position(|node| node.id == node_id) else {
        return;
    };
    let Some(label) = fragment.nodes[node_index].label.as_ref() else {
        set_node_label_recognition_meta(&mut fragment.nodes[node_index], None);
        set_node_implicit_hydrogen_label_meta(&mut fragment.nodes[node_index], None);
        return;
    };
    let text = label_source_text(label);
    let connection_count = fragment
        .bonds
        .iter()
        .filter(|bond| bond.begin == node_id || bond.end == node_id)
        .count();
    if !label_interprets_chemically(label)
        && !recognized_placeholder_label(&fragment.nodes[node_index], &text, connection_count)
    {
        let node = &mut fragment.nodes[node_index];
        set_node_label_recognition_meta(node, None);
        if let Some(label) = node.label.as_mut() {
            set_label_recognition_meta(label, None);
        }
        return;
    }
    let recognition_meta = label_recognition_meta_for_node_text(fragment, node_id, &text);
    let node = &mut fragment.nodes[node_index];
    set_node_label_recognition_meta(node, recognition_meta.clone());
    if let Some(label) = node.label.as_mut() {
        set_label_recognition_meta(label, recognition_meta);
    }
}

pub(crate) fn refresh_element_valence_recognition_for_all_nodes(
    fragment: &mut crate::MoleculeFragment,
) {
    let node_ids: Vec<_> = fragment.nodes.iter().map(|node| node.id.clone()).collect();
    for node_id in node_ids {
        refresh_element_valence_recognition_for_node(fragment, &node_id);
    }
}

fn refresh_element_valence_recognition_for_node(
    fragment: &mut crate::MoleculeFragment,
    node_id: &str,
) {
    let Some(node_index) = fragment.nodes.iter().position(|node| node.id == node_id) else {
        return;
    };
    let Some(label) = fragment.nodes[node_index].label.as_ref() else {
        return;
    };
    if !label_interprets_chemically(label) {
        return;
    }
    let text = label_source_text(label);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let node = &fragment.nodes[node_index];
    let is_element_label = label_text_matches_node_element(
        element_label_without_matching_isotope(trimmed, node),
        node,
    ) || parse_element_hydrogen_label(trimmed)
        .and_then(|parsed| element_label_replacement(parsed.element).map(|_| parsed))
        .is_some()
        || element_label_replacement(trimmed).is_some();
    if !is_element_label {
        return;
    }
    // Use the same node-aware precedence as document load. An attached
    // aryl nickname and an explicit argon atom both display as "Ar".
    let recognition_meta = label_recognition_meta_for_node_text(fragment, node_id, trimmed);
    let node = &mut fragment.nodes[node_index];
    set_node_label_recognition_meta(node, recognition_meta.clone());
    if let Some(label) = node.label.as_mut() {
        set_label_recognition_meta(label, recognition_meta);
    }
}

pub(super) fn is_generated_centered_label(label: &crate::NodeLabel) -> bool {
    label.align.as_deref() == Some("center")
        && label.anchor.as_deref() == Some("middle")
        && label.attachment.as_deref() != Some("node")
        && label.meta.pointer("/import/cdxml/boundingBox").is_none()
        && label.glyph_polygons.is_empty()
        && label.runs.len() == 1
}

pub(super) fn is_attached_node_label(label: &crate::NodeLabel) -> bool {
    label.attachment.as_deref() == Some("node")
        && label.align.as_deref() == Some("left")
        && label.anchor.as_deref() == Some("start")
}

fn is_cdxml_imported_attached_label(label: &crate::NodeLabel) -> bool {
    label.attachment.as_deref() == Some("node")
        && label.meta.pointer("/import/cdxml/boundingBox").is_some()
}

fn is_explicitly_nonchemical_cdxml_label(label: &crate::NodeLabel) -> bool {
    label
        .meta
        .pointer("/import/cdxml/interpretChemicallyExplicit")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && !label
            .meta
            .get("defaultChemical")
            .and_then(Value::as_bool)
            .unwrap_or(true)
}

fn label_interprets_chemically(label: &crate::NodeLabel) -> bool {
    label
        .meta
        .get("defaultChemical")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| source_runs_are_chemical(&source_runs_from_node_label(label)))
}

fn is_source_measured_attached_label(label: &crate::NodeLabel) -> bool {
    label.attachment.as_deref() == Some("node")
        && label.meta.pointer("/measuredGeometry/box").is_some()
}

fn measured_label_geometry_is_authoritative(label: &crate::NodeLabel) -> bool {
    label.attachment.as_deref() == Some("node")
        && label.meta.pointer("/import/cdxml/boundingBox").is_none()
        && label.meta.pointer("/measuredGeometry/box").is_some()
        && label
            .meta
            .pointer("/measuredGeometry/textPosition")
            .is_some()
        && label
            .meta
            .get("measuredTextPositionAuthoritative")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
}

fn is_cdxml_imported_right_aligned_attached_label(label: &crate::NodeLabel) -> bool {
    label.attachment.as_deref() == Some("node")
        && label.align.as_deref() == Some("right")
        && label.meta.pointer("/import/cdxml/boundingBox").is_some()
}

fn is_cdxml_imported_centered_attached_label(label: &crate::NodeLabel) -> bool {
    label.attachment.as_deref() == Some("node")
        && label.align.as_deref() == Some("center")
        && label.anchor.as_deref() == Some("middle")
        && label.layout.as_deref() == Some("attached-group-center")
        && label.meta.pointer("/import/cdxml/boundingBox").is_some()
}

fn imported_authored_text_offset(node: &crate::Node, label: &crate::NodeLabel) -> Option<[f64; 2]> {
    // LabelAlignment is ChemDraw's explicit automatic-layout instruction.
    // When it is present, ChemDraw recomputes an attached label from the atom
    // and ignores hand-edited t.p/BoundingBox values. Without it, t.p is the
    // authored anchor for valid collapsed Fragment/Nickname labels. Invalid
    // nickname text remains atom-laid-out like ChemDraw's query-style labels.
    // Ordinary element labels remain atom-laid-out even when the attribute is
    // absent. Retain the collapsed label's node-relative offset so atom
    // dragging moves it with the atom instead of pinning it to a page point.
    let collapsed_node_type = node
        .meta
        .pointer("/import/cdxml/nodeType")
        .and_then(Value::as_str)
        .is_some_and(|node_type| matches!(node_type, "Fragment" | "Nickname"));
    let explicitly_invalid = label
        .meta
        .pointer("/labelRecognition/status")
        .or_else(|| node.meta.pointer("/labelRecognition/status"))
        .and_then(Value::as_str)
        == Some("invalid");
    if !node.is_placeholder
        || !collapsed_node_type
        || explicitly_invalid
        || label
            .meta
            .pointer("/import/cdxml/labelAlignment")
            .and_then(Value::as_str)
            .is_some()
    {
        return None;
    }
    let values = label
        .meta
        .pointer("/import/cdxml/textOffsetFromNode")?
        .as_array()?;
    if values.len() != 2 {
        return None;
    }
    let x = values[0].as_f64()?;
    let y = values[1].as_f64()?;
    (x.is_finite() && y.is_finite()).then_some([x, y])
}

fn cdxml_imported_label_layout_override(
    label: &crate::NodeLabel,
) -> Option<crate::LabelLayoutDecision> {
    let display = label
        .meta
        .pointer("/import/cdxml/labelDisplay")
        .and_then(serde_json::Value::as_str);
    let normalized = |value: &str| value.trim().to_ascii_lowercase();
    let decision_for_fixed_value = |value: &str| match normalized(value).as_str() {
        "left" | "full" => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Preserve,
            anchor: crate::LabelAnchorPolicy::AuthoredFirstGlyph,
        }),
        "above" => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Preserve,
            anchor: crate::LabelAnchorPolicy::FirstGlyph,
        }),
        "below" => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Preserve,
            anchor: crate::LabelAnchorPolicy::FirstGlyph,
        }),
        "right" => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Preserve,
            anchor: crate::LabelAnchorPolicy::AuthoredLastGlyph,
        }),
        "center" => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Preserve,
            anchor: crate::LabelAnchorPolicy::WholeLabel,
        }),
        _ => None,
    };

    // LabelDisplay is the node-level override. LabelAlignment records the
    // realized alignment chosen by ChemDraw, while LabelJustification and the
    // obsolete Justification property are style defaults. Modern ChemDraw
    // still applies connection-aware chemical ordering when any of those text
    // properties are explicit, so none of them may replace the automatic flow.
    display.and_then(decision_for_fixed_value)
}

pub(super) fn label_display_mode_from_meta_value(
    meta: Option<&Value>,
) -> Option<TextCommandDisplayMode> {
    let value = meta?
        .get("displayMode")
        .or_else(|| meta?.get("labelDisplayMode"))?
        .as_str()?;
    match value.trim().to_ascii_lowercase().as_str() {
        "connection-auto" | "auto" => Some(TextCommandDisplayMode::ConnectionAuto),
        "left-auto" => Some(TextCommandDisplayMode::LeftAuto),
        "right-auto" => Some(TextCommandDisplayMode::RightAuto),
        "preserve-left" | "display-left" => Some(TextCommandDisplayMode::PreserveLeft),
        "preserve-right" | "display-right" => Some(TextCommandDisplayMode::PreserveRight),
        "preserve-center" | "display-center" | "center" => {
            Some(TextCommandDisplayMode::PreserveCenter)
        }
        "stack-above" | "above" | "display-above" => Some(TextCommandDisplayMode::StackAbove),
        "stack-below" | "below" | "display-below" => Some(TextCommandDisplayMode::StackBelow),
        _ => None,
    }
}

pub(super) fn label_layout_decision_for_command_display_mode(
    mode: Option<TextCommandDisplayMode>,
    text: &str,
) -> Option<crate::LabelLayoutDecision> {
    let mode = mode?;
    match mode {
        TextCommandDisplayMode::ConnectionAuto => None,
        TextCommandDisplayMode::LeftAuto => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Forward,
            anchor: crate::LabelAnchorPolicy::FirstGlyph,
        }),
        TextCommandDisplayMode::PreserveLeft => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Forward,
            anchor: crate::LabelAnchorPolicy::AuthoredFirstGlyph,
        }),
        TextCommandDisplayMode::RightAuto => {
            let anchor = if crate::label_text_uses_whole_label_layout(text.trim(), 1) {
                crate::LabelAnchorPolicy::WholeLabel
            } else {
                crate::LabelAnchorPolicy::OriginalFirstGroup
            };
            Some(crate::LabelLayoutDecision {
                flow: LabelFlow::Reverse,
                anchor,
            })
        }
        TextCommandDisplayMode::PreserveRight => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Forward,
            anchor: crate::LabelAnchorPolicy::AuthoredLastGlyph,
        }),
        TextCommandDisplayMode::PreserveCenter => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::Forward,
            anchor: crate::LabelAnchorPolicy::WholeLabel,
        }),
        TextCommandDisplayMode::StackAbove => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::StackAbove,
            anchor: crate::LabelAnchorPolicy::FirstGroupLeadGlyph,
        }),
        TextCommandDisplayMode::StackBelow => Some(crate::LabelLayoutDecision {
            flow: LabelFlow::StackBelow,
            anchor: crate::LabelAnchorPolicy::FirstGroupLeadGlyph,
        }),
    }
}

pub(super) fn set_label_command_display_mode_meta(
    label: &mut crate::NodeLabel,
    mode: Option<TextCommandDisplayMode>,
) {
    set_meta_object_field(
        &mut label.meta,
        "displayMode",
        mode.map(|mode| Value::String(mode.as_str().to_string())),
    );
}

fn glyph_clip_profile_for_label(label: &crate::NodeLabel) -> GlyphClipProfile {
    let _ = label;
    GlyphClipProfile::from_margin_width(crate::DEFAULT_BOND_MARGIN_WIDTH_PT.value())
}

fn reframe_stacked_attached_label_for_variable_spacing(
    label: &mut crate::NodeLabel,
    font_size: f64,
) {
    let line_count = label.line_runs.len();
    if line_count <= 1 || label.line_advances.len() != line_count - 1 {
        return;
    }
    let anchor_line = match label.layout.as_deref() {
        Some("attached-group-above") => line_count - 1,
        Some("attached-group-below") => 0,
        _ => return,
    };
    let Some(position) = label.position else {
        return;
    };
    let Some(mut bbox) = label.bbox() else {
        return;
    };
    let anchor_offset = label.line_advances[..anchor_line].iter().sum::<f64>();
    let default_line_advance = label
        .line_height
        .filter(|value| value.is_finite() && *value > 0.0)
        .expect("resolved variable spacing must have a positive default advance");
    let block_height = label.line_advances.iter().sum::<f64>() + default_line_advance;
    bbox[1] = round2(position[1] - anchor_offset - font_size * 0.82);
    bbox[3] = round2(bbox[1] + block_height);
    label.box_field = Some(bbox);
    label.box_value = Some(bbox);
}

pub(super) fn refreshed_attached_node_label(
    fragment: &crate::MoleculeFragment,
    node_id: &str,
    object_translate: [f64; 2],
    stroke_width: f64,
    glyph_clip_profile: Option<GlyphClipProfile>,
    defer_clip_polygons: bool,
) -> Option<crate::NodeLabel> {
    let node = fragment.nodes.iter().find(|node| node.id == node_id)?;
    let label = node.label.as_ref()?;
    let source_runs = source_runs_from_node_label(label);
    let source_text = label_source_text(label);
    let connection_angles = adjacent_angles_for_fragment_node(fragment, node_id);
    let world_anchor =
        attached_node_label_anchor_world(fragment, node_id, object_translate, stroke_width);
    let local_anchor = [
        round2(world_anchor.x - object_translate[0]),
        round2(world_anchor.y - object_translate[1]),
    ];
    // Periodic-element tools initially create an unconnected atom as a centered
    // label. Once that atom participates in a bond, it is chemically attached
    // and must use the same directional layout as a keyboard-authored endpoint
    // label. Keeping it centered here used to bypass reversal and stacking for
    // element-tool and generated carbon-display labels.
    let generated_chemical_attachment = is_generated_centered_label(label)
        && !connection_angles.is_empty()
        && label_interprets_chemically(label)
        && label_text_matches_node_element(&source_text, node);
    if is_generated_centered_label(label) && !generated_chemical_attachment {
        return Some(make_centered_node_label(
            &label.text,
            local_anchor,
            glyph_clip_profile.unwrap_or_else(|| glyph_clip_profile_for_label(label)),
        ));
    }
    if measured_label_geometry_is_authoritative(label) {
        let mut next_label = label.clone();
        let font_size = next_label.font_size.unwrap_or(DEFAULT_TEXT_FONT_SIZE);
        let start = next_label.position.unwrap_or(node.position);
        let geometry = build_label_glyph_geometry_with_profile(
            if next_label.line_runs.is_empty() {
                &next_label.runs
            } else {
                &[]
            },
            &next_label.line_runs,
            start,
            next_label.bbox(),
            font_size,
            next_label
                .line_height
                .unwrap_or_else(|| crate::molecule_label_line_advance(font_size)),
            &next_label.line_advances,
            node.position,
            glyph_clip_profile.unwrap_or_else(|| glyph_clip_profile_for_label(label)),
        );
        next_label.glyph_polygons = geometry.glyph_polygons;
        next_label.glyph_clip_polygons = geometry.clip_polygons.into();
        next_label.glyph_clip_polygon_owners = geometry.clip_polygon_owners;
        next_label.glyph_axis_contact_count = geometry.axis_contact_count;
        return Some(next_label);
    }
    let text = if implicit_hydrogen_label_is_user_edited(label) {
        source_text.clone()
    } else {
        implicit_hydrogen_label_text(node, label, &source_text)
    };
    if !is_attached_node_label(label)
        && !generated_chemical_attachment
        && !is_source_measured_attached_label(label)
        && !is_cdxml_imported_right_aligned_attached_label(label)
        && !is_cdxml_imported_centered_attached_label(label)
    {
        return None;
    }
    let font_family = label
        .font_family
        .clone()
        .unwrap_or_else(|| DEFAULT_TEXT_FONT_FAMILY.to_string());
    let font_size = WorldPt(label.font_size.unwrap_or(DEFAULT_TEXT_FONT_SIZE)).value();
    let fill = label
        .fill
        .clone()
        .unwrap_or_else(|| DEFAULT_TEXT_FILL.to_string());
    let source_runs = if is_explicitly_nonchemical_cdxml_label(label) {
        source_runs
    } else {
        source_runs_for_attached_label(node, source_runs, &text, label)
    };
    let display_mode = label_display_mode_from_meta_value(Some(&label.meta));
    let interpret_chemically = label_interprets_chemically(label);
    let layout_as_grouped_attached_label = (interpret_chemically
        && (source_runs_are_chemical(&source_runs) || is_cdxml_imported_attached_label(label)))
        || is_source_measured_attached_label(label);
    let mut decision = label_layout_decision_for_text_mode(
        &text,
        &connection_angles,
        layout_as_grouped_attached_label,
    );
    if interpret_chemically
        && layout_as_grouped_attached_label
        && label_text_matches_node_implicit_hydrogen_formula(&text, node)
    {
        if let Some(stereobond_angle) = single_incident_stereobond_angle(fragment, node_id) {
            if let Some(stereobond_decision) = crate::decide_near_trigonal_stereobond_label_layout(
                &connection_angles,
                stereobond_angle,
            ) {
                decision = stereobond_decision;
            }
        }
    }
    let has_authored_endpoint_attachment = fragment.bonds.iter().any(|bond| {
        (bond.begin == node_id
            && bond
                .meta
                .pointer("/endpointAttachments/begin/characterIndex")
                .is_some())
            || (bond.end == node_id
                && bond
                    .meta
                    .pointer("/endpointAttachments/end/characterIndex")
                    .is_some())
    });
    // With no bond to establish a left/right attachment direction, ChemDraw
    // writes chalcogen and halogen hydrides in element-first source order but
    // displays their conventional formula order (H2O, HCl, and so on). Group
    // 15 hydrides remain element-first (NH3), so this is a periodic-group rule
    // rather than a blanket reversal for isolated atoms.
    if interpret_chemically
        && connection_angles.is_empty()
        && matches!(
            node.atomic_number,
            8 | 9 | 16 | 17 | 34 | 35 | 52 | 53 | 84 | 85
        )
        && node.num_hydrogens > 0
        && label_text_matches_node_element(&text, node)
    {
        decision.flow = LabelFlow::Reverse;
        decision.anchor = crate::LabelAnchorPolicy::OriginalFirstGroup;
    }
    if let Some(override_decision) =
        label_layout_decision_for_command_display_mode(display_mode, &text)
    {
        decision = override_decision;
    } else if let Some(mut override_decision) = cdxml_imported_label_layout_override(label) {
        if matches!(override_decision.flow, LabelFlow::Reverse)
            && crate::label_text_uses_whole_label_layout(&text, connection_angles.len())
        {
            override_decision.anchor = crate::LabelAnchorPolicy::WholeLabel;
        }
        decision = override_decision;
    } else if has_authored_endpoint_attachment {
        // BeginAttach/EndAttach character indices address the authored text.
        // Reordering that text would move the explicit connection to another
        // glyph even though the numeric index still round-trips unchanged.
        decision.flow = LabelFlow::Preserve;
    } else if is_cdxml_imported_attached_label(label) && text.contains('\n') {
        // Authored CDXML line breaks are structural data. Automatic chemical
        // layout may choose an anchor, but it must not reorder those lines.
        decision.flow = LabelFlow::Preserve;
    }
    let display_runs = display_runs_from_source_runs(&source_runs, &font_family, font_size, &fill);
    let (anchor_offset, box_value) =
        current_node_label_editor_geometry(node, object_translate, &connection_angles);
    let (anchor_offset, box_value) = if is_cdxml_imported_attached_label(label) {
        (None, None)
    } else {
        (anchor_offset, box_value)
    };
    let session = TextEditSession {
        target: TextEditTarget::EndpointLabel {
            node_id: node_id.to_string(),
            x: world_anchor.x,
            y: world_anchor.y,
        },
        text: text.clone(),
        source_runs: source_runs.clone(),
        font_family: Some(font_family.clone()),
        font_size: Some(font_size),
        fill: Some(fill.clone()),
        align: Some("left".to_string()),
        line_height: label
            .line_height
            .or_else(|| {
                label
                    .meta
                    .pointer("/import/cdxml/resolvedLineHeight")
                    .and_then(Value::as_f64)
            })
            .or_else(|| Some(crate::molecule_label_line_advance(font_size))),
        box_value,
        anchor_offset,
        text_position: None,
        glyph_polygons: Vec::new(),
        preserve_lines: true,
        default_chemical: interpret_chemically,
        display_mode,
    };
    let use_face_text_advance =
        node_uses_plain_face_text_advance(node, &text, &display_runs, connection_angles.len());
    let mut next_label = make_centered_node_label_from_runs(
        &text,
        local_anchor,
        source_runs,
        display_runs,
        &font_family,
        font_size,
        &fill,
        &connection_angles,
        &session,
        false,
        !interpret_chemically,
        layout_as_grouped_attached_label,
        use_face_text_advance,
        Some(decision.clone()),
        glyph_clip_profile.unwrap_or_else(|| glyph_clip_profile_for_label(label)),
        defer_clip_polygons,
    );
    next_label.line_height = label.line_height.or(next_label.line_height);
    next_label.line_height_mode = label.line_height_mode.clone();
    next_label.line_advances =
        if label.line_height_mode == "variable" && next_label.line_runs.len() > 1 {
            crate::variable_text_line_advances(&next_label.line_runs, font_size)
        } else {
            label.line_advances.clone()
        };
    if let Some(first_advance) = next_label.line_advances.first().copied() {
        next_label.line_height = Some(round2(first_advance));
    }
    if next_label.line_height_mode == "variable" {
        // The stacked label's position is the attached element line's
        // baseline: the last line for StackAbove and the first for StackBelow.
        // Variable spacing is resolved after the initial scalar layout, so the
        // box must be reframed from that semantic anchor before glyph geometry
        // is rebuilt. Otherwise a fresh import retains the old scalar box and
        // shifts every rendered line even though their relative advances are
        // already correct.
        reframe_stacked_attached_label_for_variable_spacing(&mut next_label, font_size);
    }
    if is_cdxml_imported_centered_attached_label(label) {
        if let Some(mut bbox) = next_label.bbox() {
            let delta_x = round2(local_anchor[0] - (bbox[0] + bbox[2]) * 0.5);
            bbox[0] = round2(bbox[0] + delta_x);
            bbox[2] = round2(bbox[2] + delta_x);
            next_label.box_field = Some(bbox);
            next_label.box_value = Some(bbox);
            for polygon in &mut next_label.glyph_polygons {
                for point in polygon {
                    point[0] = round2(point[0] + delta_x);
                }
            }
            for polygon in std::sync::Arc::make_mut(&mut next_label.glyph_clip_polygons) {
                for point in polygon {
                    point[0] = round2(point[0] + delta_x);
                }
            }
            if let Some(position) = &mut next_label.position {
                position[0] = local_anchor[0];
            }
        }
        next_label.align = Some("center".to_string());
        next_label.anchor = Some("middle".to_string());
        next_label.layout = Some("attached-group-center".to_string());
    } else if is_cdxml_imported_right_aligned_attached_label(label) {
        let right = next_label.bbox().map(|bbox| bbox[2]);
        if let (Some(position), Some(right)) = (&mut next_label.position, right) {
            position[0] = right;
        }
        next_label.align = Some("right".to_string());
        next_label.anchor = Some("end".to_string());
    }
    if let (Some(offset), Some(position)) = (
        imported_authored_text_offset(node, label),
        next_label.position,
    ) {
        let authored_position = [
            round2(node.position[0] + offset[0]),
            round2(node.position[1] + offset[1]),
        ];
        crate::translate_node_label_geometry(
            &mut next_label,
            round2(authored_position[0] - position[0]),
            round2(authored_position[1] - position[1]),
        );
    }
    if let Some(import_meta) = label.meta.get("import").cloned() {
        set_meta_object_field(&mut next_label.meta, "import", Some(import_meta));
    }
    if let Some(default_chemical) = label.meta.get("defaultChemical").cloned() {
        set_meta_object_field(
            &mut next_label.meta,
            "defaultChemical",
            Some(default_chemical),
        );
    }
    set_label_command_display_mode_meta(&mut next_label, session.display_mode);
    if let Some(measured_geometry) = label.meta.get("measuredGeometry").cloned() {
        set_meta_object_field(
            &mut next_label.meta,
            "measuredGeometry",
            Some(measured_geometry),
        );
    }
    if let Some(authoritative) = label.meta.get("measuredTextPositionAuthoritative").cloned() {
        set_meta_object_field(
            &mut next_label.meta,
            "measuredTextPositionAuthoritative",
            Some(authoritative),
        );
    }
    let recognition_meta = label
        .meta
        .get("labelRecognition")
        .cloned()
        .or_else(|| label_recognition_meta_from_node(node));
    set_label_recognition_meta(&mut next_label, recognition_meta);
    set_label_implicit_hydrogen_label_meta(
        &mut next_label,
        implicit_hydrogen_label_meta(label).cloned(),
    );
    for key in ["queryListLabel", "carbonDisplayLabel", "carbonValenceLabel"] {
        if let Some(meta) = label.meta.get(key).cloned() {
            set_meta_object_field(&mut next_label.meta, key, Some(meta));
        }
    }
    // `make_centered_node_label_from_runs` lays out an edited label from the
    // session's scalar spacing. A geometry-only refresh must instead retain
    // imported variable per-line advances, so rebuild after the final anchor
    // and alignment adjustments rather than leaving stale uniform polygons.
    if !next_label.line_advances.is_empty() {
        let start = next_label.position.unwrap_or(node.position);
        let geometry = build_label_glyph_geometry_with_profile(
            if next_label.line_runs.is_empty() {
                &next_label.runs
            } else {
                &[]
            },
            &next_label.line_runs,
            start,
            next_label.bbox(),
            font_size,
            next_label
                .line_height
                .unwrap_or_else(|| crate::molecule_label_line_advance(font_size)),
            &next_label.line_advances,
            node.position,
            glyph_clip_profile.unwrap_or_else(|| glyph_clip_profile_for_label(label)),
        );
        next_label.glyph_polygons = geometry.glyph_polygons;
        next_label.glyph_clip_polygons = geometry.clip_polygons.into();
        next_label.glyph_clip_polygon_owners = geometry.clip_polygon_owners;
        next_label.glyph_axis_contact_count = geometry.axis_contact_count;
    }
    Some(next_label)
}

fn tracks_carbon_valence(node: &crate::Node) -> bool {
    node.atomic_number == 6
        && !node.atom_properties.abnormal_valence
        && crate::node_effective_num_hydrogens_override(node).is_none()
        && node.label.as_ref().is_some_and(|label| {
            label.meta.pointer("/carbonValenceLabel/tracksValence") == Some(&Value::Bool(true))
                && label.meta.pointer("/carbonValenceLabel/userEdited") == Some(&Value::Bool(false))
        })
}

fn refresh_generated_carbon_formula(node: &mut crate::Node, count: u8) {
    // CDX stores even an inferred count. Once the bond order changes, keep
    // the chemical run, isotope prefix and serialized count in agreement.
    if let Some(value) = node.meta.pointer_mut("/import/cdxml/explicitNumHydrogens") {
        if value.is_number() {
            *value = Value::from(count);
        }
    }
    let Some(label) = node.label.as_mut() else { return };
    let Some(runs) = label.meta.get_mut("sourceRuns").and_then(Value::as_array_mut) else {
        return;
    };
    let old = implicit_hydrogen_label_text_for_count("C", node.num_hydrogens);
    let new = implicit_hydrogen_label_text_for_count("C", count);
    for run in runs.iter_mut() {
        if run["script"] == "chemical" {
            if let Some(suffix) = run["text"].as_str().and_then(|s| s.strip_prefix(&old)) {
                run["text"] = Value::String(format!("{new}{suffix}"));
            }
        }
    }
    label.source_text = Some(runs.iter().filter_map(|r| r["text"].as_str()).collect());
}

pub(crate) fn refresh_implicit_hydrogens(fragment: &mut crate::MoleculeFragment) {
    let next_counts: Vec<(String, u8)> = fragment
        .nodes
        .iter()
        .map(|node| {
            let tracks_generated_formula = node.label.as_ref().is_some_and(|label| {
                implicit_hydrogen_label_meta(label)
                    .is_some_and(|meta| !implicit_hydrogen_label_user_edited(meta))
                    || ["carbonDisplayLabel", "carbonValenceLabel"]
                        .iter()
                        .any(|key| label.meta.pointer(&format!("/{key}/source")).is_some())
            });
            let num_hydrogens = if tracks_carbon_valence(node) {
                carbon_valence_hydrogen_count_for_node(fragment, &node.id)
            } else if tracks_generated_formula {
                formula_hydrogen_count_for_node(fragment, node.id.as_str())
            } else {
                implicit_hydrogen_count(fragment, node.id.as_str())
            };
            (node.id.clone(), num_hydrogens)
        })
        .collect();
    for (node_id, num_hydrogens) in next_counts {
        if let Some(node) = fragment.nodes.iter_mut().find(|node| node.id == node_id) {
            if node.num_hydrogens != num_hydrogens && tracks_carbon_valence(node) {
                refresh_generated_carbon_formula(node, num_hydrogens);
            }
            node.num_hydrogens = num_hydrogens;
        }
    }
}

pub(super) fn implicit_hydrogen_count(fragment: &crate::MoleculeFragment, node_id: &str) -> u8 {
    let Some(node) = fragment.nodes.iter().find(|node| node.id == node_id) else {
        return 0;
    };
    if let Some(num_hydrogens) = crate::node_user_num_hydrogens_override(node) {
        return num_hydrogens;
    }
    if let Some(num_hydrogens) = cdxml_explicit_num_hydrogens(node) {
        return num_hydrogens;
    }
    if let Some(num_hydrogens) = smiles_semantic_num_hydrogens(node) {
        return num_hydrogens;
    }
    if node.atom_properties.abnormal_valence {
        return 0;
    }
    if node.is_placeholder || node.atomic_number == 1 {
        return 0;
    }
    if node.atomic_number == 6 {
        // Skeletal carbons normally omit H from their display state. Once
        // bracket notation is required, zero would encode a bare carbon.
        return if node.label.is_none()
            && (node.atom_properties.isotope_mass.is_some()
                || node.atom_properties.radical != crate::AtomRadical::None
                || node.charge != 0)
        {
            carbon_valence_hydrogen_count_for_node(fragment, node_id)
        } else {
            0
        };
    }
    let connection_count = implicit_hydrogen_valence_usage(fragment, node);
    let radical_count = crate::node_radical_count(node);
    let charge = node.charge;
    let abs_charge = charge.abs();
    let Some(valence) = typical_valence_for_implicit_hydrogen(
        node.atomic_number,
        charge,
        connection_count,
        radical_count,
        abs_charge,
    ) else {
        return 0;
    };
    let charge_hydrogen_penalty = implicit_hydrogen_charge_penalty(node.atomic_number, charge);
    (valence - radical_count - connection_count - charge_hydrogen_penalty).clamp(0, 9) as u8
}

fn smiles_semantic_num_hydrogens(node: &crate::Node) -> Option<u8> {
    let smiles = node.meta.pointer("/chemistry/smiles")?;
    if smiles.get("noImplicit").and_then(Value::as_bool) != Some(true) {
        // Ordinary SMILES atoms keep participating in the live engine valence
        // calculation after the user edits their bonds. The imported count is
        // provenance, not a frozen override.
        return None;
    }
    let source_matches = smiles
        .get("sourceAtomicNumber")
        .and_then(Value::as_u64)
        .is_none_or(|value| value == u64::from(node.atomic_number))
        && smiles
            .get("sourceSymbol")
            .and_then(Value::as_str)
            .is_none_or(|value| value == node.element)
        && smiles
            .get("sourceCharge")
            .and_then(Value::as_i64)
            .is_none_or(|value| value == i64::from(node.charge));
    if !source_matches {
        return None;
    }
    let explicit = smiles
        .get("explicitHydrogens")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u64::from(u8::MAX)) as u8;
    Some(explicit)
}

fn cdxml_explicit_num_hydrogens(node: &crate::Node) -> Option<u8> {
    node.meta
        .pointer("/import/cdxml/explicitNumHydrogens")
        .and_then(Value::as_u64)
        .map(|value| value.min(u64::from(u8::MAX)) as u8)
}

fn implicit_hydrogen_valence_usage(fragment: &crate::MoleculeFragment, node: &crate::Node) -> i32 {
    implicit_hydrogen_connection_order(fragment, node)
        + i32::from(node.atom_properties.free_sites.unwrap_or(0))
}

fn implicit_hydrogen_connection_order(
    fragment: &crate::MoleculeFragment,
    node: &crate::Node,
) -> i32 {
    fragment
        .bonds
        .iter()
        .filter_map(|bond| {
            let node_is_begin = bond.begin == node.id;
            let other_id = if node_is_begin {
                bond.end.as_str()
            } else if bond.end == node.id {
                bond.begin.as_str()
            } else {
                return None;
            };
            let other = fragment
                .nodes
                .iter()
                .find(|candidate| candidate.id == other_id)?;
            if node_is_begin
                && bond
                    .meta
                    .pointer("/import/cdxml/order")
                    .and_then(Value::as_str)
                    .is_some_and(|order| order.eq_ignore_ascii_case("dative"))
            {
                // A dative donor supplies the electron pair; the coordinate
                // bond does not consume another ordinary donor valence.
                return Some(0);
            }
            if should_ignore_metal_coordination_for_implicit_hydrogen(
                node.atomic_number,
                other.atomic_number,
            ) {
                return Some(0);
            }
            Some(i32::from(bond.order.max(1)))
        })
        .sum()
}

fn should_ignore_metal_coordination_for_implicit_hydrogen(
    atomic_number: u8,
    other_atomic_number: u8,
) -> bool {
    !is_metal_atomic_number(atomic_number) && is_metal_atomic_number(other_atomic_number)
}

fn is_metal_atomic_number(atomic_number: u8) -> bool {
    matches!(
        atomic_number,
        3 | 4
            | 11
            | 12
            | 13
            | 19
            | 20
            | 21..=30
            | 31
            | 37
            | 38
            | 39..=48
            | 49
            | 50
            | 55
            | 56
            | 57..=80
            | 81
            | 82
            | 87
            | 88
            | 89..=112
            | 113
            | 114
            | 115
            | 116
    )
}

pub(crate) fn formula_hydrogen_count_for_node(
    fragment: &crate::MoleculeFragment,
    node_id: &str,
) -> u8 {
    let Some(node) = fragment.nodes.iter().find(|node| node.id == node_id) else {
        return 0;
    };
    if node.is_placeholder || node.atomic_number == 1 {
        return 0;
    }
    if let Some(value) = crate::node_effective_num_hydrogens_override(node) {
        return value;
    }
    if let Some(value) = cdxml_explicit_num_hydrogens(node) {
        return value;
    }
    if let Some(value) = smiles_semantic_num_hydrogens(node) {
        return value;
    }
    if node.atomic_number != 6 {
        return implicit_hydrogen_count(fragment, node_id);
    }
    carbon_valence_hydrogen_count_for_node(fragment, node_id)
}

pub(crate) fn carbon_valence_hydrogen_count_for_node(
    fragment: &crate::MoleculeFragment,
    node_id: &str,
) -> u8 {
    let Some(node) = fragment
        .nodes
        .iter()
        .find(|candidate| candidate.id == node_id && candidate.atomic_number == 6)
    else {
        return 0;
    };
    let connection_order_twice: i32 = fragment
        .bonds
        .iter()
        .filter_map(|bond| {
            let node_is_begin = bond.begin == node_id;
            let other_id = if node_is_begin {
                bond.end.as_str()
            } else if bond.end == node_id {
                bond.begin.as_str()
            } else {
                return None;
            };
            let other = fragment
                .nodes
                .iter()
                .find(|candidate| candidate.id == other_id)?;
            if node_is_begin
                && bond
                    .meta
                    .pointer("/import/cdxml/order")
                    .and_then(Value::as_str)
                    .is_some_and(|order| order.eq_ignore_ascii_case("dative"))
            {
                return Some(0);
            }
            if should_ignore_metal_coordination_for_implicit_hydrogen(
                node.atomic_number,
                other.atomic_number,
            ) {
                return Some(0);
            }
            let aromatic = bond
                .meta
                .pointer("/chemistry/smiles/kind")
                .and_then(Value::as_str)
                == Some("aromatic")
                || bond
                    .meta
                    .pointer("/import/cdxml/aromatic")
                    .and_then(Value::as_bool)
                    == Some(true);
            if aromatic {
                Some(3)
            } else {
                Some(2 * i32::from(bond.order.max(1)))
            }
        })
        .sum();
    let radical_valence_twice = 2 * crate::node_radical_count(node);
    let free_site_valence_twice = 2 * i32::from(node.atom_properties.free_sites.unwrap_or(0));
    ((8 - connection_order_twice
        - radical_valence_twice
        - free_site_valence_twice
        - 2 * node.charge.abs())
    .clamp(0, 8)
        / 2) as u8
}

pub(super) fn typical_valence_for_implicit_hydrogen(
    atomic_number: u8,
    charge: i32,
    connection_count: i32,
    radical_count: i32,
    abs_charge: i32,
) -> Option<i32> {
    if let Some(target_valence) = third_period_main_group_target_valence(
        atomic_number,
        connection_count + radical_count + abs_charge,
    ) {
        return Some(target_valence);
    }

    match atomic_number {
        5 => Some(if charge == -1 { 4 } else { 3 }),
        7 => {
            if charge == 1 {
                Some(4)
            } else {
                Some(3)
            }
        }
        8 => Some(if charge >= 1 { 3 } else { 2 }),
        9 => Some(1),
        _ => None,
    }
}

fn implicit_hydrogen_label_text(
    node: &crate::Node,
    label: &crate::NodeLabel,
    current_text: &str,
) -> String {
    if node.is_placeholder || node.atomic_number == 1 {
        return current_text.to_string();
    }
    let charge_suffix = node_charge_label_suffix(node.charge);
    let preserve_charge =
        !charge_suffix.is_empty() && current_text.trim().ends_with(&charge_suffix);
    let is_automatic_charged_element = preserve_charge
        && current_text.trim().strip_suffix(&charge_suffix) == Some(node.element.as_str())
        && shows_implicit_hydrogens_on_charged_element(label);
    if preserve_charge
        && current_text.trim().strip_suffix(&charge_suffix) == Some(node.element.as_str())
        && !is_automatic_charged_element
    {
        return current_text.to_string();
    }
    if !is_automatic_charged_element && !label_text_matches_node_element(current_text, node) {
        return current_text.to_string();
    }
    let mut text = implicit_hydrogen_label_text_for_count(&node.element, node.num_hydrogens);
    if preserve_charge {
        text.push_str(&charge_suffix);
    }
    text
}

fn shows_implicit_hydrogens_on_charged_element(label: &crate::NodeLabel) -> bool {
    implicit_hydrogen_label_meta(label)
        .and_then(|meta| meta.get("showOnChargedElement"))
        .and_then(Value::as_bool)
        == Some(true)
}

fn node_charge_label_suffix(charge: i32) -> String {
    match charge {
        0 => String::new(),
        1 => "+".to_string(),
        -1 => "-".to_string(),
        value if value > 1 => format!("{value}+"),
        value => format!("{}-", value.unsigned_abs()),
    }
}

pub(crate) fn implicit_hydrogen_label_text_for_count(element: &str, num_hydrogens: u8) -> String {
    if num_hydrogens == 0 {
        return element.to_string();
    }
    if num_hydrogens == 1 {
        format!("{element}H")
    } else {
        format!("{element}H{num_hydrogens}")
    }
}

pub(super) fn label_text_matches_node_element(text: &str, node: &crate::Node) -> bool {
    let trimmed = text.trim();
    if trimmed == node.element {
        return true;
    }
    let without_charge = node_charge_label_suffix(node.charge);
    let formula = (!without_charge.is_empty())
        .then(|| trimmed.strip_suffix(&without_charge))
        .flatten()
        .unwrap_or(trimmed);
    // A bare ion such as O- has no H suffix. Only strip the exact
    // charge of this atom and still validate the formula against its bonds.
    if formula == node.element {
        return true;
    }
    formula
        .strip_prefix(&node.element)
        .and_then(|rest| rest.strip_prefix('H'))
        .is_some_and(|count| count.chars().all(|character| character.is_ascii_digit()))
}

fn element_label_without_matching_isotope<'a>(text: &'a str, node: &crate::Node) -> &'a str {
    let body = text.trim_start_matches(|character: char| character.is_ascii_digit());
    let mass = text[..text.len() - body.len()].parse::<i16>().ok();
    if mass.is_some()
        && mass == node.atom_properties.isotope_mass
        && body.starts_with(&node.element)
    {
        body
    } else {
        text
    }
}

pub(super) fn source_runs_for_attached_label(
    node: &crate::Node,
    source_runs: Vec<LabelRun>,
    text: &str,
    label: &crate::NodeLabel,
) -> Vec<LabelRun> {
    // Imported CDXML runs are authored presentation data. InterpretChemically
    // controls chemical semantics; it does not grant permission to replace a
    // regular/subscript/superscript face with formula styling during a later
    // geometry refresh.
    // A restored automatic formula has live hydrogen counts. Its old
    // CDXML runs can only be reused while their text still matches.
    let changed_automatic_formula = implicit_hydrogen_label_meta(label).is_some_and(|meta| {
        implicit_hydrogen_label_source(meta) == Some("shortcut")
            && !implicit_hydrogen_label_user_edited(meta)
            && source_runs.iter().map(|run| run.text.as_str()).collect::<String>() != text
    });
    if label.meta.pointer("/import/cdxml/boundingBox").is_some() && !changed_automatic_formula {
        return source_runs;
    }
    if node.is_placeholder || !label_text_matches_node_element(text, node) {
        return source_runs;
    }
    let template = source_runs
        .first()
        .cloned()
        .or_else(|| label.runs.first().cloned())
        .unwrap_or(LabelRun {
            text: String::new(),
            font_family: label.font_family.clone(),
            font_size: label.font_size,
            fill: label.fill.clone(),
            font_weight: Some(400),
            font_style: Some("normal".to_string()),
            underline: Some(false),
            outline: Some(false),
            shadow: Some(false),
            script: Some("chemical".to_string()),
        });
    let mut formula_run = LabelRun {
        text: text.to_string(),
        font_family: template.font_family.or_else(|| label.font_family.clone()),
        font_size: template.font_size.or(label.font_size),
        fill: template.fill.or_else(|| label.fill.clone()),
        font_weight: template.font_weight.or(Some(400)),
        font_style: template.font_style.or_else(|| Some("normal".to_string())),
        underline: template.underline.or(Some(false)),
        outline: template.outline.or(Some(false)),
        shadow: template.shadow.or(Some(false)),
        script: Some("chemical".to_string()),
    };
    if shows_implicit_hydrogens_on_charged_element(label)
        && node.charge != 0
        && node.num_hydrogens > 0
    {
        let charge = node_charge_label_suffix(node.charge);
        if let Some(formula) = text.strip_suffix(&charge) {
            // The atom model supplies the charge, so the formula's hydrogen
            // count must keep its own script even next to the charge sign.
            formula_run.text = formula.to_string();
            let charge_run = LabelRun {
                text: charge,
                script: Some("superscript".to_string()),
                ..formula_run.clone()
            };
            return vec![formula_run, charge_run];
        }
    }
    vec![formula_run]
}

pub(super) fn source_runs_from_node_label(label: &crate::NodeLabel) -> Vec<LabelRun> {
    label
        .meta
        .get("sourceRuns")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<LabelRun>>(value).ok())
        .or_else(|| (!label.runs.is_empty()).then(|| label.runs.clone()))
        .unwrap_or_else(|| {
            let text = label
                .source_text
                .clone()
                .unwrap_or_else(|| label.text.clone());
            if text.is_empty() {
                Vec::new()
            } else {
                vec![LabelRun {
                    text,
                    font_family: label.font_family.clone(),
                    font_size: label.font_size,
                    fill: label.fill.clone(),
                    font_weight: Some(400),
                    font_style: Some("normal".to_string()),
                    underline: Some(false),
                    outline: Some(false),
                    shadow: Some(false),
                    script: Some("normal".to_string()),
                }]
            }
        })
}

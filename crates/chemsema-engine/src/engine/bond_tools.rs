use super::*;

fn refresh_attached_label_geometry_for_bond_endpoints(
    fragment: &mut crate::MoleculeFragment,
    object_translate: [f64; 2],
    stroke_width: f64,
    begin_id: &str,
    end_id: &str,
) {
    refresh_attached_node_label_geometry_for_node(
        fragment,
        object_translate,
        begin_id,
        stroke_width,
    );
    if end_id != begin_id {
        refresh_attached_node_label_geometry_for_node(
            fragment,
            object_translate,
            end_id,
            stroke_width,
        );
    }
}

impl Engine {
    pub fn text_format_icon_svg(kind: &str) -> String {
        let runs = match kind {
            "tool" => vec![text_icon_run("A", 18.0, Some(400), None, false, "normal")],
            "bold" => vec![text_icon_run("B", 16.0, Some(700), None, false, "normal")],
            "italic" => vec![text_icon_run(
                "I",
                16.0,
                Some(400),
                Some("italic"),
                false,
                "normal",
            )],
            "underline" => vec![text_icon_run("U", 16.0, Some(400), None, true, "normal")],
            "outline" => {
                let mut run = text_icon_run("O", 16.0, Some(400), None, false, "normal");
                run.outline = Some(true);
                vec![run]
            }
            "shadow" => {
                let mut run = text_icon_run("S", 16.0, Some(400), None, false, "normal");
                run.shadow = Some(true);
                vec![run]
            }
            "chemical" => vec![
                text_icon_run("CH", 14.0, Some(400), None, false, "normal"),
                text_icon_run("2", 14.0, Some(400), None, false, "subscript"),
            ],
            "subscript" => vec![
                text_icon_run("X", 16.0, Some(400), None, false, "normal"),
                text_icon_run("2", 16.0, Some(400), None, false, "subscript"),
            ],
            "superscript" => vec![
                text_icon_run("X", 16.0, Some(400), None, false, "normal"),
                text_icon_run("2", 16.0, Some(400), None, false, "superscript"),
            ],
            _ => return String::new(),
        };
        let default_font_size = runs
            .first()
            .and_then(|run| run.font_size)
            .unwrap_or(crate::DEFAULT_TEXT_FONT_SIZE_PT);
        let y = if kind == "superscript" { 16.8 } else { 17.0 };
        let primitive = crate::RenderPrimitive::Text {
            role: crate::RenderRole::DocumentText,
            object_id: Some("__text_format_icon".to_string()),
            node_id: None,
            bond_id: None,
            x: 12.0,
            y,
            baseline_offset: Some(default_font_size * 0.82),
            dominant_baseline: None,
            text: String::new(),
            font_size: default_font_size,
            font_family: Some("Times New Roman".to_string()),
            fill: Some("#000000".to_string()),
            text_anchor: Some("middle".to_string()),
            line_height: None,
            preserve_lines: false,
            box_width: None,
            runs,
            rotate: 0.0,
            rotate_center: None,
        };
        let class_name = if kind == "tool" {
            "chemsema-icon cc-tool-icon cc-text-tool-icon"
        } else if matches!(kind, "chemical" | "subscript" | "superscript") {
            "chemsema-icon cc-text-format-icon cc-script-icon"
        } else {
            "chemsema-icon cc-text-format-icon"
        };
        crate::primitives_to_svg_viewbox(&[primitive], [0.0, 0.0, 24.0, 24.0], Some(class_name))
            .replace("#000000", "currentColor")
    }

    pub fn bond_tool_icon_svg(variant: BondVariant, stroke_width: f64, bold_width: f64) -> String {
        let mut engine = Engine::new();
        engine.set_document_style_preset(ACS_DOCUMENT_1996_PRESET);
        let icon_stroke_width = stroke_width.max(0.1);
        let geometry_stroke_width = crate::DEFAULT_BOND_STROKE.max(0.1);
        engine.options.bond_stroke_width = if variant == BondVariant::Wavy {
            geometry_stroke_width
        } else {
            icon_stroke_width
        };
        engine.options.graphic_stroke_width = icon_stroke_width;
        engine.options.bold_bond_width = bold_width.max(engine.options.bond_stroke_width);
        let mut tool = engine.state.tool.clone();
        tool.active_tool = Tool::Bond;
        tool.bond_variant = variant;
        engine.set_tool_state(tool);

        let bond_length = engine.options.bond_length_world_pt().value();
        let angle = std::f64::consts::PI - std::f64::consts::FRAC_PI_6;
        let half_axis = Point::new(
            angle.cos() * bond_length * 0.5,
            angle.sin() * bond_length * 0.5,
        );
        let center = Point::new(12.0, 12.0);
        let anchor = BondAnchor {
            node_id: None,
            object_id: None,
            point: Point::new(center.x - half_axis.x, center.y - half_axis.y),
            label_anchor: None,
        };
        let end = BondAnchor {
            node_id: None,
            object_id: None,
            point: Point::new(center.x + half_axis.x, center.y + half_axis.y),
            label_anchor: None,
        };
        let order = match variant {
            BondVariant::Double | BondVariant::DashedDouble | BondVariant::CrossedDouble => 2,
            BondVariant::Triple => 3,
            _ => 1,
        };
        let Some(document) = engine.document_with_preview_bond(&anchor, &end, order) else {
            return String::new();
        };
        let mut primitives = crate::render_document(&document);
        if variant == BondVariant::Wavy {
            for primitive in &mut primitives {
                if let crate::RenderPrimitive::Path {
                    bond_id: Some(bond_id),
                    stroke_width,
                    ..
                } = primitive
                {
                    if bond_id == "__preview_bond" {
                        *stroke_width = icon_stroke_width;
                    }
                }
            }
        }
        crate::primitives_to_svg_viewbox(
            &primitives,
            [0.0, 0.0, 24.0, 24.0],
            Some("chemsema-icon cc-bond-icon"),
        )
        .replace("#000000", "currentColor")
    }

    pub(super) fn document_with_preview_bond(
        &self,
        anchor: &BondAnchor,
        end: &BondAnchor,
        order: u8,
    ) -> Option<ChemSemaDocument> {
        let mut document = self.state.document.clone();
        if let (Some(begin_id), Some(end_id)) = (&anchor.node_id, &end.node_id) {
            if begin_id == end_id || self.bond_exists_in_document(&document, begin_id, end_id) {
                return None;
            }
        }
        document.ensure_molecule_for_insert();
        let preview_object_id = self
            .editable_fragment_for_anchor(anchor)
            .map(|entry| entry.object.id.clone());
        let mut entry = if let Some(object_id) = preview_object_id.as_deref() {
            if document.find_scene_object(object_id).is_some() {
                document.editable_fragment_mut_for_object(object_id)?
            } else {
                document.insertion_fragment_mut()?
            }
        } else {
            document.insertion_fragment_mut()?
        };
        let begin_id = match &anchor.node_id {
            Some(node_id) => node_id.clone(),
            None => {
                let local = entry.local_point(anchor.point);
                let node_id = "__preview_node_begin".to_string();
                entry
                    .fragment
                    .nodes
                    .push(crate::Node::carbon(node_id.clone(), local));
                node_id
            }
        };
        let end_id = match &end.node_id {
            Some(node_id) => node_id.clone(),
            None => {
                let local = entry.local_point(end.point);
                let node_id = "__preview_node_end".to_string();
                entry
                    .fragment
                    .nodes
                    .push(crate::Node::carbon(node_id.clone(), local));
                node_id
            }
        };
        if begin_id == end_id || self.bond_exists_in_fragment(entry.fragment, &begin_id, &end_id) {
            return None;
        }
        entry.fragment.bonds.push(Bond {
            id: "__preview_bond".to_string(),
            begin: begin_id.clone(),
            end: end_id.clone(),
            order: order.max(1),
            highlight_color: None,
            properties: Default::default(),
            double: self.pending_double_state_for_new_bond(&begin_id, &end_id, order.max(1)),
            stereo: self.pending_bond_stereo(),
            stroke_width: self.options.bond_stroke_world_pt().value(),
            stroke: None,
            bold_width: Some(self.options.bold_bond_width_world_pt().value()),
            wedge_width: Some(self.options.wedge_width_world_pt().value()),
            label_clip_margin: None,
            hash_spacing: Some(self.options.hash_spacing_world_pt().value()),
            bond_spacing: Some(self.options.bond_spacing_percent()),
            bond_spacing_absolute: None,
            margin_width: Some(self.options.margin_width_world_pt().value()),
            line_styles: self.pending_line_styles(),
            line_weights: self.pending_line_weights(),
            meta: serde_json::Value::Null,
        });
        update_terminal_double_bond_placement_after_new_attachment(
            entry.fragment,
            &begin_id,
            "__preview_bond",
        );
        update_terminal_double_bond_placement_after_new_attachment(
            entry.fragment,
            &end_id,
            "__preview_bond",
        );
        refresh_attached_label_geometry_for_bond_endpoints(
            entry.fragment,
            entry.object.transform.translate,
            self.options.bond_stroke_world_pt().value(),
            &begin_id,
            &end_id,
        );
        entry.update_bounds();
        Some(document)
    }

    pub(super) fn preview_bond_overlay_document(&self) -> Option<ChemSemaDocument> {
        let drag = self.drag.as_ref()?;
        if !drag.has_dragged {
            return None;
        }
        let end_anchor = if let Some(target) = drag.target.clone() {
            target
        } else {
            BondAnchor {
                node_id: None,
                object_id: drag.anchor.object_id.clone(),
                point: drag.preview_end?,
                label_anchor: None,
            }
        };
        self.document_with_preview_bond_overlay(
            &drag.anchor,
            &end_anchor,
            self.pending_bond_order(),
        )
    }

    fn document_with_preview_bond_overlay(
        &self,
        anchor: &BondAnchor,
        end: &BondAnchor,
        order: u8,
    ) -> Option<ChemSemaDocument> {
        let blank;
        let source = match self.editable_fragment_for_anchor(anchor) {
            Some(entry) => entry,
            None if anchor.node_id.is_none() && end.node_id.is_none() => {
                blank = ChemSemaDocument::blank();
                blank.editable_fragment()?
            }
            None => return None,
        };
        if let (Some(begin_id), Some(end_id)) = (&anchor.node_id, &end.node_id) {
            if begin_id == end_id || self.bond_exists_in_fragment(source.fragment, begin_id, end_id)
            {
                return None;
            }
        }

        let mut document = self.preview_document_shell();
        let resource_id = "__preview_molecule_resource".to_string();
        let mut object = source.object.clone();
        object.children.clear();
        object.payload.resource_ref = Some(resource_id.clone());
        object.payload.bbox = Some(source.fragment.bbox);
        document.objects.push(object);
        document.resources.insert(
            resource_id,
            crate::Resource {
                resource_type: "molecule_fragment2d".to_string(),
                encoding: "chemsema.molecule.fragment2d".to_string(),
                data: crate::ResourceData::fragment(crate::MoleculeFragment::blank()),
                meta: serde_json::Value::Null,
            },
        );

        let mut copied_node_ids = std::collections::BTreeSet::new();
        for node_id in [&anchor.node_id, &end.node_id].into_iter().flatten() {
            copied_node_ids.insert(node_id.clone());
            for bond in &source.fragment.bonds {
                if bond.begin == *node_id || bond.end == *node_id {
                    copied_node_ids.insert(bond.begin.clone());
                    copied_node_ids.insert(bond.end.clone());
                }
            }
        }

        let object_translate = source.object.transform.translate;
        let stroke_width = self.options.bond_stroke_world_pt().value();
        let mut entry = document.editable_fragment_mut()?;
        entry.fragment.nodes.extend(
            source
                .fragment
                .nodes
                .iter()
                .filter(|node| copied_node_ids.contains(&node.id))
                .cloned(),
        );
        entry.fragment.bonds.extend(
            source
                .fragment
                .bonds
                .iter()
                .filter(|bond| {
                    copied_node_ids.contains(&bond.begin) && copied_node_ids.contains(&bond.end)
                })
                .cloned(),
        );

        let begin_id = match &anchor.node_id {
            Some(node_id) => node_id.clone(),
            None => {
                let node_id = "__preview_node_begin".to_string();
                entry.fragment.nodes.push(crate::Node::carbon(
                    node_id.clone(),
                    entry.local_point(anchor.point),
                ));
                node_id
            }
        };
        let end_id = match &end.node_id {
            Some(node_id) => node_id.clone(),
            None => {
                let node_id = "__preview_node_end".to_string();
                entry.fragment.nodes.push(crate::Node::carbon(
                    node_id.clone(),
                    entry.local_point(end.point),
                ));
                node_id
            }
        };
        if begin_id == end_id || self.bond_exists_in_fragment(source.fragment, &begin_id, &end_id) {
            return None;
        }

        entry.fragment.bonds.push(Bond {
            id: "__preview_bond".to_string(),
            begin: begin_id.clone(),
            end: end_id.clone(),
            order: order.max(1),
            highlight_color: None,
            properties: Default::default(),
            double: self.pending_double_state_for_new_bond_in_anchor_fragment(
                anchor,
                &begin_id,
                &end_id,
                order.max(1),
            ),
            stereo: self.pending_bond_stereo(),
            stroke_width,
            stroke: None,
            bold_width: Some(self.options.bold_bond_width_world_pt().value()),
            wedge_width: Some(self.options.wedge_width_world_pt().value()),
            label_clip_margin: None,
            hash_spacing: Some(self.options.hash_spacing_world_pt().value()),
            bond_spacing: Some(self.options.bond_spacing_percent()),
            bond_spacing_absolute: None,
            margin_width: Some(self.options.margin_width_world_pt().value()),
            line_styles: self.pending_line_styles(),
            line_weights: self.pending_line_weights(),
            meta: serde_json::Value::Null,
        });
        update_terminal_double_bond_placement_after_new_attachment(
            entry.fragment,
            &begin_id,
            "__preview_bond",
        );
        update_terminal_double_bond_placement_after_new_attachment(
            entry.fragment,
            &end_id,
            "__preview_bond",
        );
        refresh_attached_label_geometry_for_bond_endpoints(
            entry.fragment,
            object_translate,
            stroke_width,
            &begin_id,
            &end_id,
        );
        entry.update_bounds();
        Some(document)
    }

    pub fn cycle_bond_center_style(&mut self, bond_id: &str) -> bool {
        self.with_command(
            EditorCommand::CycleBondStyle {
                bond_id: bond_id.to_string(),
                variant: self.state.tool.bond_variant,
            },
            |engine| engine.cycle_bond_center_style_untracked(bond_id),
        )
    }

    pub(super) fn cycle_bond_center_style_untracked(&mut self, bond_id: &str) -> bool {
        let Some((object_id, current_order, was_double_before)) = self
            .state
            .document
            .insertion_fragments()
            .find_map(|entry| {
                let bond = entry.fragment.bonds.iter().find(|bond| bond.id == bond_id)?;
                Some((
                    entry.object.id.clone(),
                    bond.order,
                    bond.order == 2 && bond.double.is_some(),
                ))
            })
        else {
            return false;
        };
        let default_side = self
            .preferred_double_bond_side(bond_id)
            .unwrap_or(DoubleBondPlacement::Right);
        let default_placement =
            if current_order == 1 && self.should_default_center_double_bond(bond_id) {
                DoubleBondPlacement::Center
            } else {
                default_side
            };
        let should_freeze_after_change = was_double_before;
        self.push_undo_snapshot();
        let Some(mut entry) = self.state.document.editable_fragment_mut_for_object(&object_id) else {
            self.undo_stack.pop();
            return false;
        };
        let Some(bond) = entry
            .fragment
            .bonds
            .iter_mut()
            .find(|bond| bond.id == bond_id)
        else {
            self.undo_stack.pop();
            return false;
        };
        let was_unknown = bond.has_unknown_alkene_stereo();
        let crossed = self.state.tool.bond_variant == BondVariant::CrossedDouble;
        let changed = match self.state.tool.bond_variant {
            BondVariant::CrossedDouble if was_unknown => false,
            BondVariant::CrossedDouble => {
                let placement = bond.double.as_ref().map_or(default_placement, |d| d.placement);
                super::bond_styles::replace_with_plain_double_bond_style(bond, placement);
                bond.line_styles.main = crate::BondLinePattern::Wavy;
                true
            }
            BondVariant::Double if was_unknown => {
                let placement = bond.double.as_ref().map_or(default_placement, |d| d.placement);
                super::bond_styles::replace_with_plain_double_bond_style(bond, placement)
            }
            BondVariant::Single => apply_single_tool_center_style(bond, default_placement),
            BondVariant::Double => apply_double_tool_center_style(bond, default_placement),
            BondVariant::Triple => replace_with_plain_triple_bond_style(bond),
            BondVariant::Dashed => cycle_dashed_bond_center_style(bond, default_placement),
            BondVariant::DashedDouble => {
                cycle_dashed_double_bond_tool_center_style(bond, default_placement)
            }
            BondVariant::Bold => cycle_bold_bond_center_style(bond, default_placement),
            BondVariant::BoldDashed => replace_with_bold_dashed_bond_style(bond),
            BondVariant::Wavy => replace_with_plain_wavy_bond_style(bond),
            BondVariant::Wedge | BondVariant::HashedWedge | BondVariant::HollowWedge => {
                replace_with_stereo_bond_style(bond, self.state.tool.bond_variant)
            }
        };
        if !changed {
            self.undo_stack.pop();
            return false;
        }
        if let Some(import) = bond
            .meta
            .pointer_mut("/import/cdxml")
            .and_then(serde_json::Value::as_object_mut)
        {
            // The editor has replaced the imported line or wedge style.
            import.remove("display");
            import.remove("display2");
            import.insert("styleEdited".into(), serde_json::json!(true));
        }
        if crossed || was_unknown {
            bond.properties.absolute_stereo = crate::BondAbsoluteStereo::Unspecified;
            if let Some(mark) = bond.meta.pointer_mut("/import/sdf/stereo") {
                *mark = serde_json::json!(0);
            }
            if let Some(mark) = bond.meta.pointer_mut("/chemistry/smiles/unspecifiedAlkene") {
                *mark = serde_json::json!(false);
            }
            bond.meta["alkeneStyleEdited"] = serde_json::json!(true);
        }
        if let Some(double) = bond.double.as_mut() {
            double.frozen = should_freeze_after_change;
        }
        let Some((begin_id, end_id)) = entry
            .fragment
            .bonds
            .iter()
            .find(|bond| bond.id == bond_id)
            .map(|bond| (bond.begin.clone(), bond.end.clone()))
        else {
            self.undo_stack.pop();
            return false;
        };
        refresh_attached_label_geometry_for_bond_endpoints(
            entry.fragment,
            entry.object.transform.translate,
            self.options.bond_stroke_world_pt().value(),
            &begin_id,
            &end_id,
        );
        entry.update_bounds();
        self.state.selection = SelectionState::default();
        self.clear_interaction();
        self.note_pending_select_target(PendingSelectTarget::MoleculeBond(bond_id.to_string()));
        true
    }
}

fn text_icon_run(
    text: &str,
    font_size: f64,
    font_weight: Option<u32>,
    font_style: Option<&str>,
    underline: bool,
    script: &str,
) -> crate::LabelRun {
    crate::LabelRun {
        text: text.to_string(),
        font_family: Some("Times New Roman".to_string()),
        font_size: Some(font_size),
        fill: Some("#000000".to_string()),
        font_weight,
        font_style: font_style.map(ToString::to_string),
        underline: Some(underline),
        outline: Some(false),
        shadow: Some(false),
        script: Some(script.to_string()),
    }
}

use super::*;
use crate::{
    Bond, BondLinePattern, BondLineWeight, DoubleBondPlacement, LabelRun, Node, NodeLabel,
    SceneObject,
};
use serde_json::{json, Value as JsonValue};
use std::collections::BTreeSet;

impl Engine {
    pub fn context_menu_json(&self, hit_json: &str, has_paste: bool) -> String {
        let hit: JsonValue =
            serde_json::from_str(hit_json).unwrap_or_else(|_| json!({ "kind": "canvas" }));
        serde_json::to_string(&self.context_menu_items(&hit, has_paste))
            .unwrap_or_else(|_| "[]".to_string())
    }

    pub fn selection_numeric_dialog_json(&self, kind: &str) -> String {
        let payload = match kind {
            "scale" => json!({
                "kind": "scale",
                "title": "Scale",
                "field": { "key": "percent", "label": "Scale", "value": 100.0, "unit": "%" }
            }),
            "rotate" => json!({
                "kind": "rotate",
                "title": "Rotate",
                "field": { "key": "degrees", "label": "Angle", "value": 90.0, "unit": "degrees" }
            }),
            "line-height" => json!({
                "kind": "line-height",
                "title": "Line Spacing",
                "field": { "key": "lineHeight", "label": "Line Spacing", "value": self.selected_uniform_text_line_height().unwrap_or(12.0), "unit": "pt" }
            }),
            _ => json!({ "kind": "", "title": "", "field": null }),
        };
        payload.to_string()
    }

    pub fn atom_property_dialog_json(&self, property: &str) -> String {
        let payload = match property {
            "isotope" => {
                let value = self
                    .selected_uniform_atom_isotope()
                    .flatten()
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                json!({
                    "kind": "atom-property",
                    "property": "isotope",
                    "title": if value.is_empty() { "Set Isotope" } else { "Edit Isotope" },
                    "field": {
                        "key": "value",
                        "label": "Mass number",
                        "value": value,
                        "inputMode": "numeric",
                        "valueKind": "integer",
                        "minimum": 1,
                        "maximum": i16::MAX,
                        "allowEmpty": true
                    }
                })
            }
            "atom-number" => {
                let value = self
                    .selected_uniform_atom_number()
                    .flatten()
                    .unwrap_or_default();
                json!({
                    "kind": "atom-property",
                    "property": "atom-number",
                    "title": if value.is_empty() { "Set Atom Number" } else { "Edit Atom Number" },
                    "field": {
                        "key": "value",
                        "label": "Atom number",
                        "value": value,
                        "inputMode": "text",
                        "valueKind": "text",
                        "allowEmpty": true
                    }
                })
            }
            "external-connection-number" => {
                let value = self
                    .selected_uniform_external_connection_number()
                    .flatten()
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                json!({
                    "kind": "atom-property",
                    "property": "external-connection-number",
                    "title": "External Connection Number",
                    "field": {
                        "key": "value",
                        "label": "Connection number",
                        "value": value,
                        "inputMode": "numeric",
                        "valueKind": "integer",
                        "minimum": 1,
                        "maximum": u16::MAX,
                        "allowEmpty": true
                    }
                })
            }
            "stereo" => {
                let value = self
                    .selected_uniform_atom_stereo()
                    .flatten()
                    .unwrap_or_default();
                json!({
                    "kind": "atom-property",
                    "property": "stereo",
                    "title": if value.is_empty() { "Set Stereo Descriptor" } else { "Edit Stereo Descriptor" },
                    "field": {
                        "key": "value",
                        "label": "CIP descriptor",
                        "value": value,
                        "inputMode": "text",
                        "valueKind": "text",
                        "allowEmpty": true
                    }
                })
            }
            "element-list" | "generic-list" => {
                let value = self
                    .selected_uniform_atom_query_value(property)
                    .unwrap_or_default();
                json!({
                    "kind": "atom-property",
                    "property": property,
                    "title": if property == "element-list" { "Element List" } else { "Generic List" },
                    "field": {
                        "key": "value",
                        "label": if property == "element-list" { "Atomic numbers (prefix NOT to exclude)" } else { "Generic names (prefix NOT to exclude)" },
                        "value": value,
                        "inputMode": "text",
                        "valueKind": "text",
                        "allowEmpty": true
                    }
                })
            }
            "free-sites" | "substituents-up-to" | "substituents-exactly" => {
                let value = self
                    .selected_uniform_atom_query_value(property)
                    .unwrap_or_default();
                json!({
                    "kind": "atom-property",
                    "property": property,
                    "title": match property {
                        "free-sites" => "Free Sites",
                        "substituents-up-to" => "Substituents Up To",
                        _ => "Substituents Exactly"
                    },
                    "field": {
                        "key": "value",
                        "label": "Count",
                        "value": value,
                        "inputMode": "numeric",
                        "valueKind": "integer",
                        "minimum": 0,
                        "maximum": 255,
                        "allowEmpty": true
                    }
                })
            }
            _ => json!({
                "kind": "",
                "property": "",
                "title": "",
                "field": null
            }),
        };
        payload.to_string()
    }

    pub fn apply_selection_numeric_dialog_json(
        &mut self,
        payload_json: &str,
    ) -> Result<bool, String> {
        let payload: JsonValue =
            serde_json::from_str(payload_json).map_err(|error| error.to_string())?;
        let kind = payload
            .get("kind")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        let value = payload
            .get("value")
            .and_then(JsonValue::as_f64)
            .ok_or_else(|| "Dialog value must be a number.".to_string())?;
        if !value.is_finite() {
            return Err("Dialog value must be finite.".to_string());
        }
        Ok(match kind {
            "scale" if value > 0.0 => self.scale_selection(value),
            "rotate" => self.rotate_selection_degrees(value),
            "line-height" if value > 0.0 => {
                self.apply_text_style_to_selection("line-height", &value.to_string())
            }
            "scale" | "line-height" => {
                return Err("Dialog value must be greater than 0.".to_string());
            }
            _ => false,
        })
    }

    fn context_menu_items(&self, hit: &JsonValue, has_paste: bool) -> Vec<JsonValue> {
        let hit_kind = hit
            .get("kind")
            .and_then(JsonValue::as_str)
            .unwrap_or("canvas");
        if hit_kind == "canvas" {
            return self.canvas_context_menu_items(has_paste);
        }

        let selected_types = self.selected_object_types();
        let single_object_type = self.single_selected_object_type();
        let mut items = self.clipboard_items(false, has_paste);
        self.append_selection_analysis_items(&mut items);
        self.append_selection_relationship_items(&mut items);
        self.append_selection_color_items(&mut items);
        self.append_special_object_dialog_items(&mut items, single_object_type.as_deref());
        if let Some(all_locked) = self.selection_objects_are_all_locked() {
            items.extend([
                separator(),
                item(
                    if all_locked { "Unlock" } else { "Lock" },
                    "set-selection-locked",
                    if all_locked { "false" } else { "true" },
                ),
            ]);
        }

        if !self.hideable_selection_ids().is_empty() {
            items.push(item("Hide Selection", "hide-selection", ""));
        }

        if single_object_type.as_deref() == Some("table") {
            items.extend(self.table_cell_context_menu_items(hit));
            return items;
        }
        if single_object_type.as_deref() == Some("stoichiometry-grid") {
            self.append_stoichiometry_grid_items(&mut items, hit);
            return items;
        }
        self.append_annotation_creation_items(&mut items);

        if self.context_selection_count() > 1 || selected_types.contains("group") {
            self.append_multi_selection_items(&mut items, &selected_types);
            return items;
        }
        if hit_kind == "bond" || !self.state.selection.bonds.is_empty() {
            self.append_bond_context_items(&mut items);
            return items;
        }
        if self.hit_or_selection_targets_atom_text(hit_kind) {
            self.append_atom_context_items(&mut items);
            return items;
        }
        self.append_scene_object_context_items(&mut items, single_object_type.as_deref());
        items
    }

    fn canvas_context_menu_items(&self, has_paste: bool) -> Vec<JsonValue> {
        let mut items = self.clipboard_items(true, has_paste);
        if self.can_show_hidden_objects() {
            items.push(item("Show All Unlocked Objects", "show-all-objects", ""));
        }
        if self.state.document.scene_objects().iter().any(|object| object.locked) {
            items.push(item("Unlock All Objects", "unlock-all-objects", ""));
        }
        if self.selection_is_complete_molecule() {
            items.extend([
                separator(),
                nmr_prediction_submenu(),
                chemical_analysis_submenu(),
                item("Chemical Property...", "chemical-property-dialog", ""),
            ]);
        } else if self.selection_supports_component_smiles() {
            items.extend([
                separator(),
                submenu(
                    "Chemical Analysis",
                    vec![item("SMILES", "chemical-copy", "smiles")],
                ),
            ]);
        }
        items.extend([
            separator(),
            item("Insert Image...", "insert-image", ""),
            item("From SMILES...", "smiles-dialog", ""),
            separator(),
            item("Logical Objects...", "logical-objects-dialog", ""),
        ]);
        items
    }

    fn append_selection_analysis_items(&self, items: &mut Vec<JsonValue>) {
        if self.selection_is_complete_molecule() {
            items.extend([
                separator(),
                nmr_prediction_submenu(),
                chemical_analysis_submenu(),
                item("Chemical Property...", "chemical-property-dialog", ""),
            ]);
        } else if self.selection_supports_component_smiles() {
            items.extend([
                separator(),
                submenu(
                    "Chemical Analysis",
                    vec![item("SMILES", "chemical-copy", "smiles")],
                ),
            ]);
        }
        if self.selection_has_chemical_property() {
            items.extend([
                separator(),
                item("Chemical Property...", "chemical-property-dialog", ""),
            ]);
        }
        if self.can_analyze_stoichiometry() {
            items.extend([
                separator(),
                item("Analyze Stoichiometry", "analyze-stoichiometry", ""),
            ]);
        }
    }

    fn append_selection_relationship_items(&self, items: &mut Vec<JsonValue>) {
        if !self.state.selection.is_empty() {
            items.extend([
                separator(),
                self.link_menu(),
                item("Logical Objects...", "logical-objects-dialog", ""),
            ]);
        }
    }

    fn append_selection_color_items(&self, items: &mut Vec<JsonValue>) {
        if self.selection_has_molecular_coloring_targets() {
            items.extend([
                separator(),
                molecular_color_menu(
                    "Highlight",
                    "molecular-highlight",
                    "molecular-highlight-other",
                    "molecular-highlight-remove",
                    self.selected_uniform_molecular_highlight().as_deref(),
                ),
            ]);
            if !self.selected_ring_cycles().is_empty() {
                items.push(molecular_color_menu(
                    "Ring Fill",
                    "ring-fill",
                    "ring-fill-other",
                    "ring-fill-remove",
                    self.selected_uniform_ring_fill().as_deref(),
                ));
            }
        }
    }

    fn append_special_object_dialog_items(
        &self,
        items: &mut Vec<JsonValue>,
        single_object_type: Option<&str>,
    ) {
        if let [object] = self.selected_scene_objects().as_slice() {
            let dialog = self.chromatography_dialog_spec(object)
                .map(|spec| {
                    (
                        "Chromatography Properties...",
                        "chromatography-properties-dialog",
                        spec,
                    )
                })
                .or_else(|| {
                    Self::spectrum_axes_dialog_spec(object)
                        .map(|spec| ("Spectrum Axes...", "spectrum-axes-dialog", spec))
                });
            if let Some((label, command, spec)) = dialog {
                if self
                    .state
                    .document
                    .visible_unlocked_scene_objects()
                    .iter()
                    .any(|target| target.id == object.id)
                {
                    items.extend([separator(), item(label, command, &spec.to_string())]);
                }
            }
        }
        if let Some(object) = self.selected_single_plasmid_map() {
            items.extend([
                separator(),
                item(
                    "Plasmid Map...",
                    "plasmid-map-dialog",
                    &json!({
                        "kind": "plasmid-map",
                        "mode": "edit",
                        "title": "Plasmid Map",
                        "objectId": object.id,
                        "data": object.payload.plasmid_map,
                    })
                    .to_string(),
                ),
            ]);
        }
        if let Some(object) = self.selected_single_bio_shape() {
            let data = object
                .payload
                .bio_shape
                .as_ref()
                .expect("filtered BioShape");
            items.extend([
                separator(),
                item(
                    "BioShape Properties...",
                    "bio-shape-dialog",
                    &json!({
                        "kind": "bio-shape",
                        "mode": "edit",
                        "title": "BioShape Properties",
                        "objectId": object.id,
                        "data": data,
                        "parameterFields": data.kind.parameter_field_specs(),
                    })
                    .to_string(),
                ),
            ]);
        }
        if matches!(single_object_type, Some("geometry" | "constraint")) {
            items.extend([
                separator(),
                item("Annotation Properties...", "annotation-dialog", "selected"),
            ]);
        }
        if single_object_type == Some("image") {
            if let Some(object) = self.selected_scene_objects().first() {
                let image = object
                    .payload
                    .resource_ref
                    .as_deref()
                    .and_then(|resource_ref| self.state.document.resources.get(resource_ref))
                    .and_then(crate::Resource::display_image);
                if let Some(image) = image {
                    let crop = object.payload.image_crop().ok().flatten().unwrap_or(
                        crate::ImageCropRect {
                            x: 0.0,
                            y: 0.0,
                            width: f64::from(image.pixel_width),
                            height: f64::from(image.pixel_height),
                        },
                    );
                    items.extend([
                        separator(),
                        item(
                            "Crop Image...",
                            "image-crop-dialog",
                            json!({
                                "kind": "image-crop",
                                "title": "Crop Image",
                                "objectId": object.id,
                                "sourceWidth": image.pixel_width,
                                "sourceHeight": image.pixel_height,
                                "crop": crop,
                            })
                            .to_string(),
                        ),
                        json!({
                            "label": "Reset Image Crop",
                            "command": "image-crop-reset",
                            "value": object.id,
                            "disabled": object.payload.image_crop().ok().flatten().is_none(),
                        }),
                    ]);
                }
            }
        }
    }

    fn append_stoichiometry_grid_items(&self, items: &mut Vec<JsonValue>, hit: &JsonValue) {
        let Some(object_id) = self.state.selection.arrow_objects.first() else {
            return;
        };
        items.extend(self.stoichiometry_cell_context_menu_items(hit, object_id));
        items.extend([
            separator(),
            submenu(
                "Stoichiometry Grid",
                vec![
                    item(
                        "Refresh Calculations",
                        "stoichiometry-grid-edit",
                        &format!("{object_id}:refresh:"),
                    ),
                    item(
                        "Add Concentration Row",
                        "stoichiometry-grid-edit",
                        &format!("{object_id}:add-row:Concentration"),
                    ),
                    item(
                        "Add Volume Row",
                        "stoichiometry-grid-edit",
                        &format!("{object_id}:add-row:Volume"),
                    ),
                    item(
                        "Add Density Row",
                        "stoichiometry-grid-edit",
                        &format!("{object_id}:add-row:Density"),
                    ),
                    item(
                        "Add Yield Row",
                        "stoichiometry-grid-edit",
                        &format!("{object_id}:add-row:Yield"),
                    ),
                    separator(),
                    item(
                        "Detach from Reaction",
                        "stoichiometry-grid-edit",
                        &format!("{object_id}:detach:"),
                    ),
                ],
            ),
        ]);
    }

    fn append_annotation_creation_items(&self, items: &mut Vec<JsonValue>) {
        let annotation_items = self.annotation_menu_values();
        if !annotation_items.is_empty() {
            items.extend([
                separator(),
                submenu(
                    "Annotation",
                    annotation_items
                        .into_iter()
                        .map(|(label, value)| item(label, "create-annotation", value))
                        .collect(),
                ),
            ]);
        }
    }

    fn append_multi_selection_items(
        &self,
        items: &mut Vec<JsonValue>,
        selected_types: &BTreeSet<&str>,
    ) {
        // The batch setters operate on explicit, unlocked targets. Never offer
        // an action that would silently skip part of a mixed selection.
        let selection = &self.state.selection;
        if self.selected_scene_object_count() == 0 {
            if selection.bonds.is_empty() {
                let targets = selection
                    .nodes
                    .iter()
                    .chain(&selection.label_nodes)
                    .collect::<BTreeSet<_>>();
                if targets.len() > 1 && self.selected_label_nodes().len() == targets.len() {
                    items.extend([
                        separator(),
                        self.atom_properties_menu(),
                        self.atom_query_menu(),
                    ]);
                }
            } else if selection.nodes.is_empty()
                && selection.label_nodes.is_empty()
                && self.selected_bonds().len() == selection.bonds.len()
            {
                items.extend([
                    separator(),
                    self.bond_type_menu(),
                    self.bond_query_reaction_menu(),
                ]);
            }
        } else if selected_types.len() == 1 && selected_types.contains("line") {
            items.extend([
                separator(),
                self.line_style_menu(),
                self.arrow_type_menu(),
                self.arrow_head_size_menu(),
                self.arrow_curve_menu(),
                self.arrow_no_go_menu(),
                self.arrowheads_menu(),
                json!({"label":"Swap Arrowheads","command":"swap-arrowheads","disabled":!self.can_swap_arrowheads()}),
            ]);
        } else if selected_types.len() == 1 && selected_types.contains("curve") {
            items.extend([separator(), self.line_style_menu()]);
        } else if selected_types.len() == 1 && selected_types.contains("text") {
            items.extend([
                separator(),
                self.text_font_menu(),
                self.text_style_menu(),
                self.text_size_menu(),
                self.text_alignment_menu(),
                item("Line Spacing...", "text-line-spacing", ""),
            ]);
        } else if self.selection_contains_only_orbitals() {
            items.extend([
                separator(),
                self.orbital_template_menu(),
                self.orbital_style_menu(),
                self.orbital_phase_menu(),
            ]);
        } else if selected_types.len() == 1 && selected_types.contains("shape") {
            items.extend([separator(), self.shape_style_menu()]);
        } else if self.selection_contains_only_bracket_targets() {
            items.extend([separator(), self.bracket_type_menu()]);
        }
        items.extend([
            separator(),
            item("Bring Forward", "order", "bring-forward"),
            item("Send Backward", "order", "send-backward"),
            item("Bring to Front", "order", "bring-front"),
            item("Send to Back", "order", "send-back"),
            separator(),
            item("Flip Horizontal", "arrange", "flip-h"),
            item("Flip Vertical", "arrange", "flip-v"),
            item("Rotate...", "rotate-dialog", ""),
            item("Scale...", "scale-dialog", ""),
            separator(),
            self.color_menu(),
            group_menu(
                selected_types.contains("group"),
                self.selected_scene_object_count(),
            ),
            separator(),
            self.object_settings_item(),
        ]);
    }

    fn append_bond_context_items(&self, items: &mut Vec<JsonValue>) {
        items.extend([
            separator(),
            self.bond_type_menu(),
            self.bond_query_reaction_menu(),
            separator(),
            self.color_menu(),
            self.object_settings_item(),
        ]);
    }

    fn hit_or_selection_targets_atom_text(&self, hit_kind: &str) -> bool {
        hit_kind == "atom"
            || hit_kind == "label"
            || !self.state.selection.nodes.is_empty()
            || !self.state.selection.label_nodes.is_empty()
    }

    fn append_atom_context_items(&self, items: &mut Vec<JsonValue>) {
        items.extend([
            separator(),
            item("Edit Label", "edit-text", ""),
            json!({"label": "Expand Label", "command": "expand-label", "disabled": !self.selected_can_expand_label()}),
        ]);
        if self.selected_text_target_count() > 0 {
            items.extend([
                separator(),
                self.text_font_menu(),
                self.text_style_menu(),
                self.text_size_menu(),
                self.text_alignment_menu(),
            ]);
        }
        items.extend([
            separator(),
            json!({"label": "Interpret Chemically", "command": "interpret-chemically", "value": if self.selected_interpret_chemically_enabled() { "off" } else { "on" }, "checked": self.selected_interpret_chemically_enabled()}),
            self.implicit_hydrogen_menu(),
            self.external_connection_menu(),
            self.atom_properties_menu(),
            self.atom_query_menu(),
            separator(),
            self.color_menu(),
            self.object_settings_item(),
        ]);
    }

    fn append_scene_object_context_items(
        &self,
        items: &mut Vec<JsonValue>,
        single_object_type: Option<&str>,
    ) {
        match single_object_type {
            Some("line") => {
                items.extend([
                    separator(),
                    self.line_style_menu(),
                    self.arrow_type_menu(),
                    self.arrow_head_size_menu(),
                    self.arrow_curve_menu(),
                    self.arrow_no_go_menu(),
                    self.arrowheads_menu(),
                    json!({"label":"Swap Arrowheads","command":"swap-arrowheads","disabled":!self.can_swap_arrowheads()}),
                    separator(),
                    order_subitems_flat(),
                    separator(),
                    transform_subitems_flat(true),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
            Some("curve") => {
                items.extend([
                    separator(),
                    self.line_style_menu(),
                    separator(),
                    order_subitems_flat(),
                    separator(),
                    transform_subitems_flat(true),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
            Some("shape") => {
                let is_orbital = self
                    .selected_scene_objects()
                    .first()
                    .and_then(|object| payload_string(object, "kind"))
                    .is_some_and(|kind| kind == "orbital");
                items.push(separator());
                if is_orbital {
                    items.push(self.orbital_template_menu());
                    items.push(self.orbital_style_menu());
                    items.push(self.orbital_phase_menu());
                } else {
                    items.push(self.shape_style_menu());
                }
                items.extend([
                    separator(),
                    order_subitems_flat(),
                    json!({"label": "Center on Page", "command": "center-page"}),
                    separator(),
                    transform_subitems_flat(true),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
            Some("bracket") => {
                items.extend([
                    separator(),
                    self.bracket_type_menu(),
                    separator(),
                    order_subitems_flat(),
                    separator(),
                    transform_subitems_flat(true),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
            Some("symbol") => {
                items.extend([
                    separator(),
                    order_subitems_flat(),
                    json!({"label": "Center on Page", "command": "center-page"}),
                    separator(),
                    transform_subitems_flat(true),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
            Some("text") => {
                items.extend([
                    separator(),
                    item("Edit Text", "edit-text", ""),
                    separator(),
                    self.text_font_menu(),
                    self.text_style_menu(),
                    self.text_size_menu(),
                    self.text_alignment_menu(),
                    item("Line Spacing...", "text-line-spacing", ""),
                    separator(),
                    order_subitems_flat(),
                    json!({"label": "Center on Page", "command": "center-page"}),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
            _ => {
                items.extend([
                    separator(),
                    order_subitems_flat(),
                    separator(),
                    self.color_menu(),
                    self.object_settings_item(),
                ]);
            }
        }
    }

    fn table_cell_context_menu_items(&self, hit: &JsonValue) -> Vec<JsonValue> {
        let object_id = hit
            .get("objectId")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        let row = hit
            .pointer("/tableCell/row")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        let column = hit
            .pointer("/tableCell/column")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        let value = |action: &str| format!("{object_id}:{row}:{column}:{action}");
        let border_dialog = self.table_border_dialog_spec(object_id, row, column);
        vec![
            separator(),
            item("Borders...", "table-borders-dialog", border_dialog),
            item("Add Row Before", "table-edit", value("add-row-before")),
            item("Add Row After", "table-edit", value("add-row-after")),
            item(
                "Add Column Before",
                "table-edit",
                value("add-column-before"),
            ),
            item("Add Column After", "table-edit", value("add-column-after")),
            item("Delete Row", "table-edit", value("delete-row")),
            item("Delete Column", "table-edit", value("delete-column")),
            item("Clear Contents", "table-edit", value("clear-contents")),
            item(
                "Size To Fit Contents",
                "table-edit",
                value("size-to-fit-contents"),
            ),
            submenu(
                "Align",
                vec![
                    item("Left", "table-edit", value("align-left")),
                    item("Center", "table-edit", value("align-center")),
                    item("Right", "table-edit", value("align-right")),
                    separator(),
                    item("Top", "table-edit", value("align-top")),
                    item("Middle", "table-edit", value("align-middle")),
                    item("Bottom", "table-edit", value("align-bottom")),
                ],
            ),
            separator(),
            order_subitems_flat(),
            separator(),
            self.object_settings_item(),
        ]
    }

    fn stoichiometry_cell_context_menu_items(
        &self,
        hit: &JsonValue,
        object_id: &str,
    ) -> Vec<JsonValue> {
        let Some(cell) = hit.get("stoichiometryCell") else {
            return Vec::new();
        };
        let Some(component_id) = cell.get("componentId").and_then(JsonValue::as_str) else {
            return Vec::new();
        };
        if cell.get("header").and_then(JsonValue::as_bool) == Some(true) {
            return vec![
                separator(),
                item(
                    "Hide/Show Component",
                    "stoichiometry-grid-edit",
                    format!("{object_id}:toggle-component-visible:{component_id}"),
                ),
                item(
                    "Delete Component",
                    "stoichiometry-grid-edit",
                    format!("{object_id}:delete-component:{component_id}"),
                ),
            ];
        }
        let Some(row_id) = cell.get("rowId").and_then(JsonValue::as_str) else {
            return Vec::new();
        };
        let cell_id = format!("{component_id}|{row_id}");
        let mut entries = vec![separator()];
        if cell.get("readOnly").and_then(JsonValue::as_bool) != Some(true) {
            entries.push(item(
                "Edit Value...",
                "stoichiometry-datum-dialog",
                json!({
                    "title": cell.get("label").and_then(JsonValue::as_str).unwrap_or("Stoichiometry Value"),
                    "objectId": object_id,
                    "componentId": component_id,
                    "rowId": row_id,
                    "field": {
                        "label": cell.get("label").and_then(JsonValue::as_str).unwrap_or("Value"),
                        "value": cell.get("value").and_then(JsonValue::as_str).unwrap_or(""),
                        "unit": cell.get("unit").and_then(JsonValue::as_str).unwrap_or(""),
                        "units": cell.get("units"),
                        "unitValues": cell.get("unitValues"),
                        "preservePrecision": true,
                        "allowEmpty": true,
                        "inputMode": if cell.get("dataType").and_then(JsonValue::as_str) == Some("Number") {
                            "decimal"
                        } else {
                            "text"
                        }
                    }
                })
                .to_string(),
            ));
        }
        entries.extend([
            item(
                if cell.get("hidden").and_then(JsonValue::as_bool) == Some(true) {
                    "Show Cell"
                } else {
                    "Hide Cell"
                },
                "stoichiometry-grid-edit",
                format!("{object_id}:toggle-datum-hidden:{cell_id}"),
            ),
            item(
                if cell.get("readOnly").and_then(JsonValue::as_bool) == Some(true) {
                    "Make Cell Editable"
                } else {
                    "Make Cell Read-only"
                },
                "stoichiometry-grid-edit",
                format!("{object_id}:toggle-datum-read-only:{cell_id}"),
            ),
            separator(),
            item(
                "Hide/Show Row",
                "stoichiometry-grid-edit",
                format!("{object_id}:toggle-row-visible:{row_id}"),
            ),
            item(
                "Delete Row",
                "stoichiometry-grid-edit",
                format!("{object_id}:delete-row:{row_id}"),
            ),
            item(
                "Hide/Show Component",
                "stoichiometry-grid-edit",
                format!("{object_id}:toggle-component-visible:{component_id}"),
            ),
            item(
                "Delete Component",
                "stoichiometry-grid-edit",
                format!("{object_id}:delete-component:{component_id}"),
            ),
            submenu(
                "Component Role",
                [
                    ("Reactant", "reactant"),
                    ("Product", "product"),
                    ("Reagent", "reagent"),
                    ("Condition", "condition"),
                    ("Unspecified", "unspecified"),
                ]
                .into_iter()
                .map(|(label, role)| {
                    item(
                        label,
                        "stoichiometry-grid-edit",
                        format!("{object_id}:set-component-role-{role}:{component_id}"),
                    )
                })
                .collect(),
            ),
        ]);
        entries
    }

    fn table_border_dialog_spec(&self, object_id: &str, row: u64, column: u64) -> String {
        self.state
            .document
            .find_scene_object(object_id)
            .and_then(|object| object.payload.table.as_ref())
            .and_then(|table| {
                let cell = table
                    .cells
                    .iter()
                    .find(|cell| cell.row == row as usize && cell.column == column as usize)?;
                let borders = [
                    (
                        "top",
                        cell.borders
                            .top
                            .clone()
                            .unwrap_or_else(|| table.default_border.clone()),
                    ),
                    (
                        "left",
                        cell.borders
                            .left
                            .clone()
                            .unwrap_or_else(|| table.default_border.clone()),
                    ),
                    (
                        "bottom",
                        cell.borders
                            .bottom
                            .clone()
                            .unwrap_or_else(|| table.default_border.clone()),
                    ),
                    (
                        "right",
                        cell.borders
                            .right
                            .clone()
                            .unwrap_or_else(|| table.default_border.clone()),
                    ),
                ];
                let sides = borders
                    .iter()
                    .filter(|(_, border)| border.visible)
                    .map(|(side, _)| *side)
                    .collect::<Vec<_>>();
                let representative = borders
                    .iter()
                    .find(|(_, border)| border.visible)
                    .map(|(_, border)| border)
                    .unwrap_or(&table.default_border);
                serde_json::to_string(&json!({
                    "kind": "table-borders",
                    "title": "Table Borders",
                    "objectId": object_id,
                    "row": row,
                    "column": column,
                    "setting": if sides.is_empty() { "none" } else if sides.len() == 4 { "all" } else { "custom" },
                    "sides": sides,
                    "lineStyle": representative.line_style,
                    "width": representative.width,
                    "color": representative.color,
                }))
                .ok()
            })
            .unwrap_or_default()
    }

    fn clipboard_items(&self, include_select_all: bool, has_paste: bool) -> Vec<JsonValue> {
        let has_selection = !self.state.selection.is_empty();
        let mut items = vec![
            json!({"label": "Cut", "command": "cut", "shortcut": "Ctrl+X", "disabled": !has_selection}),
            json!({"label": "Copy", "command": "copy", "shortcut": "Ctrl+C", "disabled": !has_selection}),
            json!({"label": "Duplicate", "command": "duplicate-selection", "shortcut": "Ctrl+D", "disabled": !has_selection}),
            json!({"label": "Paste", "command": "paste", "shortcut": "Ctrl+V", "disabled": !has_paste}),
            submenu("Paste Special", vec![
                json!({"label": "SMILES", "command": "paste-smiles", "shortcut": "Ctrl+Alt+P"}),
                json!({"label": "MOL/CDXML Text", "command": "paste-structure-text", "shortcut": "Ctrl+Alt+Shift+P"}),
            ]),
        ];
        if include_select_all {
            let available: std::collections::BTreeSet<_> = self.state.document.objects.iter()
                .filter_map(|object| self.selectable_type(object)).collect();
            let choices = [
                ("Molecules", "molecule"), ("Arrows and Lines", "line"), ("Text", "text"),
                ("Curves", "curve"), ("Brackets", "bracket"), ("Symbols", "symbol"),
                ("Shapes", "shape"), ("Images", "image"), ("Tables", "table"),
                ("Stoichiometry Grids", "stoichiometry-grid"), ("Spectra", "spectrum"),
                ("Geometry", "geometry"), ("Constraints", "constraint"), ("Groups", "group"),
            ].into_iter().filter(|(_, kind)| available.contains(kind))
                .map(|(label, kind)| item(label, "select-by-type", kind)).collect::<Vec<_>>();
            if !choices.is_empty() {
                items.push(submenu("Select by Type", choices));
            }
            items.push(json!({"label": "Select All", "command": "select-all", "shortcut": "Ctrl+A", "disabled": !self.document_has_selectable_content()}));
        } else {
            items.push(json!({"label": "Delete", "command": "delete", "disabled": !has_selection}));
        }
        items.push(json!({"label": "Invert Selection", "command": "invert-selection", "shortcut": "Ctrl+Shift+I", "disabled": !self.document_has_selectable_content()}));
        items
    }

    fn context_selection_count(&self) -> usize {
        self.selected_scene_object_count()
            + self.state.selection.nodes.len()
            + self.state.selection.bonds.len()
            + self.state.selection.label_nodes.len()
    }

    fn selection_is_complete_molecule(&self) -> bool {
        self.selected_single_molecule_fragment().is_ok()
    }

    fn selected_scene_object_count(&self) -> usize {
        self.state.selection.text_objects.len()
            + self.state.selection.arrow_objects.len()
            + self.state.selection.molecule_objects.len()
    }

    fn link_menu(&self) -> JsonValue {
        let selected = self.selected_scene_objects();
        let all_auto = !selected.is_empty()
            && selected
                .iter()
                .all(|object| object.link_policy == crate::LinkPolicy::Auto);
        let all_linked = !selected.is_empty()
            && selected
                .iter()
                .all(|object| object.link_policy == crate::LinkPolicy::Linked);
        let all_unlinked = !selected.is_empty()
            && selected
                .iter()
                .all(|object| object.link_policy == crate::LinkPolicy::Unlinked);
        json!({
            "label": "Link",
            "submenu": [
                {"label": "Auto", "command": "link-policy", "value": "auto", "checked": all_auto},
                {"label": "Link", "command": "link", "shortcut": "Ctrl+L", "disabled": !self.selection_can_link(), "checked": all_linked},
                {"label": "Unlink", "command": "unlink", "shortcut": "Ctrl+Shift+L", "disabled": !self.selection_can_unlink(), "checked": all_unlinked}
            ]
        })
    }

    fn selected_object_types(&self) -> BTreeSet<&str> {
        let selected: BTreeSet<&str> = self
            .state
            .selection
            .text_objects
            .iter()
            .chain(self.state.selection.arrow_objects.iter())
            .chain(self.state.selection.molecule_objects.iter())
            .map(String::as_str)
            .collect();
        self.state
            .document
            .scene_objects()
            .into_iter()
            .filter(|object| selected.contains(object.id.as_str()))
            .map(|object| object.object_type.as_str())
            .collect()
    }

    fn single_selected_object_type(&self) -> Option<String> {
        let selected: BTreeSet<&str> = self
            .state
            .selection
            .text_objects
            .iter()
            .chain(self.state.selection.arrow_objects.iter())
            .chain(self.state.selection.molecule_objects.iter())
            .map(String::as_str)
            .collect();
        if selected.len() != 1 {
            return None;
        }
        self.state
            .document
            .scene_objects()
            .into_iter()
            .find(|object| selected.contains(object.id.as_str()))
            .map(|object| object.object_type.clone())
    }

    fn document_has_selectable_content(&self) -> bool {
        self.state
            .document
            .objects
            .iter()
            .any(|object| object.visible)
            || self
                .state
                .document
                .editable_fragment()
                .is_some_and(|entry| {
                    !entry.fragment.nodes.is_empty() || !entry.fragment.bonds.is_empty()
                })
    }

    fn selected_can_expand_label(&self) -> bool {
        self.selected_label_nodes().into_iter().any(|node| {
            label_recognition_status(node) == Some("recognized")
                && label_recognition_expansion_complete(node) != Some(false)
        })
    }

    fn selected_interpret_chemically_enabled(&self) -> bool {
        self.selected_label_nodes().into_iter().all(|node| {
            node.label
                .as_ref()
                .and_then(|label| label.meta.get("defaultChemical"))
                .and_then(JsonValue::as_bool)
                .unwrap_or(true)
        })
    }

    fn selected_implicit_hydrogen_override(&self) -> Option<Option<u8>> {
        let nodes = self.selected_label_nodes();
        if nodes.is_empty() {
            return None;
        }
        let mut values = nodes
            .iter()
            .map(|node| crate::node_user_num_hydrogens_override(node));
        let first = values.next()?;
        values.all(|value| value == first).then_some(first)
    }

    fn color_menu(&self) -> JsonValue {
        color_menu(self.selected_uniform_color().as_deref())
    }

    fn shape_style_menu(&self) -> JsonValue {
        shape_style_menu(self.selected_uniform_shape_style().as_deref())
    }

    fn bracket_type_menu(&self) -> JsonValue {
        bracket_type_menu(self.selected_uniform_bracket_kind().as_deref())
    }

    fn line_style_menu(&self) -> JsonValue {
        line_style_menu(self.selected_uniform_line_style().as_deref())
    }

    fn arrowheads_menu(&self) -> JsonValue {
        arrowheads_menu(
            self.selected_uniform_arrow_endpoint("head").as_deref(),
            self.selected_uniform_arrow_endpoint("tail").as_deref(),
        )
    }

    fn arrow_type_menu(&self) -> JsonValue {
        arrow_type_menu(self.selected_uniform_arrow_kind().as_deref())
    }

    fn arrow_head_size_menu(&self) -> JsonValue {
        arrow_head_size_menu(self.selected_uniform_arrow_head_size().as_deref())
    }

    fn arrow_curve_menu(&self) -> JsonValue {
        arrow_curve_menu(self.selected_uniform_arrow_curve().as_deref())
    }

    fn arrow_no_go_menu(&self) -> JsonValue {
        arrow_no_go_menu(self.selected_uniform_arrow_no_go().as_deref())
    }

    fn bond_type_menu(&self) -> JsonValue {
        bond_type_menu(self.selected_uniform_bond_style().as_deref())
    }

    fn bond_query_reaction_menu(&self) -> JsonValue {
        let query_orders = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| {
                    bond.properties
                        .query_orders
                        .iter()
                        .map(|value| value.mnemonic())
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .collect(),
        );
        let topology = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| format!("{:?}", bond.properties.topology).to_ascii_lowercase())
                .collect(),
        );
        let reaction = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| {
                    format!("{:?}", bond.properties.reaction_participation).to_ascii_lowercase()
                })
                .collect(),
        );
        let absolute_stereo = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| format!("{:?}", bond.properties.absolute_stereo).to_ascii_lowercase())
                .collect(),
        );
        let show_query = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| bond.properties.show_query)
                .collect(),
        );
        let show_reaction = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| bond.properties.show_reaction)
                .collect(),
        );
        let show_stereo = uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(|bond| bond.properties.show_stereo)
                .collect(),
        );
        json!({
            "label": "Bond Query & Reaction",
            "submenu": [
                {
                    "label": "Query Order",
                    "submenu": [
                        bond_property_item("None", "query-orders", "none", query_orders.as_deref() == Some("")),
                        bond_property_item("Single or Double (S/D)", "query-orders", "single-double", query_orders.as_deref() == Some("S/D")),
                        bond_property_item("Single or Aromatic (S/A)", "query-orders", "single-aromatic", query_orders.as_deref() == Some("S/A")),
                        bond_property_item("Double or Aromatic (D/A)", "query-orders", "double-aromatic", query_orders.as_deref() == Some("D/A"))
                    ]
                },
                {
                    "label": "Topology",
                    "submenu": [
                        bond_property_item("Unspecified", "topology", "unspecified", topology.as_deref() == Some("unspecified")),
                        bond_property_item("Ring", "topology", "ring", topology.as_deref() == Some("ring")),
                        bond_property_item("Chain", "topology", "chain", topology.as_deref() == Some("chain")),
                        bond_property_item("Ring or Chain", "topology", "ring-or-chain", topology.as_deref() == Some("ringorchain"))
                    ]
                },
                {
                    "label": "Reaction Participation",
                    "submenu": [
                        bond_property_item("Unspecified", "reaction-participation", "unspecified", reaction.as_deref() == Some("unspecified")),
                        bond_property_item("Reaction Center", "reaction-participation", "reaction-center", reaction.as_deref() == Some("reactioncenter")),
                        bond_property_item("Make or Break", "reaction-participation", "make-or-break", reaction.as_deref() == Some("makeorbreak")),
                        bond_property_item("Change Type", "reaction-participation", "change-type", reaction.as_deref() == Some("changetype")),
                        bond_property_item("Make and Change", "reaction-participation", "make-and-change", reaction.as_deref() == Some("makeandchange")),
                        separator(),
                        bond_property_item("Not Reaction Center", "reaction-participation", "not-reaction-center", reaction.as_deref() == Some("notreactioncenter")),
                        bond_property_item("No Change", "reaction-participation", "no-change", reaction.as_deref() == Some("nochange")),
                        bond_property_item("Unmapped", "reaction-participation", "unmapped", reaction.as_deref() == Some("unmapped"))
                    ]
                },
                {
                    "label": "Absolute Stereo",
                    "submenu": [
                        bond_property_item("Unspecified", "absolute-stereo", "unspecified", absolute_stereo.as_deref() == Some("unspecified")),
                        bond_property_item("None", "absolute-stereo", "none", absolute_stereo.as_deref() == Some("none")),
                        bond_property_item("E", "absolute-stereo", "e", absolute_stereo.as_deref() == Some("e")),
                        bond_property_item("Z", "absolute-stereo", "z", absolute_stereo.as_deref() == Some("z"))
                    ]
                },
                separator(),
                bond_visibility_menu("Show Query", "show-query", show_query),
                bond_visibility_menu("Show Reaction", "show-reaction", show_reaction),
                bond_visibility_menu("Show Stereo", "show-stereo", show_stereo)
            ]
        })
    }

    fn orbital_template_menu(&self) -> JsonValue {
        orbital_template_menu(self.selected_uniform_orbital_template().as_deref())
    }

    fn orbital_style_menu(&self) -> JsonValue {
        orbital_style_menu(self.selected_uniform_orbital_style().as_deref())
    }

    fn orbital_phase_menu(&self) -> JsonValue {
        orbital_phase_menu(self.selected_uniform_orbital_phase().as_deref())
    }

    fn text_font_menu(&self) -> JsonValue {
        text_font_menu(self.selected_uniform_text_font_family().as_deref())
    }

    fn text_size_menu(&self) -> JsonValue {
        text_size_menu(self.selected_uniform_text_font_size())
    }

    fn text_style_menu(&self) -> JsonValue {
        text_style_menu(self.selected_text_style_state())
    }

    fn text_alignment_menu(&self) -> JsonValue {
        text_alignment_menu(self.selected_uniform_text_align().as_deref())
    }

    fn implicit_hydrogen_menu(&self) -> JsonValue {
        let override_count = self.selected_implicit_hydrogen_override().flatten();
        json!({
            "label": "Implicit Hydrogens",
            "submenu": [
                {
                    "label": "Automatic",
                    "command": "implicit-hydrogen-count",
                    "value": "auto",
                    "checked": self.selected_implicit_hydrogen_override() == Some(None)
                },
                {
                    "label": "Hide",
                    "command": "implicit-hydrogen-count",
                    "value": "0",
                    "checked": override_count == Some(0)
                }
            ]
        })
    }

    fn atom_properties_menu(&self) -> JsonValue {
        let isotope = self.selected_uniform_atom_isotope();
        let abundance = self.selected_uniform_isotopic_abundance();
        let radical = self.selected_uniform_atom_radical();
        let number = self.selected_uniform_atom_number();
        let show_number = self.selected_uniform_show_atom_number().unwrap_or(false);
        let stereo = self.selected_uniform_atom_stereo();
        let stereo_value = stereo.as_ref().and_then(|value| value.as_deref());
        let show_stereo = self.selected_uniform_show_atom_stereo().unwrap_or(false);
        json!({
            "label": "Atom Properties",
            "submenu": [
                {
                    "label": "Isotope",
                    "submenu": [
                        atom_property_item("Natural (unset)", "isotope", "", isotope == Some(None)),
                        atom_property_item("²H / 2", "isotope", "2", isotope == Some(Some(2))),
                        atom_property_item("³H / 3", "isotope", "3", isotope == Some(Some(3))),
                        atom_property_item("¹³C / 13", "isotope", "13", isotope == Some(Some(13))),
                        atom_property_item("¹⁴C / 14", "isotope", "14", isotope == Some(Some(14))),
                        atom_property_item("¹⁵N / 15", "isotope", "15", isotope == Some(Some(15))),
                        atom_property_item("¹⁸O / 18", "isotope", "18", isotope == Some(Some(18))),
                        separator(),
                        atom_property_item("Other…", "isotope", "__prompt__", false)
                    ]
                },
                {
                    "label": "Isotopic Abundance",
                    "submenu": [
                        atom_property_item("Unspecified", "isotopic-abundance", "unspecified", abundance.as_deref() == Some("unspecified")),
                        atom_property_item("Any", "isotopic-abundance", "any", abundance.as_deref() == Some("any")),
                        atom_property_item("Natural", "isotopic-abundance", "natural", abundance.as_deref() == Some("natural")),
                        atom_property_item("Enriched", "isotopic-abundance", "enriched", abundance.as_deref() == Some("enriched")),
                        atom_property_item("Deficient", "isotopic-abundance", "deficient", abundance.as_deref() == Some("deficient")),
                        atom_property_item("Nonnatural", "isotopic-abundance", "nonnatural", abundance.as_deref() == Some("nonnatural"))
                    ]
                },
                {
                    "label": "Radical",
                    "submenu": [
                        atom_property_item("None", "radical", "none", radical.as_deref() == Some("none")),
                        atom_property_item("Singlet", "radical", "singlet", radical.as_deref() == Some("singlet")),
                        atom_property_item("Doublet", "radical", "doublet", radical.as_deref() == Some("doublet")),
                        atom_property_item("Triplet", "radical", "triplet", radical.as_deref() == Some("triplet"))
                    ]
                },
                separator(),
                json!({
                    "label": "Show Atom Number",
                    "command": "atom-property",
                    "value": format!("show-atom-number:{}", !show_number),
                    "checked": show_number
                }),
                json!({
                    "label": if number.as_ref().and_then(|value| value.as_ref()).is_some() { "Edit Atom Number…" } else { "Set Atom Number…" },
                    "command": "atom-property",
                    "value": "atom-number:__prompt__"
                }),
                atom_property_item("Clear Atom Number", "atom-number", "", false),
                separator(),
                json!({
                    "label": "Show Stereochemistry",
                    "command": "atom-property",
                    "value": format!("show-stereo:{}", !show_stereo),
                    "checked": show_stereo
                }),
                {
                    "label": "Stereo Descriptor",
                    "submenu": [
                        atom_property_item("Calculated / unset", "stereo", "", stereo == Some(None)),
                        atom_property_item("R", "stereo", "R", stereo_value == Some("R")),
                        atom_property_item("S", "stereo", "S", stereo_value == Some("S")),
                        atom_property_item("r", "stereo", "r", stereo_value == Some("r")),
                        atom_property_item("s", "stereo", "s", stereo_value == Some("s")),
                        atom_property_item("Other…", "stereo", "__prompt__", false)
                    ]
                }
            ]
        })
    }

    fn atom_query_menu(&self) -> JsonValue {
        let show_terminal_default = self
            .state
            .document
            .document
            .meta
            .pointer("/import/cdxml/defaults/showTerminalCarbonLabels")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let show_non_terminal_default = self
            .state
            .document
            .document
            .meta
            .pointer("/import/cdxml/defaults/showNonTerminalCarbonLabels")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let show_terminal_carbon = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties
                .show_terminal_carbon_label
                .unwrap_or(show_terminal_default)
        });
        let show_non_terminal_carbon = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties
                .show_non_terminal_carbon_label
                .unwrap_or(show_non_terminal_default)
        });
        let ring_bond_count = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.ring_bond_count
        });
        let unsaturated_bonds = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.unsaturated_bonds
        });
        let translation = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.translation
        });
        let abnormal_valence = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.abnormal_valence
        });
        let reaction_change = uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.reaction_change
        });
        let reaction_stereo = uniform_node_value(self.selected_label_nodes(), |node| {
            format!("{:?}", node.atom_properties.reaction_stereo).to_ascii_lowercase()
        });
        json!({
            "label": "Atom Query",
            "submenu": [
                atom_property_item("Element List...", "element-list", "__prompt__", false),
                atom_property_item("Generic List...", "generic-list", "__prompt__", false),
                atom_property_item("Free Sites...", "free-sites", "__prompt__", false),
                atom_property_item("Substituents Up To...", "substituents-up-to", "__prompt__", false),
                atom_property_item("Substituents Exactly...", "substituents-exactly", "__prompt__", false),
                separator(),
                atom_property_item("Show Query Indicator", "show-atom-query", "true", false),
                atom_property_item("Hide Query Indicator", "show-atom-query", "false", false),
                separator(),
                {
                    "label": "Ring Bond Count",
                    "submenu": [
                        atom_property_item("Unspecified", "ring-bond-count", "unspecified", ring_bond_count == Some(crate::RingBondCount::Unspecified)),
                        atom_property_item("No Ring Bonds", "ring-bond-count", "no-ring-bonds", ring_bond_count == Some(crate::RingBondCount::NoRingBonds)),
                        atom_property_item("As Drawn", "ring-bond-count", "as-drawn", ring_bond_count == Some(crate::RingBondCount::AsDrawn)),
                        atom_property_item("Simple Ring", "ring-bond-count", "simple-ring", ring_bond_count == Some(crate::RingBondCount::SimpleRing)),
                        atom_property_item("Fusion", "ring-bond-count", "fusion", ring_bond_count == Some(crate::RingBondCount::Fusion)),
                        atom_property_item("Spiro or Higher", "ring-bond-count", "spiro-or-higher", ring_bond_count == Some(crate::RingBondCount::SpiroOrHigher))
                    ]
                },
                {
                    "label": "Unsaturated Bonds",
                    "submenu": [
                        atom_property_item("Unspecified", "unsaturated-bonds", "unspecified", unsaturated_bonds == Some(crate::UnsaturatedBonds::Unspecified)),
                        atom_property_item("Must Be Absent", "unsaturated-bonds", "must-be-absent", unsaturated_bonds == Some(crate::UnsaturatedBonds::MustBeAbsent)),
                        atom_property_item("Must Be Present", "unsaturated-bonds", "must-be-present", unsaturated_bonds == Some(crate::UnsaturatedBonds::MustBePresent))
                    ]
                },
                {
                    "label": "Translation",
                    "submenu": [
                        atom_property_item("Equal", "translation", "equal", translation == Some(crate::QueryTranslation::Equal)),
                        atom_property_item("Broad", "translation", "broad", translation == Some(crate::QueryTranslation::Broad)),
                        atom_property_item("Narrow", "translation", "narrow", translation == Some(crate::QueryTranslation::Narrow)),
                        atom_property_item("Any", "translation", "any", translation == Some(crate::QueryTranslation::Any))
                    ]
                },
                separator(),
                atom_property_item("Allow Abnormal Valence", "abnormal-valence", "true", abnormal_valence == Some(true)),
                atom_property_item("Use Normal Valence", "abnormal-valence", "false", abnormal_valence == Some(false)),
                separator(),
                {
                    "label": "Reaction Change",
                    "submenu": [
                        atom_property_item("No Change", "reaction-change", "false", reaction_change == Some(false)),
                        atom_property_item("Changed", "reaction-change", "true", reaction_change == Some(true))
                    ]
                },
                {
                    "label": "Reaction Stereo",
                    "submenu": [
                        atom_property_item("Unspecified", "reaction-stereo", "unspecified", reaction_stereo.as_deref() == Some("unspecified")),
                        atom_property_item("Inversion", "reaction-stereo", "inversion", reaction_stereo.as_deref() == Some("inversion")),
                        atom_property_item("Retention", "reaction-stereo", "retention", reaction_stereo.as_deref() == Some("retention"))
                    ]
                },
                separator(),
                atom_property_item("Show Terminal Carbon Labels", "show-terminal-carbon-label", "true", show_terminal_carbon == Some(true)),
                atom_property_item("Hide Terminal Carbon Labels", "show-terminal-carbon-label", "false", show_terminal_carbon == Some(false)),
                atom_property_item("Show Nonterminal Carbon Labels", "show-non-terminal-carbon-label", "true", show_non_terminal_carbon == Some(true)),
                atom_property_item("Hide Nonterminal Carbon Labels", "show-non-terminal-carbon-label", "false", show_non_terminal_carbon == Some(false))
            ]
        })
    }

    fn external_connection_menu(&self) -> JsonValue {
        let current = uniform_node_value(self.selected_label_nodes(), |node| {
            node.external_connection
                .as_ref()
                .map(|connection| connection.connection_type)
        })
        .flatten();
        let checked = |value| current == Some(value);
        json!({
            "label": "External Connection",
            "submenu": [
                atom_property_item("None", "external-connection-type", "none", current.is_none()),
                separator(),
                atom_property_item("Unspecified (Diamond)", "external-connection-type", "unspecified", checked(crate::ExternalConnectionType::Unspecified)),
                atom_property_item("Diamond", "external-connection-type", "diamond", checked(crate::ExternalConnectionType::Diamond)),
                atom_property_item("Star", "external-connection-type", "star", checked(crate::ExternalConnectionType::Star)),
                atom_property_item("Polymer Bead", "external-connection-type", "polymer-bead", checked(crate::ExternalConnectionType::PolymerBead)),
                atom_property_item("Wavy", "external-connection-type", "wavy", checked(crate::ExternalConnectionType::Wavy)),
                separator(),
                atom_property_item("Residue", "external-connection-type", "residue", checked(crate::ExternalConnectionType::Residue)),
                atom_property_item("Peptide", "external-connection-type", "peptide", checked(crate::ExternalConnectionType::Peptide)),
                atom_property_item("DNA", "external-connection-type", "dna", checked(crate::ExternalConnectionType::Dna)),
                atom_property_item("RNA", "external-connection-type", "rna", checked(crate::ExternalConnectionType::Rna)),
                atom_property_item("Terminus", "external-connection-type", "terminus", checked(crate::ExternalConnectionType::Terminus)),
                atom_property_item("Sulfide", "external-connection-type", "sulfide", checked(crate::ExternalConnectionType::Sulfide)),
                atom_property_item("Nucleotide", "external-connection-type", "nucleotide", checked(crate::ExternalConnectionType::Nucleotide)),
                atom_property_item("Unlinked Branch", "external-connection-type", "unlinked-branch", checked(crate::ExternalConnectionType::UnlinkedBranch)),
                separator(),
                atom_property_item("Set Connection Number...", "external-connection-number", "__prompt__", false),
                atom_property_item("Clear Connection Number", "external-connection-number", "", false)
            ]
        })
    }

    fn selected_uniform_atom_query_value(&self, property: &str) -> Option<String> {
        uniform_node_value(self.selected_label_nodes(), |node| match property {
            "element-list" => {
                let value = node
                    .atom_properties
                    .element_list
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ");
                format!(
                    "{}{}",
                    if node.atom_properties.element_list_excluded && !value.is_empty() {
                        "NOT "
                    } else {
                        ""
                    },
                    value
                )
            }
            "generic-list" => {
                let value = node.atom_properties.generic_list.join(" ");
                format!(
                    "{}{}",
                    if node.atom_properties.generic_list_excluded && !value.is_empty() {
                        "NOT "
                    } else {
                        ""
                    },
                    value
                )
            }
            "free-sites" => node
                .atom_properties
                .free_sites
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "substituents-up-to" => node
                .atom_properties
                .substituents_up_to
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "substituents-exactly" => node
                .atom_properties
                .substituents_exactly
                .map(|value| value.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        })
    }

    fn selected_uniform_atom_isotope(&self) -> Option<Option<i16>> {
        uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.isotope_mass
        })
    }

    fn selected_uniform_isotopic_abundance(&self) -> Option<String> {
        uniform_node_value(self.selected_label_nodes(), |node| {
            format!("{:?}", node.atom_properties.isotopic_abundance).to_ascii_lowercase()
        })
    }

    fn selected_uniform_atom_radical(&self) -> Option<String> {
        uniform_node_value(self.selected_label_nodes(), |node| {
            format!("{:?}", node.atom_properties.radical).to_ascii_lowercase()
        })
    }

    fn selected_uniform_atom_number(&self) -> Option<Option<String>> {
        uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.atom_number.clone()
        })
    }

    fn selected_uniform_external_connection_number(&self) -> Option<Option<u16>> {
        uniform_node_value(self.selected_label_nodes(), |node| {
            node.external_connection
                .as_ref()
                .and_then(|connection| connection.number)
        })
    }

    fn selected_uniform_show_atom_number(&self) -> Option<bool> {
        let default = self
            .state
            .document
            .document
            .meta
            .pointer("/import/cdxml/defaults/showAtomNumber")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.show_atom_number.unwrap_or(default)
        })
    }

    fn selected_uniform_atom_stereo(&self) -> Option<Option<String>> {
        uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.cip_stereo.clone()
        })
    }

    fn selected_uniform_show_atom_stereo(&self) -> Option<bool> {
        let default = self
            .state
            .document
            .document
            .meta
            .pointer("/import/cdxml/defaults/showAtomStereo")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        uniform_node_value(self.selected_label_nodes(), |node| {
            node.atom_properties.show_atom_stereo.unwrap_or(default)
        })
    }

    fn object_settings_item(&self) -> JsonValue {
        json!({
            "label": "Object Settings...",
            "command": "object-settings",
            "disabled": !self.has_object_settings_fields(),
        })
    }

    fn selected_scene_objects(&self) -> Vec<&SceneObject> {
        let selected: BTreeSet<&str> = self
            .state
            .selection
            .text_objects
            .iter()
            .chain(self.state.selection.arrow_objects.iter())
            .chain(self.state.selection.molecule_objects.iter())
            .map(String::as_str)
            .collect();
        self.state
            .document
            .scene_objects()
            .into_iter()
            .filter(|object| selected.contains(object.id.as_str()))
            .collect()
    }

    fn selected_single_plasmid_map(&self) -> Option<&SceneObject> {
        let selected = self.selected_scene_objects();
        if selected.len() != 1 {
            return None;
        }
        selected
            .first()
            .copied()
            .filter(|object| object.payload.plasmid_map.is_some())
    }

    fn selected_single_bio_shape(&self) -> Option<&SceneObject> {
        let selected = self.selected_scene_objects();
        if selected.len() != 1 {
            return None;
        }
        selected
            .first()
            .copied()
            .filter(|object| object.payload.bio_shape.is_some())
    }

    pub(crate) fn selected_bonds(&self) -> Vec<&Bond> {
        let selected: BTreeSet<&str> = self
            .state
            .selection
            .bonds
            .iter()
            .map(String::as_str)
            .collect();
        self.state
            .document
            .unlocked_editable_fragments()
            .flat_map(|entry| &entry.fragment.bonds)
            .filter(|bond| selected.contains(bond.id.as_str()))
            .collect()
    }

    fn selected_label_nodes(&self) -> Vec<&Node> {
        let selected: BTreeSet<&str> = self
            .state
            .selection
            .nodes
            .iter()
            .chain(self.state.selection.label_nodes.iter())
            .map(String::as_str)
            .collect();
        self.state
            .document
            .unlocked_editable_fragments()
            .flat_map(|entry| &entry.fragment.nodes)
            .filter(|node| selected.contains(node.id.as_str()))
            .collect()
    }

    fn selected_text_objects(&self) -> Vec<&SceneObject> {
        self.selected_scene_objects()
            .into_iter()
            .filter(|object| object.object_type == "text")
            .collect()
    }

    fn selected_text_target_count(&self) -> usize {
        self.selected_text_objects().len()
            + self
                .selected_label_nodes()
                .into_iter()
                .filter(|node| node.label.is_some())
                .count()
    }

    fn selected_uniform_color(&self) -> Option<String> {
        let mut colors = Vec::new();
        for object in self.selected_scene_objects() {
            collect_visible_bracket_colors(&self.state.document, object, &mut colors);
        }
        for bond in self.selected_bonds() {
            colors.push(css_color_to_hex(
                bond.stroke.as_deref().unwrap_or("#000000"),
            ));
        }
        for node in self.selected_label_nodes() {
            if let Some(label) = &node.label {
                colors.push(css_color_to_hex(label.fill.as_deref().unwrap_or("#000000")));
            }
        }
        uniform_value(colors)
    }

    fn selection_has_molecular_coloring_targets(&self) -> bool {
        !self.state.selection.nodes.is_empty()
            || !self.state.selection.label_nodes.is_empty()
            || !self.state.selection.bonds.is_empty()
            || !self.state.selection.molecule_objects.is_empty()
    }

    fn selected_uniform_molecular_highlight(&self) -> Option<String> {
        let selected_nodes = self
            .state
            .selection
            .nodes
            .iter()
            .chain(self.state.selection.label_nodes.iter())
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let selected_bonds = self
            .state
            .selection
            .bonds
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let selected_objects = self
            .state
            .selection
            .molecule_objects
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let mut colors = Vec::new();
        for entry in self.state.document.editable_fragments() {
            let whole = selected_objects.contains(entry.object.id.as_str());
            colors.extend(
                entry
                    .fragment
                    .nodes
                    .iter()
                    .filter(|node| whole || selected_nodes.contains(node.id.as_str()))
                    .map(|node| node.highlight_color.clone()),
            );
            colors.extend(
                entry
                    .fragment
                    .bonds
                    .iter()
                    .filter(|bond| whole || selected_bonds.contains(bond.id.as_str()))
                    .map(|bond| bond.highlight_color.clone()),
            );
        }
        let first = colors.first()?.as_ref()?.clone();
        colors
            .iter()
            .all(|color| color.as_deref() == Some(first.as_str()))
            .then_some(first)
    }

    fn selected_uniform_ring_fill(&self) -> Option<String> {
        let cycles = self.selected_ring_cycles();
        let mut colors = Vec::new();
        for cycle in cycles {
            let color = self
                .state
                .document
                .editable_fragments()
                .into_iter()
                .flat_map(|entry| entry.fragment.colored_areas.iter())
                .find(|area| {
                    area.basis_bonds.len() == cycle.len()
                        && area.basis_bonds.iter().all(|id| cycle.contains(id))
                })
                .map(|area| area.color.clone());
            colors.push(color);
        }
        let first = colors.first()?.as_ref()?.clone();
        colors
            .iter()
            .all(|color| color.as_deref() == Some(first.as_str()))
            .then_some(first)
    }

    fn selected_uniform_shape_style(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "shape")
                .map(|object| shape_style_for_object(&self.state.document, object))
                .collect(),
        )
    }

    fn selected_uniform_bracket_kind(&self) -> Option<String> {
        let mut kinds = Vec::new();
        for object in self.selected_scene_objects() {
            collect_bracket_kinds(object, &mut kinds);
        }
        uniform_value(kinds)
    }

    fn selection_contains_only_bracket_targets(&self) -> bool {
        let selected = self.selected_scene_objects();
        !selected.is_empty() && selected.into_iter().all(scene_object_is_bracket_target)
    }

    fn selection_contains_only_orbitals(&self) -> bool {
        let selected = self.selected_scene_objects();
        !selected.is_empty()
            && selected.into_iter().all(|object| {
                object.object_type == "shape"
                    && payload_string(object, "kind").as_deref() == Some("orbital")
            })
    }

    fn selected_uniform_line_style(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| {
                    matches!(
                        object.kind(),
                        crate::SceneObjectKind::Line | crate::SceneObjectKind::Curve
                    )
                })
                .map(|object| line_object_style(&self.state.document, object))
                .collect(),
        )
    }

    fn selected_uniform_arrow_endpoint(&self, endpoint: &str) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "line")
                .map(|object| {
                    object
                        .payload
                        .extra
                        .get("arrowHead")
                        .and_then(|arrow| arrow.get(endpoint))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("none")
                        .to_string()
                })
                .collect(),
        )
    }

    fn selected_uniform_arrow_kind(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "line")
                .map(|object| {
                    object
                        .payload
                        .extra
                        .get("arrowHead")
                        .and_then(|arrow| arrow.get("kind"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("solid")
                        .to_string()
                })
                .collect(),
        )
    }

    fn selected_uniform_arrow_head_size(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "line")
                .map(arrow_object_head_size_name)
                .collect(),
        )
    }

    fn selected_uniform_arrow_curve(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "line")
                .map(|object| {
                    let curve = object
                        .payload
                        .extra
                        .get("arrowHead")
                        .and_then(|arrow| arrow.get("curve"))
                        .and_then(JsonValue::as_f64)
                        .unwrap_or(0.0)
                        .abs();
                    if curve >= 260.0 {
                        "270"
                    } else if curve >= 150.0 {
                        "180"
                    } else if curve >= 105.0 {
                        "120"
                    } else if curve >= 60.0 {
                        "90"
                    } else {
                        "none"
                    }
                    .to_string()
                })
                .collect(),
        )
    }

    fn selected_uniform_arrow_no_go(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "line")
                .map(|object| {
                    object
                        .payload
                        .extra
                        .get("arrowHead")
                        .and_then(|arrow| arrow.get("noGo"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("none")
                        .to_string()
                })
                .collect(),
        )
    }

    fn selected_uniform_bond_style(&self) -> Option<String> {
        uniform_value(
            self.selected_bonds()
                .into_iter()
                .map(bond_style_key)
                .collect(),
        )
    }

    fn selected_uniform_orbital_template(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "shape")
                .filter(|object| payload_string(object, "kind").as_deref() == Some("orbital"))
                .map(|object| {
                    payload_string(object, "orbitalTemplate").unwrap_or_else(|| "s".to_string())
                })
                .collect(),
        )
    }

    fn selected_uniform_orbital_style(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "shape")
                .filter(|object| payload_string(object, "kind").as_deref() == Some("orbital"))
                .map(|object| {
                    payload_string(object, "orbitalStyle").unwrap_or_else(|| "hollow".to_string())
                })
                .collect(),
        )
    }

    fn selected_uniform_orbital_phase(&self) -> Option<String> {
        uniform_value(
            self.selected_scene_objects()
                .into_iter()
                .filter(|object| object.object_type == "shape")
                .filter(|object| payload_string(object, "kind").as_deref() == Some("orbital"))
                .map(|object| {
                    payload_string(object, "orbitalPhase").unwrap_or_else(|| "plus".to_string())
                })
                .collect(),
        )
    }

    fn selected_uniform_text_font_family(&self) -> Option<String> {
        let mut values = Vec::new();
        for object in self.selected_text_objects() {
            values.push(text_object_font_family(object));
        }
        for node in self.selected_label_nodes() {
            if let Some(label) = &node.label {
                values.push(label_font_family(label));
            }
        }
        uniform_value(values)
    }

    fn selected_uniform_text_font_size(&self) -> Option<f64> {
        let mut values = Vec::new();
        for object in self.selected_text_objects() {
            values.push(normalize_toolbar_font_size(text_object_font_size(object)));
        }
        for node in self.selected_label_nodes() {
            if let Some(label) = &node.label {
                values.push(normalize_toolbar_font_size(label_font_size(label)));
            }
        }
        uniform_value(values)
    }

    fn selected_uniform_text_align(&self) -> Option<String> {
        let mut values = Vec::new();
        for object in self.selected_text_objects() {
            values.push(
                object
                    .payload
                    .extra
                    .get("align")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("left")
                    .to_string(),
            );
        }
        for node in self.selected_label_nodes() {
            if let Some(label) = &node.label {
                values.push(label.align.as_deref().unwrap_or("left").to_string());
            }
        }
        uniform_value(values)
    }

    fn selected_uniform_text_line_height(&self) -> Option<f64> {
        let mut values: Vec<Option<f64>> = Vec::new();
        for object in self.selected_text_objects() {
            values.push(Some(
                object
                    .payload
                    .extra
                    .get("lineHeight")
                    .and_then(JsonValue::as_f64)
                    .unwrap_or(crate::DEFAULT_TEXT_LINE_HEIGHT_PT),
            ));
        }
        for node in self.selected_label_nodes() {
            if node.label.is_some() {
                values.push(None);
            }
        }
        uniform_value(values).flatten().filter(|value| *value > 0.0)
    }

    fn selected_text_style_state(&self) -> TextStyleState {
        let mut bold = Vec::new();
        let mut italic = Vec::new();
        let mut underline = Vec::new();
        let mut outline = Vec::new();
        let mut shadow = Vec::new();
        let mut superscript = Vec::new();
        let mut subscript = Vec::new();
        let mut formula = Vec::new();
        for object in self.selected_text_objects() {
            push_json_run_flags(
                text_object_runs(object),
                text_object_plain_text(object),
                &mut bold,
                &mut italic,
                &mut underline,
                &mut outline,
                &mut shadow,
                &mut superscript,
                &mut subscript,
                &mut formula,
            );
        }
        for node in self.selected_label_nodes() {
            if let Some(label) = &node.label {
                push_label_run_flags(
                    label,
                    &mut bold,
                    &mut italic,
                    &mut underline,
                    &mut outline,
                    &mut shadow,
                    &mut superscript,
                    &mut subscript,
                    &mut formula,
                );
            }
        }
        TextStyleState {
            bold: uniform_value(bold),
            italic: uniform_value(italic),
            underline: uniform_value(underline),
            outline: uniform_value(outline),
            shadow: uniform_value(shadow),
            superscript: uniform_value(superscript),
            subscript: uniform_value(subscript),
            formula: uniform_value(formula),
        }
    }
}

fn label_recognition_status(node: &Node) -> Option<&str> {
    node.meta
        .get("labelRecognition")
        .or_else(|| {
            node.label
                .as_ref()
                .and_then(|label| label.meta.get("labelRecognition"))
        })
        .and_then(|value| value.get("status"))
        .and_then(JsonValue::as_str)
}

fn label_recognition_expansion_complete(node: &Node) -> Option<bool> {
    node.meta
        .get("labelRecognition")
        .or_else(|| {
            node.label
                .as_ref()
                .and_then(|label| label.meta.get("labelRecognition"))
        })
        .and_then(|value| value.get("expansion"))
        .and_then(|value| value.get("complete"))
        .and_then(JsonValue::as_bool)
}

fn separator() -> JsonValue {
    json!({ "type": "separator" })
}

fn chemical_analysis_submenu() -> JsonValue {
    submenu(
        "Chemical Analysis",
        vec![
            item("SMILES", "chemical-copy", "smiles"),
            item("InChI", "chemical-copy", "inchi"),
            item("InChIKey", "chemical-copy", "inchi-key"),
        ],
    )
}

fn nmr_prediction_submenu() -> JsonValue {
    submenu(
        "NMR Prediction",
        vec![
            item("Generate ¹H NMR Spectrum", "nmr-predict", "1H"),
            item("Generate ¹³C NMR Spectrum", "nmr-predict", "13C"),
        ],
    )
}

fn item(label: &str, command: &str, value: impl Into<String>) -> JsonValue {
    let value = value.into();
    if value.is_empty() {
        json!({ "label": label, "command": command })
    } else {
        json!({ "label": label, "command": command, "value": value })
    }
}

fn atom_property_item(label: &str, property: &str, value: &str, checked: bool) -> JsonValue {
    json!({
        "label": label,
        "command": "atom-property",
        "value": format!("{property}:{value}"),
        "checked": checked
    })
}

fn bond_property_item(label: &str, property: &str, value: &str, checked: bool) -> JsonValue {
    json!({
        "label": label,
        "command": "bond-property",
        "value": format!("{property}:{value}"),
        "checked": checked
    })
}

fn bond_visibility_menu(label: &str, property: &str, current: Option<Option<bool>>) -> JsonValue {
    json!({
        "label": label,
        "submenu": [
            bond_property_item("Inherit Document Setting", property, "inherit", current == Some(None)),
            bond_property_item("Show", property, "true", current == Some(Some(true))),
            bond_property_item("Hide", property, "false", current == Some(Some(false)))
        ]
    })
}

fn uniform_node_value<T, F>(nodes: Vec<&Node>, mut value: F) -> Option<T>
where
    T: Clone + PartialEq,
    F: FnMut(&Node) -> T,
{
    let mut nodes = nodes.into_iter();
    let first = value(nodes.next()?);
    nodes.all(|node| value(node) == first).then_some(first)
}

fn checked_item(label: &str, command: &str, value: &str, checked: bool) -> JsonValue {
    if value.is_empty() {
        json!({ "label": label, "command": command, "checked": checked })
    } else {
        json!({ "label": label, "command": command, "value": value, "checked": checked })
    }
}

fn submenu(label: &str, children: Vec<JsonValue>) -> JsonValue {
    json!({ "label": label, "submenu": children })
}

fn color_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Color",
        vec![
            checked_item("Black", "color", "#000000", current == Some("#000000")),
            checked_item("Red", "color", "#ff0000", current == Some("#ff0000")),
            checked_item("Blue", "color", "#0000ff", current == Some("#0000ff")),
            checked_item("Green", "color", "#008000", current == Some("#008000")),
            checked_item("Yellow", "color", "#ffff00", current == Some("#ffff00")),
            checked_item("Orange", "color", "#ffa500", current == Some("#ffa500")),
            checked_item("Purple", "color", "#800080", current == Some("#800080")),
            checked_item("Gray", "color", "#808080", current == Some("#808080")),
            item("Other...", "color-other", ""),
        ],
    )
}

fn molecular_color_menu(
    label: &str,
    command: &str,
    other_command: &str,
    remove_command: &str,
    current: Option<&str>,
) -> JsonValue {
    submenu(
        label,
        vec![
            checked_item("Black", command, "#000000", current == Some("#000000")),
            checked_item("Red", command, "#ff0000", current == Some("#ff0000")),
            checked_item("Yellow", command, "#ffff00", current == Some("#ffff00")),
            checked_item("Green", command, "#00ff00", current == Some("#00ff00")),
            checked_item("Cyan", command, "#00ffff", current == Some("#00ffff")),
            checked_item("Blue", command, "#0000ff", current == Some("#0000ff")),
            checked_item("Magenta", command, "#ff00ff", current == Some("#ff00ff")),
            separator(),
            item("Other...", other_command, ""),
            separator(),
            item("Remove", remove_command, ""),
        ],
    )
}

fn group_menu(has_group: bool, scene_count: usize) -> JsonValue {
    submenu(
        "Group",
        vec![
            json!({"label": "Group", "command": "group", "disabled": scene_count < 2}),
            json!({"label": "Ungroup", "command": "ungroup", "disabled": !has_group}),
        ],
    )
}

fn order_subitems_flat() -> JsonValue {
    submenu(
        "Order",
        vec![
            item("Bring Forward", "order", "bring-forward"),
            item("Send Backward", "order", "send-backward"),
            item("Bring to Front", "order", "bring-front"),
            item("Send to Back", "order", "send-back"),
        ],
    )
}

fn transform_subitems_flat(include_flip: bool) -> JsonValue {
    let mut children = Vec::new();
    if include_flip {
        children.push(item("Flip Horizontal", "arrange", "flip-h"));
        children.push(item("Flip Vertical", "arrange", "flip-v"));
    }
    children.push(item("Rotate...", "rotate-dialog", ""));
    children.push(item("Scale...", "scale-dialog", ""));
    submenu("Transform", children)
}

fn shape_style_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Shape Style",
        vec![
            checked_item("Plain", "shape-style", "plain", current == Some("plain")),
            checked_item("Dashed", "shape-style", "dashed", current == Some("dashed")),
            checked_item("Filled", "shape-style", "filled", current == Some("filled")),
            checked_item("Shaded", "shape-style", "shaded", current == Some("shaded")),
            checked_item("Faded", "shape-style", "faded", current == Some("faded")),
            checked_item(
                "Shadowed",
                "shape-style",
                "shadowed",
                current == Some("shadowed"),
            ),
        ],
    )
}

fn bracket_type_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Bracket Type",
        vec![
            checked_item(
                "Parentheses",
                "bracket-kind",
                "round",
                current == Some("round"),
            ),
            checked_item(
                "Square Brackets",
                "bracket-kind",
                "square",
                current == Some("square"),
            ),
            checked_item("Braces", "bracket-kind", "curly", current == Some("curly")),
        ],
    )
}

fn line_style_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Line Style",
        vec![
            checked_item("Plain", "line-style", "plain", current == Some("plain")),
            checked_item("Dashed", "line-style", "dashed", current == Some("dashed")),
            checked_item("Bold", "line-style", "bold", current == Some("bold")),
        ],
    )
}

fn arrow_type_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Arrow Type",
        vec![
            checked_item(
                "Solid",
                "arrow-property",
                "variant:solid",
                current == Some("solid"),
            ),
            checked_item(
                "Curved",
                "arrow-property",
                "variant:curved",
                current == Some("curved"),
            ),
            checked_item(
                "Mirrored Curved",
                "arrow-property",
                "variant:curved-mirror",
                current == Some("curved-mirror"),
            ),
            checked_item(
                "Hollow",
                "arrow-property",
                "variant:hollow",
                current == Some("hollow"),
            ),
            checked_item(
                "Open Hollow",
                "arrow-property",
                "variant:open",
                current == Some("open"),
            ),
            checked_item(
                "Equilibrium",
                "arrow-property",
                "variant:equilibrium",
                current == Some("equilibrium"),
            ),
            checked_item(
                "Unequal Equilibrium",
                "arrow-property",
                "variant:unequal-equilibrium",
                current == Some("unequal-equilibrium"),
            ),
        ],
    )
}

fn arrow_head_size_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Arrow Head Size",
        vec![
            checked_item(
                "Small",
                "arrow-property",
                "headSize:small",
                current == Some("small"),
            ),
            checked_item(
                "Medium",
                "arrow-property",
                "headSize:medium",
                current == Some("medium"),
            ),
            checked_item(
                "Large",
                "arrow-property",
                "headSize:large",
                current == Some("large"),
            ),
        ],
    )
}

fn arrow_curve_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Arrow Curve",
        vec![
            checked_item(
                "90 degrees",
                "arrow-property",
                "curve:90",
                current == Some("90"),
            ),
            checked_item(
                "120 degrees",
                "arrow-property",
                "curve:120",
                current == Some("120"),
            ),
            checked_item(
                "180 degrees",
                "arrow-property",
                "curve:180",
                current == Some("180"),
            ),
            checked_item(
                "270 degrees",
                "arrow-property",
                "curve:270",
                current == Some("270"),
            ),
        ],
    )
}

fn arrow_no_go_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "No-Go Mark",
        vec![
            checked_item(
                "None",
                "arrow-property",
                "noGo:none",
                current == Some("none"),
            ),
            checked_item(
                "Cross",
                "arrow-property",
                "noGo:cross",
                current == Some("cross"),
            ),
            checked_item(
                "Double Slash",
                "arrow-property",
                "noGo:hash",
                current == Some("hash"),
            ),
        ],
    )
}

fn arrowheads_menu(head: Option<&str>, tail: Option<&str>) -> JsonValue {
    submenu(
        "Arrowheads",
        vec![
            checked_item(
                "Full Arrow at Start",
                "arrow-endpoint",
                "tail:full",
                tail == Some("full"),
            ),
            checked_item(
                "Full Arrow at End",
                "arrow-endpoint",
                "head:full",
                head == Some("full"),
            ),
            checked_item(
                "Half Arrow at Start Left",
                "arrow-endpoint",
                "tail:left",
                matches!(tail, Some("half-left" | "left")),
            ),
            checked_item(
                "Half Arrow at Start Right",
                "arrow-endpoint",
                "tail:right",
                matches!(tail, Some("half-right" | "right")),
            ),
            checked_item(
                "Half Arrow at End Left",
                "arrow-endpoint",
                "head:left",
                matches!(head, Some("half-left" | "left")),
            ),
            checked_item(
                "Half Arrow at End Right",
                "arrow-endpoint",
                "head:right",
                matches!(head, Some("half-right" | "right")),
            ),
        ],
    )
}

fn bond_type_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Bond Type",
        vec![
            submenu(
                "Single",
                vec![
                    checked_item(
                        "Plain",
                        "bond-style",
                        "single-plain",
                        current == Some("single-plain"),
                    ),
                    checked_item(
                        "Dashed",
                        "bond-style",
                        "single-dashed",
                        current == Some("single-dashed"),
                    ),
                    checked_item(
                        "Hashed",
                        "bond-style",
                        "single-hashed",
                        current == Some("single-hashed"),
                    ),
                    checked_item(
                        "Hashed Wedged",
                        "bond-style",
                        "single-hashed-wedged",
                        current == Some("single-hashed-wedged"),
                    ),
                    checked_item(
                        "Bold",
                        "bond-style",
                        "single-bold",
                        current == Some("single-bold"),
                    ),
                    checked_item(
                        "Bold Wedged",
                        "bond-style",
                        "single-bold-wedged",
                        current == Some("single-bold-wedged"),
                    ),
                    checked_item(
                        "Hollow Wedged",
                        "bond-style",
                        "single-hollow-wedged",
                        current == Some("single-hollow-wedged"),
                    ),
                    checked_item(
                        "Wavy",
                        "bond-style",
                        "single-wavy",
                        current == Some("single-wavy"),
                    ),
                ],
            ),
            submenu(
                "Double",
                vec![
                    checked_item(
                        "Left",
                        "bond-style",
                        "double-left",
                        current == Some("double-left"),
                    ),
                    checked_item(
                        "Right",
                        "bond-style",
                        "double-right",
                        current == Some("double-right"),
                    ),
                    checked_item(
                        "Center",
                        "bond-style",
                        "double-center",
                        current == Some("double-center"),
                    ),
                    checked_item(
                        "Bold",
                        "bond-style",
                        "double-bold",
                        current == Some("double-bold"),
                    ),
                    checked_item(
                        "Dashed",
                        "bond-style",
                        "double-dashed",
                        current == Some("double-dashed"),
                    ),
                    checked_item(
                        "Double Dashed",
                        "bond-style",
                        "double-double-dashed",
                        current == Some("double-double-dashed"),
                    ),
                ],
            ),
            submenu(
                "Triple",
                vec![checked_item(
                    "Plain",
                    "bond-style",
                    "triple-plain",
                    current == Some("triple-plain"),
                )],
            ),
        ],
    )
}

fn orbital_template_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Orbital Template",
        vec![
            checked_item("s", "orbital-template", "s", current == Some("s")),
            checked_item("p", "orbital-template", "p", current == Some("p")),
            checked_item("dxy", "orbital-template", "dxy", current == Some("dxy")),
            checked_item("oval", "orbital-template", "oval", current == Some("oval")),
            checked_item(
                "hybrid",
                "orbital-template",
                "hybrid",
                current == Some("hybrid"),
            ),
            checked_item("dz2", "orbital-template", "dz2", current == Some("dz2")),
            checked_item("lobe", "orbital-template", "lobe", current == Some("lobe")),
        ],
    )
}

fn orbital_style_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Orbital Style",
        vec![
            checked_item(
                "Hollow",
                "orbital-style",
                "hollow",
                current == Some("hollow"),
            ),
            checked_item(
                "Filled",
                "orbital-style",
                "filled",
                current == Some("filled"),
            ),
            checked_item(
                "Shaded",
                "orbital-style",
                "shaded",
                current == Some("shaded"),
            ),
        ],
    )
}

fn orbital_phase_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Orbital Phase",
        vec![
            checked_item("Plus", "orbital-phase", "plus", current == Some("plus")),
            checked_item("Minus", "orbital-phase", "minus", current == Some("minus")),
        ],
    )
}

fn text_font_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Font",
        [
            "Arial",
            "Arial Narrow",
            "Arial Black",
            "Helvetica",
            "TeX Gyre Heros",
            "Times New Roman",
            "Georgia",
            "Cambria",
            "Calibri",
            "Courier New",
            "Consolas",
            "Verdana",
            "Tahoma",
            "Trebuchet MS",
            "Symbol",
            "Segoe UI Symbol",
            "SimSun",
            "Noto Sans SC",
            "Noto Serif SC",
        ]
        .into_iter()
        .map(|font| {
            checked_item(
                font,
                "text-style",
                &format!("font-family:{font}"),
                current == Some(font),
            )
        })
        .collect(),
    )
}

fn text_size_menu(current: Option<f64>) -> JsonValue {
    let mut sizes = vec![5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 14.0, 16.0, 18.0, 24.0];
    if let Some(current) = current {
        if !sizes
            .iter()
            .any(|size| (*size - current).abs() < crate::EPSILON)
        {
            sizes.push(current);
            sizes.sort_by(|left, right| left.total_cmp(right));
        }
    }
    submenu(
        "Size",
        sizes
            .into_iter()
            .map(|size| {
                checked_item(
                    &format_toolbar_font_size(size),
                    "text-style",
                    &format!("font-size:{}", format_toolbar_font_size(size)),
                    current.is_some_and(|current| (current - size).abs() < crate::EPSILON),
                )
            })
            .collect(),
    )
}

fn text_style_menu(current: TextStyleState) -> JsonValue {
    submenu(
        "Style",
        vec![
            toggle_style_item("Bold", "bold", current.bold),
            toggle_style_item("Italic", "italic", current.italic),
            toggle_style_item("Underline", "underline", current.underline),
            toggle_style_item("Outline", "outline", current.outline),
            toggle_style_item("Shadow", "shadow", current.shadow),
            toggle_style_item("Superscript", "superscript", current.superscript),
            toggle_style_item("Subscript", "subscript", current.subscript),
            toggle_style_item("Formula", "formula", current.formula),
        ],
    )
}

fn text_alignment_menu(current: Option<&str>) -> JsonValue {
    submenu(
        "Alignment",
        vec![
            checked_item("Left", "text-style", "align:left", current == Some("left")),
            checked_item(
                "Center",
                "text-style",
                "align:center",
                current == Some("center"),
            ),
            checked_item(
                "Right",
                "text-style",
                "align:right",
                current == Some("right"),
            ),
            checked_item(
                "Justified",
                "text-style",
                "align:justify",
                current == Some("justify"),
            ),
        ],
    )
}

#[derive(Default)]
struct TextStyleState {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    outline: Option<bool>,
    shadow: Option<bool>,
    superscript: Option<bool>,
    subscript: Option<bool>,
    formula: Option<bool>,
}

fn toggle_style_item(label: &str, command: &str, current: Option<bool>) -> JsonValue {
    let checked = current == Some(true);
    checked_item(
        label,
        "text-style",
        &format!("{command}:{}", if checked { "off" } else { "on" }),
        checked,
    )
}

fn uniform_value<T>(values: Vec<T>) -> Option<T>
where
    T: PartialEq + Clone,
{
    let first = values.first()?.clone();
    values.iter().all(|value| *value == first).then_some(first)
}

fn style_color_for_object(document: &crate::ChemSemaDocument, object: &SceneObject) -> String {
    let style = object
        .style_ref
        .as_ref()
        .and_then(|style_ref| document.styles.get(style_ref));
    css_color_to_hex(
        payload_string(object, "fill")
            .or_else(|| payload_string(object, "stroke"))
            .or_else(|| style.and_then(|style| style_string(style, "fill")))
            .or_else(|| style.and_then(|style| style_string(style, "stroke")))
            .or_else(|| payload_string(object, "color"))
            .as_deref()
            .unwrap_or("#000000"),
    )
}

fn scene_object_is_bracket_target(object: &SceneObject) -> bool {
    object.object_type == "bracket"
        || (object.object_type == "group"
            && object.meta.get("kind").and_then(JsonValue::as_str) == Some("bracket-group"))
}

fn collect_bracket_kinds(object: &SceneObject, kinds: &mut Vec<String>) {
    if object.object_type == "bracket" {
        kinds.push(
            object
                .payload
                .extra
                .get("kind")
                .and_then(JsonValue::as_str)
                .unwrap_or("round")
                .to_string(),
        );
        return;
    }
    if scene_object_is_bracket_target(object) {
        for child in &object.children {
            collect_bracket_kinds(child, kinds);
        }
    }
}

fn collect_visible_bracket_colors(
    document: &crate::ChemSemaDocument,
    object: &SceneObject,
    colors: &mut Vec<String>,
) {
    if object.object_type == "bracket" {
        colors.push(style_color_for_object(document, object));
        return;
    }
    if scene_object_is_bracket_target(object) {
        for child in &object.children {
            collect_visible_bracket_colors(document, child, colors);
        }
    } else {
        colors.push(style_color_for_object(document, object));
    }
}

fn shape_style_for_object(document: &crate::ChemSemaDocument, object: &SceneObject) -> String {
    let style = object
        .style_ref
        .as_ref()
        .and_then(|style_ref| document.styles.get(style_ref));
    if style.is_some_and(|style| truthy_field(style, "shadow") || truthy_field(style, "shadowed")) {
        return "shadowed".to_string();
    }
    if style.is_some_and(|style| truthy_field(style, "faded")) {
        return "faded".to_string();
    }
    if style.is_some_and(|style| truthy_field(style, "shaded")) {
        return "shaded".to_string();
    }
    if style.is_some_and(|style| {
        style.get("fill").is_some_and(|value| !value.is_null())
            && style.get("stroke").is_none_or(|value| value.is_null())
    }) {
        return "filled".to_string();
    }
    if style.is_some_and(|style| {
        style
            .get("dashArray")
            .and_then(JsonValue::as_array)
            .is_some_and(|items| !items.is_empty())
    }) {
        return "dashed".to_string();
    }
    "plain".to_string()
}

fn line_object_style(document: &crate::ChemSemaDocument, object: &SceneObject) -> String {
    let style = object
        .style_ref
        .as_ref()
        .and_then(|style_ref| document.styles.get(style_ref));
    if object
        .payload
        .extra
        .get("arrowHead")
        .and_then(|arrow| arrow.get("bold"))
        .and_then(JsonValue::as_bool)
        == Some(true)
    {
        return "bold".to_string();
    }
    if style.is_some_and(|style| {
        style
            .get("dashArray")
            .and_then(JsonValue::as_array)
            .is_some_and(|items| !items.is_empty())
    }) {
        return "dashed".to_string();
    }
    "plain".to_string()
}

fn arrow_object_head_size_name(object: &SceneObject) -> String {
    let arrow = object.payload.extra.get("arrowHead");
    let kind = arrow
        .and_then(|value| value.get("kind"))
        .and_then(JsonValue::as_str)
        .unwrap_or("solid");
    let bold = arrow
        .and_then(|value| value.get("bold"))
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let length = arrow
        .and_then(|value| value.get("length"))
        .and_then(JsonValue::as_f64)
        .unwrap_or(10.0)
        / if bold { 2.0 } else { 1.0 };
    if matches!(kind, "hollow" | "open") {
        if length >= 9.0 {
            "large"
        } else {
            "small"
        }
    } else if length >= 18.0 {
        "large"
    } else if length >= 12.5 {
        "medium"
    } else {
        "small"
    }
    .to_string()
}

fn bond_style_key(bond: &Bond) -> String {
    if bond
        .meta
        .get("contextMenuBondStyle")
        .and_then(JsonValue::as_str)
        == Some("single-wavy")
    {
        return "single-wavy".to_string();
    }
    if bond.order == 3 {
        return "triple-plain".to_string();
    }
    if bond.order == 2 {
        let placement = bond
            .double
            .as_ref()
            .map(|double| double.placement)
            .unwrap_or(DoubleBondPlacement::Center);
        if bond.line_styles.left == BondLinePattern::Dashed
            && bond.line_styles.right == BondLinePattern::Dashed
        {
            return "double-double-dashed".to_string();
        }
        if bond.line_styles.main == BondLinePattern::Dashed {
            return "double-dashed".to_string();
        }
        if bond.line_weights.main == BondLineWeight::Bold {
            return "double-bold".to_string();
        }
        return match placement {
            DoubleBondPlacement::Left => "double-left",
            DoubleBondPlacement::Right => "double-right",
            DoubleBondPlacement::Center => "double-center",
        }
        .to_string();
    }
    if bond.line_styles.main == BondLinePattern::Hash {
        return "single-hashed".to_string();
    }
    let stereo = bond
        .stereo
        .as_ref()
        .map(|stereo| stereo.kind.as_str())
        .unwrap_or("");
    if stereo.contains("hashed") {
        return "single-hashed-wedged".to_string();
    }
    if stereo.contains("hollow-wedge") {
        return "single-hollow-wedged".to_string();
    }
    if stereo.contains("wedge") {
        return "single-bold-wedged".to_string();
    }
    if bond.line_weights.main == BondLineWeight::Bold {
        return "single-bold".to_string();
    }
    if bond.line_styles.main == BondLinePattern::Dashed {
        return "single-dashed".to_string();
    }
    "single-plain".to_string()
}

fn text_object_runs(object: &SceneObject) -> Vec<&JsonValue> {
    object
        .payload
        .extra
        .get("sourceRuns")
        .and_then(JsonValue::as_array)
        .filter(|runs| !runs.is_empty())
        .or_else(|| {
            object
                .payload
                .extra
                .get("runs")
                .and_then(JsonValue::as_array)
        })
        .map(|runs| runs.iter().collect())
        .unwrap_or_default()
}

fn text_object_plain_text(object: &SceneObject) -> String {
    object
        .payload
        .extra
        .get("text")
        .and_then(JsonValue::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            text_object_runs(object)
                .into_iter()
                .filter_map(|run| run.get("text").and_then(JsonValue::as_str))
                .collect()
        })
}

fn text_object_font_family(object: &SceneObject) -> String {
    payload_string(object, "fontFamily")
        .or_else(|| {
            text_object_runs(object)
                .first()
                .and_then(|run| run.get("fontFamily"))
                .and_then(JsonValue::as_str)
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| "Arial".to_string())
}

fn text_object_font_size(object: &SceneObject) -> f64 {
    payload_number(object, "fontSize")
        .or_else(|| {
            text_object_runs(object)
                .first()
                .and_then(|run| run.get("fontSize"))
                .and_then(JsonValue::as_f64)
        })
        .unwrap_or(crate::DEFAULT_TEXT_FONT_SIZE_PT)
}

fn label_runs(label: &NodeLabel) -> Vec<&LabelRun> {
    if !label.runs.is_empty() {
        return label.runs.iter().collect();
    }
    label.line_runs.iter().flatten().collect()
}

fn label_font_family(label: &NodeLabel) -> String {
    label
        .font_family
        .clone()
        .or_else(|| {
            label_runs(label)
                .first()
                .and_then(|run| run.font_family.clone())
        })
        .unwrap_or_else(|| "Arial".to_string())
}

fn label_font_size(label: &NodeLabel) -> f64 {
    label
        .font_size
        .or_else(|| label_runs(label).first().and_then(|run| run.font_size))
        .unwrap_or(crate::DEFAULT_TEXT_FONT_SIZE_PT)
}

#[allow(clippy::too_many_arguments)]
fn push_json_run_flags(
    runs: Vec<&JsonValue>,
    plain_text: String,
    bold: &mut Vec<bool>,
    italic: &mut Vec<bool>,
    underline: &mut Vec<bool>,
    outline: &mut Vec<bool>,
    shadow: &mut Vec<bool>,
    superscript: &mut Vec<bool>,
    subscript: &mut Vec<bool>,
    formula: &mut Vec<bool>,
) {
    if runs.is_empty() && !plain_text.is_empty() {
        bold.push(false);
        italic.push(false);
        underline.push(false);
        outline.push(false);
        shadow.push(false);
        superscript.push(false);
        subscript.push(false);
        formula.push(false);
        return;
    }
    for run in runs {
        bold.push(
            run.get("fontWeight")
                .and_then(JsonValue::as_u64)
                .unwrap_or(400)
                >= 600,
        );
        italic.push(
            run.get("fontStyle")
                .and_then(JsonValue::as_str)
                .unwrap_or("normal")
                == "italic",
        );
        underline.push(run.get("underline").and_then(JsonValue::as_bool) == Some(true));
        outline.push(run.get("outline").and_then(JsonValue::as_bool) == Some(true));
        shadow.push(run.get("shadow").and_then(JsonValue::as_bool) == Some(true));
        let script = run
            .get("script")
            .and_then(JsonValue::as_str)
            .unwrap_or("normal");
        superscript.push(script == "superscript");
        subscript.push(script == "subscript");
        formula.push(script == "chemical");
    }
}

#[allow(clippy::too_many_arguments)]
fn push_label_run_flags(
    label: &NodeLabel,
    bold: &mut Vec<bool>,
    italic: &mut Vec<bool>,
    underline: &mut Vec<bool>,
    outline: &mut Vec<bool>,
    shadow: &mut Vec<bool>,
    superscript: &mut Vec<bool>,
    subscript: &mut Vec<bool>,
    formula: &mut Vec<bool>,
) {
    let runs = label_runs(label);
    if runs.is_empty() && !label.text.is_empty() {
        bold.push(false);
        italic.push(false);
        underline.push(false);
        outline.push(false);
        shadow.push(false);
        superscript.push(false);
        subscript.push(false);
        formula.push(false);
        return;
    }
    for run in runs {
        bold.push(run.font_weight.unwrap_or(400) >= 600);
        italic.push(run.font_style.as_deref().unwrap_or("normal") == "italic");
        underline.push(run.underline.unwrap_or(false));
        outline.push(run.outline.unwrap_or(false));
        shadow.push(run.shadow.unwrap_or(false));
        let script = run.script.as_deref().unwrap_or("normal");
        superscript.push(script == "superscript");
        subscript.push(script == "subscript");
        formula.push(script == "chemical");
    }
}

fn payload_string(object: &SceneObject, key: &str) -> Option<String> {
    object
        .payload
        .extra
        .get(key)
        .and_then(JsonValue::as_str)
        .map(ToString::to_string)
}

fn payload_number(object: &SceneObject, key: &str) -> Option<f64> {
    object.payload.extra.get(key).and_then(JsonValue::as_f64)
}

fn style_string(style: &JsonValue, key: &str) -> Option<String> {
    style
        .get(key)
        .filter(|value| !value.is_null())
        .and_then(JsonValue::as_str)
        .map(ToString::to_string)
}

fn truthy_field(style: &JsonValue, key: &str) -> bool {
    style.get(key).and_then(JsonValue::as_bool) == Some(true)
}

fn css_color_to_hex(value: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    if let Some(hex) = normalize_hex_color(&value) {
        return hex;
    }
    if let Some(hex) = rgb_color_to_hex(&value) {
        return hex;
    }
    match value.as_str() {
        "black" => "#000000",
        "red" => "#ff0000",
        "blue" => "#0000ff",
        "green" => "#008000",
        "yellow" => "#ffff00",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "gray" | "grey" => "#808080",
        _ => value.as_str(),
    }
    .to_string()
}

fn normalize_hex_color(value: &str) -> Option<String> {
    let hex = value.strip_prefix('#')?;
    if hex.len() == 3 && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        let mut out = String::from("#");
        for ch in hex.chars() {
            out.push(ch);
            out.push(ch);
        }
        return Some(out);
    }
    if hex.len() >= 6 && hex.chars().take(6).all(|ch| ch.is_ascii_hexdigit()) {
        return Some(format!("#{}", &hex[..6]));
    }
    None
}

fn rgb_color_to_hex(value: &str) -> Option<String> {
    let inner = value
        .strip_prefix("rgb(")
        .and_then(|value| value.strip_suffix(')'))
        .or_else(|| {
            value
                .strip_prefix("rgba(")
                .and_then(|value| value.strip_suffix(')'))
        })?;
    let parts: Vec<u8> = inner
        .split(',')
        .take(3)
        .map(|part| {
            part.trim()
                .parse::<f64>()
                .ok()
                .map(|value| value.round() as i32)
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .map(|value| value.clamp(0, 255) as u8)
        .collect();
    (parts.len() == 3).then(|| format!("#{:02x}{:02x}{:02x}", parts[0], parts[1], parts[2]))
}

fn normalize_toolbar_font_size(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        return 10.0;
    }
    let rounded = value.round();
    if (value - rounded).abs() < 0.05 {
        return rounded;
    }
    (value * 10.0).round() / 10.0
}

fn format_toolbar_font_size(value: f64) -> String {
    let normalized = normalize_toolbar_font_size(value);
    if (normalized - normalized.round()).abs() < crate::EPSILON {
        format!("{}", normalized.round() as i64)
    } else {
        format!("{normalized:.1}")
    }
}

use super::*;

impl Engine {
    pub fn execute_command_json(&mut self, command_json: &str) -> Result<String, String> {
        let command: EditorCommand =
            serde_json::from_str(command_json).map_err(|error| error.to_string())?;
        let result = self.execute_command(command)?;
        serde_json::to_string(&result).map_err(|error| error.to_string())
    }

    pub(super) fn execute_immediate_command(
        &mut self,
        command: EditorCommand,
    ) -> Result<CommandResult, String> {
        match command.clone() {
            EditorCommand::LoadDocument {
                format,
                content,
                bytes,
            } => self.execute_load_document_command(command, format, &content, &bytes),
            EditorCommand::ExportDocument { format } => {
                self.execute_export_document_command(command, format)
            }
            EditorCommand::ConvertDocument {
                from,
                to,
                content,
                bytes,
            } => self.execute_convert_document_command(command, from, to, &content, &bytes),
            EditorCommand::InspectDocument { include } => {
                Ok(self
                    .readonly_command_result(Some(command), self.inspect_document_output(&include)))
            }
            EditorCommand::ChemicalAnalysis { format, targets } => {
                let output = self.chemical_analysis_output(format, &targets)?;
                Ok(self.readonly_command_result(Some(command), output))
            }
            EditorCommand::SelectTargets { targets } => {
                let changed = self.select_targets_direct(&targets);
                Ok(self
                    .readonly_command_result(Some(command), self.selection_command_output(changed)))
            }
            EditorCommand::SelectByType { kind } => {
                let changed = self.select_by_type(&kind);
                Ok(self
                    .readonly_command_result(Some(command), self.selection_command_output(changed)))
            }
            EditorCommand::InvertSelection => {
                let changed = self.invert_selection();
                Ok(self
                    .readonly_command_result(Some(command), self.selection_command_output(changed)))
            }
            EditorCommand::SelectAll => {
                let changed = self.select_all();
                Ok(self
                    .readonly_command_result(Some(command), self.selection_command_output(changed)))
            }
            EditorCommand::ClearSelection => {
                let changed = self.clear_selection();
                Ok(self
                    .readonly_command_result(Some(command), self.selection_command_output(changed)))
            }
            EditorCommand::PlanBond {
                begin,
                cursor,
                angle,
                bond_length,
                order,
                variant,
            } => {
                let output = self.plan_bond_command_output(
                    begin,
                    cursor,
                    angle,
                    bond_length,
                    order,
                    variant,
                );
                Ok(self.readonly_command_result(Some(command), output))
            }
            EditorCommand::PlanTemplate {
                template,
                x,
                y,
                anchor,
                bond_id,
                cursor,
                angle,
                bond_length,
                side,
            } => {
                let output = self.plan_template_command_output(
                    template,
                    x,
                    y,
                    anchor,
                    bond_id,
                    cursor,
                    angle,
                    bond_length,
                    side,
                )?;
                Ok(self.readonly_command_result(Some(command), output))
            }
            _ => unreachable!("immediate commands are classified before dispatch"),
        }
    }

    pub(super) fn execute_creation_command(
        &mut self,
        command: EditorCommand,
    ) -> Result<bool, String> {
        let changed = match command.clone() {
            EditorCommand::InsertSmiles { smiles, x, y }
            | EditorCommand::PasteSmiles { smiles, x, y } => {
                let avoid_overlap = matches!(command, EditorCommand::PasteSmiles { .. });
                let molecule =
                    chemsema_chemistry::parse_smiles(&smiles).map_err(|error| error.to_string())?;
                self.with_command(command, |engine| {
                    engine.insert_smiles_untracked(&molecule, &smiles, Point::new(x, y), avoid_overlap)
                })
            }
            EditorCommand::AddBond {
                begin,
                end,
                order,
                variant,
                wide_end,
                double_placement,
                double,
                line_weights,
                stroke,
                endpoint_attachments,
            } => {
                let previous_tool = self.state.tool.clone();
                self.state.tool.bond_variant = variant;
                let changed = self.add_bond_between_with_style_override(
                    bond_anchor_from_command(begin),
                    bond_anchor_from_command(end),
                    order,
                    wide_end,
                    command_double_bond_override(double_placement, double),
                    line_weights,
                    stroke,
                    endpoint_attachments,
                );
                self.state.tool = previous_tool;
                changed
            }
            EditorCommand::AddArrow {
                begin,
                end,
                variant,
                head_size,
                curve,
                head_style,
                tail_style,
                head,
                tail,
                bold,
                no_go,
            } => {
                let previous_tool = self.state.tool.clone();
                self.state.tool.arrow_variant = variant;
                self.state.tool.arrow_head_size = head_size;
                self.state.tool.arrow_curve = curve;
                self.state.tool.arrow_head_style = head_style;
                self.state.tool.arrow_tail_style = tail_style;
                self.state.tool.arrow_head = head;
                self.state.tool.arrow_tail = tail;
                self.state.tool.arrow_bold = bold;
                self.state.tool.arrow_no_go = no_go;
                let changed = self
                    .add_arrow_between(point_from_command(&begin), point_from_command(&end))
                    .is_some();
                self.state.tool = previous_tool;
                changed
            }
            EditorCommand::AddShape {
                kind,
                style,
                color,
                begin,
                end,
            } => self.with_command(command, |engine| {
                let previous_tool = engine.state.tool.clone();
                engine.state.tool.shape_kind = kind;
                engine.state.tool.shape_style = style;
                engine.state.tool.shape_color = color;
                let start = point_from_command(&begin);
                let current = point_from_command(&end);
                let drag = ShapeDragState {
                    pointer_start: start,
                    start,
                    current,
                    anchor: ShapeDrawAnchor {
                        kind: ShapeDrawAnchorKind::Free,
                        point: start,
                        bounds: None,
                    },
                    has_dragged: start.distance(current) > crate::EPSILON,
                };
                let changed = engine.insert_shape_from_drag(&drag);
                engine.state.tool = previous_tool;
                changed
            }),
            EditorCommand::AddBioShape {
                kind,
                fill_type,
                line_type,
                color,
                begin,
                end,
            } => self.with_command(command, |engine| {
                let previous_tool = engine.state.tool.clone();
                engine.state.tool.active_tool = Tool::BioDraw;
                engine.state.tool.bio_draw_kind = kind.into();
                engine.state.tool.bio_shape_fill_type = fill_type;
                engine.state.tool.bio_shape_line_type = line_type;
                engine.state.tool.shape_color = color;
                let start = point_from_command(&begin);
                let current = point_from_command(&end);
                let drag = ShapeDragState {
                    pointer_start: start,
                    start,
                    current,
                    anchor: ShapeDrawAnchor {
                        kind: ShapeDrawAnchorKind::Free,
                        point: start,
                        bounds: None,
                    },
                    has_dragged: start.distance(current) > crate::EPSILON,
                };
                let changed = engine.insert_shape_from_drag(&drag);
                engine.state.tool = previous_tool;
                changed
            }),
            EditorCommand::AddTable {
                begin,
                end,
                rows,
                columns,
            } => self.with_command(command, |engine| {
                engine.insert_table(
                    point_from_command(&begin),
                    point_from_command(&end),
                    rows,
                    columns,
                )
            }),
            EditorCommand::AddBracket { kind, begin, end } => {
                self.with_command(command, |engine| {
                    let previous_tool = engine.state.tool.clone();
                    engine.state.tool.bracket_kind = kind;
                    let drag = BracketDragState {
                        start: point_from_command(&begin),
                        current: point_from_command(&end),
                        symbol_anchor: None,
                        has_dragged: true,
                    };
                    let changed = engine.insert_bracket_from_drag(&drag);
                    engine.state.tool = previous_tool;
                    changed
                })
            }
            EditorCommand::AddSymbol { kind, center } => self.with_command(command, |engine| {
                let previous_tool = engine.state.tool.clone();
                engine.state.tool.symbol_kind = kind;
                let changed = engine.insert_bracket_symbol(point_from_command(&center));
                engine.state.tool = previous_tool;
                changed
            }),
            EditorCommand::AddElement {
                symbol,
                atomic_number,
                center,
            } => self.with_command(command, |engine| {
                let previous_tool = engine.state.tool.clone();
                engine.state.tool.element_symbol = symbol;
                engine.state.tool.element_atomic_number = atomic_number;
                let changed = engine.insert_periodic_element(point_from_command(&center));
                engine.state.tool = previous_tool;
                changed
            }),
            EditorCommand::AddText { position, content } => {
                self.with_command(command, |engine| engine.add_text_direct(position, content))
            }
            EditorCommand::AddImage {
                mime_type,
                data_base64,
                pixel_width,
                pixel_height,
                position,
                width,
                height,
                source_name,
            } => self.with_command(command, |engine| {
                engine.add_image_direct(
                    &mime_type,
                    &data_base64,
                    pixel_width,
                    pixel_height,
                    position,
                    width,
                    height,
                    source_name.as_deref(),
                )
            }),
            EditorCommand::AddOrbital {
                template,
                style,
                phase,
                color,
                center,
                end,
            } => self.with_command(command, |engine| {
                let previous_tool = engine.state.tool.clone();
                engine.state.tool.orbital_template = template;
                engine.state.tool.orbital_style = style;
                engine.state.tool.orbital_phase = phase;
                engine.state.tool.orbital_color = color;
                let drag = OrbitalDragState {
                    anchor: point_from_command(&center),
                    current: point_from_command(&end),
                    has_dragged: true,
                };
                let changed = engine.insert_orbital_from_drag(&drag);
                engine.state.tool = previous_tool;
                changed
            }),
            _ => unreachable!("creation commands are classified before dispatch"),
        };
        Ok(changed)
    }

    pub(super) fn completed_command_result(&mut self, changed: bool) -> CommandResult {
        if !changed && self.last_command_result.is_none() {
            self.last_command_result = Some(self.unchanged_command_result());
        }
        self.last_command_result
            .clone()
            .unwrap_or_else(|| self.unchanged_command_result())
    }

    fn execute_selection_semantic_command(&mut self, command: EditorCommand) -> bool {
        match command {
            EditorCommand::SetInterpretChemicallyForSelection { enabled } => {
                self.set_interpret_chemically_for_selection(enabled)
            }
            EditorCommand::SetImplicitHydrogenCountForSelection { count } => {
                self.set_implicit_hydrogen_count_for_selection(count)
            }
            EditorCommand::SetAtomPropertyForSelection { property, value } => {
                self.set_atom_property_for_selection(&property, value.as_deref())
            }
            EditorCommand::SetBondPropertyForSelection { property, value } => {
                self.set_bond_property_for_selection(&property, value.as_deref())
            }
            EditorCommand::SetChemicalCheckForSelection { enabled } => {
                self.set_chemical_check_for_selection(enabled)
            }
            _ => unreachable!("selection semantic commands are classified before dispatch"),
        }
    }

    fn execute_relationship_command(&mut self, command: EditorCommand) -> bool {
        match command {
            EditorCommand::PasteAnalysisCaption { digits } => {
                self.paste_selection_analysis_caption(digits)
            }
            EditorCommand::ApplyChemicalProperty {
                property_id,
                property_type,
                value,
                is_active,
            } => self.with_command(
                EditorCommand::ApplyChemicalProperty {
                    property_id: property_id.clone(),
                    property_type: property_type.clone(),
                    value: value.clone(),
                    is_active,
                },
                |engine| {
                    engine.apply_chemical_property_untracked(
                        property_id.as_deref(),
                        property_type,
                        &value,
                        is_active,
                    )
                },
            ),
            EditorCommand::ApplyChemicalPropertyResult { property_id, value } => self.with_command(
                EditorCommand::ApplyChemicalPropertyResult {
                    property_id: property_id.clone(),
                    value: value.clone(),
                },
                |engine| engine.apply_chemical_property_result_untracked(&property_id, &value),
            ),
            EditorCommand::DeleteChemicalProperty { property_id } => self.with_command(
                EditorCommand::DeleteChemicalProperty {
                    property_id: property_id.clone(),
                },
                |engine| engine.delete_chemical_property_untracked(&property_id, true),
            ),
            EditorCommand::CreateAnnotation {
                annotation,
                properties,
            } => self.with_command(
                EditorCommand::CreateAnnotation {
                    annotation: annotation.clone(),
                    properties: properties.clone(),
                },
                |engine| {
                    engine
                        .create_annotation_untracked(&annotation, properties)
                        .unwrap_or(false)
                },
            ),
            EditorCommand::UpdateAnnotation {
                object_id,
                properties,
            } => self.with_command(
                EditorCommand::UpdateAnnotation {
                    object_id: object_id.clone(),
                    properties: properties.clone(),
                },
                |engine| {
                    engine
                        .update_annotation_untracked(&object_id, properties)
                        .unwrap_or(false)
                },
            ),
            EditorCommand::AnalyzeStoichiometry { reaction_step_id } => self.with_command(
                EditorCommand::AnalyzeStoichiometry {
                    reaction_step_id: reaction_step_id.clone(),
                },
                |engine| engine.analyze_stoichiometry_untracked(reaction_step_id.as_deref()),
            ),
            EditorCommand::SetStoichiometryDatum {
                object_id,
                component_id,
                row_id,
                value,
                unit,
            } => self.with_command(
                EditorCommand::SetStoichiometryDatum {
                    object_id: object_id.clone(),
                    component_id: component_id.clone(),
                    row_id: row_id.clone(),
                    value: value.clone(),
                    unit: unit.clone(),
                },
                |engine| {
                    engine.set_stoichiometry_datum_untracked(
                        &object_id,
                        &component_id,
                        &row_id,
                        &value,
                        unit.as_deref(),
                    )
                },
            ),
            EditorCommand::EditStoichiometryGrid {
                object_id,
                action,
                entity_id,
            } => self.with_command(
                EditorCommand::EditStoichiometryGrid {
                    object_id: object_id.clone(),
                    action: action.clone(),
                    entity_id: entity_id.clone(),
                },
                |engine| {
                    engine.edit_stoichiometry_grid_untracked(
                        &object_id,
                        &action,
                        entity_id.as_deref(),
                    )
                },
            ),
            EditorCommand::BindStoichiometryGrid {
                object_id,
                reaction_step_id,
                policy,
            } => self.with_command(
                EditorCommand::BindStoichiometryGrid {
                    object_id: object_id.clone(),
                    reaction_step_id: reaction_step_id.clone(),
                    policy,
                },
                |engine| {
                    engine.bind_stoichiometry_grid_untracked(
                        &object_id,
                        reaction_step_id.as_deref(),
                        policy,
                    )
                },
            ),
            EditorCommand::LinkSelection { object_ids } => {
                if !object_ids.is_empty() {
                    self.state.selection =
                        scene_object_selection_from_ids(&self.state.document, &object_ids);
                }
                self.link_selection()
            }
            EditorCommand::SetLinkPolicy { object_ids, policy } => {
                if !object_ids.is_empty() {
                    self.state.selection =
                        scene_object_selection_from_ids(&self.state.document, &object_ids);
                }
                self.set_link_policy_for_selection(policy)
            }
            EditorCommand::UnlinkSelection { object_ids } => {
                if !object_ids.is_empty() {
                    self.state.selection =
                        scene_object_selection_from_ids(&self.state.document, &object_ids);
                }
                self.unlink_selection()
            }
            _ => unreachable!("relationship commands are classified before dispatch"),
        }
    }

    fn execute_style_command(&mut self, command: EditorCommand) -> bool {
        match command.clone() {
            EditorCommand::ApplyArrowStyle {
                object_ids,
                variant,
                head_size,
                curve,
                head_style,
                tail_style,
                head,
                tail,
                bold,
                no_go,
            } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_arrow_options_to_selection(
                    variant, head_size, curve, head_style, tail_style, head, tail, bold, no_go,
                )
            }
            EditorCommand::SwapArrowheads { object_ids } => {
                self.select_scene_objects_for_style(object_ids);
                self.swap_selected_arrowheads()
            }
            EditorCommand::ApplyArrowEndpoints {
                object_ids,
                head_style,
                tail_style,
            } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_arrow_endpoints_to_selection(head_style, tail_style)
            }
            EditorCommand::ApplyArrowStylePatch { object_ids, patch } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_arrow_style_patch_to_selection(patch)
            }
            EditorCommand::ApplyShapeStyle { object_ids, style } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_shape_style_to_selection(&style)
            }
            EditorCommand::ApplyBracketKind { object_ids, kind } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_bracket_kind_to_selection(&kind)
            }
            EditorCommand::ApplyOrbitalTemplate {
                object_ids,
                template,
            } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_orbital_template_to_selection(&template)
            }
            EditorCommand::ApplyOrbitalStyle { object_ids, style } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_orbital_style_to_selection(&style)
            }
            EditorCommand::ApplyOrbitalPhase { object_ids, phase } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_orbital_phase_to_selection(&phase)
            }
            EditorCommand::ApplyLineStyle { object_ids, style } => {
                self.select_scene_objects_for_style(object_ids);
                self.apply_line_style_to_selection(&style)
            }
            EditorCommand::ApplyBondStyle { bond_ids, style } => {
                let bond_ids = if bond_ids.is_empty() {
                    self.state.selection.bonds.clone()
                } else {
                    bond_ids
                };
                self.with_command(command, |engine| {
                    engine.apply_bond_style_to_bond_ids_untracked(&bond_ids, &style)
                })
            }
            EditorCommand::ApplyMolecularHighlight { color } => {
                self.apply_molecular_highlight(color.as_deref())
            }
            EditorCommand::ApplyRingFill { color } => self.apply_ring_fill(color.as_deref()),
            EditorCommand::ApplyTextStyle {
                text_object_ids,
                label_node_ids,
                node_ids,
                command,
                value,
            } => {
                if !text_object_ids.is_empty() || !label_node_ids.is_empty() || !node_ids.is_empty()
                {
                    self.state.selection = SelectionState {
                        text_objects: text_object_ids,
                        label_nodes: label_node_ids,
                        nodes: node_ids,
                        ..SelectionState::default()
                    };
                }
                self.apply_text_style_to_selection(&command, &value)
            }
            _ => unreachable!("style commands are classified before dispatch"),
        }
    }

    fn select_scene_objects_for_style(&mut self, object_ids: Vec<String>) {
        if !object_ids.is_empty() {
            self.state.selection = SelectionState {
                arrow_objects: object_ids,
                ..SelectionState::default()
            };
        }
    }

    pub fn execute_command(&mut self, command: EditorCommand) -> Result<CommandResult, String> {
        self.last_command_result = None;
        if editor_command_is_immediate(&command) {
            return self.execute_immediate_command(command);
        }
        if editor_command_is_creation(&command) {
            let changed = self.execute_creation_command(command)?;
            return Ok(self.completed_command_result(changed));
        }
        if editor_command_is_selection_semantic(&command) {
            let changed = self.execute_selection_semantic_command(command);
            return Ok(self.completed_command_result(changed));
        }
        if editor_command_is_relationship(&command) {
            let changed = self.execute_relationship_command(command);
            return Ok(self.completed_command_result(changed));
        }
        if editor_command_is_logical_object(&command) {
            let changed = self.execute_logical_object_command(command)?;
            return Ok(self.completed_command_result(changed));
        }
        if editor_command_is_style(&command) {
            let changed = self.execute_style_command(command);
            return Ok(self.completed_command_result(changed));
        }
        let changed = match command.clone() {
            EditorCommand::LoadDocument { .. }
            | EditorCommand::ExportDocument { .. }
            | EditorCommand::ConvertDocument { .. }
            | EditorCommand::InspectDocument { .. }
            | EditorCommand::ChemicalAnalysis { .. }
            | EditorCommand::SelectTargets { .. }
            | EditorCommand::SelectAll
            | EditorCommand::InvertSelection
            | EditorCommand::SelectByType { .. }
            | EditorCommand::ClearSelection
            | EditorCommand::PlanBond { .. }
            | EditorCommand::PlanTemplate { .. } => {
                unreachable!("immediate commands are dispatched before the main command match")
            }
            EditorCommand::InsertSmiles { .. }
            | EditorCommand::PasteSmiles { .. }
            | EditorCommand::AddBond { .. }
            | EditorCommand::AddArrow { .. }
            | EditorCommand::AddShape { .. }
            | EditorCommand::AddBioShape { .. }
            | EditorCommand::AddTable { .. }
            | EditorCommand::AddBracket { .. }
            | EditorCommand::AddSymbol { .. }
            | EditorCommand::AddElement { .. }
            | EditorCommand::AddText { .. }
            | EditorCommand::AddImage { .. }
            | EditorCommand::AddOrbital { .. } => {
                unreachable!("creation commands are dispatched before the main command match")
            }
            EditorCommand::Undo => self.undo(),
            EditorCommand::Redo => self.redo(),
            EditorCommand::EditTable {
                object_id,
                row,
                column,
                action,
            } => self.with_command(command.clone(), |engine| {
                engine.edit_table(&object_id, row, column, &action)
            }),
            EditorCommand::SetTableBorders {
                object_id,
                row,
                column,
                sides,
                line_style,
                width,
                color,
            } => self.with_command(command.clone(), |engine| {
                engine.set_table_borders(&object_id, row, column, &sides, line_style, width, &color)
            }),
            EditorCommand::SetPlasmidMap {
                object_id,
                data,
                finalize_insert,
            } => {
                data.validate()?;
                let changed = self.with_command(command.clone(), |engine| {
                    engine.set_plasmid_map_direct(&object_id, data)
                });
                if changed && finalize_insert {
                    self.coalesce_plasmid_insert_history(&object_id);
                }
                changed
            }
            EditorCommand::SetBioShape { object_id, data } => {
                data.validate()?;
                self.with_command(command.clone(), |engine| {
                    engine.set_bio_shape_direct(&object_id, data)
                })
            }
            EditorCommand::SetImageCrop { object_id, crop } => {
                self.validate_image_crop_candidate(&object_id, crop)?;
                self.with_command(command.clone(), |engine| {
                    engine.set_image_crop_direct(&object_id, crop)
                })
            }
            EditorCommand::InitializeDocumentLayout => {
                self.initialize_document_layout_direct();
                false
            }
            EditorCommand::StoreDocumentMagnification { percent } => {
                if !(1.0..=999.0).contains(&percent) {
                    return Err("document magnification must be between 1 and 999 percent".into());
                }
                self.state.document.document.layout.magnification_percent = percent;
                false
            }
            EditorCommand::SetDocumentLayout { layout } => {
                layout.validate()?;
                self.validate_document_layout_candidate(&layout)?;
                self.with_command(command.clone(), |engine| {
                    engine.set_document_layout_direct(layout)
                })
            }
            EditorCommand::SetTextRuns { object_id, content } => self
                .with_command(command.clone(), |engine| {
                    engine.set_text_runs_direct(&object_id, content)
                }),
            EditorCommand::SetNodeLabelRuns { node_id, content } => self
                .with_command(command.clone(), |engine| {
                    engine.set_node_label_runs_direct(&node_id, content)
                }),
            EditorCommand::SetNodeCharge { node_id, charge } => self
                .with_command(command.clone(), |engine| {
                    engine.set_node_charge_direct(&node_id, charge)
                }),
            EditorCommand::ReplaceNodeLabel { node_id, label } => self
                .with_command(command.clone(), |engine| {
                    engine.replace_node_label_untracked(&node_id, &label)
                }),
            EditorCommand::MoveChromatographyMark { .. }
            | EditorCommand::MoveSelection
            | EditorCommand::RotateSelection
            | EditorCommand::ResizeSelection
            | EditorCommand::EditArrowGeometry { .. }
            | EditorCommand::EditShapeGeometry { .. }
            | EditorCommand::ApplyTextEdit { .. } => {
                return Err(format!(
                    "Command '{}' requires an active interaction context.",
                    editor_command_type_name(&command)
                ));
            }
            EditorCommand::ApplyArrowStyle { .. }
            | EditorCommand::SwapArrowheads { .. }
            | EditorCommand::ApplyArrowEndpoints { .. }
            | EditorCommand::ApplyArrowStylePatch { .. }
            | EditorCommand::ApplyShapeStyle { .. }
            | EditorCommand::ApplyBracketKind { .. }
            | EditorCommand::ApplyOrbitalTemplate { .. }
            | EditorCommand::ApplyOrbitalStyle { .. }
            | EditorCommand::ApplyOrbitalPhase { .. }
            | EditorCommand::ApplyLineStyle { .. }
            | EditorCommand::ApplyBondStyle { .. }
            | EditorCommand::ApplyMolecularHighlight { .. }
            | EditorCommand::ApplyRingFill { .. }
            | EditorCommand::ApplyTextStyle { .. } => {
                unreachable!("style commands are dispatched before the main match")
            }
            EditorCommand::CycleBondStyle { bond_id, variant } => {
                let previous_tool = self.state.tool.clone();
                self.state.tool.bond_variant = variant;
                let changed = self.cycle_bond_center_style(&bond_id);
                self.state.tool = previous_tool;
                changed
            }
            EditorCommand::DeleteSelection => self.delete_selection(),
            EditorCommand::HideSelection { object_ids } => self.hide_selected_objects(object_ids),
            EditorCommand::ShowAllObjects => self.show_all_objects(),
            EditorCommand::UnlockAllObjects => self.unlock_all_objects(),
            EditorCommand::SetObjectsLocked { object_ids, locked } => {
                if object_ids.is_empty() {
                    self.set_selection_locked(locked)
                } else {
                    self.with_command(command.clone(), |engine| {
                        engine.set_objects_locked_direct(&object_ids, locked)
                    })
                }
            }
            EditorCommand::DeleteTargets { targets } => self
                .with_command(command.clone(), |engine| {
                    engine.delete_targets_direct(&targets)
                }),
            EditorCommand::DeleteFocusedAtPoint { x, y, source } => self.delete_focused_at_point(
                Point::new(x, y),
                match source {
                    FocusedDeleteSource::DeleteTool => FocusedDeleteMode::DeleteToolClick,
                    FocusedDeleteSource::CommandKey => FocusedDeleteMode::CommandKey,
                },
            ),
            EditorCommand::DuplicateSelection => self.duplicate_selection(),
            EditorCommand::PasteClipboard => self.paste_clipboard(),
            EditorCommand::CutSelection => self.cut_selection(),
            EditorCommand::InsertTemplate {
                template,
                x,
                y,
                anchor,
                bond_id,
                cursor,
                angle,
                bond_length,
                side,
            } => self.insert_template_command(
                template,
                x,
                y,
                anchor,
                bond_id,
                cursor,
                angle,
                bond_length,
                side,
            ),
            EditorCommand::ApplySelectionArrange { command } => {
                self.apply_selection_arrange_command(&command)
            }
            EditorCommand::ApplySelectionOrder {
                object_ids,
                command,
            } => {
                if !object_ids.is_empty() {
                    self.state.selection =
                        scene_object_selection_from_ids(&self.state.document, &object_ids);
                }
                self.apply_selection_order_command(&command)
            }
            EditorCommand::ApplySelectionColor { color } => self.apply_color_to_selection(&color),
            EditorCommand::SetInterpretChemicallyForSelection { .. }
            | EditorCommand::SetImplicitHydrogenCountForSelection { .. }
            | EditorCommand::SetAtomPropertyForSelection { .. }
            | EditorCommand::SetBondPropertyForSelection { .. }
            | EditorCommand::SetChemicalCheckForSelection { .. } => {
                unreachable!("selection semantic commands are dispatched before the main match")
            }
            EditorCommand::LinkSelection { .. }
            | EditorCommand::UnlinkSelection { .. }
            | EditorCommand::SetLinkPolicy { .. }
            | EditorCommand::PasteAnalysisCaption { .. }
            | EditorCommand::ApplyChemicalProperty { .. }
            | EditorCommand::ApplyChemicalPropertyResult { .. }
            | EditorCommand::DeleteChemicalProperty { .. }
            | EditorCommand::AnalyzeStoichiometry { .. }
            | EditorCommand::SetStoichiometryDatum { .. }
            | EditorCommand::EditStoichiometryGrid { .. }
            | EditorCommand::BindStoichiometryGrid { .. } => {
                unreachable!("relationship commands are dispatched before the main match")
            }
            EditorCommand::CreateAnnotation { .. } | EditorCommand::UpdateAnnotation { .. } => {
                unreachable!("relationship commands are dispatched before the main match")
            }
            EditorCommand::SetLogicalObject { .. }
            | EditorCommand::DeleteLogicalObject { .. }
            | EditorCommand::ReorderLogicalObject { .. } => {
                unreachable!("logical-object commands are dispatched before the main match")
            }
            EditorCommand::ExpandLabelsInSelection => self.expand_labels_in_selection(),
            EditorCommand::CenterSelectionOnPage => self.center_selection_on_page(),
            EditorCommand::GroupSelection { object_ids } => {
                if !object_ids.is_empty() {
                    self.state.selection =
                        scene_object_selection_from_ids(&self.state.document, &object_ids);
                }
                self.group_selection()
            }
            EditorCommand::UngroupSelection { object_ids } => {
                if !object_ids.is_empty() {
                    self.state.selection =
                        scene_object_selection_from_ids(&self.state.document, &object_ids);
                }
                self.ungroup_selection()
            }
            EditorCommand::JoinSelection => self.join_selection(),
            EditorCommand::MoveTargets { targets, delta } => self
                .with_command(command.clone(), |engine| {
                    engine.move_targets_by_delta(&targets, delta)
                }),
            EditorCommand::RotateTargets {
                targets,
                center,
                degrees,
            } => self.with_command(command.clone(), |engine| {
                engine.rotate_targets_by_degrees(&targets, center, degrees)
            }),
            EditorCommand::ScaleTargets {
                targets,
                scale_x,
                scale_y,
                pivot,
            } => self.with_command(command.clone(), |engine| {
                engine.scale_targets_by_factors(&targets, scale_x, scale_y, pivot)
            }),
            EditorCommand::ScaleSelection { percent } => self.scale_selection(percent),
            EditorCommand::ApplyObjectSettings { settings } => self.apply_object_settings(settings),
            EditorCommand::ApplyObjectSettingsToSelection {
                bond_ids,
                object_ids,
                settings,
            } => {
                if !bond_ids.is_empty() || !object_ids.is_empty() {
                    self.state.selection = SelectionState {
                        bonds: bond_ids,
                        arrow_objects: object_ids,
                        ..SelectionState::default()
                    };
                }
                self.apply_object_settings_to_selection(SelectedObjectSettings {
                    bond_length: settings.bond_length,
                    line_width: settings.line_width,
                    bold_width: settings.bold_width,
                    bond_spacing: settings.bond_spacing,
                    margin_width: settings.margin_width,
                    hash_spacing: settings.hash_spacing,
                })
            }
            EditorCommand::ApplyDocumentStyle { preset } => self.set_document_style_preset(&preset),
            EditorCommand::SetArrowGeometry {
                object_id,
                begin,
                end,
                curve,
                head_style,
                tail_style,
            } => self.with_command(command.clone(), |engine| {
                engine.set_arrow_geometry_direct(
                    &object_id,
                    point_from_command(&begin),
                    point_from_command(&end),
                    curve,
                    head_style,
                    tail_style,
                )
            }),
            EditorCommand::SetShapeGeometry {
                object_id,
                begin,
                end,
            } => self.with_command(command.clone(), |engine| {
                engine.set_shape_geometry_direct(
                    &object_id,
                    point_from_command(&begin),
                    point_from_command(&end),
                )
            }),
            EditorCommand::SetChromatographyProperties {
                object_id,
                properties,
            } => self.with_command(command.clone(), |engine| {
                engine.set_chromatography_properties_direct(&object_id, properties)
            }),
            EditorCommand::SetSpectrumData {
                object_id,
                spectrum,
            } => self.with_command(command.clone(), |engine| {
                engine.set_spectrum_data_direct(&object_id, spectrum)
            }),
            EditorCommand::SetSpectrumAxes { object_id, axes } => self
                .with_command(command.clone(), |engine| {
                    engine.set_spectrum_axes_direct(&object_id, axes)
                }),
            EditorCommand::ReplaceHoveredEndpointLabel { label } => {
                self.replace_hovered_endpoint_label(&label)
            }
        };
        Ok(self.completed_command_result(changed))
    }
}

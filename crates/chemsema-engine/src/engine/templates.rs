use super::text_edit::refresh_attached_node_label_geometry_for_all_nodes;
use super::{CommandAnchor, EditorCommand, Engine, PendingSelectTarget};
use crate::{
    adjacent_directions, angle_between, direction_from_angle, hit_test_bond, hit_test_bond_center,
    hit_test_endpoint, nearest_angle, normalize_angle, Bond, BondAnchor, BondPreview,
    ChemSemaDocument, DoubleBond, DoubleBondPlacement, EndpointHit, Node, Point, PointerEvent,
    BOND_CENTER_HIT_RADIUS, BOND_HIT_RADIUS, DRAG_START_THRESHOLD, GLOBAL_SNAP_ANGLES,
};
use serde_json::{json, Value as JsonValue};

const RING_REUSE_RADIUS: f64 = crate::px_to_pt(5.0);

#[derive(Clone)]
enum TemplateAnchor {
    Endpoint(BondAnchor),
    Center(Point),
    Bond {
        bond_id: String,
        begin_id: String,
        end_id: String,
        begin: Point,
        end: Point,
    },
}

#[derive(Clone)]
pub(super) struct TemplateDrag {
    start: Point,
    current: Point,
    anchor: TemplateAnchor,
    has_dragged: bool,
}

#[derive(Clone)]
struct RingPlan {
    vertices: Vec<RingVertex>,
    edges: Vec<RingEdge>,
    attach_edges: Vec<(String, usize)>,
    aromatic_cycle_relayout: Option<Vec<String>>,
}

#[derive(Clone)]
struct RingVertex {
    point: Point,
    node_id: Option<String>,
}

#[derive(Clone)]
struct RingEdge {
    begin: usize,
    end: usize,
    order: u8,
    double_placement: Option<DoubleBondPlacement>,
}

#[derive(Clone, Copy)]
enum ChairTemplate {
    Right,
    Left,
}

impl Engine {
    pub fn chain_tool_icon_svg(stroke_width: f64) -> String {
        let stroke_width = stroke_width.max(0.1);
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" class="chemsema-icon cc-tool-icon cc-kernel-chain-icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M4.2 14.5 L8.4 9.8 L12.6 14.5 L16.8 9.8" fill="none" stroke="currentColor" stroke-width="{stroke_width:.3}" stroke-linecap="butt" stroke-linejoin="miter"/><text x="18.2" y="18.2" text-anchor="middle" style="font-family:'Times New Roman',serif;font-size:6.2px;font-style:italic;fill:currentColor;stroke:none">n</text></svg>"#
        )
    }

    pub(super) fn pointer_move_template(&mut self, event: PointerEvent) {
        let point = event.point();
        if let Some(mut drag) = self.template_drag.take() {
            drag.current = point;
            if drag.start.distance(point) >= DRAG_START_THRESHOLD {
                drag.has_dragged = true;
            }
            self.state.overlay.hover_endpoint = None;
            self.state.overlay.hover_bond_center = None;
            self.state.overlay.hover_shape = None;
            self.state.overlay.hover_text_box = None;
            self.state.overlay.preview = None;
            if drag.has_dragged {
                let focus = template_drag_focus_point(&drag.anchor);
                self.state.overlay.preview = Some(BondPreview {
                    start: focus,
                    end: focus,
                });
                self.refresh_template_drag_anchor_overlay(&drag.anchor);
            }
            self.template_drag = Some(drag);
            return;
        }

        self.state.overlay.hover_endpoint = None;
        self.state.overlay.hover_bond_center = None;
        self.state.overlay.hover_shape = None;
        self.state.overlay.hover_text_box = None;
        self.state.overlay.preview = None;
        let endpoint_hit =
            hit_test_endpoint(&self.state.document, point, self.endpoint_hit_radius());
        if endpoint_hit
            .as_ref()
            .is_some_and(|endpoint| endpoint.distance <= self.endpoint_focus_radius())
        {
            self.state.overlay.hover_endpoint = endpoint_hit;
            return;
        }
        if let Some(center) =
            hit_test_bond_center(&self.state.document, point, BOND_CENTER_HIT_RADIUS)
        {
            self.state.overlay.hover_bond_center = Some(center);
            return;
        }
        if let Some(endpoint) = endpoint_hit {
            self.state.overlay.hover_endpoint = Some(endpoint);
        }
    }

    pub(super) fn pointer_down_template(&mut self, event: PointerEvent) {
        let point = event.point();
        self.drag = None;
        self.selection_drag = None;
        let hovered_endpoint = self.state.overlay.hover_endpoint.clone();
        let hovered_bond_center = self.state.overlay.hover_bond_center.clone();
        // Template creation starts a new gesture; stale hover endpoints from
        // the previous tool action must not survive into the preview.
        self.clear_overlay();
        self.state.selection = crate::SelectionState::default();
        let is_chain = selected_chain_template(&self.state.tool.template);
        let endpoint_hit = hovered_endpoint
            .filter(|endpoint| endpoint.point.distance(point) <= self.endpoint_hit_radius())
            .or_else(|| hit_test_endpoint(&self.state.document, point, self.endpoint_hit_radius()));
        let precise_endpoint_hit = endpoint_hit
            .as_ref()
            .is_some_and(|endpoint| endpoint.distance <= self.endpoint_focus_radius());
        if let Some(endpoint) = endpoint_hit.clone().filter(|_| precise_endpoint_hit) {
            self.template_drag = Some(TemplateDrag {
                start: point,
                current: point,
                anchor: TemplateAnchor::Endpoint(BondAnchor {
                    node_id: Some(endpoint.node_id),
                    object_id: Some(endpoint.object_id),
                    point: endpoint.point,
                    label_anchor: endpoint.label_anchor,
                }),
                has_dragged: false,
            });
            return;
        }
        if !is_chain {
            if let Some(center) = hovered_bond_center
                .filter(|center| center.point.distance(point) <= BOND_CENTER_HIT_RADIUS)
                .or_else(|| {
                    hit_test_bond_center(&self.state.document, point, BOND_CENTER_HIT_RADIUS)
                })
            {
                let Some((begin_id, end_id, begin, end)) =
                    self.template_bond_anchor_from_id(&center.bond_id)
                else {
                    return;
                };
                self.template_drag = Some(TemplateDrag {
                    start: point,
                    current: point,
                    anchor: TemplateAnchor::Bond {
                        bond_id: center.bond_id,
                        begin_id,
                        end_id,
                        begin,
                        end,
                    },
                    has_dragged: false,
                });
                return;
            }
            if let Some(endpoint) = endpoint_hit {
                self.template_drag = Some(TemplateDrag {
                    start: point,
                    current: point,
                    anchor: TemplateAnchor::Endpoint(BondAnchor {
                        node_id: Some(endpoint.node_id),
                        object_id: Some(endpoint.object_id),
                        point: endpoint.point,
                        label_anchor: endpoint.label_anchor,
                    }),
                    has_dragged: false,
                });
                return;
            }
            if let Some(bond) = hit_test_bond(&self.state.document, point, BOND_HIT_RADIUS) {
                let Some((begin_id, end_id)) = self.bond_node_ids(&bond.bond_id) else {
                    return;
                };
                self.template_drag = Some(TemplateDrag {
                    start: point,
                    current: point,
                    anchor: TemplateAnchor::Bond {
                        bond_id: bond.bond_id,
                        begin_id,
                        end_id,
                        begin: bond.begin,
                        end: bond.end,
                    },
                    has_dragged: false,
                });
                return;
            }
        }
        self.template_drag = Some(TemplateDrag {
            start: point,
            current: point,
            anchor: TemplateAnchor::Center(point),
            has_dragged: false,
        });
    }

    pub(super) fn pointer_up_template(&mut self, event: PointerEvent) {
        let Some(drag) = self.template_drag.take() else {
            return;
        };
        let Some(plan) = self.template_ring_plan(&drag, event.point()) else {
            return;
        };
        let point = event.point();
        let inserted = self.with_command(
            EditorCommand::InsertTemplate {
                template: self.state.tool.template.clone(),
                x: point.x,
                y: point.y,
                anchor: None,
                bond_id: None,
                cursor: None,
                angle: None,
                bond_length: None,
                side: None,
            },
            |engine| {
                engine.push_undo_snapshot();
                if !engine.insert_ring_plan(plan, false, drag.start) {
                    engine.undo_stack.pop();
                    return false;
                }
                true
            },
        );
        if !inserted {
            return;
        }
        // Do not immediately re-hit-test at the release point. The next real
        // pointer move should decide whether a template endpoint is hovered.
        self.clear_interaction();
    }

    pub(super) fn template_preview_document(&self) -> Option<ChemSemaDocument> {
        let drag = self.template_drag.as_ref()?;
        if !drag.has_dragged {
            return None;
        }
        let plan = self.template_ring_plan(drag, drag.current)?;
        let mut document = self.state.document.clone();
        let object_id = ring_destination(&mut document, &plan, drag.start, self)?;
        insert_ring_plan_into_document(&object_id, &mut document, plan, true, &mut 0, self)?;
        Some(document)
    }

    pub(super) fn template_preview_overlay_document(&self) -> Option<ChemSemaDocument> {
        let drag = self.template_drag.as_ref()?;
        if !drag.has_dragged {
            return None;
        }
        let plan = self.template_ring_plan(drag, drag.current)?;
        let mut document = ChemSemaDocument::blank();
        document.format = self.state.document.format.clone();
        document.document = self.state.document.document.clone();
        document.styles = self.state.document.styles.clone();
        document.ensure_molecule_for_insert();
        let object_id = document.insertion_fragment()?.object.id.clone();
        insert_ring_plan_into_document(&object_id, &mut document, plan, true, &mut 0, self)?;
        Some(document)
    }

    pub(super) fn template_chain_count_label(&self) -> Option<(Point, usize)> {
        let drag = self.template_drag.as_ref()?;
        if !drag.has_dragged || !selected_chain_template(&self.state.tool.template) {
            return None;
        }
        let plan = self.template_ring_plan(drag, drag.current)?;
        let count = plan.vertices.len();
        let end = plan.vertices.last()?.point;
        let previous = plan
            .vertices
            .get(plan.vertices.len().saturating_sub(2))
            .map(|vertex| vertex.point)
            .unwrap_or(end);
        Some((chain_count_label_point(previous, end), count))
    }

    fn template_ring_plan(&self, drag: &TemplateDrag, point: Point) -> Option<RingPlan> {
        self.template_ring_plan_with_options(
            &self.state.tool.template,
            drag,
            point,
            self.template_ring_bond_length(),
            None,
            None,
        )
    }

    fn template_ring_plan_with_options(
        &self,
        template: &str,
        drag: &TemplateDrag,
        point: Point,
        side_length: f64,
        explicit_angle: Option<f64>,
        explicit_side: Option<f64>,
    ) -> Option<RingPlan> {
        let side_length = side_length.max(crate::EPSILON);
        if selected_chain_template(template) {
            return self.template_chain_plan(drag, point, side_length, explicit_angle);
        }
        if let Some(chair) = selected_chair_template(template) {
            return self.template_chair_plan(drag, point, chair, side_length, explicit_angle);
        }

        let ring_size = selected_ring_size(template)?;
        let aromatic = template == "benzene";
        match &drag.anchor {
            TemplateAnchor::Endpoint(anchor) => {
                let angle = if let Some(angle) = explicit_angle {
                    normalize_angle(angle)
                } else if drag.has_dragged {
                    nearest_angle(angle_between(anchor.point, point), GLOBAL_SNAP_ANGLES)
                } else {
                    endpoint_click_ring_axis_angle(&self.state.document, anchor)
                };
                Some(endpoint_ring_plan(
                    ring_size,
                    anchor,
                    angle,
                    aromatic,
                    side_length,
                ))
            }
            TemplateAnchor::Center(center) => {
                if drag.has_dragged {
                    let angle = explicit_angle.map(normalize_angle).unwrap_or_else(|| {
                        nearest_angle(angle_between(*center, point), GLOBAL_SNAP_ANGLES)
                    });
                    Some(endpoint_ring_plan(
                        ring_size,
                        &BondAnchor {
                            node_id: None,
                            object_id: None,
                            point: *center,
                            label_anchor: None,
                        },
                        angle,
                        aromatic,
                        side_length,
                    ))
                } else {
                    Some(centered_ring_plan(
                        ring_size,
                        *center,
                        explicit_angle.map(normalize_angle).unwrap_or(270.0),
                        aromatic,
                        side_length,
                    ))
                }
            }
            TemplateAnchor::Bond {
                bond_id,
                begin_id,
                end_id,
                begin,
                end,
            } => {
                let side = if let Some(side) = explicit_side {
                    if side < 0.0 {
                        -1.0
                    } else {
                        1.0
                    }
                } else if drag.has_dragged {
                    side_for_point(*begin, *end, point).unwrap_or(1.0)
                } else {
                    self.preferred_ring_side_for_bond(bond_id, *begin, *end)
                };
                let anchor_bond_order = self.template_bond_order_from_id(bond_id);
                let aromatic_cycle_relayout = (aromatic && anchor_bond_order == Some(1))
                    .then(|| self.template_alternating_six_cycle_for_single_bond(bond_id))
                    .flatten();
                let first_double_edge_index = if aromatic
                    && (anchor_bond_order == Some(2) || aromatic_cycle_relayout.is_some())
                {
                    0
                } else {
                    1
                };
                Some(fused_bond_ring_plan(
                    ring_size,
                    aromatic,
                    begin_id.clone(),
                    end_id.clone(),
                    *begin,
                    *end,
                    side,
                    side_length,
                    first_double_edge_index,
                    aromatic_cycle_relayout,
                ))
            }
        }
    }

    fn template_chair_plan(
        &self,
        drag: &TemplateDrag,
        point: Point,
        chair: ChairTemplate,
        side_length: f64,
        explicit_angle: Option<f64>,
    ) -> Option<RingPlan> {
        match &drag.anchor {
            TemplateAnchor::Endpoint(anchor) => {
                let angle = if let Some(angle) = explicit_angle {
                    normalize_angle(angle)
                } else if drag.has_dragged {
                    nearest_angle(angle_between(anchor.point, point), GLOBAL_SNAP_ANGLES)
                } else {
                    endpoint_click_ring_axis_angle(&self.state.document, anchor)
                };
                Some(chair_plan_from_anchor(anchor, angle, chair, side_length))
            }
            TemplateAnchor::Center(center) => {
                if drag.has_dragged {
                    let angle = explicit_angle.map(normalize_angle).unwrap_or_else(|| {
                        nearest_angle(angle_between(*center, point), GLOBAL_SNAP_ANGLES)
                    });
                    Some(chair_plan_from_anchor(
                        &BondAnchor {
                            node_id: None,
                            object_id: None,
                            point: *center,
                            label_anchor: None,
                        },
                        angle,
                        chair,
                        side_length,
                    ))
                } else {
                    Some(centered_chair_plan(*center, chair, side_length))
                }
            }
            TemplateAnchor::Bond { .. } => None,
        }
    }

    fn template_chain_plan(
        &self,
        drag: &TemplateDrag,
        point: Point,
        side_length: f64,
        explicit_angle: Option<f64>,
    ) -> Option<RingPlan> {
        if !drag.has_dragged && explicit_angle.is_none() {
            return None;
        }
        match &drag.anchor {
            TemplateAnchor::Endpoint(anchor) => Some(chain_plan_from_anchor(
                anchor,
                point,
                side_length,
                explicit_angle,
            )),
            TemplateAnchor::Center(center) => Some(chain_plan_from_anchor(
                &BondAnchor {
                    node_id: None,
                    object_id: None,
                    point: *center,
                    label_anchor: None,
                },
                point,
                side_length,
                explicit_angle,
            )),
            TemplateAnchor::Bond { .. } => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_template_command_output(
        &self,
        template: String,
        x: f64,
        y: f64,
        anchor: Option<CommandAnchor>,
        bond_id: Option<String>,
        cursor: Option<Point>,
        angle: Option<f64>,
        bond_length: Option<f64>,
        side: Option<f64>,
    ) -> Result<JsonValue, String> {
        let side_length = bond_length.unwrap_or_else(|| self.template_ring_bond_length());
        let (drag, current, anchor_kind) = self.template_drag_from_command(
            x,
            y,
            anchor.clone(),
            bond_id.clone(),
            cursor,
            angle,
            side,
        )?;
        let plan = self
            .template_ring_plan_with_options(&template, &drag, current, side_length, angle, side)
            .ok_or_else(|| format!("Unsupported template '{template}'."))?;
        let insert_command = json!({
            "type": "insert-template",
            "template": template,
            "x": x,
            "y": y,
            "anchor": anchor,
            "bondId": bond_id,
            "cursor": cursor,
            "angle": angle,
            "bondLength": bond_length,
            "side": side,
        });
        Ok(ring_plan_json(
            &plan,
            "chemsema.plan.template.v1",
            &anchor_kind,
            side_length,
            Some(insert_command),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn insert_template_command(
        &mut self,
        template: String,
        x: f64,
        y: f64,
        anchor: Option<CommandAnchor>,
        bond_id: Option<String>,
        cursor: Option<Point>,
        angle: Option<f64>,
        bond_length: Option<f64>,
        side: Option<f64>,
    ) -> bool {
        let previous_tool = self.state.tool.clone();
        self.state.tool.template = template.clone();
        let side_length = bond_length.unwrap_or_else(|| self.template_ring_bond_length());
        let command = EditorCommand::InsertTemplate {
            template: template.clone(),
            x,
            y,
            anchor: anchor.clone(),
            bond_id: bond_id.clone(),
            cursor,
            angle,
            bond_length,
            side,
        };
        let plan = self
            .template_drag_from_command(x, y, anchor, bond_id, cursor, angle, side)
            .ok()
            .and_then(|(drag, current, _)| {
                self.template_ring_plan_with_options(
                    &template,
                    &drag,
                    current,
                    side_length,
                    angle,
                    side,
                )
            });
        let Some(plan) = plan else {
            self.state.tool = previous_tool;
            return false;
        };
        let changed = self.with_command(command, |engine| {
            engine.push_undo_snapshot();
            if !engine.insert_ring_plan(plan, false, Point::new(x, y)) {
                engine.undo_stack.pop();
                return false;
            }
            true
        });
        self.state.tool = previous_tool;
        changed
    }

    #[allow(clippy::too_many_arguments)]
    fn template_drag_from_command(
        &self,
        x: f64,
        y: f64,
        anchor: Option<CommandAnchor>,
        bond_id: Option<String>,
        cursor: Option<Point>,
        angle: Option<f64>,
        side: Option<f64>,
    ) -> Result<(TemplateDrag, Point, String), String> {
        let start = Point::new(x, y);
        if let Some(bond_id) = bond_id {
            let (begin_id, end_id, begin, end) = self
                .template_bond_anchor_from_id(&bond_id)
                .ok_or_else(|| format!("Template anchor bond '{bond_id}' was not found."))?;
            let current = cursor.unwrap_or(start);
            let drag = TemplateDrag {
                start,
                current,
                anchor: TemplateAnchor::Bond {
                    bond_id,
                    begin_id,
                    end_id,
                    begin,
                    end,
                },
                has_dragged: cursor.is_some() || side.is_some(),
            };
            return Ok((drag, current, "bond".to_string()));
        }

        if let Some(anchor) = anchor {
            let point = Point::new(anchor.x, anchor.y);
            let current = cursor.unwrap_or(point);
            let drag = TemplateDrag {
                start: point,
                current,
                anchor: TemplateAnchor::Endpoint(BondAnchor {
                    node_id: anchor.node_id,
                    object_id: anchor.object_id,
                    point,
                    label_anchor: None,
                }),
                has_dragged: cursor.is_some() || angle.is_some(),
            };
            return Ok((drag, current, "endpoint".to_string()));
        }

        let current = cursor.unwrap_or(start);
        let drag = TemplateDrag {
            start,
            current,
            anchor: TemplateAnchor::Center(start),
            has_dragged: cursor.is_some(),
        };
        Ok((drag, current, "center".to_string()))
    }

    fn template_bond_anchor_from_id(
        &self,
        bond_id: &str,
    ) -> Option<(String, String, Point, Point)> {
        let entry = self.state.document.insertion_fragments().find(|e| e.fragment.bonds.iter().any(|b| b.id == bond_id))?;
        let bond = entry
            .fragment
            .bonds
            .iter()
            .find(|bond| bond.id == bond_id)?;
        let begin = entry
            .fragment
            .nodes
            .iter()
            .find(|node| node.id == bond.begin)?;
        let end = entry
            .fragment
            .nodes
            .iter()
            .find(|node| node.id == bond.end)?;
        Some((
            bond.begin.clone(),
            bond.end.clone(),
            entry.world_point_for_node(begin),
            entry.world_point_for_node(end),
        ))
    }

    fn template_bond_order_from_id(&self, bond_id: &str) -> Option<u8> {
        self.state
            .document
            .insertion_fragments().find(|e| e.fragment.bonds.iter().any(|b| b.id == bond_id))?
            .fragment
            .bonds
            .iter()
            .find(|bond| bond.id == bond_id)
            .map(|bond| bond.order)
    }

    fn template_alternating_six_cycle_for_single_bond(&self, bond_id: &str) -> Option<Vec<String>> {
        alternating_six_cycle_for_single_bond(
            self.state.document.insertion_fragments().find(|e| e.fragment.bonds.iter().any(|b| b.id == bond_id))?.fragment,
            bond_id,
        )
    }

    fn insert_ring_plan(&mut self, plan: RingPlan, preview: bool, start: Point) -> bool {
        let mut ignored = 0;
        let mut document = self.state.document.clone();
        let Some(object_id) = ring_destination(&mut document, &plan, start, self) else { return false; };
        let changed =
            insert_ring_plan_into_document(&object_id, &mut document, plan, preview, &mut ignored, self)
                .unwrap_or(false);
        if changed {
            self.state.document = document;
            self.next_id = self.infer_next_id();
            let last_bond = self
                .state
                .document
                .insertion_fragments().find(|e| e.object.id == object_id)
                .and_then(|entry| entry.fragment.bonds.last())
                .map(|bond| bond.id.clone());
            if let Some(bond_id) = last_bond {
                self.note_pending_select_target(PendingSelectTarget::MoleculeBond(bond_id));
            }
        }
        changed
    }

    fn refresh_template_drag_anchor_overlay(&mut self, anchor: &TemplateAnchor) {
        match anchor {
            TemplateAnchor::Endpoint(anchor) => {
                let node_id = anchor
                    .node_id
                    .clone()
                    .unwrap_or_else(|| "__template_anchor".to_string());
                self.state.overlay.hover_endpoint = Some(EndpointHit {
                    node_id,
                    object_id: anchor.object_id.clone().unwrap_or_default(),
                    point: anchor.point,
                    distance: 0.0,
                    label_anchor: anchor.label_anchor.clone(),
                });
            }
            TemplateAnchor::Center(point) => {
                self.state.overlay.hover_endpoint = Some(EndpointHit {
                    node_id: "__template_anchor".to_string(),
                    object_id: String::new(),
                    point: *point,
                    distance: 0.0,
                    label_anchor: None,
                });
            }
            TemplateAnchor::Bond { begin, end, .. } => {
                let center = Point::new((begin.x + end.x) * 0.5, (begin.y + end.y) * 0.5);
                self.state.overlay.hover_bond_center =
                    hit_test_bond_center(&self.state.document, center, BOND_CENTER_HIT_RADIUS);
            }
        }
    }

    fn bond_node_ids(&self, bond_id: &str) -> Option<(String, String)> {
        let entry = self.state.document.insertion_fragments().find(|e| e.fragment.bonds.iter().any(|b| b.id == bond_id))?;
        let bond = entry
            .fragment
            .bonds
            .iter()
            .find(|bond| bond.id == bond_id)?;
        Some((bond.begin.clone(), bond.end.clone()))
    }

    fn preferred_ring_side_for_bond(&self, bond_id: &str, begin: Point, end: Point) -> f64 {
        let left_count = self.bond_substituent_side_count(bond_id, begin, end, 1.0);
        let right_count = self.bond_substituent_side_count(bond_id, begin, end, -1.0);
        if left_count < right_count {
            return 1.0;
        }
        if right_count < left_count {
            return -1.0;
        }
        let ring_size = selected_ring_size(&self.state.tool.template).unwrap_or(6);
        let side_length = self.template_ring_bond_length();
        let left_score = self.ring_reuse_score(&fused_bond_ring_plan(
            ring_size,
            false,
            String::new(),
            String::new(),
            begin,
            end,
            1.0,
            side_length,
            1,
            None,
        ));
        let right_score = self.ring_reuse_score(&fused_bond_ring_plan(
            ring_size,
            false,
            String::new(),
            String::new(),
            begin,
            end,
            -1.0,
            side_length,
            1,
            None,
        ));
        if right_score > left_score {
            -1.0
        } else {
            1.0
        }
    }

    fn template_ring_bond_length(&self) -> f64 {
        self.options
            .bond_length_world_pt()
            .value()
            .max(crate::EPSILON)
    }

    fn bond_substituent_side_count(
        &self,
        bond_id: &str,
        begin: Point,
        end: Point,
        side: f64,
    ) -> usize {
        let Some(entry) = self.state.document.insertion_fragments().find(|e| e.fragment.bonds.iter().any(|b| b.id == bond_id)) else {
            return 0;
        };
        let Some((begin_id, end_id)) = self.bond_node_ids(bond_id) else {
            return 0;
        };
        entry
            .fragment
            .bonds
            .iter()
            .filter(|bond| bond.id != bond_id)
            .filter_map(|bond| {
                let other_id = if bond.begin == begin_id {
                    Some(bond.end.as_str())
                } else if bond.end == begin_id {
                    Some(bond.begin.as_str())
                } else if bond.begin == end_id {
                    Some(bond.end.as_str())
                } else if bond.end == end_id {
                    Some(bond.begin.as_str())
                } else {
                    None
                }?;
                entry
                    .fragment
                    .nodes
                    .iter()
                    .find(|node| node.id == other_id)
                    .map(|node| entry.world_point_for_node(node))
            })
            .filter(|point| side_for_point(begin, end, *point).is_some_and(|value| value == side))
            .count()
    }

    fn ring_reuse_score(&self, plan: &RingPlan) -> usize {
        plan.vertices
            .iter()
            .filter(|vertex| self.reusable_node_id_at(vertex.point).is_some())
            .count()
    }

    fn reusable_node_id_at(&self, point: Point) -> Option<String> {
        let entry = self.state.document.insertion_fragment()?;
        for node in &entry.fragment.nodes {
            let node_point = entry.world_point_for_node(node);
            if node_point.distance(point) <= RING_REUSE_RADIUS {
                return Some(node.id.clone());
            }
            if let Some(label) = &node.label {
                if let Some(bounds) = label.bbox() {
                    let center = Point::new(
                        entry.object.transform.translate[0] + (bounds[0] + bounds[2]) * 0.5,
                        entry.object.transform.translate[1] + (bounds[1] + bounds[3]) * 0.5,
                    );
                    if center.distance(point) <= RING_REUSE_RADIUS {
                        return Some(node.id.clone());
                    }
                }
            }
        }
        None
    }
}

fn selected_ring_size(template: &str) -> Option<usize> {
    match template {
        "ring-3" => Some(3),
        "ring-4" => Some(4),
        "ring-5" => Some(5),
        "ring-6" | "benzene" => Some(6),
        "ring-7" => Some(7),
        "ring-8" => Some(8),
        _ => None,
    }
}

fn selected_chair_template(template: &str) -> Option<ChairTemplate> {
    match template {
        "chair-6-right" => Some(ChairTemplate::Right),
        "chair-6-left" => Some(ChairTemplate::Left),
        _ => None,
    }
}

fn selected_chain_template(template: &str) -> bool {
    template == "chain"
}

fn chain_plan_from_anchor(
    anchor: &BondAnchor,
    point: Point,
    side_length: f64,
    explicit_axis_angle: Option<f64>,
) -> RingPlan {
    let axis_angle = explicit_axis_angle
        .map(normalize_angle)
        .unwrap_or_else(|| nearest_angle(angle_between(anchor.point, point), GLOBAL_SNAP_ANGLES));
    let distance = anchor.point.distance(point);
    let bond_count = (distance / side_length).round().max(1.0) as usize;
    let points = chain_points_for_cursor(anchor.point, point, axis_angle, bond_count, side_length);
    let vertices = points
        .into_iter()
        .enumerate()
        .map(|(index, point)| RingVertex {
            point,
            node_id: if index == 0 {
                anchor.node_id.clone()
            } else {
                None
            },
        })
        .collect::<Vec<_>>();
    let edges = (0..vertices.len().saturating_sub(1))
        .map(|index| RingEdge {
            begin: index,
            end: index + 1,
            order: 1,
            double_placement: None,
        })
        .collect();
    RingPlan {
        vertices,
        edges,
        attach_edges: Vec::new(),
        aromatic_cycle_relayout: None,
    }
}

fn ring_plan_json(
    plan: &RingPlan,
    schema: &str,
    anchor_kind: &str,
    side_length: f64,
    insert_command: Option<JsonValue>,
) -> JsonValue {
    let vertices = plan
        .vertices
        .iter()
        .enumerate()
        .map(|(index, vertex)| {
            json!({
                "index": index,
                "point": vertex.point,
                "nodeId": vertex.node_id,
            })
        })
        .collect::<Vec<_>>();
    let edges = plan
        .edges
        .iter()
        .map(|edge| {
            json!({
                "begin": edge.begin,
                "end": edge.end,
                "order": edge.order,
                "doublePlacement": edge.double_placement,
                "beginPoint": plan.vertices[edge.begin].point,
                "endPoint": plan.vertices[edge.end].point,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "schema": schema,
        "anchorKind": anchor_kind,
        "bondLength": side_length,
        "vertices": vertices,
        "edges": edges,
        "insertCommand": insert_command,
    })
}

fn chain_points_for_cursor(
    start: Point,
    cursor: Point,
    axis_angle: f64,
    bond_count: usize,
    side_length: f64,
) -> Vec<Point> {
    let up = zigzag_chain_points(start, axis_angle, 1.0, bond_count, side_length);
    let down = zigzag_chain_points(start, axis_angle, -1.0, bond_count, side_length);
    let up_distance = up
        .last()
        .map_or(f64::INFINITY, |point| point.distance(cursor));
    let down_distance = down
        .last()
        .map_or(f64::INFINITY, |point| point.distance(cursor));
    if down_distance < up_distance {
        down
    } else {
        up
    }
}

fn zigzag_chain_points(
    start: Point,
    axis_angle: f64,
    phase: f64,
    bond_count: usize,
    side_length: f64,
) -> Vec<Point> {
    let mut points = Vec::with_capacity(bond_count + 1);
    points.push(start);
    let mut current = start;
    for index in 0..bond_count {
        let sign = if index % 2 == 0 { phase } else { -phase };
        let segment_angle = axis_angle + sign * 30.0;
        current = current.translated(direction_from_angle(segment_angle).scaled(side_length));
        points.push(current);
    }
    points
}

fn chain_count_label_point(previous: Point, end: Point) -> Point {
    let dx = end.x - previous.x;
    let dy = end.y - previous.y;
    let length = (dx * dx + dy * dy).sqrt().max(crate::EPSILON);
    let ux = dx / length;
    let uy = dy / length;
    let nx = -uy;
    let ny = ux;
    Point::new(end.x + ux * 2.0 - nx * 4.0, end.y + uy * 2.0 - ny * 4.0)
}

fn endpoint_click_ring_axis_angle(document: &ChemSemaDocument, anchor: &BondAnchor) -> f64 {
    let Some(node_id) = anchor.node_id.as_deref() else {
        return crate::default_angle_for_anchor(document, anchor);
    };
    let Some(entry) = document.insertion_fragments().find(|e| e.fragment.nodes.iter().any(|n| n.id == node_id)) else {
        return crate::default_angle_for_anchor(document, anchor);
    };
    let directions = adjacent_directions(&entry, node_id);
    if directions.len() == 1 {
        normalize_angle(directions[0] + 180.0)
    } else {
        crate::default_angle_for_anchor(document, anchor)
    }
}

fn chair_plan_from_anchor(
    anchor: &BondAnchor,
    axis_angle: f64,
    chair: ChairTemplate,
    side_length: f64,
) -> RingPlan {
    let vertices = chair_vertices_from_anchor(anchor.point, axis_angle, chair, side_length)
        .into_iter()
        .enumerate()
        .map(|(index, point)| RingVertex {
            point,
            node_id: if index == 0 {
                anchor.node_id.clone()
            } else {
                None
            },
        })
        .collect::<Vec<_>>();
    chair_ring_plan(vertices)
}

fn centered_chair_plan(center: Point, chair: ChairTemplate, side_length: f64) -> RingPlan {
    let mut points = chair_local_vertices(chair)
        .into_iter()
        .map(|(x, y)| Point::new(x * side_length, y * side_length))
        .collect::<Vec<_>>();
    let visual_center = points_center(&points);
    for point in &mut points {
        point.x += center.x - visual_center.x;
        point.y += center.y - visual_center.y;
    }
    chair_ring_plan(
        points
            .into_iter()
            .map(|point| RingVertex {
                point,
                node_id: None,
            })
            .collect(),
    )
}

fn chair_ring_plan(vertices: Vec<RingVertex>) -> RingPlan {
    let edges = (0..vertices.len())
        .map(|index| RingEdge {
            begin: index,
            end: (index + 1) % vertices.len(),
            order: 1,
            double_placement: None,
        })
        .collect();
    RingPlan {
        vertices,
        edges,
        attach_edges: Vec::new(),
        aromatic_cycle_relayout: None,
    }
}

fn chair_vertices_from_anchor(
    anchor: Point,
    axis_angle: f64,
    chair: ChairTemplate,
    side_length: f64,
) -> Vec<Point> {
    let local = chair_local_vertices(chair);
    let local_axis = chair_local_anchor_axis_angle(&local);
    let rotation = (axis_angle - local_axis).to_radians();
    let cos = rotation.cos();
    let sin = rotation.sin();
    local
        .iter()
        .map(|(x, y)| {
            let scaled_x = x * side_length;
            let scaled_y = y * side_length;
            Point::new(
                anchor.x + scaled_x * cos - scaled_y * sin,
                anchor.y + scaled_x * sin + scaled_y * cos,
            )
        })
        .collect()
}

fn chair_local_vertices(chair: ChairTemplate) -> [(f64, f64); 6] {
    match chair {
        ChairTemplate::Right => [
            (0.0, 0.0),
            (0.5, 0.866),
            (1.467_667, 0.612_667),
            (2.429, 0.887_333),
            (1.929, 0.021_333),
            (0.961_667, 0.274_667),
        ],
        ChairTemplate::Left => [
            (0.0, 0.0),
            (-0.5, 0.866),
            (0.461_333, 0.591_333),
            (1.428_667, 0.844_667),
            (1.929, -0.021_333),
            (0.967_333, 0.253_333),
        ],
    }
}

fn chair_local_anchor_axis_angle(local: &[(f64, f64); 6]) -> f64 {
    let first = crate::Vector::new(local[1].0 - local[0].0, local[1].1 - local[0].1).normalized();
    let last = crate::Vector::new(local[5].0 - local[0].0, local[5].1 - local[0].1).normalized();
    normalize_angle((first.y + last.y).atan2(first.x + last.x).to_degrees())
}

fn points_center(points: &[Point]) -> Point {
    let count = points.len().max(1) as f64;
    Point::new(
        points.iter().map(|point| point.x).sum::<f64>() / count,
        points.iter().map(|point| point.y).sum::<f64>() / count,
    )
}

fn endpoint_ring_plan(
    ring_size: usize,
    anchor: &BondAnchor,
    angle: f64,
    aromatic: bool,
    side_length: f64,
) -> RingPlan {
    let direction = direction_from_angle(angle);
    let side = side_length;
    let radius = side / (2.0 * (std::f64::consts::PI / ring_size as f64).sin());
    let center = anchor.point.translated(direction.scaled(radius));
    let first_vector = crate::Vector::new(anchor.point.x - center.x, anchor.point.y - center.y);
    let vertices = regular_vertices_from_vector(ring_size, center, first_vector, 1.0)
        .into_iter()
        .enumerate()
        .map(|(index, point)| RingVertex {
            point,
            node_id: if index == 0 {
                anchor.node_id.clone()
            } else {
                None
            },
        })
        .collect::<Vec<_>>();
    let edges = ring_edges_for_vertices(&vertices, aromatic, 0);
    RingPlan {
        vertices,
        edges,
        attach_edges: Vec::new(),
        aromatic_cycle_relayout: None,
    }
}

fn centered_ring_plan(
    ring_size: usize,
    center: Point,
    angle: f64,
    aromatic: bool,
    side_length: f64,
) -> RingPlan {
    let side = side_length;
    let radius = side / (2.0 * (std::f64::consts::PI / ring_size as f64).sin());
    let direction = direction_from_angle(angle);
    let first_vector = direction.scaled(radius);
    let vertices = regular_vertices_from_vector(ring_size, center, first_vector, 1.0)
        .into_iter()
        .map(|point| RingVertex {
            point,
            node_id: None,
        })
        .collect::<Vec<_>>();
    let edges = ring_edges_for_vertices(&vertices, aromatic, 0);
    RingPlan {
        vertices,
        edges,
        attach_edges: Vec::new(),
        aromatic_cycle_relayout: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn fused_bond_ring_plan(
    ring_size: usize,
    aromatic: bool,
    begin_id: String,
    end_id: String,
    begin: Point,
    end: Point,
    side_sign: f64,
    default_side_length: f64,
    first_double_edge_index: usize,
    aromatic_cycle_relayout: Option<Vec<String>>,
) -> RingPlan {
    let side = begin.distance(end).max(default_side_length);
    let apothem = side / (2.0 * (std::f64::consts::PI / ring_size as f64).tan());
    let unit = crate::Vector::new((end.x - begin.x) / side, (end.y - begin.y) / side);
    let normal = crate::Vector::new(-unit.y, unit.x).scaled(side_sign);
    let center = Point::new(
        (begin.x + end.x) * 0.5 + normal.x * apothem,
        (begin.y + end.y) * 0.5 + normal.y * apothem,
    );
    let begin_vector = crate::Vector::new(begin.x - center.x, begin.y - center.y);
    let positive = regular_vertices_from_vector(ring_size, center, begin_vector, 1.0);
    let negative = regular_vertices_from_vector(ring_size, center, begin_vector, -1.0);
    let points = if positive
        .get(1)
        .is_some_and(|point| point.distance(end) <= 0.05)
    {
        positive
    } else {
        negative
    };
    let vertices = points
        .into_iter()
        .enumerate()
        .map(|(index, point)| RingVertex {
            point,
            node_id: match index {
                0 if !begin_id.is_empty() => Some(begin_id.clone()),
                1 if !end_id.is_empty() => Some(end_id.clone()),
                _ => None,
            },
        })
        .collect::<Vec<_>>();
    let edges = ring_edges_for_vertices(&vertices, aromatic, first_double_edge_index);
    RingPlan {
        vertices,
        edges,
        attach_edges: Vec::new(),
        aromatic_cycle_relayout,
    }
}

fn regular_vertices_from_vector(
    ring_size: usize,
    center: Point,
    first_vector: crate::Vector,
    direction: f64,
) -> Vec<Point> {
    let step = direction * 2.0 * std::f64::consts::PI / ring_size as f64;
    (0..ring_size)
        .map(|index| {
            let angle = step * index as f64;
            let cos = angle.cos();
            let sin = angle.sin();
            Point::new(
                center.x + first_vector.x * cos - first_vector.y * sin,
                center.y + first_vector.x * sin + first_vector.y * cos,
            )
        })
        .collect()
}

fn ring_edges_for_vertices(
    vertices: &[RingVertex],
    aromatic: bool,
    first_double_edge_index: usize,
) -> Vec<RingEdge> {
    let center = ring_vertices_center(vertices);
    (0..vertices.len())
        .map(|index| {
            let next = (index + 1) % vertices.len();
            let aromatic_double = aromatic && index % 2 == first_double_edge_index % 2;
            RingEdge {
                begin: index,
                end: next,
                order: if aromatic_double { 2 } else { 1 },
                double_placement: aromatic_double.then(|| {
                    inward_double_placement(vertices[index].point, vertices[next].point, center)
                }),
            }
        })
        .collect()
}

fn ring_vertices_center(vertices: &[RingVertex]) -> Point {
    let count = vertices.len().max(1) as f64;
    Point::new(
        vertices.iter().map(|vertex| vertex.point.x).sum::<f64>() / count,
        vertices.iter().map(|vertex| vertex.point.y).sum::<f64>() / count,
    )
}

fn template_drag_focus_point(anchor: &TemplateAnchor) -> Point {
    match anchor {
        TemplateAnchor::Endpoint(anchor) => anchor.point,
        TemplateAnchor::Center(point) => *point,
        TemplateAnchor::Bond { begin, end, .. } => {
            Point::new((begin.x + end.x) * 0.5, (begin.y + end.y) * 0.5)
        }
    }
}

fn inward_double_placement(begin: Point, end: Point, center: Point) -> DoubleBondPlacement {
    match side_for_point(begin, end, center).unwrap_or(1.0) {
        side if side > 0.0 => DoubleBondPlacement::Left,
        _ => DoubleBondPlacement::Right,
    }
}

fn side_for_point(begin: Point, end: Point, point: Point) -> Option<f64> {
    let cross = (end.x - begin.x) * (point.y - begin.y) - (end.y - begin.y) * (point.x - begin.x);
    if cross.abs() <= crate::EPSILON {
        None
    } else if cross > 0.0 {
        Some(1.0)
    } else {
        Some(-1.0)
    }
}

fn alternating_six_cycle_for_single_bond(
    fragment: &crate::MoleculeFragment,
    anchor_bond_id: &str,
) -> Option<Vec<String>> {
    let anchor = fragment
        .bonds
        .iter()
        .find(|bond| bond.id == anchor_bond_id && bond.order == 1)?;
    let mut candidates = Vec::new();
    let mut stack = vec![(
        anchor.end.clone(),
        vec![anchor.end.clone()],
        Vec::<String>::new(),
    )];

    while let Some((current, visited_nodes, path_bonds)) = stack.pop() {
        if current == anchor.begin {
            if path_bonds.len() == 5 {
                let mut cycle_bonds = Vec::with_capacity(6);
                cycle_bonds.push(anchor.id.clone());
                cycle_bonds.extend(path_bonds);
                let is_alternating = cycle_bonds.iter().enumerate().all(|(index, bond_id)| {
                    fragment
                        .bonds
                        .iter()
                        .find(|bond| bond.id == *bond_id)
                        .is_some_and(|bond| bond.order == if index % 2 == 0 { 1 } else { 2 })
                });
                if is_alternating {
                    candidates.push(cycle_bonds);
                }
            }
            continue;
        }
        if path_bonds.len() >= 5 {
            continue;
        }

        let mut neighbors = fragment
            .bonds
            .iter()
            .filter(|bond| bond.id != anchor.id)
            .filter_map(|bond| {
                if bond.begin == current {
                    Some((bond.id.clone(), bond.end.clone()))
                } else if bond.end == current {
                    Some((bond.id.clone(), bond.begin.clone()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        neighbors.sort();
        for (bond_id, neighbor) in neighbors.into_iter().rev() {
            if visited_nodes.iter().any(|node_id| node_id == &neighbor) && neighbor != anchor.begin
            {
                continue;
            }
            let mut next_nodes = visited_nodes.clone();
            next_nodes.push(neighbor.clone());
            let mut next_bonds = path_bonds.clone();
            next_bonds.push(bond_id);
            stack.push((neighbor, next_nodes, next_bonds));
        }
    }

    candidates.sort();
    candidates.into_iter().next()
}

fn relayout_alternating_cycle_with_shared_double(
    entry: &mut crate::EditableFragmentMut<'_>,
    cycle_bond_ids: &[String],
) -> bool {
    let node_ids = cycle_bond_ids
        .iter()
        .filter_map(|bond_id| entry.fragment.bonds.iter().find(|bond| bond.id == *bond_id))
        .flat_map(|bond| [bond.begin.clone(), bond.end.clone()])
        .collect::<std::collections::BTreeSet<_>>();
    if cycle_bond_ids.len() != 6 || node_ids.len() != 6 {
        return false;
    }
    let points = node_ids
        .iter()
        .filter_map(|node_id| {
            entry
                .fragment
                .nodes
                .iter()
                .find(|node| node.id == *node_id)
                .map(|node| (node_id.clone(), node.point()))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    if points.len() != 6 {
        return false;
    }
    let center = Point::new(
        points.values().map(|point| point.x).sum::<f64>() / points.len() as f64,
        points.values().map(|point| point.y).sum::<f64>() / points.len() as f64,
    );
    let updates = cycle_bond_ids
        .iter()
        .enumerate()
        .filter_map(|(index, bond_id)| {
            let bond = entry
                .fragment
                .bonds
                .iter()
                .find(|bond| bond.id == *bond_id)?;
            let placement = if index % 2 == 0 {
                Some(inward_double_placement(
                    *points.get(&bond.begin)?,
                    *points.get(&bond.end)?,
                    center,
                ))
            } else {
                None
            };
            Some((bond_id.clone(), placement))
        })
        .collect::<Vec<_>>();
    if updates.len() != 6 {
        return false;
    }

    let mut changed = false;
    for (bond_id, placement) in updates {
        let Some(bond) = entry
            .fragment
            .bonds
            .iter_mut()
            .find(|bond| bond.id == bond_id)
        else {
            continue;
        };
        match placement {
            Some(placement) => {
                let matches = bond.order == 2
                    && bond.double.as_ref().is_some_and(|double| {
                        double.placement == placement
                            && double.center_exit_side.is_none()
                            && !double.frozen
                    });
                if !matches {
                    bond.order = 2;
                    bond.double = Some(DoubleBond {
                        placement,
                        center_exit_side: None,
                        frozen: false,
                    });
                    changed = true;
                }
            }
            None => {
                if bond.order != 1 || bond.double.is_some() {
                    bond.order = 1;
                    bond.double = None;
                    changed = true;
                }
            }
        }
    }
    changed
}

fn ring_destination(
    document: &mut ChemSemaDocument,
    plan: &RingPlan,
    start: Point,
    engine: &Engine,
) -> Option<String> {
    let mut anchors = plan.attach_edges.iter().map(|(id, _)| id)
        .chain(plan.vertices.iter().filter_map(|v| v.node_id.as_ref()));
    if let Some(first) = anchors.next() {
        let entry = document.insertion_fragments()
            .find(|e| e.fragment.nodes.iter().any(|n| &n.id == first))?;
        // Never create bonds referring to nodes in another resource.
        return anchors.all(|id| entry.fragment.nodes.iter().any(|n| &n.id == id))
            .then(|| entry.object.id.clone());
    }
    Some(Engine::free_molecule_in_document(document, engine.editable_cell_hit(start)))
}

fn insert_ring_plan_into_document(
    object_id: &str,
    document: &mut ChemSemaDocument,
    plan: RingPlan,
    preview: bool,
    preview_counter: &mut usize,
    engine: &Engine,
) -> Option<bool> {
    let stroke_width = template_stroke_width(object_id, document, &plan, engine);
    let line_styles = engine.pending_line_styles();
    let line_weights = engine.pending_line_weights();
    let mut node_ids = Vec::new();
    let mut nodes_to_insert = Vec::new();
    let mut changed = false;

    {
        let entry = document.insertion_fragments().find(|e| e.object.id == object_id)?;
        let object_translate = entry.object.transform.translate;
        for (index, vertex) in plan.vertices.iter().enumerate() {
            if let Some(node_id) = &vertex.node_id {
                node_ids.push(node_id.clone());
                continue;
            }
            if let Some(node_id) = reusable_node_id_in_entry(&entry, vertex.point) {
                node_ids.push(node_id);
                continue;
            }
            let local = Point::new(
                vertex.point.x - object_translate[0],
                vertex.point.y - object_translate[1],
            );
            let node_id = if preview {
                format!("__preview_ring_node_{index}")
            } else {
                format!("n_{}", engine.next_id + *preview_counter as u64)
            };
            *preview_counter += 1;
            nodes_to_insert.push(Node::carbon(node_id.clone(), local));
            node_ids.push(node_id);
            changed = true;
        }
    }

    let mut entry = document.editable_fragment_mut_for_object(object_id)?;
    let object_translate = entry.object.transform.translate;
    entry.fragment.nodes.extend(nodes_to_insert);

    if let Some(cycle_bond_ids) = plan.aromatic_cycle_relayout.as_deref() {
        changed |= relayout_alternating_cycle_with_shared_double(&mut entry, cycle_bond_ids);
    }

    for edge in plan.edges {
        changed |= insert_ring_bond(
            &mut entry,
            &node_ids[edge.begin],
            &node_ids[edge.end],
            edge.order,
            edge.double_placement,
            preview,
            preview_counter,
            engine,
            stroke_width,
            line_styles.clone(),
            line_weights.clone(),
        );
    }
    for (existing_id, vertex_index) in plan.attach_edges {
        changed |= insert_ring_bond(
            &mut entry,
            &existing_id,
            &node_ids[vertex_index],
            1,
            None,
            preview,
            preview_counter,
            engine,
            stroke_width,
            line_styles.clone(),
            line_weights.clone(),
        );
    }

    refresh_attached_node_label_geometry_for_all_nodes(
        entry.fragment,
        object_translate,
        stroke_width,
    );
    entry.update_bounds();
    Some(changed)
}

fn template_stroke_width(object_id: &str, document: &ChemSemaDocument, plan: &RingPlan, engine: &Engine) -> f64 {
    let default_stroke_width = engine.options.bond_stroke_world_pt().value();
    let Some(entry) = document.insertion_fragments().find(|e| e.object.id == object_id) else {
        return default_stroke_width;
    };
    let style_width = entry
        .object
        .style_ref
        .as_ref()
        .and_then(|style_ref| document.styles.get(style_ref))
        .and_then(|style| {
            style
                .get("strokeWidth")
                .or_else(|| style.get("stroke_width"))
                .and_then(|value| value.as_f64())
        })
        .unwrap_or(default_stroke_width);

    let existing_node_ids = plan
        .vertices
        .iter()
        .filter_map(|vertex| vertex.node_id.as_deref())
        .chain(
            plan.attach_edges
                .iter()
                .map(|(node_id, _)| node_id.as_str()),
        )
        .collect::<std::collections::BTreeSet<_>>();

    entry
        .fragment
        .bonds
        .iter()
        .find(|bond| {
            existing_node_ids.contains(bond.begin.as_str())
                || existing_node_ids.contains(bond.end.as_str())
        })
        .map(|bond| {
            if bond.stroke_width > 0.0 {
                bond.stroke_width
            } else {
                style_width
            }
        })
        .unwrap_or(style_width)
}

#[allow(clippy::too_many_arguments)]
fn insert_ring_bond(
    entry: &mut crate::EditableFragmentMut<'_>,
    begin_id: &str,
    end_id: &str,
    order: u8,
    double_placement: Option<DoubleBondPlacement>,
    preview: bool,
    preview_counter: &mut usize,
    engine: &Engine,
    stroke_width: f64,
    line_styles: crate::BondLineStyles,
    line_weights: crate::BondLineWeights,
) -> bool {
    if begin_id == end_id {
        return false;
    }
    if let Some(existing_bond) = entry.fragment.bonds.iter_mut().find(|bond| {
        (bond.begin == begin_id && bond.end == end_id)
            || (bond.begin == end_id && bond.end == begin_id)
    }) {
        let Some(placement) = double_placement.filter(|_| order == 2 && existing_bond.order == 2)
        else {
            return false;
        };
        let already_matches = existing_bond.double.as_ref().is_some_and(|double| {
            double.placement == placement && double.center_exit_side.is_none() && !double.frozen
        });
        if already_matches {
            return false;
        }
        existing_bond.double = Some(DoubleBond {
            placement,
            center_exit_side: None,
            frozen: false,
        });
        return true;
    }
    let bond_id = if preview {
        let id = format!("__preview_ring_bond_{}", *preview_counter);
        *preview_counter += 1;
        id
    } else {
        let id = format!("b_{}", engine.next_id + *preview_counter as u64);
        *preview_counter += 1;
        id
    };
    entry.fragment.bonds.push(Bond {
        id: bond_id,
        begin: begin_id.to_string(),
        end: end_id.to_string(),
        order: order.max(1),
        highlight_color: None,
        properties: Default::default(),
        double: double_placement.map(|placement| DoubleBond {
            placement,
            center_exit_side: None,
            frozen: false,
        }),
        stereo: None,
        stroke_width,
        stroke: None,
        bold_width: Some(engine.options.bold_bond_width_world_pt().value()),
        wedge_width: Some(engine.options.wedge_width_world_pt().value()),
        label_clip_margin: None,
        hash_spacing: Some(engine.options.hash_spacing_world_pt().value()),
        bond_spacing: Some(engine.options.bond_spacing_percent()),
        bond_spacing_absolute: None,
        margin_width: Some(engine.options.margin_width_world_pt().value()),
        line_styles,
        line_weights,
        meta: serde_json::Value::Null,
    });
    true
}

fn reusable_node_id_in_entry(entry: &crate::EditableFragment<'_>, point: Point) -> Option<String> {
    for node in &entry.fragment.nodes {
        let node_point = entry.world_point_for_node(node);
        if node_point.distance(point) <= RING_REUSE_RADIUS {
            return Some(node.id.clone());
        }
        if let Some(label) = &node.label {
            if let Some(bounds) = label.bbox() {
                let center = Point::new(
                    entry.object.transform.translate[0] + (bounds[0] + bounds[2]) * 0.5,
                    entry.object.transform.translate[1] + (bounds[1] + bounds[3]) * 0.5,
                );
                if center.distance(point) <= RING_REUSE_RADIUS {
                    return Some(node.id.clone());
                }
            }
        }
    }
    None
}

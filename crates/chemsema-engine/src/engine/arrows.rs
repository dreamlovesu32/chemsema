use super::*;
use serde_json::json;

fn round_point(point: Point) -> Point {
    Point::new(crate::round2(point.x), crate::round2(point.y))
}

pub(super) fn arrow_drag_end(start: Point, point: Point, alt_key: bool) -> Point {
    if alt_key {
        return point;
    }
    let dx = point.x - start.x;
    let dy = point.y - start.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length <= crate::EPSILON {
        return point;
    }
    let angle = nearest_angle(crate::angle_between(start, point), GLOBAL_SNAP_ANGLES);
    let direction = crate::direction_from_angle(angle);
    start.translated(direction.scaled(length))
}

fn arrow_head_dimensions(size: ArrowHeadSize, bold: bool) -> (f64, f64, f64) {
    let (length, center_length, width) = match size {
        ArrowHeadSize::Large => (22.5, 19.69, 5.63),
        ArrowHeadSize::Medium => (15.0, 13.13, 3.75),
        ArrowHeadSize::Small => (10.0, 8.75, 2.5),
    };
    if bold {
        (length * 2.0, center_length * 2.0, width * 2.0)
    } else {
        (length, center_length, width)
    }
}

fn open_arrow_head_dimensions(size: ArrowHeadSize, bold: bool) -> (f64, f64, f64) {
    let (length, center_length, width) = match size {
        ArrowHeadSize::Large => (12.0, 12.0, 3.0),
        ArrowHeadSize::Medium | ArrowHeadSize::Small => (6.0, 6.0, 1.5),
    };
    if bold {
        (length * 2.0, center_length * 2.0, width * 2.0)
    } else {
        (length, center_length, width)
    }
}

fn equilibrium_arrow_shaft_spacing(_size: ArrowHeadSize, _bold: bool) -> f64 {
    3.0
}

fn unequal_equilibrium_arrow_ratio() -> f64 {
    3.0
}

pub(super) fn arrow_payload_dimensions(
    variant: ArrowVariant,
    size: ArrowHeadSize,
    bold: bool,
) -> (f64, f64, f64) {
    match variant {
        ArrowVariant::Solid => arrow_head_dimensions(size, bold),
        ArrowVariant::Curved
        | ArrowVariant::CurvedMirror
        | ArrowVariant::Equilibrium
        | ArrowVariant::UnequalEquilibrium => arrow_head_dimensions(size, bold),
        ArrowVariant::Hollow | ArrowVariant::Open => open_arrow_head_dimensions(size, bold),
    }
}

fn arrow_payload_shaft_spacing(
    variant: ArrowVariant,
    size: ArrowHeadSize,
    bold: bool,
) -> Option<f64> {
    if matches!(
        variant,
        ArrowVariant::Equilibrium | ArrowVariant::UnequalEquilibrium
    ) {
        Some(equilibrium_arrow_shaft_spacing(size, bold))
    } else {
        None
    }
}

fn arrow_payload_equilibrium_ratio(variant: ArrowVariant) -> Option<f64> {
    if variant == ArrowVariant::UnequalEquilibrium {
        Some(unequal_equilibrium_arrow_ratio())
    } else {
        None
    }
}

fn arrow_curve_degrees(curve: ArrowCurve) -> f64 {
    match curve {
        ArrowCurve::Arc270 => 270.0,
        ArrowCurve::Arc180 => 180.0,
        ArrowCurve::Arc120 => 120.0,
        ArrowCurve::Arc90 => 90.0,
    }
}

fn line_object_arrow_curve(object: &SceneObject) -> f64 {
    object
        .payload
        .extra
        .get("arrowHead")
        .and_then(|value| value.get("curve"))
        .and_then(JsonValue::as_f64)
        .unwrap_or(0.0)
}

pub(super) fn arrow_curve_sweep_degrees(variant: ArrowVariant, curve: ArrowCurve) -> f64 {
    match variant {
        ArrowVariant::Curved => -arrow_curve_degrees(curve),
        ArrowVariant::CurvedMirror => arrow_curve_degrees(curve),
        ArrowVariant::Solid
        | ArrowVariant::Hollow
        | ArrowVariant::Open
        | ArrowVariant::Equilibrium
        | ArrowVariant::UnequalEquilibrium => 0.0,
    }
}

pub(super) fn arrow_endpoint_enabled(style: ArrowEndpointStyle) -> bool {
    !matches!(style, ArrowEndpointStyle::None)
}

pub(super) fn arrow_endpoint_payload_name(style: ArrowEndpointStyle) -> &'static str {
    match style {
        ArrowEndpointStyle::None => "none",
        ArrowEndpointStyle::Full => "full",
        ArrowEndpointStyle::Left => "half-left",
        ArrowEndpointStyle::Right => "half-right",
    }
}

pub(super) fn arrow_no_go_payload_name(no_go: ArrowNoGo) -> &'static str {
    match no_go {
        ArrowNoGo::None => "none",
        ArrowNoGo::Cross => "cross",
        ArrowNoGo::Hash => "hash",
    }
}

pub(super) fn arrow_variant_name(variant: ArrowVariant) -> &'static str {
    match variant {
        ArrowVariant::Solid => "solid",
        ArrowVariant::Curved => "curved",
        ArrowVariant::CurvedMirror => "curved-mirror",
        ArrowVariant::Hollow => "hollow",
        ArrowVariant::Open => "open",
        ArrowVariant::Equilibrium => "equilibrium",
        ArrowVariant::UnequalEquilibrium => "unequal-equilibrium",
    }
}

pub(super) fn ensure_arrow_style(
    document: &mut ChemSemaDocument,
    style_id: &str,
    stroke_width: f64,
) {
    document
        .styles
        .entry(style_id.to_string())
        .or_insert_with(|| {
            json!({
                "kind": "stroke",
                "stroke": "#000000",
                "strokeWidth": stroke_width,
                "lineCap": "butt",
                "lineJoin": "miter"
            })
        });
}

fn arrow_icon_variant_and_size(kind: &str) -> Option<(ArrowVariant, ArrowHeadSize)> {
    let (variant, size) = match kind {
        "equilibrium-small" => (ArrowVariant::Equilibrium, ArrowHeadSize::Small),
        "equilibrium-medium" => (ArrowVariant::Equilibrium, ArrowHeadSize::Medium),
        "equilibrium-large" => (ArrowVariant::Equilibrium, ArrowHeadSize::Large),
        "unequal-equilibrium-small" => (ArrowVariant::UnequalEquilibrium, ArrowHeadSize::Small),
        "unequal-equilibrium-medium" => (ArrowVariant::UnequalEquilibrium, ArrowHeadSize::Medium),
        "unequal-equilibrium-large" => (ArrowVariant::UnequalEquilibrium, ArrowHeadSize::Large),
        _ => return None,
    };
    Some((variant, size))
}

impl Engine {
    pub fn arrow_tool_icon_svg(kind: &str) -> String {
        let Some((variant, size)) = arrow_icon_variant_and_size(kind) else {
            return String::new();
        };
        let mut engine = Engine::new();
        engine.options.graphic_stroke_width = crate::DEFAULT_BOND_STROKE;
        let mut tool = engine.state.tool.clone();
        tool.active_tool = Tool::Arrow;
        tool.arrow_variant = variant;
        tool.arrow_head_size = size;
        tool.arrow_head_style = ArrowEndpointStyle::Left;
        tool.arrow_tail_style = ArrowEndpointStyle::Left;
        tool.arrow_bold = false;
        tool.arrow_no_go = ArrowNoGo::None;
        engine.set_tool_state(tool);

        let mut document = ChemSemaDocument::blank();
        document.objects.clear();
        let style_id = "style_arrow_default".to_string();
        ensure_arrow_style(
            &mut document,
            &style_id,
            engine.options.graphic_stroke_width,
        );
        document.objects.push(engine.arrow_scene_object(
            Point::new(5.0, 12.0),
            Point::new(31.0, 12.0),
            "__arrow_tool_icon".to_string(),
            style_id,
        ));
        crate::primitives_to_svg_viewbox(
            &crate::render_document(&document),
            [0.0, 0.0, 36.0, 24.0],
            Some("chemsema-icon cc-arrow-icon cc-kernel-arrow-icon"),
        )
        .replace("#000000", "currentColor")
    }

    pub(super) fn pointer_move_arrow(&mut self, event: PointerEvent) {
        let point = event.point();
        self.state.overlay.hover_endpoint = None;
        self.state.overlay.hover_bond_center = None;
        self.state.overlay.hover_text_box = None;
        self.state.overlay.hover_arrow = None;
        self.state.overlay.hover_shape = None;
        if let Some(mut drag) = self.arrow_drag.take() {
            if drag.start.distance(point) >= DRAG_START_THRESHOLD {
                drag.has_dragged = true;
            }
            if drag.has_dragged {
                let end = arrow_drag_end(drag.start, point, event.alt_key);
                drag.end = Some(end);
                self.state.overlay.preview = Some(BondPreview {
                    start: drag.start,
                    end,
                });
            }
            self.arrow_drag = Some(drag);
            return;
        }
        self.state.overlay.preview = None;
        self.state.overlay.hover_arrow =
            hit_test_arrow_center(&self.state.document, point, ARROW_HIT_RADIUS);
    }

    pub(super) fn pointer_down_arrow(&mut self, event: PointerEvent) {
        self.state.selection = SelectionState::default();
        self.clear_interaction();
        self.arrow_drag = Some(ArrowDragState {
            start: event.point(),
            end: None,
            has_dragged: false,
        });
    }

    pub(super) fn pointer_up_arrow(&mut self, event: PointerEvent) {
        let Some(drag) = self.arrow_drag.take() else {
            return;
        };
        self.state.overlay.preview = None;
        let point = event.point();
        if !drag.has_dragged && drag.start.distance(point) < DRAG_START_THRESHOLD {
            return;
        }
        let end = arrow_drag_end(drag.start, point, event.alt_key);
        if drag.start.distance(end) <= crate::EPSILON {
            return;
        }
        if self.add_arrow_between(drag.start, end).is_some() {
            self.state.overlay.hover_arrow = None;
            self.state.overlay.hover_shape = None;
        }
    }

    pub(super) fn add_arrow_between(&mut self, start: Point, end: Point) -> Option<String> {
        let command = EditorCommand::AddArrow {
            begin: CommandAnchor::from(start),
            end: CommandAnchor::from(end),
            variant: self.state.tool.arrow_variant,
            head_size: self.state.tool.arrow_head_size,
            curve: self.state.tool.arrow_curve,
            head_style: self.state.tool.arrow_head_style,
            tail_style: self.state.tool.arrow_tail_style,
            head: arrow_endpoint_enabled(self.state.tool.arrow_head_style),
            tail: arrow_endpoint_enabled(self.state.tool.arrow_tail_style),
            bold: self.state.tool.arrow_bold,
            no_go: self.state.tool.arrow_no_go,
        };
        let mut object_id = None;
        let changed = self.with_command(command, |engine| {
            object_id = engine.add_arrow_between_untracked(start, end);
            object_id.is_some()
        });
        changed.then_some(object_id).flatten()
    }

    pub(super) fn add_arrow_between_untracked(
        &mut self,
        start: Point,
        end: Point,
    ) -> Option<String> {
        self.push_undo_snapshot();
        self.state.selection = SelectionState::default();
        let style_id = self.arrow_style_id();
        ensure_arrow_style(
            &mut self.state.document,
            &style_id,
            self.options.graphic_stroke_width,
        );
        let object_id = self.next_id("obj_line");
        let object = self.arrow_scene_object(start, end, object_id.clone(), style_id);
        self.state.document.objects.push(object);
        self.attach_new_object_to_cell(start, object_id.clone());
        self.note_pending_select_target(PendingSelectTarget::GraphicObject(object_id.clone()));
        Some(object_id)
    }

    pub(super) fn set_arrow_geometry_direct(
        &mut self,
        object_id: &str,
        start: Point,
        end: Point,
        curve: Option<f64>,
        head_style: Option<ArrowEndpointStyle>,
        tail_style: Option<ArrowEndpointStyle>,
    ) -> bool {
        if start.distance(end) <= crate::EPSILON {
            return false;
        }
        self.push_undo_snapshot();
        let mut changed = update_direct_arrow_object_points(self, object_id, start, end);
        if let Some(curve) = curve {
            if curve.is_finite() {
                changed |= update_direct_arrow_object_curve(self, object_id, curve);
            }
        }
        changed |= update_arrow_object_endpoint_styles(self, object_id, head_style, tail_style);
        if changed {
            self.note_pending_select_target(PendingSelectTarget::GraphicObject(
                object_id.to_string(),
            ));
        }
        changed
    }

    pub(super) fn arrow_scene_object(
        &self,
        start: Point,
        end: Point,
        object_id: String,
        style_id: String,
    ) -> SceneObject {
        let (length, center_length, width) = arrow_payload_dimensions(
            self.state.tool.arrow_variant,
            self.state.tool.arrow_head_size,
            self.state.tool.arrow_bold,
        );
        let shaft_spacing = arrow_payload_shaft_spacing(
            self.state.tool.arrow_variant,
            self.state.tool.arrow_head_size,
            self.state.tool.arrow_bold,
        );
        let equilibrium_ratio = arrow_payload_equilibrium_ratio(self.state.tool.arrow_variant);
        let head_style = self.state.tool.arrow_head_style;
        let tail_style = self.state.tool.arrow_tail_style;
        let head_enabled = arrow_endpoint_enabled(head_style);
        let tail_enabled = arrow_endpoint_enabled(tail_style);
        let mut extra = std::collections::BTreeMap::new();
        extra.insert("kind".to_string(), json!("line"));
        extra.insert(
            "points".to_string(),
            json!([
                [round_point(start).x, round_point(start).y],
                [round_point(end).x, round_point(end).y]
            ]),
        );
        extra.insert(
            "head".to_string(),
            JsonValue::String(if head_enabled { "end" } else { "none" }.to_string()),
        );
        extra.insert(
            "tail".to_string(),
            JsonValue::String(if tail_enabled { "start" } else { "none" }.to_string()),
        );
        let curve =
            arrow_curve_sweep_degrees(self.state.tool.arrow_variant, self.state.tool.arrow_curve);
        let mut arrow_head_payload = json!({
                "kind": arrow_variant_name(self.state.tool.arrow_variant),
                "curve": curve,
                "head": arrow_endpoint_payload_name(head_style),
                "tail": arrow_endpoint_payload_name(tail_style),
                "length": length,
                "centerLength": center_length,
                "width": width,
                "bold": self.state.tool.arrow_bold,
                "noGo": arrow_no_go_payload_name(self.state.tool.arrow_no_go),
        });
        if let Some(shaft_spacing) = shaft_spacing {
            if let Some(object) = arrow_head_payload.as_object_mut() {
                object.insert("shaftSpacing".to_string(), json!(shaft_spacing));
            }
        }
        if let Some(equilibrium_ratio) = equilibrium_ratio {
            if let Some(object) = arrow_head_payload.as_object_mut() {
                object.insert("equilibriumRatio".to_string(), json!(equilibrium_ratio));
            }
        }
        extra.insert("arrowHead".to_string(), arrow_head_payload);
        if let Some(geometry) = crate::default_arrow_arc_geometry_payload(start, end, curve) {
            extra.insert("arrowGeometry".to_string(), geometry);
        }
        SceneObject {
            id: object_id,
            object_type: "line".to_string(),
            name: "arrow".to_string(),
            visible: true,
            locked: false,
            z_index: 20,
            transform: crate::Transform::identity(),
            style_ref: Some(style_id),
            link_policy: Default::default(),
            meta: json!({"source": "chemsema-editor"}),
            payload: crate::ObjectPayload {
                resource_ref: None,
                bbox: None,
                spectrum: None,
                geometry: None,
                constraint: None,
                table: None,
                stoichiometry_grid: None,
                gel_electrophoresis: None,
                plasmid_map: None,
                bio_shape: None,
                extra,
            },
            children: Vec::new(),
        }
    }

    pub(super) fn arrow_style_id(&self) -> String {
        if (self.options.graphic_stroke_width - crate::DEFAULT_BOND_STROKE).abs() <= crate::EPSILON
        {
            "style_arrow_default".to_string()
        } else {
            format!("style_arrow_{:.2}", self.options.graphic_stroke_width).replace('.', "_")
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_arrow_options_to_selection(
        &mut self,
        variant: ArrowVariant,
        head_size: ArrowHeadSize,
        curve: ArrowCurve,
        head_style: ArrowEndpointStyle,
        tail_style: ArrowEndpointStyle,
        head: bool,
        tail: bool,
        bold: bool,
        no_go: ArrowNoGo,
    ) -> bool {
        let object_ids = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter(|object_id| {
                !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(object_id)
            })
            .cloned()
            .collect::<Vec<_>>();
        if object_ids.is_empty() {
            return false;
        }
        let command = EditorCommand::ApplyArrowStyle {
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
        };
        self.with_command(command, |engine| {
            engine.apply_arrow_options_to_selection_untracked(
                variant, head_size, curve, head_style, tail_style, bold, no_go,
            )
        })
    }

    fn swappable_arrowheads(&self, id: &str) -> Option<(ArrowEndpointStyle, ArrowEndpointStyle)> {
        let document = &self.state.document;
        let object = document.find_scene_object(id)?;
        if object.object_type != "line" || document.scene_object_is_effectively_locked(id) {
            return None;
        }
        let head = crate::line_object_endpoint_style(object, "head", "end");
        let tail = crate::line_object_endpoint_style(object, "tail", "start");
        (head != tail).then_some((head, tail))
    }

    pub(super) fn can_swap_arrowheads(&self) -> bool {
        self.state
            .selection
            .arrow_objects
            .iter()
            .any(|id| self.swappable_arrowheads(id).is_some())
    }

    pub fn swap_selected_arrowheads(&mut self) -> bool {
        let changes: Vec<_> = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter_map(|id| self.swappable_arrowheads(id).map(|ends| (id.clone(), ends)))
            .collect();
        if changes.is_empty() {
            return false;
        }
        let object_ids = changes.iter().map(|(id, _)| id.clone()).collect();
        self.with_command(EditorCommand::SwapArrowheads { object_ids }, |engine| {
            engine.push_undo_snapshot();
            let mut changed = false;
            for (id, (head, tail)) in changes {
                changed |= update_arrow_object_endpoint_styles(engine, &id, Some(tail), Some(head));
            }
            if !changed {
                engine.undo_stack.pop();
                return false;
            }
            engine.state.overlay.hover_arrow = None;
            engine.state.overlay.hover_shape = None;
            true
        })
    }

    pub fn apply_arrow_endpoints_to_selection(
        &mut self,
        head_style: Option<ArrowEndpointStyle>,
        tail_style: Option<ArrowEndpointStyle>,
    ) -> bool {
        if head_style.is_none() && tail_style.is_none() {
            return false;
        }
        let object_ids = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter(|object_id| {
                !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(object_id)
            })
            .cloned()
            .collect::<Vec<_>>();
        if object_ids.is_empty() {
            return false;
        }
        let command = EditorCommand::ApplyArrowEndpoints {
            object_ids,
            head_style,
            tail_style,
        };
        self.with_command(command, |engine| {
            engine.apply_arrow_endpoints_to_selection_untracked(head_style, tail_style)
        })
    }

    fn apply_arrow_endpoints_to_selection_untracked(
        &mut self,
        head_style: Option<ArrowEndpointStyle>,
        tail_style: Option<ArrowEndpointStyle>,
    ) -> bool {
        let object_ids = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter(|object_id| {
                !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(object_id)
                    && self
                        .state
                        .document
                        .find_scene_object(object_id)
                        .is_some_and(|object| object.object_type == "line")
            })
            .cloned()
            .collect::<Vec<_>>();
        if object_ids.is_empty() {
            return false;
        }
        self.push_undo_snapshot();
        let mut changed = false;
        for object_id in object_ids {
            changed |=
                update_arrow_object_endpoint_styles(self, &object_id, head_style, tail_style);
        }
        if !changed {
            self.undo_stack.pop();
            return false;
        }
        self.state.overlay.hover_arrow = None;
        self.state.overlay.hover_shape = None;
        true
    }

    pub fn apply_arrow_style_patch_to_selection(&mut self, patch: ArrowStylePatch) -> bool {
        if patch.is_empty() {
            return false;
        }
        let object_ids = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter(|object_id| {
                !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(object_id)
            })
            .cloned()
            .collect::<Vec<_>>();
        if object_ids.is_empty() {
            return false;
        }
        let command = EditorCommand::ApplyArrowStylePatch { object_ids, patch };
        self.with_command(command, |engine| {
            engine.apply_arrow_style_patch_to_selection_untracked(patch)
        })
    }

    fn apply_arrow_style_patch_to_selection_untracked(&mut self, patch: ArrowStylePatch) -> bool {
        if patch.is_empty() {
            return false;
        }
        let object_ids = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter(|object_id| {
                !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(object_id)
                    && self
                        .state
                        .document
                        .find_scene_object(object_id)
                        .is_some_and(|object| object.object_type == "line")
            })
            .cloned()
            .collect::<Vec<_>>();
        if object_ids.is_empty() {
            return false;
        }
        self.push_undo_snapshot();
        let mut changed = false;
        for object_id in object_ids {
            changed |= update_arrow_object_style_patch(self, &object_id, patch);
        }
        if !changed {
            self.undo_stack.pop();
            return false;
        }
        self.state.overlay.hover_arrow = None;
        self.state.overlay.hover_shape = None;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_arrow_options_to_selection_untracked(
        &mut self,
        variant: ArrowVariant,
        head_size: ArrowHeadSize,
        curve: ArrowCurve,
        head_style: ArrowEndpointStyle,
        tail_style: ArrowEndpointStyle,
        bold: bool,
        no_go: ArrowNoGo,
    ) -> bool {
        let selected: std::collections::BTreeSet<String> = self
            .state
            .selection
            .arrow_objects
            .iter()
            .filter(|object_id| {
                !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(object_id)
            })
            .cloned()
            .collect();
        if selected.is_empty() {
            return false;
        }
        let (length, center_length, width) = arrow_payload_dimensions(variant, head_size, bold);
        let shaft_spacing = arrow_payload_shaft_spacing(variant, head_size, bold);
        let equilibrium_ratio = arrow_payload_equilibrium_ratio(variant);
        let mut updates = Vec::new();
        for (index, object) in self.state.document.objects.iter().enumerate() {
            if object.object_type != "line" || !selected.contains(&object.id) {
                continue;
            }
            let mut next_extra = object.payload.extra.clone();
            next_extra.insert(
                "head".to_string(),
                JsonValue::String(
                    if arrow_endpoint_enabled(head_style) {
                        "end"
                    } else {
                        "none"
                    }
                    .to_string(),
                ),
            );
            next_extra.insert(
                "tail".to_string(),
                JsonValue::String(
                    if arrow_endpoint_enabled(tail_style) {
                        "start"
                    } else {
                        "none"
                    }
                    .to_string(),
                ),
            );
            let curve_degrees = if matches!(
                variant,
                ArrowVariant::Hollow | ArrowVariant::Equilibrium | ArrowVariant::UnequalEquilibrium
            ) {
                line_object_arrow_curve(object)
            } else {
                arrow_curve_sweep_degrees(variant, curve)
            };
            let mut arrow_head_payload = json!({
                    "kind": arrow_variant_name(variant),
                    "curve": curve_degrees,
                    "head": arrow_endpoint_payload_name(head_style),
                    "tail": arrow_endpoint_payload_name(tail_style),
                    "length": length,
                    "centerLength": center_length,
                    "width": width,
                    "bold": bold,
                    "noGo": arrow_no_go_payload_name(no_go),
            });
            if let Some(shaft_spacing) = shaft_spacing {
                if let Some(object) = arrow_head_payload.as_object_mut() {
                    object.insert("shaftSpacing".to_string(), json!(shaft_spacing));
                }
            }
            if let Some(equilibrium_ratio) = equilibrium_ratio {
                if let Some(object) = arrow_head_payload.as_object_mut() {
                    object.insert("equilibriumRatio".to_string(), json!(equilibrium_ratio));
                }
            }
            next_extra.insert("arrowHead".to_string(), arrow_head_payload);
            if let Some((start, end)) = crate::arrow_payload_line_endpoints(&next_extra) {
                if let Some(geometry) =
                    crate::default_arrow_arc_geometry_payload(start, end, curve_degrees)
                {
                    next_extra.insert("arrowGeometry".to_string(), geometry);
                } else {
                    next_extra.remove("arrowGeometry");
                }
            }
            if object.payload.extra != next_extra
                || object.style_ref.as_deref() != Some("style_arrow_default")
            {
                updates.push((index, next_extra));
            }
        }
        if updates.is_empty() {
            return false;
        }
        self.push_undo_snapshot();
        for (index, next_extra) in updates {
            if let Some(object) = self.state.document.objects.get_mut(index) {
                object.payload.extra = next_extra;
                object.style_ref = Some("style_arrow_default".to_string());
            }
        }
        self.state.overlay.hover_arrow = None;
        self.state.overlay.hover_shape = None;
        true
    }
}

fn update_arrow_object_endpoint_styles(
    engine: &mut Engine,
    object_id: &str,
    head_style: Option<ArrowEndpointStyle>,
    tail_style: Option<ArrowEndpointStyle>,
) -> bool {
    if head_style.is_none() && tail_style.is_none() {
        return false;
    }
    let Some(object) = engine
        .state
        .document
        .find_scene_object_mut(object_id)
        .filter(|object| object.object_type == "line")
    else {
        return false;
    };
    let mut changed = false;
    let mut arrow_head = object
        .payload
        .extra
        .get("arrowHead")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let Some(arrow_head_object) = arrow_head.as_object_mut() else {
        return false;
    };
    if let Some(style) = head_style {
        let legacy_value = if arrow_endpoint_enabled(style) {
            "end"
        } else {
            "none"
        };
        if object.payload.extra.get("head").and_then(JsonValue::as_str) != Some(legacy_value) {
            object
                .payload
                .extra
                .insert("head".to_string(), json!(legacy_value));
            changed = true;
        }
        let payload_value = arrow_endpoint_payload_name(style);
        if arrow_head_object.get("head").and_then(JsonValue::as_str) != Some(payload_value) {
            arrow_head_object.insert("head".to_string(), json!(payload_value));
            changed = true;
        }
    }
    if let Some(style) = tail_style {
        let legacy_value = if arrow_endpoint_enabled(style) {
            "start"
        } else {
            "none"
        };
        if object.payload.extra.get("tail").and_then(JsonValue::as_str) != Some(legacy_value) {
            object
                .payload
                .extra
                .insert("tail".to_string(), json!(legacy_value));
            changed = true;
        }
        let payload_value = arrow_endpoint_payload_name(style);
        if arrow_head_object.get("tail").and_then(JsonValue::as_str) != Some(payload_value) {
            arrow_head_object.insert("tail".to_string(), json!(payload_value));
            changed = true;
        }
    }
    if object.payload.extra.get("arrowHead") != Some(&arrow_head) {
        object
            .payload
            .extra
            .insert("arrowHead".to_string(), arrow_head);
        changed = true;
    }
    changed
}

fn update_arrow_object_style_patch(
    engine: &mut Engine,
    object_id: &str,
    patch: ArrowStylePatch,
) -> bool {
    if patch.is_empty() {
        return false;
    }
    let Some(object) = engine
        .state
        .document
        .find_scene_object_mut(object_id)
        .filter(|object| object.object_type == "line")
    else {
        return false;
    };
    let original_extra = object.payload.extra.clone();
    let current_variant = line_object_arrow_variant(object);
    let current_bold = line_object_arrow_bold(object);
    let current_size = line_object_arrow_head_size(object, current_variant, current_bold);
    let current_curve = line_object_arrow_curve_choice(object);
    let variant = patch.variant.unwrap_or(current_variant);
    let bold = patch.bold.unwrap_or(current_bold);
    let head_size = patch.head_size.unwrap_or(current_size);
    let curve = patch.curve.unwrap_or(current_curve);
    let dimensions_changed =
        patch.variant.is_some() || patch.head_size.is_some() || patch.bold.is_some();
    let curve_changed = patch.variant.is_some() || patch.curve.is_some();

    let mut arrow_head = object
        .payload
        .extra
        .get("arrowHead")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let Some(arrow_head_object) = arrow_head.as_object_mut() else {
        return false;
    };
    if patch.variant.is_some() {
        arrow_head_object.insert("kind".to_string(), json!(arrow_variant_name(variant)));
    }
    if curve_changed {
        arrow_head_object.insert(
            "curve".to_string(),
            json!(arrow_curve_sweep_degrees(variant, curve)),
        );
    }
    if dimensions_changed {
        let (length, center_length, width) = arrow_payload_dimensions(variant, head_size, bold);
        arrow_head_object.insert("length".to_string(), json!(length));
        arrow_head_object.insert("centerLength".to_string(), json!(center_length));
        arrow_head_object.insert("width".to_string(), json!(width));
        if let Some(shaft_spacing) = arrow_payload_shaft_spacing(variant, head_size, bold) {
            arrow_head_object.insert("shaftSpacing".to_string(), json!(shaft_spacing));
        } else {
            arrow_head_object.remove("shaftSpacing");
        }
        if let Some(ratio) = arrow_payload_equilibrium_ratio(variant) {
            arrow_head_object.insert("equilibriumRatio".to_string(), json!(ratio));
        } else {
            arrow_head_object.remove("equilibriumRatio");
        }
    }
    if let Some(value) = patch.bold {
        arrow_head_object.insert("bold".to_string(), json!(value));
    }
    if let Some(value) = patch.no_go {
        arrow_head_object.insert("noGo".to_string(), json!(arrow_no_go_payload_name(value)));
    }
    if let Some(style) = patch.head_style {
        arrow_head_object.insert(
            "head".to_string(),
            json!(arrow_endpoint_payload_name(style)),
        );
        object.payload.extra.insert(
            "head".to_string(),
            json!(if arrow_endpoint_enabled(style) {
                "end"
            } else {
                "none"
            }),
        );
    }
    if let Some(style) = patch.tail_style {
        arrow_head_object.insert(
            "tail".to_string(),
            json!(arrow_endpoint_payload_name(style)),
        );
        object.payload.extra.insert(
            "tail".to_string(),
            json!(if arrow_endpoint_enabled(style) {
                "start"
            } else {
                "none"
            }),
        );
    }
    object
        .payload
        .extra
        .insert("arrowHead".to_string(), arrow_head);
    if curve_changed {
        refresh_direct_arrow_arc_geometry(object);
    }
    object.payload.extra != original_extra
}

pub(super) fn set_line_arrow_bold_preserving_size(object: &mut SceneObject, bold: bool) -> bool {
    let variant = line_object_arrow_variant(object);
    let previous = line_object_arrow_bold(object);
    if previous == bold {
        return false;
    }
    let head_size = line_object_arrow_head_size(object, variant, previous);
    let Some(arrow_head) = object
        .payload
        .extra
        .get_mut("arrowHead")
        .and_then(JsonValue::as_object_mut)
    else {
        return false;
    };
    let (length, center_length, width) = arrow_payload_dimensions(variant, head_size, bold);
    arrow_head.insert("length".to_string(), json!(length));
    arrow_head.insert("centerLength".to_string(), json!(center_length));
    arrow_head.insert("width".to_string(), json!(width));
    arrow_head.insert("bold".to_string(), json!(bold));
    if let Some(shaft_spacing) = arrow_payload_shaft_spacing(variant, head_size, bold) {
        arrow_head.insert("shaftSpacing".to_string(), json!(shaft_spacing));
    } else {
        arrow_head.remove("shaftSpacing");
    }
    true
}

fn line_object_arrow_variant(object: &SceneObject) -> ArrowVariant {
    match object
        .payload
        .extra
        .get("arrowHead")
        .and_then(|value| value.get("kind"))
        .and_then(JsonValue::as_str)
        .unwrap_or("solid")
        .to_ascii_lowercase()
        .as_str()
    {
        "curved" => ArrowVariant::Curved,
        "curved-mirror" => ArrowVariant::CurvedMirror,
        "hollow" => ArrowVariant::Hollow,
        "open" => ArrowVariant::Open,
        "equilibrium" => ArrowVariant::Equilibrium,
        "unequal-equilibrium" => ArrowVariant::UnequalEquilibrium,
        _ => ArrowVariant::Solid,
    }
}

fn line_object_arrow_bold(object: &SceneObject) -> bool {
    object
        .payload
        .extra
        .get("arrowHead")
        .and_then(|value| value.get("bold"))
        .and_then(JsonValue::as_bool)
        .unwrap_or(false)
}

fn line_object_arrow_head_size(
    object: &SceneObject,
    variant: ArrowVariant,
    bold: bool,
) -> ArrowHeadSize {
    let length = object
        .payload
        .extra
        .get("arrowHead")
        .and_then(|value| value.get("length"))
        .and_then(JsonValue::as_f64)
        .unwrap_or(10.0)
        / if bold { 2.0 } else { 1.0 };
    if matches!(variant, ArrowVariant::Hollow | ArrowVariant::Open) {
        if length >= 9.0 {
            ArrowHeadSize::Large
        } else {
            ArrowHeadSize::Small
        }
    } else if length >= 18.0 {
        ArrowHeadSize::Large
    } else if length >= 12.5 {
        ArrowHeadSize::Medium
    } else {
        ArrowHeadSize::Small
    }
}

fn line_object_arrow_curve_choice(object: &SceneObject) -> ArrowCurve {
    let curve = line_object_arrow_curve(object).abs();
    if curve >= 260.0 {
        ArrowCurve::Arc270
    } else if curve >= 150.0 {
        ArrowCurve::Arc180
    } else if curve >= 105.0 {
        ArrowCurve::Arc120
    } else {
        ArrowCurve::Arc90
    }
}

fn refresh_direct_arrow_arc_geometry(object: &mut SceneObject) {
    let curve = object
        .payload
        .extra
        .get("arrowHead")
        .and_then(|value| value.get("curve"))
        .and_then(JsonValue::as_f64)
        .unwrap_or(0.0);
    let Some((start, end)) = crate::arrow_payload_line_endpoints(&object.payload.extra) else {
        object.payload.extra.remove("arrowGeometry");
        return;
    };
    if let Some(geometry) = crate::default_arrow_arc_geometry_payload(start, end, curve) {
        object
            .payload
            .extra
            .insert("arrowGeometry".to_string(), geometry);
    } else {
        object.payload.extra.remove("arrowGeometry");
    }
}

fn update_direct_arrow_object_points(
    engine: &mut Engine,
    object_id: &str,
    start: Point,
    end: Point,
) -> bool {
    let Some(object) = engine
        .state
        .document
        .find_scene_object_mut(object_id)
        .filter(|object| object.object_type == "line")
    else {
        return false;
    };
    let tx = object.transform.translate[0];
    let ty = object.transform.translate[1];
    let next_points = json!([[start.x - tx, start.y - ty], [end.x - tx, end.y - ty]]);
    if object.payload.extra.get("points") == Some(&next_points) {
        return false;
    }
    object
        .payload
        .extra
        .insert("points".to_string(), next_points);
    refresh_direct_arrow_arc_geometry(object);
    true
}

fn update_direct_arrow_object_curve(engine: &mut Engine, object_id: &str, curve: f64) -> bool {
    let Some(object) = engine
        .state
        .document
        .find_scene_object_mut(object_id)
        .filter(|object| object.object_type == "line")
    else {
        return false;
    };
    let mut arrow_head = object
        .payload
        .extra
        .get("arrowHead")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let Some(arrow_head_object) = arrow_head.as_object_mut() else {
        return false;
    };
    let rounded_curve = (curve * 1000.0).round() / 1000.0;
    arrow_head_object.insert("curve".to_string(), json!(rounded_curve));
    let kind = arrow_head_object
        .get("kind")
        .and_then(JsonValue::as_str)
        .unwrap_or("solid")
        .to_ascii_lowercase();
    if kind == "open" {
        arrow_head_object.insert("curve".to_string(), json!(0.0));
    } else if kind != "hollow" && kind != "equilibrium" && kind != "unequal-equilibrium" {
        let next_kind = if rounded_curve < -crate::EPSILON {
            "curved"
        } else if rounded_curve > crate::EPSILON {
            "curved-mirror"
        } else {
            "solid"
        };
        arrow_head_object.insert("kind".to_string(), json!(next_kind));
    }
    if object.payload.extra.get("arrowHead") == Some(&arrow_head) {
        return false;
    }
    object
        .payload
        .extra
        .insert("arrowHead".to_string(), arrow_head);
    refresh_direct_arrow_arc_geometry(object);
    true
}

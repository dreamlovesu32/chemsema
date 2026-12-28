use super::text_edit::{
    endpoint_label_world_bounds, refresh_attached_node_label_geometry_for_all_nodes,
    text_object_arrange_bounds, text_object_world_bounds,
};
use super::{
    ArrowEditDragState, ArrowEditMode, CommandDelta, CommandTargetSet, EditorCommand, Engine,
    HistoryEntry, PendingSelectTarget,
};
use crate::{
    angle_between, arrow_endpoint_style_handle_points, arrow_object_focus_points,
    arrow_object_handle_points, arrow_object_has_curve_handle, bracket_object_visual_bounds,
    curve_object_visual_bounds, direction_from_angle, fragment_bond_visual_bounds,
    hit_test_arrow_center, hit_test_bond_center, hit_test_endpoint, line_object_arrow_dimension,
    line_object_endpoint_style, line_object_graphic_stroke_width, line_object_points,
    line_object_visual_bounds, nearest_angle, point_at_distance_from_start, point_in_polygon,
    polyline_length, rotate_point_around, round2, shape_object_visual_bounds, ArrowEndpointStyle,
    HoverTextBox, Point, RenderPrimitive, RenderRole, SceneObject, SelectionState,
    ARROW_HIT_RADIUS, BOND_CENTER_HIT_RADIUS, DEFAULT_BOND_LENGTH, DRAG_START_THRESHOLD,
    ENDPOINT_FOCUS_RADIUS, ENDPOINT_HIT_RADIUS, GLOBAL_SNAP_ANGLES,
};
use serde_json::{json, Value as JsonValue};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const SELECTION_NODE_BOX_SIZE: f64 = ENDPOINT_FOCUS_RADIUS * 2.0;
const SELECTION_BOX_STROKE_WIDTH: f64 = 1.0;
const SELECTION_BOND_DOT_RADIUS: f64 = 0.5;
const SELECTION_RESIZE_HANDLE_SIZE: f64 = 2.0;
const SELECTION_ROTATE_HANDLE_RADIUS: f64 = 3.75;
const SELECTION_ROTATE_HANDLE_OFFSET: f64 = 13.5;
const SELECTION_CENTER_CROSS_HALF_SIZE: f64 = 3.75;

#[path = "select/arrange.rs"]
mod arrange;
#[path = "select/arrows.rs"]
mod arrows;
#[path = "select/drag.rs"]
pub(super) mod drag;
#[path = "select/geometry.rs"]
mod geometry;
#[path = "select/render.rs"]
mod render;

use self::arrange::*;
use self::arrows::*;
pub(in crate::engine) use self::drag::translated_scene_object;
use self::drag::*;
use self::geometry::*;
use self::render::*;

pub(super) fn object_selection_bounds_for_render(
    document: &crate::ChemSemaDocument,
    object: &crate::SceneObject,
) -> Option<[f64; 4]> {
    scene_object_selection_bounds(document, object)
        .map(|bounds| [bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y])
}

fn selection_state_has_items(selection: &SelectionState) -> bool {
    selection.region
        || !selection.nodes.is_empty()
        || !selection.bonds.is_empty()
        || !selection.label_nodes.is_empty()
        || !selection.arrow_objects.is_empty()
        || !selection.text_objects.is_empty()
}

fn selection_contains_native_annotation(engine: &Engine) -> bool {
    engine
        .state
        .selection
        .arrow_objects
        .iter()
        .any(|object_id| {
            engine
                .state
                .document
                .find_scene_object(object_id)
                .is_some_and(|object| {
                    matches!(
                        object.kind(),
                        crate::SceneObjectKind::Geometry | crate::SceneObjectKind::Constraint
                    )
                })
        })
}

#[derive(Clone)]
enum SelectHit {
    TextObject { object_id: String },
    ArrowObject { object_id: String },
    Label { node_id: String },
    Node { node_id: String },
    Bond { bond_id: String },
}

#[derive(Clone, Copy)]
struct AxisBounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl AxisBounds {
    fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x: min_x.min(max_x),
            min_y: min_y.min(max_y),
            max_x: min_x.max(max_x),
            max_y: min_y.max(max_y),
        }
    }

    fn around_point(point: Point, half_size: f64) -> Self {
        Self::new(
            point.x - half_size,
            point.y - half_size,
            point.x + half_size,
            point.y + half_size,
        )
    }

    fn from_array(bounds: [f64; 4]) -> Self {
        Self::new(bounds[0], bounds[1], bounds[2], bounds[3])
    }

    fn center(&self) -> Point {
        Point::new(
            (self.min_x + self.max_x) * 0.5,
            (self.min_y + self.max_y) * 0.5,
        )
    }

    fn include_point(&mut self, point: Point) {
        self.min_x = self.min_x.min(point.x);
        self.min_y = self.min_y.min(point.y);
        self.max_x = self.max_x.max(point.x);
        self.max_y = self.max_y.max(point.y);
    }

    fn include_bounds(&mut self, bounds: AxisBounds) {
        self.min_x = self.min_x.min(bounds.min_x);
        self.min_y = self.min_y.min(bounds.min_y);
        self.max_x = self.max_x.max(bounds.max_x);
        self.max_y = self.max_y.max(bounds.max_y);
    }

    fn expanded(self, amount: f64) -> Self {
        Self {
            min_x: self.min_x - amount,
            min_y: self.min_y - amount,
            max_x: self.max_x + amount,
            max_y: self.max_y + amount,
        }
    }

    fn with_minimum_size(self, minimum: f64) -> Self {
        let expand_x = (minimum - self.width()).max(0.0) * 0.5;
        let expand_y = (minimum - self.height()).max(0.0) * 0.5;
        Self {
            min_x: self.min_x - expand_x,
            min_y: self.min_y - expand_y,
            max_x: self.max_x + expand_x,
            max_y: self.max_y + expand_y,
        }
    }

    fn width(self) -> f64 {
        (self.max_x - self.min_x).max(0.0)
    }

    fn height(self) -> f64 {
        (self.max_y - self.min_y).max(0.0)
    }

    fn center_x(self) -> f64 {
        (self.min_x + self.max_x) * 0.5
    }

    fn center_y(self) -> f64 {
        (self.min_y + self.max_y) * 0.5
    }
}

struct ComponentSelection {
    node_ids: Vec<String>,
    label_node_ids: Vec<String>,
    bond_ids: Vec<String>,
    complete: bool,
}

#[derive(Clone, Copy)]
enum FragmentItemKind {
    Node,
    Label,
    Bond,
}

#[derive(Clone, Copy)]
struct FragmentSelectionItem {
    kind: FragmentItemKind,
    bounds: AxisBounds,
    center: Point,
}

#[derive(Clone)]
struct SelectionArrangeItem {
    original_bounds: AxisBounds,
    bounds: AxisBounds,
    fragment_object_id: Option<String>,
    node_ids: Vec<String>,
    text_object_ids: Vec<String>,
    mirror_x: Option<f64>,
    mirror_y: Option<f64>,
}

#[derive(Clone)]
struct NodeMoveOriginal {
    object_id: String,
    node_id: String,
    position: [f64; 2],
    label: Option<crate::NodeLabel>,
}

#[derive(Clone)]
struct TextMoveOriginal {
    object_id: String,
    object: SceneObject,
}

#[derive(Clone)]
enum SelectionMoveMode {
    Translate,
    TerminalNode {
        node_id: String,
        pivot: Point,
        length: f64,
    },
}

#[derive(Clone)]
pub(super) struct SelectionMoveDrag {
    start: Point,
    node_originals: Vec<NodeMoveOriginal>,
    text_originals: Vec<TextMoveOriginal>,
    attached_symbol_translations: Vec<(String, [f64; 2])>,
    mode: SelectionMoveMode,
    preserve_selection_after_drag: bool,
    clear_selection_after_drag: bool,
    transient_only: bool,
    preview_point: Option<Point>,
    before: Option<HistoryEntry>,
    changed: bool,
}

#[derive(Clone)]
pub(super) struct SelectionRotateDrag {
    center: Point,
    start_angle: f64,
    node_originals: Vec<NodeMoveOriginal>,
    text_originals: Vec<TextMoveOriginal>,
    before: Option<HistoryEntry>,
    changed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionResizeHandle {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

impl SelectionResizeHandle {
    fn from_name(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().replace(['_', '-'], "").as_str() {
            "n" | "north" | "top" => Some(Self::North),
            "s" | "south" | "bottom" => Some(Self::South),
            "e" | "east" | "right" => Some(Self::East),
            "w" | "west" | "left" => Some(Self::West),
            "ne" | "northeast" | "topright" => Some(Self::NorthEast),
            "nw" | "northwest" | "topleft" => Some(Self::NorthWest),
            "se" | "southeast" | "bottomright" => Some(Self::SouthEast),
            "sw" | "southwest" | "bottomleft" => Some(Self::SouthWest),
            _ => None,
        }
    }

    fn is_corner(self) -> bool {
        matches!(
            self,
            Self::NorthEast | Self::NorthWest | Self::SouthEast | Self::SouthWest
        )
    }

    fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::NorthEast => "northeast",
            Self::NorthWest => "northwest",
            Self::SouthEast => "southeast",
            Self::SouthWest => "southwest",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelectionRotateHandleShape {
    Circle,
    Square,
}

#[derive(Clone, Copy)]
struct SelectionOverlayBehavior {
    show_resize_handles: bool,
    show_rotate_handle: bool,
    rotate_handle_shape: SelectionRotateHandleShape,
    show_rotate_glyph: bool,
    show_center_cross: bool,
    use_global_bounds_only: bool,
}

impl Default for SelectionOverlayBehavior {
    fn default() -> Self {
        Self {
            show_resize_handles: true,
            show_rotate_handle: true,
            rotate_handle_shape: SelectionRotateHandleShape::Circle,
            show_rotate_glyph: true,
            show_center_cross: false,
            use_global_bounds_only: false,
        }
    }
}

#[derive(Clone)]
struct ObjectResizeOriginal {
    object: SceneObject,
}

#[derive(Clone)]
pub(super) struct SelectionResizeDrag {
    handle: SelectionResizeHandle,
    bounds: AxisBounds,
    node_originals: Vec<NodeMoveOriginal>,
    object_originals: Vec<ObjectResizeOriginal>,
    before: Option<HistoryEntry>,
    changed: bool,
}

impl Engine {
    pub fn selection_contains_point(&self, point: Point) -> bool {
        let mut hit_bounds = self.selection_hit_bounds();
        hit_bounds.extend(self.explicit_selected_object_hit_bounds());
        if hit_bounds
            .iter()
            .any(|bounds| point_in_bounds(point, *bounds))
        {
            return true;
        }
        if let Some(hit) = self.select_hit_at_point(point) {
            if selection_contains_hit(&self.state.selection, &hit) {
                return true;
            }
        }
        let mut selection_bounds = None;
        for bounds in hit_bounds {
            include_optional_bounds(&mut selection_bounds, bounds);
        }
        selection_bounds.is_some_and(|bounds| point_in_bounds(point, bounds))
    }

    fn explicit_selected_object_hit_bounds(&self) -> Vec<AxisBounds> {
        let mut bounds = Vec::new();
        for object in self.state.document.visible_scene_objects() {
            if !object.visible {
                continue;
            }
            if self.state.selection.text_objects.contains(&object.id) {
                if let Some(text_bounds) = text_object_arrange_bounds(&self.state.document, object)
                {
                    bounds.push(AxisBounds::from_array(text_bounds));
                }
                continue;
            }
            if self.state.selection.arrow_objects.contains(&object.id) {
                if let Some(object_bounds) =
                    scene_object_selection_bounds(&self.state.document, object)
                {
                    bounds.push(object_bounds);
                }
            }
        }
        bounds
    }

    pub fn hover_arrow_action_at_point(&self, point: Point) -> &'static str {
        match self.hover_arrow_edit_mode_at_point(point) {
            Some(ArrowEditMode::Head) => "head",
            Some(ArrowEditMode::Tail) => "tail",
            Some(ArrowEditMode::HeadStyle) => "head-style",
            Some(ArrowEditMode::TailStyle) => "tail-style",
            Some(ArrowEditMode::Curve) => "curve",
            None => "",
        }
    }

    pub fn begin_hover_arrow_edit(&mut self, point: Point) -> &'static str {
        let Some((object_id, mode, points, curve)) = self.hover_arrow_edit_target_at_point(point)
        else {
            return "";
        };
        self.arrow_edit_drag = Some(ArrowEditDragState {
            object_id,
            mode,
            original_points: points,
            start_pointer: point,
            has_dragged: false,
            changed: false,
            current_degrees: curve.abs().round(),
            undo_pushed: false,
        });
        clear_select_hover_overlay(self);
        self.state.overlay.preview = None;
        self.drag = None;
        self.arrow_drag = None;
        self.selection_drag = None;
        self.selection_rotate_drag = None;
        match mode {
            ArrowEditMode::Head => "head",
            ArrowEditMode::Tail => "tail",
            ArrowEditMode::HeadStyle => "head-style",
            ArrowEditMode::TailStyle => "tail-style",
            ArrowEditMode::Curve => "curve",
        }
    }

    pub fn update_hover_arrow_edit(&mut self, point: Point, alt_key: bool) -> bool {
        let command = self.hover_arrow_edit_command();
        self.with_transient_command(command, |engine| {
            engine.update_hover_arrow_edit_untracked(point, alt_key)
        })
    }

    fn update_hover_arrow_edit_untracked(&mut self, point: Point, alt_key: bool) -> bool {
        let Some(mut drag) = self.arrow_edit_drag.take() else {
            return false;
        };
        if drag.start_pointer.distance(point) >= DRAG_START_THRESHOLD {
            drag.has_dragged = true;
        }
        if drag.has_dragged {
            drag.changed |= self.apply_arrow_edit_drag(&mut drag, point, alt_key);
        }
        self.arrow_edit_drag = Some(drag);
        true
    }

    pub fn finish_hover_arrow_edit(&mut self, point: Point, alt_key: bool) -> bool {
        let command = self.hover_arrow_edit_command();
        self.with_command(command, |engine| {
            engine.finish_hover_arrow_edit_untracked(point, alt_key)
        })
    }

    fn finish_hover_arrow_edit_untracked(&mut self, point: Point, alt_key: bool) -> bool {
        let Some(mut drag) = self.arrow_edit_drag.take() else {
            return false;
        };
        if drag.start_pointer.distance(point) >= DRAG_START_THRESHOLD {
            drag.has_dragged = true;
        }
        if !drag.has_dragged {
            self.hover_select_target(point);
            return false;
        }
        let changed = self.apply_arrow_edit_drag(&mut drag, point, alt_key) || drag.changed;
        if changed {
            self.note_pending_select_target(PendingSelectTarget::GraphicObject(
                drag.object_id.clone(),
            ));
        }
        clear_select_hover_overlay(self);
        changed
    }

    pub fn active_arrow_edit_degrees(&self) -> f64 {
        self.arrow_edit_drag
            .as_ref()
            .map(|drag| drag.current_degrees)
            .unwrap_or(0.0)
    }

    fn hover_arrow_edit_command(&self) -> EditorCommand {
        let (object_id, action) = self
            .arrow_edit_drag
            .as_ref()
            .map(|drag| {
                (
                    Some(drag.object_id.clone()),
                    arrow_edit_mode_name(drag.mode).to_string(),
                )
            })
            .unwrap_or_else(|| (None, "unknown".to_string()));
        EditorCommand::EditArrowGeometry { object_id, action }
    }

    fn hover_arrow_edit_mode_at_point(&self, point: Point) -> Option<ArrowEditMode> {
        self.hover_arrow_edit_target_at_point(point)
            .map(|(_, mode, _, _)| mode)
    }

    fn hover_arrow_edit_target_at_point(
        &self,
        point: Point,
    ) -> Option<(String, ArrowEditMode, Vec<Point>, f64)> {
        let mut best: Option<(f64, String, ArrowEditMode, Vec<Point>, f64)> = None;
        for object in self
            .state
            .document
            .visible_scene_objects()
            .into_iter()
            .filter(|object| object.object_type == "line" && object.visible)
        {
            if self.state.selection.arrow_objects.contains(&object.id) {
                continue;
            }
            let points = line_object_points(object);
            if points.len() < 2 {
                continue;
            }
            let focus_points = arrow_object_focus_points(object, &points);
            if focus_points.len() < 2 {
                continue;
            }
            let mut candidates = Vec::new();
            candidates.push((focus_points[0].distance(point), ArrowEditMode::Tail));
            if let Some(head) = focus_points.last() {
                candidates.push((head.distance(point), ArrowEditMode::Head));
            }
            if arrow_object_has_curve_handle(object) {
                if let Some(center) = point_at_distance_from_start(
                    &focus_points,
                    polyline_length(&focus_points) * 0.5,
                ) {
                    candidates.push((center.distance(point), ArrowEditMode::Curve));
                }
            }
            let stroke_width = line_object_graphic_stroke_width(&self.state.document, object);
            let head_length = line_object_arrow_dimension(object, "length", 15.0) * stroke_width;
            let head_width = line_object_arrow_dimension(object, "width", 3.75) * stroke_width;
            let head_style = line_object_endpoint_style(object, "head", "end");
            let tail_style = line_object_endpoint_style(object, "tail", "start");
            for handle in arrow_endpoint_style_handle_points(
                &focus_points,
                false,
                head_style,
                head_length,
                head_width,
            ) {
                candidates.push((handle.distance(point), ArrowEditMode::HeadStyle));
            }
            for handle in arrow_endpoint_style_handle_points(
                &focus_points,
                true,
                tail_style,
                head_length,
                head_width,
            ) {
                candidates.push((handle.distance(point), ArrowEditMode::TailStyle));
            }
            let Some((distance, mode)) = candidates
                .into_iter()
                .filter(|(distance, _)| *distance <= ENDPOINT_HIT_RADIUS)
                .min_by(|left, right| left.0.total_cmp(&right.0))
            else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(current, _, _, _, _)| distance < *current)
            {
                best = Some((
                    distance,
                    object.id.clone(),
                    mode,
                    points,
                    object_arrow_curve(object),
                ));
            }
        }
        best.map(|(_, object_id, mode, points, curve)| (object_id, mode, points, curve))
    }

    fn apply_arrow_edit_drag(
        &mut self,
        drag: &mut ArrowEditDragState,
        point: Point,
        alt_key: bool,
    ) -> bool {
        if drag.original_points.len() < 2 {
            return false;
        }
        if !drag.undo_pushed {
            self.push_undo_snapshot();
            drag.undo_pushed = true;
        }
        let start = drag.original_points[0];
        let end = *drag.original_points.last().unwrap_or(&start);
        match drag.mode {
            ArrowEditMode::Head => {
                let next_end = snapped_arrow_endpoint(start, point, alt_key);
                update_arrow_object_points(self, &drag.object_id, start, next_end)
            }
            ArrowEditMode::Tail => {
                let next_start = snapped_arrow_endpoint(end, point, alt_key);
                update_arrow_object_points(self, &drag.object_id, next_start, end)
            }
            ArrowEditMode::Curve => {
                let curve = snapped_arrow_curve_from_point(start, end, point, alt_key);
                drag.current_degrees = curve.abs().round();
                update_arrow_object_curve(self, &drag.object_id, curve)
            }
            ArrowEditMode::HeadStyle => {
                update_arrow_object_head_dimensions(self, &drag.object_id, start, end, point, false)
            }
            ArrowEditMode::TailStyle => {
                update_arrow_object_head_dimensions(self, &drag.object_id, start, end, point, true)
            }
        }
    }

    pub fn begin_selection_move_at_point(
        &mut self,
        point: Point,
        additive: bool,
        alt_key: bool,
    ) -> bool {
        let mut preserve_selection_after_drag = true;
        let direct_hit = if alt_key {
            self.chemistry_select_hit_at_point(point)
                .or_else(|| self.select_hit_at_point(point))
        } else {
            self.select_hit_at_point(point)
        };
        let clear_selection_after_drag = direct_hit.as_ref().is_some_and(|hit| match hit {
            SelectHit::ArrowObject { object_id } => self
                .state
                .document
                .find_scene_object(object_id)
                .is_some_and(|object| object.object_type == "image"),
            _ => false,
        }) && !direct_hit
            .as_ref()
            .is_some_and(|hit| selection_contains_hit(&self.state.selection, hit));
        if self.state.selection.is_empty() || !self.selection_contains_point(point) {
            let Some(hit) = direct_hit else {
                return false;
            };
            preserve_selection_after_drag = selection_contains_hit(&self.state.selection, &hit);
            let mut selection = if additive || preserve_selection_after_drag {
                self.state.selection.clone()
            } else {
                SelectionState::default()
            };
            if !additive && !preserve_selection_after_drag {
                selection.region = false;
            }
            add_hit_to_selection(&mut selection, hit);
            self.state.selection = selection;
        }
        let Some(drag) = self.build_selection_move_drag(
            point,
            preserve_selection_after_drag,
            clear_selection_after_drag,
        ) else {
            return false;
        };
        self.drag = None;
        clear_select_hover_overlay(self);
        self.selection_rotate_drag = None;
        self.selection_resize_drag = None;
        self.selection_drag = Some(drag);
        true
    }

    pub fn begin_selection_rotate(&mut self, point: Point) -> bool {
        let Some(drag) = self.build_selection_rotate_drag(point) else {
            return false;
        };
        self.drag = None;
        self.selection_drag = None;
        self.selection_resize_drag = None;
        clear_select_hover_overlay(self);
        self.selection_rotate_drag = Some(drag);
        true
    }

    pub fn begin_selection_resize(&mut self, handle: &str, point: Point) -> bool {
        let Some(handle) = SelectionResizeHandle::from_name(handle) else {
            return false;
        };
        let Some(drag) = self.build_selection_resize_drag(handle, point) else {
            return false;
        };
        self.drag = None;
        self.selection_drag = None;
        self.selection_rotate_drag = None;
        clear_select_hover_overlay(self);
        self.selection_resize_drag = Some(drag);
        true
    }

    pub(super) fn move_targets_by_delta(
        &mut self,
        targets: &CommandTargetSet,
        delta: CommandDelta,
    ) -> bool {
        if targets.is_empty()
            || !delta.dx.is_finite()
            || !delta.dy.is_finite()
            || (delta.dx.abs() <= crate::EPSILON && delta.dy.abs() <= crate::EPSILON)
        {
            return false;
        }
        let previous_selection = self.state.selection.clone();
        self.state.selection = selection_from_command_targets(&self.state.document, targets);
        let Some(mut drag) = self.build_selection_move_drag(Point::new(0.0, 0.0), true, false)
        else {
            self.state.selection = previous_selection;
            return false;
        };
        drag.mode = SelectionMoveMode::Translate;
        self.push_undo_snapshot();
        apply_selection_drag_to_document(self, &drag, Point::new(delta.dx, delta.dy), true);
        self.state.selection = previous_selection;
        self.clear_interaction();
        true
    }

    pub(super) fn rotate_targets_by_degrees(
        &mut self,
        targets: &CommandTargetSet,
        center: Point,
        degrees: f64,
    ) -> bool {
        if targets.is_empty() || !degrees.is_finite() || degrees.abs() <= crate::EPSILON {
            return false;
        }
        let previous_selection = self.state.selection.clone();
        self.state.selection = selection_from_command_targets(&self.state.document, targets);
        let Some(mut drag) = self.build_selection_rotate_drag(center) else {
            self.state.selection = previous_selection;
            return false;
        };
        drag.center = center;
        self.push_undo_snapshot();
        apply_selection_rotation_to_document(self, &drag, degrees);
        self.state.selection = previous_selection;
        self.clear_interaction();
        true
    }

    pub(super) fn scale_targets_by_factors(
        &mut self,
        targets: &CommandTargetSet,
        scale_x: f64,
        scale_y: f64,
        pivot: Option<Point>,
    ) -> bool {
        if targets.is_empty()
            || !scale_x.is_finite()
            || !scale_y.is_finite()
            || scale_x <= 0.0
            || scale_y <= 0.0
            || ((scale_x - 1.0).abs() <= crate::EPSILON && (scale_y - 1.0).abs() <= crate::EPSILON)
        {
            return false;
        }
        let previous_selection = self.state.selection.clone();
        self.state.selection = selection_from_command_targets(&self.state.document, targets);
        let Some(bounds) = self.selection_rotation_bounds() else {
            self.state.selection = previous_selection;
            return false;
        };
        let Some(drag) = self.build_selection_resize_drag(
            SelectionResizeHandle::SouthEast,
            Point::new(bounds.max_x, bounds.max_y),
        ) else {
            self.state.selection = previous_selection;
            return false;
        };
        let pivot = pivot.unwrap_or_else(|| Point::new(bounds.center_x(), bounds.center_y()));
        self.push_undo_snapshot();
        apply_selection_scale_to_document(
            self,
            &drag.node_originals,
            &drag.object_originals,
            pivot,
            scale_x,
            scale_y,
        );
        self.state.selection = previous_selection;
        self.clear_interaction();
        true
    }

    pub fn update_selection_rotate(&mut self, point: Point, alt_key: bool) -> bool {
        self.with_transient_command(EditorCommand::RotateSelection, |engine| {
            engine.update_selection_rotate_untracked(point, alt_key)
        })
    }

    fn update_selection_rotate_untracked(&mut self, point: Point, alt_key: bool) -> bool {
        if self.selection_rotate_drag.is_none() {
            return false;
        }
        clear_select_hover_overlay(self);
        self.apply_selection_rotate_drag(point, alt_key);
        true
    }

    pub fn finish_selection_rotate(&mut self, point: Point, alt_key: bool) -> bool {
        self.with_command(EditorCommand::RotateSelection, |engine| {
            engine.finish_selection_rotate_untracked(point, alt_key)
        })
    }

    fn finish_selection_rotate_untracked(&mut self, point: Point, alt_key: bool) -> bool {
        if self.selection_rotate_drag.is_none() {
            return false;
        }
        self.apply_selection_rotate_drag(point, alt_key);
        let drag = self
            .selection_rotate_drag
            .take()
            .expect("selection transform exists");
        let changed = drag.changed;
        if let Some(entry) = drag.before {
            self.end_selection_transform_preview(entry, changed);
        }
        if changed {
            clear_select_hover_overlay(self);
        } else {
            self.hover_select_target(point);
        }
        changed
    }

    pub fn update_selection_resize(&mut self, point: Point) -> bool {
        self.with_transient_command(EditorCommand::ResizeSelection, |engine| {
            engine.update_selection_resize_untracked(point)
        })
    }

    fn update_selection_resize_untracked(&mut self, point: Point) -> bool {
        if self.selection_resize_drag.is_none() {
            return false;
        }
        clear_select_hover_overlay(self);
        self.apply_selection_resize_drag(point);
        true
    }

    pub fn finish_selection_resize(&mut self, point: Point) -> bool {
        self.with_command(EditorCommand::ResizeSelection, |engine| {
            engine.finish_selection_resize_untracked(point)
        })
    }

    fn finish_selection_resize_untracked(&mut self, point: Point) -> bool {
        if self.selection_resize_drag.is_none() {
            return false;
        }
        self.apply_selection_resize_drag(point);
        let drag = self
            .selection_resize_drag
            .take()
            .expect("selection transform exists");
        let changed = drag.changed;
        if let Some(entry) = drag.before {
            self.end_selection_transform_preview(entry, changed);
        }
        if changed {
            clear_select_hover_overlay(self);
        } else {
            self.hover_select_target(point);
        }
        changed
    }

    pub fn update_selection_move(&mut self, point: Point, alt_key: bool) -> bool {
        self.with_transient_command(EditorCommand::MoveSelection, |engine| {
            engine.update_selection_move_untracked(point, alt_key)
        })
    }

    fn update_selection_move_untracked(&mut self, point: Point, alt_key: bool) -> bool {
        if self.selection_drag.is_none() {
            return false;
        }
        clear_select_hover_overlay(self);
        self.apply_selection_move_drag(point, alt_key);
        true
    }

    pub fn finish_selection_move(&mut self, point: Point, alt_key: bool) -> bool {
        self.with_command(EditorCommand::MoveSelection, |engine| {
            engine.finish_selection_move_untracked(point, alt_key)
        })
    }

    // Only a completed translation of a whole object changes cell ownership.
    // Never split a molecule on a node drag, or reassign a moving table's children.
    fn update_moved_cell_contents(&mut self, drag: &SelectionMoveDrag, entry: &mut HistoryEntry) {
        if !self.state.document.objects.iter().any(|o| o.payload.table.is_some() || !o.children.is_empty()) {
            return;
        }
        let mut targets = BTreeMap::new();
        let mut carried = BTreeSet::new();
        for original in &drag.text_originals {
            if let Some(table) = &original.object.payload.table {
                carried.extend(table.cells.iter().flat_map(|c| c.content_object_ids.iter().cloned()));
                continue;
            }
            if !matches!(original.object.object_type.as_str(), "text" | "shape" | "line" | "molecule") {
                continue;
            }
            if let Some(obj) = self.state.document.find_scene_object(&original.object_id) {
                if let Some(bounds) = scene_object_selection_bounds(&self.state.document, obj) {
                    targets.insert(obj.id.clone(), Point::new(
                        (bounds.min_x + bounds.max_x) * 0.5,
                        (bounds.min_y + bounds.max_y) * 0.5,
                    ));
                }
            }
        }
        if !drag.node_originals.is_empty() {
            let mut counts = BTreeMap::new();
            for node in &drag.node_originals {
                *counts.entry(node.object_id.as_str()).or_insert(0usize) += 1;
            }
            for fragment in self.state.document.editable_fragments() {
                let nodes = &fragment.fragment.nodes;
                if nodes.is_empty() || counts.get(fragment.object.id.as_str()) != Some(&nodes.len()) {
                    continue;
                }
                let mut center = Point::new(0., 0.);
                for node in nodes {
                    let point = fragment.world_point_for_node(node);
                    center.x += point.x / nodes.len() as f64;
                    center.y += point.y / nodes.len() as f64;
                }
                targets.insert(fragment.object.id.clone(), center);
            }
        }
        targets.retain(|id, _| !carried.contains(id));
        if targets.is_empty() { return; }
        let destinations: BTreeMap<_, _> = targets.into_iter()
            .map(|(id, point)| (id, self.editable_cell_hit(point))).collect();
        let mut changes = Vec::new();
        for object in self.state.document.scene_objects() {
            let Some(table) = &object.payload.table else { continue };
            if self.state.document.scene_object_is_effectively_locked(&object.id) { continue; }
            for (index, cell) in table.cells.iter().enumerate() {
                for (id, dest) in &destinations {
                    let belongs = dest.as_ref().is_some_and(|hit|
                        hit.object_id == object.id && hit.row == cell.row && hit.column == cell.column);
                    if belongs != cell.content_object_ids.contains(id) {
                        changes.push((object.id.clone(), index, id.clone(), belongs));
                    }
                }
            }
        }
        for (table_id, index, id, belongs) in changes {
            let Some(object) = self.state.document.find_scene_object_mut(&table_id) else { continue };
            if let super::HistorySnapshot::SceneObjects { before_objects, .. } = &mut entry.snapshot {
                if !before_objects.iter().any(|o| o.id == table_id) {
                    before_objects.push(object.clone());
                }
            }
            let Some(table) = &mut object.payload.table else { continue };
            let ids = &mut table.cells[index].content_object_ids;
            if belongs { ids.push(id); } else { ids.retain(|i| i != &id); }
        }
    }

    fn finish_selection_move_untracked(&mut self, point: Point, alt_key: bool) -> bool {
        if self.selection_drag.is_none() {
            return false;
        }
        self.apply_selection_move_drag(point, alt_key);
        let mut drag = self.selection_drag.take().expect("selection move exists");
        let changed = drag.changed;
        let clear_selection_after_drag = drag.clear_selection_after_drag;
        // A native annotation move is only a render preview.
        let committed_change = changed && !drag.transient_only;
        if let Some(mut entry) = drag.before.take() {
            if committed_change && matches!(drag.mode, SelectionMoveMode::Translate) {
                self.update_moved_cell_contents(&drag, &mut entry);
            }
            self.end_selection_transform_preview(entry, committed_change);
        }
        if changed {
            if clear_selection_after_drag {
                self.state.selection = SelectionState::default();
            }
            clear_select_hover_overlay(self);
        } else {
            self.hover_select_target(point);
        }
        committed_change
    }

    pub fn apply_selection_arrange_command(&mut self, command: &str) -> bool {
        // Match the reference editor's one-pixel step at 96 DPI and 100% zoom.
        const NUDGE_STEP_PT: f64 = 0.75;
        let delta = match command {
            "nudge-left" => Some(Point::new(-NUDGE_STEP_PT, 0.0)),
            "nudge-right" => Some(Point::new(NUDGE_STEP_PT, 0.0)),
            "nudge-up" => Some(Point::new(0.0, -NUDGE_STEP_PT)),
            "nudge-down" => Some(Point::new(0.0, NUDGE_STEP_PT)),
            _ => None,
        };
        if let Some(delta) = delta {
            return self.with_command(EditorCommand::MoveSelection, |engine| {
                engine.nudge_selection_untracked(delta)
            });
        }
        self.with_command(
            EditorCommand::ApplySelectionArrange {
                command: command.to_string(),
            },
            |engine| engine.apply_selection_arrange_command_untracked(command),
        )
    }

    fn nudge_selection_untracked(&mut self, delta: Point) -> bool {
        if self.drag.is_some()
            || self.selection_drag.is_some()
            || self.selection_rotate_drag.is_some()
            || self.selection_resize_drag.is_some()
            || self.has_active_creation_drag()
            || self.arrow_edit_drag.is_some()
            || self.shape_edit_drag.is_some()
            || self.bracket_edit_drag.is_some()
            || self.tlc_spot_drag.is_some()
        {
            return false;
        }
        let Some(mut drag) = self.build_selection_move_drag(Point::new(0.0, 0.0), true, false)
        else {
            return false;
        };
        if drag.transient_only {
            return false;
        }
        drag.mode = SelectionMoveMode::Translate;
        self.push_undo_snapshot();
        apply_selection_drag_to_document(self, &drag, delta, true);
        self.clear_interaction();
        true
    }

    fn apply_selection_arrange_command_untracked(&mut self, command: &str) -> bool {
        let mut items = self.selection_arrange_items();
        if items.is_empty() {
            return false;
        }
        let changed = match command {
            "align-left" => align_items(&mut items, AlignAxis::XMin),
            "align-right" => align_items(&mut items, AlignAxis::XMax),
            "align-top" => align_items(&mut items, AlignAxis::YMin),
            "align-bottom" => align_items(&mut items, AlignAxis::YMax),
            "align-h-center" => align_items(&mut items, AlignAxis::XCenter),
            "align-v-center" => align_items(&mut items, AlignAxis::YCenter),
            "distribute-h" => distribute_items(&mut items, DistributeAxis::Horizontal),
            "distribute-v" => distribute_items(&mut items, DistributeAxis::Vertical),
            "flip-h" => flip_items(&mut items, FlipAxis::Horizontal),
            "flip-v" => flip_items(&mut items, FlipAxis::Vertical),
            _ => false,
        };
        if !changed {
            return false;
        }
        self.push_undo_snapshot();
        apply_arrange_items_to_document(self, &items);
        self.clear_interaction();
        true
    }

    pub fn scale_selection(&mut self, percent: f64) -> bool {
        let scale = percent / 100.0;
        if !scale.is_finite() || scale <= 0.0 || (scale - 1.0).abs() <= crate::EPSILON {
            return false;
        }
        self.with_command(EditorCommand::ScaleSelection { percent }, |engine| {
            engine.scale_selection_untracked(scale)
        })
    }

    fn scale_selection_untracked(&mut self, scale: f64) -> bool {
        let Some(bounds) = self.selection_rotation_bounds() else {
            return false;
        };
        let Some(drag) = self.build_selection_resize_drag(
            SelectionResizeHandle::SouthEast,
            Point::new(bounds.max_x, bounds.max_y),
        ) else {
            return false;
        };
        self.push_undo_snapshot();
        apply_selection_scale_to_document(
            self,
            &drag.node_originals,
            &drag.object_originals,
            Point::new(bounds.center_x(), bounds.center_y()),
            scale,
            scale,
        );
        self.clear_interaction();
        true
    }

    pub fn rotate_selection_degrees(&mut self, degrees: f64) -> bool {
        if !degrees.is_finite() || degrees.abs() <= crate::EPSILON {
            return false;
        }
        self.with_command(EditorCommand::RotateSelection, |engine| {
            engine.rotate_selection_degrees_untracked(degrees)
        })
    }

    fn rotate_selection_degrees_untracked(&mut self, degrees: f64) -> bool {
        let Some(bounds) = self.selection_rotation_bounds() else {
            return false;
        };
        let center = Point::new(bounds.center_x(), bounds.center_y());
        let Some(mut drag) = self.build_selection_rotate_drag(Point::new(center.x + 1.0, center.y))
        else {
            return false;
        };
        drag.center = center;
        self.push_undo_snapshot();
        apply_selection_rotation_to_document(self, &drag, degrees);
        self.clear_interaction();
        true
    }

    pub fn center_selection_on_page(&mut self) -> bool {
        self.with_command(EditorCommand::CenterSelectionOnPage, |engine| {
            engine.center_selection_on_page_untracked()
        })
    }

    fn center_selection_on_page_untracked(&mut self) -> bool {
        let Some(bounds) = self.selection_rotation_bounds() else {
            return false;
        };
        let page = &self.state.document.document.page;
        let delta_x = page.width * 0.5 - bounds.center_x();
        let delta_y = page.height * 0.5 - bounds.center_y();
        if delta_x.abs() <= crate::EPSILON && delta_y.abs() <= crate::EPSILON {
            return false;
        }
        let Some(drag) = self.build_selection_move_drag(Point::new(0.0, 0.0), true, false) else {
            return false;
        };
        self.push_undo_snapshot();
        apply_selection_drag_to_document(self, &drag, Point::new(delta_x, delta_y), true);
        self.clear_interaction();
        true
    }

    pub fn apply_color_to_selection(&mut self, color: &str) -> bool {
        let color = normalize_selection_color(color);
        self.with_command(
            EditorCommand::ApplySelectionColor {
                color: color.clone(),
            },
            |engine| engine.apply_color_to_selection_untracked(&color),
        )
    }

    fn apply_color_to_selection_untracked(&mut self, color: &str) -> bool {
        if self.state.selection.is_empty() {
            return false;
        }
        let protected = self.state.document.protected_selection_ids(&self.state.selection);
        self.push_undo_snapshot();
        let selected_text: BTreeSet<String> =
            self.state.selection.text_objects.iter().cloned().collect();
        let mut selected_graphics: BTreeSet<String> =
            self.state.selection.arrow_objects.iter().cloned().collect();
        let selected_bracket_groups = self
            .state
            .document
            .scene_objects()
            .into_iter()
            .filter(|object| {
                selected_graphics.contains(&object.id)
                    && object.object_type == "group"
                    && object.meta.get("kind").and_then(JsonValue::as_str) == Some("bracket-group")
            })
            .cloned()
            .collect::<Vec<_>>();
        for group in selected_bracket_groups {
            selected_graphics.remove(&group.id);
            collect_bracket_descendant_ids(&group, &mut selected_graphics);
        }
        let mut changed = false;
        let selected_object_ids = self
            .state
            .document
            .scene_objects()
            .into_iter()
            .map(|object| (object.id.clone(), object.object_type.clone()))
            .collect::<Vec<_>>();
        for (object_id, object_type) in selected_object_ids {
            if !selected_text.contains(&object_id) && !selected_graphics.contains(&object_id) {
                continue;
            }
            if protected.contains(&object_id) {
                continue;
            }
            if selected_text.contains(&object_id) && object_type == "text" {
                changed |= self.apply_color_to_object_by_id(&object_id, color, ColorTarget::Text);
            } else if selected_graphics.contains(&object_id) {
                changed |=
                    self.apply_color_to_object_by_id(&object_id, color, ColorTarget::Graphic);
            }
        }
        changed |= self.apply_color_to_selected_fragment(color, &protected);
        if !changed {
            self.undo_stack.pop();
            return false;
        }
        self.state.overlay.hover_arrow = None;
        self.state.overlay.hover_shape = None;
        self.state.overlay.hover_text_box = None;
        self.state.overlay.hover_endpoint = None;
        true
    }

    fn apply_color_to_selected_fragment(&mut self, color: &str, protected: &BTreeSet<String>) -> bool {
        let selected_labels: BTreeSet<String> =
            self.state.selection.label_nodes.iter().cloned().collect();
        let selected_nodes: BTreeSet<String> = self.state.selection.nodes.iter().cloned().collect();
        let selected_bonds: BTreeSet<String> = self.state.selection.bonds.iter().cloned().collect();
        let mut changed = false;
        let object_ids = self
            .state
            .document
            .editable_fragments()
            .into_iter()
            .map(|entry| entry.object.id.clone())
            .collect::<Vec<_>>();
        for object_id in object_ids {
            if protected.contains(&object_id) {
                continue;
            }
            let mut color_molecule_object = false;
            if let Some(entry) = self
                .state
                .document
                .editable_fragment_mut_for_object(&object_id)
            {
                for node in &mut entry.fragment.nodes {
                    if !selected_labels.contains(&node.id) && !selected_nodes.contains(&node.id) {
                        continue;
                    }
                    color_molecule_object = true;
                    if let Some(label) = &mut node.label {
                        if label.fill.as_deref() != Some(color) {
                            label.fill = Some(color.to_string());
                            changed = true;
                        }
                        for run in &mut label.runs {
                            if run.fill.as_deref() != Some(color) {
                                run.fill = Some(color.to_string());
                                changed = true;
                            }
                        }
                        for line in &mut label.line_runs {
                            for run in line {
                                if run.fill.as_deref() != Some(color) {
                                    run.fill = Some(color.to_string());
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                for bond in &mut entry.fragment.bonds {
                    if !selected_bonds.contains(&bond.id) || bond.stroke.as_deref() == Some(color) {
                        continue;
                    }
                    bond.stroke = Some(color.to_string());
                    changed = true;
                }
            }
            if color_molecule_object {
                changed |=
                    self.apply_color_to_object_by_id(&object_id, color, ColorTarget::Molecule);
            }
        }
        changed
    }

    fn apply_color_to_object_by_id(
        &mut self,
        object_id: &str,
        color: &str,
        target: ColorTarget,
    ) -> bool {
        let Some(object) = self.state.document.find_scene_object(object_id) else {
            return false;
        };
        let object_type = object.object_type.clone();
        let source_style_ref = object.style_ref.clone();
        let style_id = format!("style_{object_id}_color");
        let base_style = source_style_ref
            .as_ref()
            .and_then(|style_ref| self.state.document.styles.get(style_ref))
            .cloned()
            .unwrap_or_else(|| json!({ "kind": object_type }));
        let mut style = base_style.as_object().cloned().unwrap_or_default();
        let mut changed = source_style_ref.as_deref() != Some(style_id.as_str());
        match target {
            ColorTarget::Text => {
                changed |= set_style_string(&mut style, "fill", color);
                changed |= self.apply_color_to_text_object_runs(object_id, color);
            }
            ColorTarget::Molecule => {
                changed |= set_style_string(&mut style, "stroke", color);
                changed |= set_style_string(&mut style, "fill", color);
            }
            ColorTarget::Graphic => {
                let (color_stroke, color_fill) = match object_type.as_str() {
                    "symbol" => (false, true),
                    "bracket" => (true, false),
                    _ => {
                        let has_stroke = style.get("stroke").is_some_and(|value| !value.is_null());
                        let has_fill = style.get("fill").is_some_and(|value| !value.is_null());
                        (has_stroke || !has_fill, has_fill)
                    }
                };
                if color_stroke {
                    changed |= set_style_string(&mut style, "stroke", color);
                }
                if color_fill {
                    changed |= set_style_string(&mut style, "fill", color);
                }
                changed |=
                    self.apply_color_to_graphic_payload(object_id, color, color_stroke, color_fill);
            }
        }
        if !changed {
            return false;
        }
        self.state
            .document
            .styles
            .insert(style_id.clone(), JsonValue::Object(style));
        if let Some(object) = self.state.document.find_scene_object_mut(object_id) {
            object.style_ref = Some(style_id);
        }
        true
    }

    fn apply_color_to_graphic_payload(
        &mut self,
        object_id: &str,
        color: &str,
        color_stroke: bool,
        color_fill: bool,
    ) -> bool {
        let Some(object) = self.state.document.find_scene_object_mut(object_id) else {
            return false;
        };
        let mut changed = false;
        if object.payload.extra.get("kind").and_then(JsonValue::as_str) == Some("tlcPlate") {
            if let Some(lanes) = object
                .payload
                .extra
                .get_mut("lanes")
                .and_then(JsonValue::as_array_mut)
            {
                for lane in lanes {
                    if let Some(spots) = lane.get_mut("spots").and_then(JsonValue::as_array_mut) {
                        for spot in spots {
                            if let Some(spot) = spot.as_object_mut() {
                                changed |= set_style_string(spot, "color", color);
                            }
                        }
                    }
                }
            }
        }
        if let Some(gel) = object.payload.gel_electrophoresis.as_mut() {
            if gel.color != color {
                gel.color = color.to_string();
                changed = true;
            }
            for lane in &mut gel.lanes {
                for band in &mut lane.bands {
                    if band.color != color {
                        band.color = color.to_string();
                        changed = true;
                    }
                }
            }
        }
        match object.object_type.as_str() {
            "bracket" => {
                changed |= set_payload_string(&mut object.payload.extra, "stroke", color);
            }
            "symbol" => {
                changed |= set_payload_string(&mut object.payload.extra, "fill", color);
            }
            _ => {
                if color_stroke && object.payload.extra.contains_key("stroke") {
                    changed |= set_payload_string(&mut object.payload.extra, "stroke", color);
                }
                if color_fill && object.payload.extra.contains_key("fill") {
                    changed |= set_payload_string(&mut object.payload.extra, "fill", color);
                }
            }
        }
        changed
    }

    fn apply_color_to_text_object_runs(&mut self, object_id: &str, color: &str) -> bool {
        let Some(object) = self.state.document.find_scene_object_mut(object_id) else {
            return false;
        };
        let mut changed = false;
        for key in ["runs", "sourceRuns", "displayRuns"] {
            let Some(runs) = object
                .payload
                .extra
                .get_mut(key)
                .and_then(JsonValue::as_array_mut)
            else {
                continue;
            };
            for run in runs {
                if let Some(run_object) = run.as_object_mut() {
                    changed |= set_style_string(run_object, "fill", color);
                }
            }
        }
        changed
    }

    pub fn select_at_point(&mut self, point: Point, additive: bool) {
        let hit = self.select_hit_at_point(point).map(|hit| {
            self.locked_ancestor_group_id_for_hit(&hit)
                .map(|object_id| SelectHit::ArrowObject { object_id })
                .unwrap_or(hit)
        });
        self.state.selection = if let Some(hit) = hit {
            let mut selection = if additive {
                self.state.selection.clone()
            } else {
                SelectionState::default()
            };
            if !additive {
                selection.region = false;
            }
            add_hit_to_selection(&mut selection, hit);
            selection
        } else if additive {
            self.state.selection.clone()
        } else {
            SelectionState::default()
        };
        self.state.overlay.preview = None;
        clear_select_hover_overlay(self);
    }

    pub fn select_component_at_point(&mut self, point: Point, additive: bool) -> bool {
        let Some(hit) = self.component_select_hit_at_point(point) else {
            return false;
        };
        if let Some(group_id) = self.ancestor_group_id_for_hit(&hit) {
            let mut selection = if additive {
                self.state.selection.clone()
            } else {
                SelectionState::default()
            };
            selection.region = false;
            push_unique(&mut selection.arrow_objects, group_id);
            self.state.selection = selection;
            self.clear_interaction();
            return true;
        }
        let seed_node_id = match &hit {
            SelectHit::Label { node_id } | SelectHit::Node { node_id } => node_id.clone(),
            SelectHit::Bond { bond_id } => {
                let Some(begin) = self
                    .state
                    .document
                    .editable_fragments()
                    .into_iter()
                    .find_map(|entry| {
                        entry
                            .fragment
                            .bonds
                            .iter()
                            .find(|bond| bond.id == *bond_id)
                            .map(|bond| bond.begin.clone())
                    })
                else {
                    return false;
                };
                begin
            }
            SelectHit::TextObject { .. } | SelectHit::ArrowObject { .. } => return false,
        };
        let Some(entry) = self
            .state
            .document
            .editable_fragments()
            .into_iter()
            .find(|entry| {
                entry
                    .fragment
                    .nodes
                    .iter()
                    .any(|node| node.id == seed_node_id.as_str())
            })
        else {
            return false;
        };
        let component_node_ids = connected_component_node_ids(entry.fragment, &seed_node_id);
        let component_bond_ids: Vec<String> = entry
            .fragment
            .bonds
            .iter()
            .filter(|bond| {
                component_node_ids.contains(&bond.begin) && component_node_ids.contains(&bond.end)
            })
            .map(|bond| bond.id.clone())
            .collect();
        let component_covers_whole_molecule_object = component_node_ids.len()
            == entry.fragment.nodes.len()
            && component_bond_ids.len() == entry.fragment.bonds.len();
        let label_node_ids: Vec<String> = entry
            .fragment
            .nodes
            .iter()
            .filter(|node| component_node_ids.contains(&node.id) && node.label.is_some())
            .map(|node| node.id.clone())
            .collect();
        let bracket_ids = bracket_object_ids_containing_component(
            &self.state.document,
            &entry,
            &component_node_ids,
        );
        let mut selection = if additive {
            self.state.selection.clone()
        } else {
            SelectionState::default()
        };
        selection.region = false;
        for node_id in component_node_ids {
            push_unique(&mut selection.nodes, node_id);
        }
        for bond_id in component_bond_ids {
            push_unique(&mut selection.bonds, bond_id);
        }
        if component_covers_whole_molecule_object {
            push_unique(&mut selection.molecule_objects, entry.object.id.clone());
        }
        for node_id in label_node_ids {
            push_unique(&mut selection.label_nodes, node_id);
        }
        for object_id in bracket_ids.arrow_object_ids {
            push_unique(&mut selection.arrow_objects, object_id);
        }
        for object_id in bracket_ids.text_object_ids {
            push_unique(&mut selection.text_objects, object_id);
        }
        self.state.selection = selection;
        self.clear_interaction();
        true
    }

    pub fn select_linked_at_point(&mut self, point: Point, additive: bool) -> bool {
        let Some(hit) = self.component_select_hit_at_point(point) else {
            return false;
        };
        let mut seeds = BTreeSet::new();
        match &hit {
            SelectHit::TextObject { object_id } | SelectHit::ArrowObject { object_id } => {
                seeds.insert(object_id.clone());
            }
            SelectHit::Label { node_id } | SelectHit::Node { node_id } => {
                seeds.insert(node_id.clone());
                if let Some(entry) = self
                    .state
                    .document
                    .editable_fragments()
                    .into_iter()
                    .find(|entry| entry.fragment.nodes.iter().any(|node| node.id == *node_id))
                {
                    seeds.insert(entry.object.id.clone());
                }
            }
            SelectHit::Bond { bond_id } => {
                seeds.insert(bond_id.clone());
                if let Some(entry) = self
                    .state
                    .document
                    .editable_fragments()
                    .into_iter()
                    .find(|entry| entry.fragment.bonds.iter().any(|bond| bond.id == *bond_id))
                {
                    seeds.insert(entry.object.id.clone());
                }
            }
        }
        let mut linked = seeds.clone();
        linked.extend(self.stoichiometry_relation_bundle(&seeds));
        let mut pending = seeds.into_iter().collect::<Vec<_>>();
        while let Some(entity_id) = pending.pop() {
            for relation in self.state.document.links.iter().filter(|relation| {
                relation
                    .endpoints
                    .iter()
                    .any(|endpoint| endpoint.entity_id == entity_id)
            }) {
                for endpoint in &relation.endpoints {
                    if linked.insert(endpoint.entity_id.clone()) {
                        pending.push(endpoint.entity_id.clone());
                    }
                }
            }
        }
        if linked.len() < 2 {
            self.select_at_point(point, additive);
            return true;
        }
        let mut selection = if additive {
            self.state.selection.clone()
        } else {
            SelectionState::default()
        };
        selection.region = false;
        for entity_id in linked {
            if let Some(object) = self.state.document.find_scene_object(&entity_id) {
                match object.object_type.as_str() {
                    "text" => push_unique(&mut selection.text_objects, entity_id),
                    "molecule" => push_unique(&mut selection.molecule_objects, entity_id),
                    _ => push_unique(&mut selection.arrow_objects, entity_id),
                }
            } else if self
                .state
                .document
                .editable_fragments()
                .into_iter()
                .any(|entry| entry.fragment.nodes.iter().any(|node| node.id == entity_id))
            {
                push_unique(&mut selection.nodes, entity_id.clone());
                if self
                    .state
                    .document
                    .editable_fragments()
                    .into_iter()
                    .any(|entry| {
                        entry
                            .fragment
                            .nodes
                            .iter()
                            .any(|node| node.id == entity_id && node.label.is_some())
                    })
                {
                    push_unique(&mut selection.label_nodes, entity_id);
                }
            } else if self
                .state
                .document
                .editable_fragments()
                .into_iter()
                .any(|entry| entry.fragment.bonds.iter().any(|bond| bond.id == entity_id))
            {
                push_unique(&mut selection.bonds, entity_id);
            }
        }
        self.state.selection = selection;
        self.clear_interaction();
        true
    }

    fn ancestor_group_id_for_hit(&self, hit: &SelectHit) -> Option<String> {
        match hit {
            SelectHit::TextObject { object_id } | SelectHit::ArrowObject { object_id } => self
                .state
                .document
                .ancestor_group_id_for_scene_object(object_id),
            SelectHit::Label { node_id } | SelectHit::Node { node_id } => self
                .state
                .document
                .editable_fragments()
                .into_iter()
                .find(|entry| entry.fragment.nodes.iter().any(|node| node.id == *node_id))
                .and_then(|entry| {
                    self.state
                        .document
                        .ancestor_group_id_for_scene_object(&entry.object.id)
                }),
            SelectHit::Bond { bond_id } => self
                .state
                .document
                .editable_fragments()
                .into_iter()
                .find(|entry| entry.fragment.bonds.iter().any(|bond| bond.id == *bond_id))
                .and_then(|entry| {
                    self.state
                        .document
                        .ancestor_group_id_for_scene_object(&entry.object.id)
                }),
        }
    }

    fn selected_ancestor_group_id_for_hit(&self, hit: &SelectHit) -> Option<String> {
        let mut ancestor_id = self.ancestor_group_id_for_hit(hit);
        while let Some(group_id) = ancestor_id {
            if self.state.selection.arrow_objects.contains(&group_id) {
                return Some(group_id);
            }
            ancestor_id = self
                .state
                .document
                .ancestor_group_id_for_scene_object(&group_id);
        }
        None
    }

    fn locked_ancestor_group_id_for_hit(&self, hit: &SelectHit) -> Option<String> {
        let mut ancestor_id = self.ancestor_group_id_for_hit(hit);
        while let Some(group_id) = ancestor_id {
            let group = self.state.document.find_scene_object(&group_id)?;
            if group.locked {
                return Some(group_id);
            }
            ancestor_id = self
                .state
                .document
                .ancestor_group_id_for_scene_object(&group_id);
        }
        None
    }

    pub fn select_in_rect(&mut self, start: Point, end: Point, additive: bool) {
        let bounds = AxisBounds::new(start.x, start.y, end.x, end.y);
        let selection = self.collect_region_selection(
            |point| point_in_bounds(point, bounds),
            |segment_start, segment_end| {
                segment_intersects_bounds(segment_start, segment_end, bounds)
            },
            |candidate_bounds| bounds_intersect(bounds, candidate_bounds),
        );
        self.state.selection = merge_selection(self.state.selection.clone(), selection, additive);
        self.clear_interaction();
    }

    pub fn select_in_polygon(&mut self, points: Vec<Point>, additive: bool) {
        if points.len() < 3 {
            return;
        }
        let polygon_bounds = polygon_bounds(&points);
        let selection = self.collect_region_selection(
            |point| point_in_polygon(point, &points),
            |segment_start, segment_end| {
                segment_intersects_polygon(segment_start, segment_end, &points, polygon_bounds)
            },
            |candidate_bounds| {
                bounds_intersect(polygon_bounds, candidate_bounds)
                    && rect_intersects_polygon(candidate_bounds, &points, polygon_bounds)
            },
        );
        self.state.selection = merge_selection(self.state.selection.clone(), selection, additive);
        self.clear_interaction();
    }

    // Keep groups atomic. Selecting an individual child can break group transforms.
    pub(super) fn selectable_type(&self, object: &crate::SceneObject) -> Option<&'static str> {
        if !object.visible || object.locked {
            return None;
        }
        if object.kind() == crate::SceneObjectKind::Molecule {
            let resource = self.state.document.resources.get(object.payload.resource_ref.as_ref()?)?;
            let fragment = resource.data.as_fragment()?;
            if fragment.nodes.is_empty() && fragment.bonds.is_empty() {
                return None;
            }
        }
        Some(object.kind().as_str())
    }

    pub(super) fn select_by_type(&mut self, kind: &str) -> bool {
        let mut selection = SelectionState::default();
        for object in &self.state.document.objects {
            if self.selectable_type(object) != Some(kind) {
                continue;
            }
            match object.kind() {
                crate::SceneObjectKind::Text => selection.text_objects.push(object.id.clone()),
                crate::SceneObjectKind::Molecule => {
                    let Some(fragment) = object.payload.resource_ref.as_ref()
                        .and_then(|key| self.state.document.resources.get(key))
                        .and_then(|resource| resource.data.as_fragment()) else { continue };
                    selection.molecule_objects.push(object.id.clone());
                    for node in &fragment.nodes {
                        selection.nodes.push(node.id.clone());
                        if node.label.is_some() {
                            selection.label_nodes.push(node.id.clone());
                        }
                    }
                    selection.bonds.extend(fragment.bonds.iter().map(|bond| bond.id.clone()));
                }
                _ => selection.arrow_objects.push(object.id.clone()),
            }
        }
        if selection.is_empty() {
            return false;
        }
        let changed = self.state.selection != selection;
        self.state.selection = selection;
        self.clear_interaction();
        changed
    }

    pub(super) fn invert_selection(&mut self) -> bool {
        let current = &self.state.selection;
        let selected = |ids: &[String]| ids.iter().cloned().collect::<std::collections::BTreeSet<_>>();
        let objects = selected(&current.arrow_objects);
        let texts = selected(&current.text_objects);
        let molecules = selected(&current.molecule_objects);
        let mut nodes = selected(&current.nodes);
        nodes.extend(current.label_nodes.iter().cloned());
        let bonds = selected(&current.bonds);
        let mut next = SelectionState::default();
        for object in &self.state.document.objects {
            if self.selectable_type(object).is_none() {
                continue;
            }
            match object.kind() {
                crate::SceneObjectKind::Text => {
                    if !texts.contains(&object.id) {
                        next.text_objects.push(object.id.clone());
                    }
                }
                crate::SceneObjectKind::Molecule => {
                    if molecules.contains(&object.id) {
                        continue;
                    }
                    let Some(fragment) = object.payload.resource_ref.as_ref()
                        .and_then(|key| self.state.document.resources.get(key))
                        .and_then(|resource| resource.data.as_fragment()) else { continue };
                    // A partial complement must never promote the entire molecule.
                    let mut complete = true;
                    for node in &fragment.nodes {
                        if nodes.contains(&node.id) {
                            complete = false;
                            continue;
                        }
                        next.nodes.push(node.id.clone());
                        if node.label.is_some() {
                            next.label_nodes.push(node.id.clone());
                        }
                    }
                    for bond in &fragment.bonds {
                        if bonds.contains(&bond.id) {
                            complete = false;
                        } else {
                            next.bonds.push(bond.id.clone());
                        }
                    }
                    if complete {
                        next.molecule_objects.push(object.id.clone());
                    }
                }
                _ if !objects.contains(&object.id) => next.arrow_objects.push(object.id.clone()),
                _ => {}
            }
        }
        let changed = current != &next;
        self.state.selection = next;
        self.clear_interaction();
        changed
    }

    pub fn select_all(&mut self) -> bool {
        let mut selection = SelectionState::default();
        for object in &self.state.document.objects {
            if !object.visible {
                continue;
            }
            match object.kind() {
                crate::SceneObjectKind::Text => selection.text_objects.push(object.id.clone()),
                crate::SceneObjectKind::Line
                | crate::SceneObjectKind::Curve
                | crate::SceneObjectKind::Bracket
                | crate::SceneObjectKind::Symbol
                | crate::SceneObjectKind::Shape
                | crate::SceneObjectKind::Table
                | crate::SceneObjectKind::StoichiometryGrid
                | crate::SceneObjectKind::Image
                | crate::SceneObjectKind::Spectrum
                | crate::SceneObjectKind::Geometry
                | crate::SceneObjectKind::Constraint
                | crate::SceneObjectKind::Group => selection.arrow_objects.push(object.id.clone()),
                crate::SceneObjectKind::Molecule => {}
            }
        }
        for entry in self.state.document.editable_fragments() {
            if entry.object.id == "obj_editor_molecule"
                && entry.fragment.nodes.is_empty()
                && entry.fragment.bonds.is_empty()
            {
                continue;
            }
            selection.molecule_objects.push(entry.object.id.clone());
            selection
                .nodes
                .extend(entry.fragment.nodes.iter().map(|node| node.id.clone()));
            selection.label_nodes.extend(
                entry
                    .fragment
                    .nodes
                    .iter()
                    .filter_map(|node| node.label.as_ref().map(|_| node.id.clone())),
            );
            selection
                .bonds
                .extend(entry.fragment.bonds.iter().map(|bond| bond.id.clone()));
        }
        let changed = self.state.selection != selection;
        self.state.selection = selection;
        self.clear_interaction();
        changed
    }

    pub fn clear_selection(&mut self) -> bool {
        let changed = !self.state.selection.is_empty();
        self.state.selection = SelectionState::default();
        self.clear_interaction();
        changed
    }

    pub(super) fn select_targets_direct(&mut self, targets: &CommandTargetSet) -> bool {
        let selection = selection_from_command_targets(&self.state.document, targets);
        let changed = self.state.selection != selection;
        self.state.selection = selection;
        self.clear_interaction();
        changed
    }

    pub(super) fn selection_command_output(&self, selection_changed: bool) -> JsonValue {
        let selection = &self.state.selection;
        json!({
            "selectionChanged": selection_changed,
            "empty": selection.is_empty(),
            "selection": selection,
            "counts": {
                "textObjects": selection.text_objects.len(),
                "graphicObjects": selection.arrow_objects.len(),
                "moleculeObjects": selection.molecule_objects.len(),
                "labelNodes": selection.label_nodes.len(),
                "nodes": selection.nodes.len(),
                "bonds": selection.bonds.len()
            }
        })
    }

    pub fn context_hit_test_json(&self, point: Point) -> String {
        let hit = self.select_hit_at_point(point).or_else(|| {
            crate::editing::hit_test_rendered_line(&self.state.document, point).map(|object| {
                SelectHit::ArrowObject {
                    object_id: object.id.clone(),
                }
            })
        });
        let Some(hit) = hit else {
            return json!({ "kind": "canvas" }).to_string();
        };
        if let Some(group_id) = self.selected_ancestor_group_id_for_hit(&hit) {
            return json!({
                "kind": "object",
                "objectId": group_id,
                "objectType": "group",
                "selected": true,
            })
            .to_string();
        }
        if let Some(group_id) = self.locked_ancestor_group_id_for_hit(&hit) {
            return json!({
                "kind": "object",
                "objectId": group_id,
                "objectType": "group",
                "selected": self.state.selection.arrow_objects.contains(&group_id),
            })
            .to_string();
        }
        let selected = selection_contains_hit(&self.state.selection, &hit);
        match hit {
            SelectHit::TextObject { object_id } => json!({
                "kind": "text",
                "objectId": object_id,
                "objectType": "text",
                "selected": selected,
            }),
            SelectHit::ArrowObject { object_id } => {
                let object = self
                    .state
                    .document
                    .visible_scene_objects()
                    .into_iter()
                    .find(|object| object.id == object_id);
                let table_cell = object
                    .filter(|object| object.object_type == "table")
                    .and_then(|object| {
                        self.table_cell_at_point(&object.id, point)
                            .map(|(row, column, bounds)| {
                                json!({
                                    "row": row,
                                    "column": column,
                                    "bounds": bounds,
                                })
                            })
                    });
                let stoichiometry_cell = object
                    .filter(|object| object.object_type == "stoichiometry-grid")
                    .and_then(|object| self.stoichiometry_cell_at_point(&object.id, point));
                json!({
                    "kind": "object",
                    "objectId": object_id,
                    "objectType": object.map(|object| object.object_type.as_str()).unwrap_or(""),
                    "tableCell": table_cell,
                    "stoichiometryCell": stoichiometry_cell,
                    "selected": selected,
                })
            }
            SelectHit::Label { node_id } => json!({
                "kind": "label",
                "nodeId": node_id,
                "selected": selected,
            }),
            SelectHit::Node { node_id } => json!({
                "kind": "atom",
                "nodeId": node_id,
                "selected": selected,
            }),
            SelectHit::Bond { bond_id } => json!({
                "kind": "bond",
                "bondId": bond_id,
                "selected": selected,
            }),
        }
        .to_string()
    }

    pub(super) fn hover_select_target(&mut self, point: Point) {
        self.drag = None;
        if self.selection_drag.is_some() {
            return;
        }
        self.state.overlay.hover_bond_center = None;
        self.state.overlay.hover_arrow = None;
        self.state.overlay.hover_shape = None;
        self.state.overlay.hover_text_box = None;
        self.state.overlay.hover_endpoint = None;
        self.state.overlay.preview = None;
        self.pointer_bond_target = None;
        if let Some((object_id, bounds)) = self.image_hover_at_point(point) {
            if !self.state.selection.arrow_objects.contains(&object_id) {
                self.state.overlay.hover_arrow = Some(crate::HoverArrow {
                    object_id,
                    center: Point::new(
                        (bounds.min_x + bounds.max_x) * 0.5,
                        (bounds.min_y + bounds.max_y) * 0.5,
                    ),
                    handles: Vec::new(),
                });
            }
            return;
        }
        if let Some(hover_shape) = self
            .bracket_hover_at_point(point)
            .or_else(|| self.shape_hover_at_point(point))
        {
            if !self
                .state
                .selection
                .arrow_objects
                .contains(&hover_shape.object_id)
            {
                self.state.overlay.hover_shape = Some(hover_shape);
            }
            return;
        }
        if selection_state_has_items(&self.state.selection) {
            if let Some(hit) = self.select_hit_at_point(point) {
                if selection_contains_hit(&self.state.selection, &hit) {
                    if let SelectHit::Bond { bond_id } = hit {
                        self.pointer_bond_target = Some(bond_id);
                    }
                    return;
                }
            }
        }
        if self
            .selection_bounds()
            .map(|bounds| point_in_bounds(point, AxisBounds::from_array(bounds)))
            .unwrap_or(false)
        {
            return;
        }
        if let Some((object_id, bounds)) = self.hit_test_text_object(point) {
            if self.state.selection.text_objects.contains(&object_id) {
                return;
            }
            self.state.overlay.hover_text_box = Some(HoverTextBox {
                bounds,
                object_id: Some(object_id),
                node_id: None,
            });
            return;
        }
        if let Some((node_id, bounds)) = self.hit_test_endpoint_label_box(point) {
            if self.state.selection.label_nodes.contains(&node_id)
                || self.state.selection.nodes.contains(&node_id)
            {
                return;
            }
            self.state.overlay.hover_text_box = Some(HoverTextBox {
                bounds,
                object_id: None,
                node_id: Some(node_id),
            });
            return;
        }
        if let Some(endpoint) = hit_test_endpoint(&self.state.document, point, ENDPOINT_HIT_RADIUS)
        {
            self.state.overlay.hover_endpoint = Some(endpoint);
            return;
        }
        if let Some(center) =
            hit_test_bond_center(&self.state.document, point, BOND_CENTER_HIT_RADIUS)
        {
            self.state.overlay.hover_bond_center = Some(center);
            return;
        }
        if let Some(arrow) = hit_test_arrow_center(&self.state.document, point, ARROW_HIT_RADIUS) {
            if !self
                .state
                .selection
                .arrow_objects
                .contains(&arrow.object_id)
            {
                self.state.overlay.hover_arrow = Some(arrow);
            }
        }
    }

    fn select_hit_at_point(&self, point: Point) -> Option<SelectHit> {
        if let Some(hit) = self.graphic_select_hit_at_point(point) {
            return Some(hit);
        }
        self.chemistry_select_hit_at_point(point)
    }

    fn image_hover_at_point(&self, point: Point) -> Option<(String, AxisBounds)> {
        let mut objects = self.state.document.visible_scene_objects();
        objects.sort_by(|a, b| b.z_index.cmp(&a.z_index).then_with(|| b.id.cmp(&a.id)));
        objects.into_iter().find_map(|object| {
            if object.object_type != "image" || !object.visible || object.locked {
                return None;
            }
            let bounds = scene_object_selection_bounds(&self.state.document, object)?;
            point_in_bounds(point, bounds).then(|| (object.id.clone(), bounds))
        })
    }

    fn component_select_hit_at_point(&self, point: Point) -> Option<SelectHit> {
        self.chemistry_select_hit_at_point(point)
            .or_else(|| self.graphic_select_hit_at_point(point))
    }

    fn chemistry_select_hit_at_point(&self, point: Point) -> Option<SelectHit> {
        if let Some((object_id, _)) = self.hit_test_text_object(point) {
            return Some(SelectHit::TextObject { object_id });
        }
        if let Some((node_id, _)) = self.hit_test_endpoint_label_box(point) {
            return Some(SelectHit::Label { node_id });
        }
        if let Some(endpoint) = hit_test_endpoint(&self.state.document, point, ENDPOINT_HIT_RADIUS)
        {
            return Some(SelectHit::Node {
                node_id: endpoint.node_id,
            });
        }
        if let Some(center) =
            hit_test_bond_center(&self.state.document, point, BOND_CENTER_HIT_RADIUS)
        {
            return Some(SelectHit::Bond {
                bond_id: center.bond_id,
            });
        }
        None
    }

    // Keep a table background draggable without obscuring the objects
    // belonging to its cells. Unrelated objects behind the table stay hidden.
    fn table_content_hit(&self, table: &crate::TableData, point: Point) -> Option<SelectHit> {
        let owns = |id: &str| table.cells.iter()
            .any(|cell| cell.content_object_ids.iter().any(|v| v == id));
        if let Some(arrow) = hit_test_arrow_center(&self.state.document, point, ARROW_HIT_RADIUS) {
            if owns(&arrow.object_id) {
                return Some(SelectHit::ArrowObject { object_id: arrow.object_id });
            }
        }
        let hit = self.chemistry_select_hit_at_point(point)?;
        let belongs = match &hit {
            SelectHit::TextObject { object_id } | SelectHit::ArrowObject { object_id } => owns(object_id),
            _ => self.state.document.editable_fragments().into_iter().any(|entry| {
                owns(&entry.object.id) && match &hit {
                    SelectHit::Label { node_id } | SelectHit::Node { node_id } =>
                        entry.fragment.nodes.iter().any(|n| &n.id == node_id),
                    SelectHit::Bond { bond_id } =>
                        entry.fragment.bonds.iter().any(|b| &b.id == bond_id),
                    _ => false,
                }
            }),
        };
        belongs.then_some(hit)
    }

    fn graphic_select_hit_at_point(&self, point: Point) -> Option<SelectHit> {
        let mut objects = self.state.document.visible_scene_objects();
        objects.sort_by(|a, b| b.z_index.cmp(&a.z_index).then_with(|| b.id.cmp(&a.id)));
        for object in objects {
            if !matches!(
                object.object_type.as_str(),
                "curve"
                    | "bracket"
                    | "symbol"
                    | "shape"
                    | "table"
                    | "stoichiometry-grid"
                    | "image"
                    | "spectrum"
                    | "geometry"
                    | "constraint"
            ) || !object.visible
            {
                continue;
            }
            if object.object_type == "curve" {
                if curve_object_visual_bounds(&self.state.document, object)
                    .map(AxisBounds::from_array)
                    .is_some_and(|bounds| {
                        point_in_bounds(point, bounds.expanded(crate::px_to_pt(3.0)))
                    })
                {
                    return Some(SelectHit::ArrowObject {
                        object_id: object.id.clone(),
                    });
                }
            } else if object.object_type == "shape" {
                if self.shape_select_hit_at_point(point, object) {
                    return Some(SelectHit::ArrowObject {
                        object_id: object.id.clone(),
                    });
                }
            } else if object.object_type == "bracket" {
                if super::brackets::bracket_object_hit_at_point(object, point) {
                    return Some(SelectHit::ArrowObject {
                        object_id: object.id.clone(),
                    });
                }
            } else {
                let Some(bounds) = scene_object_selection_bounds(&self.state.document, object)
                else {
                    continue;
                };
                if point_in_bounds(point, bounds.expanded(crate::px_to_pt(3.0))) {
                    if let Some(table) = object.payload.table.as_ref() {
                        if let Some(hit) = self.table_content_hit(table, point) {
                            return Some(hit);
                        }
                    }
                    return Some(SelectHit::ArrowObject {
                        object_id: object.id.clone(),
                    });
                }
            }
        }
        hit_test_arrow_center(&self.state.document, point, ARROW_HIT_RADIUS).map(|arrow| {
            SelectHit::ArrowObject {
                object_id: arrow.object_id,
            }
        })
    }

    fn collect_region_selection<FP, FS, FB>(
        &self,
        mut point_inside: FP,
        mut segment_selected: FS,
        mut bounds_selected: FB,
    ) -> SelectionState
    where
        FP: FnMut(Point) -> bool,
        FS: FnMut(Point, Point) -> bool,
        FB: FnMut(AxisBounds) -> bool,
    {
        let mut selection = SelectionState {
            region: true,
            ..SelectionState::default()
        };
        for object in self.state.document.visible_scene_objects() {
            if object.object_type != "text" || !object.visible {
                continue;
            }
            let Some(bounds) = text_object_world_bounds(&self.state.document, object) else {
                continue;
            };
            if bounds_selected(AxisBounds::from_array(bounds)) {
                selection.text_objects.push(object.id.clone());
            }
        }
        for object in self.state.document.visible_scene_objects() {
            if object.object_type != "line" || !object.visible {
                continue;
            }
            let points = line_object_points(object);
            if points.len() < 2 {
                continue;
            }
            let start = points[0];
            let end = *points.last().unwrap_or(&start);
            if segment_selected(start, end) {
                selection.arrow_objects.push(object.id.clone());
            }
        }
        for object in self.state.document.visible_scene_objects() {
            if !matches!(
                object.object_type.as_str(),
                "curve"
                    | "bracket"
                    | "symbol"
                    | "shape"
                    | "table"
                    | "stoichiometry-grid"
                    | "image"
                    | "spectrum"
            ) || !object.visible
            {
                continue;
            }
            if object.object_type == "bracket" {
                if super::brackets::bracket_object_region_selected(
                    object,
                    &mut point_inside,
                    &mut segment_selected,
                ) {
                    selection.arrow_objects.push(object.id.clone());
                }
                continue;
            }
            let Some(bounds) = scene_object_selection_bounds(&self.state.document, object) else {
                continue;
            };
            if bounds_selected(bounds) {
                selection.arrow_objects.push(object.id.clone());
            }
        }

        for entry in self.state.document.editable_fragments() {
            for node in &entry.fragment.nodes {
                if let Some(bounds) =
                    endpoint_label_world_bounds(node, entry.object.transform.translate)
                {
                    if bounds_selected(AxisBounds::from_array(bounds)) {
                        selection.label_nodes.push(node.id.clone());
                    }
                }
                let node_point = entry.world_point_for_node(node);
                if point_inside(node_point) {
                    selection.nodes.push(node.id.clone());
                }
            }

            for bond in &entry.fragment.bonds {
                let Some(begin) = entry
                    .fragment
                    .nodes
                    .iter()
                    .find(|node| node.id == bond.begin)
                else {
                    continue;
                };
                let Some(end) = entry.fragment.nodes.iter().find(|node| node.id == bond.end) else {
                    continue;
                };
                let begin_point = entry.world_point_for_node(begin);
                let end_point = entry.world_point_for_node(end);
                let (select_start, select_end) =
                    Self::bond_region_selection_segment(begin_point, end_point);
                if segment_selected(select_start, select_end) {
                    selection.bonds.push(bond.id.clone());
                }
            }
        }
        selection
    }

    fn bond_region_selection_segment(begin: Point, end: Point) -> (Point, Point) {
        let dx = end.x - begin.x;
        let dy = end.y - begin.y;
        let length = (dx * dx + dy * dy).sqrt();
        let inset = ENDPOINT_HIT_RADIUS.min(length * 0.45);
        if length <= crate::EPSILON || inset <= crate::EPSILON {
            let center = Point::new((begin.x + end.x) * 0.5, (begin.y + end.y) * 0.5);
            return (center, center);
        }
        let ux = dx / length;
        let uy = dy / length;
        (
            Point::new(begin.x + ux * inset, begin.y + uy * inset),
            Point::new(end.x - ux * inset, end.y - uy * inset),
        )
    }

    fn selection_hit_bounds(&self) -> Vec<AxisBounds> {
        let overlay = group_selection_overlay(self);
        let mut bounds = Vec::new();
        for object in self.state.document.visible_scene_objects() {
            if overlay.hides_object(&object.id) {
                continue;
            }
            if !self
                .state
                .selection
                .text_objects
                .iter()
                .any(|object_id| object_id == &object.id)
            {
                continue;
            }
            if let Some(text_bounds) = text_object_arrange_bounds(&self.state.document, object) {
                bounds.push(AxisBounds::from_array(text_bounds));
            }
        }
        for object in self.state.document.visible_scene_objects() {
            if overlay.hides_object(&object.id) {
                continue;
            }
            if object.object_type == "group" {
                if !overlay.group_is_complete(&object.id) {
                    continue;
                }
            } else if !self.state.selection.arrow_objects.contains(&object.id) {
                continue;
            }
            if let Some(arrow_bounds) = scene_object_selection_bounds(&self.state.document, object)
            {
                bounds.push(arrow_bounds);
            }
        }

        for entry in self.state.document.editable_fragments() {
            if overlay.hides_object(&entry.object.id) {
                continue;
            }
            for component in selected_component_summaries_for_entry(self, &entry) {
                if let Some(component_bounds) = component_selection_bounds_fast(&entry, &component)
                {
                    bounds.push(component_bounds);
                }
            }
        }
        bounds
    }

    pub fn selection_bounds(&self) -> Option<[f64; 4]> {
        let mut out = None;
        for bounds in self.selection_hit_bounds() {
            include_optional_bounds(&mut out, bounds);
        }
        out.map(|bounds| [bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y])
    }

    fn selection_arrange_items(&self) -> Vec<SelectionArrangeItem> {
        let mut items = Vec::new();
        for object in self.state.document.scene_objects() {
            if self
                .state
                .document
                .scene_object_is_effectively_locked(&object.id)
            {
                continue;
            }
            if !self
                .state
                .selection
                .text_objects
                .iter()
                .any(|object_id| object_id == &object.id)
            {
                continue;
            }
            let Some(bounds) = text_object_arrange_bounds(&self.state.document, object) else {
                continue;
            };
            items.push(SelectionArrangeItem {
                original_bounds: AxisBounds::from_array(bounds),
                bounds: AxisBounds::from_array(bounds),
                fragment_object_id: None,
                node_ids: Vec::new(),
                text_object_ids: vec![object.id.clone()],
                mirror_x: None,
                mirror_y: None,
            });
        }

        for entry in self.state.document.editable_fragments() {
            if self
                .state
                .document
                .scene_object_is_effectively_locked(&entry.object.id)
            {
                continue;
            }
            for component in selected_component_summaries_for_entry(self, &entry) {
                let fragment_items =
                    component_selection_items(&self.state.document, &entry, &component);
                if fragment_items.is_empty() {
                    continue;
                }
                let bounds = fragment_items.iter().skip(1).fold(
                    fragment_items[0].bounds,
                    |mut acc, item| {
                        acc.include_bounds(item.bounds);
                        acc
                    },
                );
                let node_ids = component_movable_node_ids(entry.fragment, &component);
                if node_ids.is_empty() {
                    continue;
                }
                items.push(SelectionArrangeItem {
                    original_bounds: bounds,
                    bounds,
                    fragment_object_id: Some(entry.object.id.clone()),
                    node_ids,
                    text_object_ids: Vec::new(),
                    mirror_x: None,
                    mirror_y: None,
                });
            }
        }
        items
    }

    fn build_selection_move_drag(
        &self,
        start: Point,
        preserve_selection_after_drag: bool,
        clear_selection_after_drag: bool,
    ) -> Option<SelectionMoveDrag> {
        if self.state.selection.is_empty() {
            return None;
        }
        let mut node_ids = selected_movable_node_ids(self);
        let text_ids = self.selected_transform_object_ids();
        if node_ids.is_empty() && text_ids.is_empty() {
            return None;
        }

        let mut mode = SelectionMoveMode::Translate;
        node_ids.sort();
        let node_originals = node_move_originals_for_ids(&self.state.document, &node_ids);
        if node_ids.len() == 1 && text_ids.is_empty() && self.state.selection.bonds.is_empty() {
            if let Some(entry) =
                self.state
                    .document
                    .editable_fragments()
                    .into_iter()
                    .find(|entry| {
                        entry
                            .fragment
                            .nodes
                            .iter()
                            .any(|node| node.id == node_ids[0])
                    })
            {
                if let Some((pivot, length)) = terminal_node_drag_axis(entry, &node_ids[0]) {
                    mode = SelectionMoveMode::TerminalNode {
                        node_id: node_ids[0].clone(),
                        pivot,
                        length,
                    };
                }
            }
        }

        let mut text_originals = Vec::new();
        let mut attached_symbol_translations = Vec::new();
        for object in self.state.document.scene_objects() {
            if text_ids.contains(&object.id) {
                text_originals.push(TextMoveOriginal {
                    object_id: object.id.clone(),
                    object: object.clone(),
                });
            }
            if object.object_type == "symbol"
                && object
                    .payload
                    .extra
                    .get("attachedAtomId")
                    .and_then(JsonValue::as_str)
                    .is_some_and(|atom| {
                        node_ids
                            .binary_search_by(|id| id.as_str().cmp(atom))
                            .is_ok()
                    })
                && !self
                    .state
                    .document
                    .scene_object_is_effectively_locked(&object.id)
            {
                attached_symbol_translations.push((object.id.clone(), object.transform.translate));
            }
        }

        if node_originals.is_empty() && text_originals.is_empty() {
            return None;
        }
        let transient_only = node_originals.is_empty()
            && !text_originals.is_empty()
            && text_originals.iter().all(|original| {
                matches!(
                    original.object.kind(),
                    crate::SceneObjectKind::Geometry | crate::SceneObjectKind::Constraint
                )
            });

        Some(SelectionMoveDrag {
            start,
            node_originals,
            text_originals,
            attached_symbol_translations,
            mode,
            preserve_selection_after_drag,
            clear_selection_after_drag,
            transient_only,
            preview_point: None,
            before: None,
            changed: false,
        })
    }

    fn apply_selection_move_drag(&mut self, point: Point, alt_key: bool) {
        let Some(mut drag) = self.selection_drag.take() else {
            return;
        };
        let changed = selection_drag_changes_document(&drag, point, alt_key);
        if drag.transient_only {
            drag.preview_point = changed.then_some(point);
            drag.changed = changed;
            self.selection_drag = Some(drag);
            return;
        }
        if changed && drag.before.is_none() {
            drag.before = Some(self.capture_undo_snapshot());
        }
        if changed {
            apply_selection_drag_to_document(self, &drag, point, alt_key);
        } else if let Some(entry) = drag.before.take() {
            self.end_selection_transform_preview(entry, false);
        }
        drag.changed = changed;
        self.selection_drag = Some(drag);
    }

    pub(super) fn cancel_selection_transform_preview(&mut self) {
        let moving = self.selection_drag.take().and_then(|drag| drag.before);
        let rotating = self
            .selection_rotate_drag
            .take()
            .and_then(|drag| drag.before);
        let resizing = self
            .selection_resize_drag
            .take()
            .and_then(|drag| drag.before);
        if let Some(entry) = moving.or(rotating).or(resizing) {
            self.end_selection_transform_preview(entry, false);
        }
    }

    fn end_selection_transform_preview(&mut self, entry: HistoryEntry, changed: bool) {
        if changed {
            self.record_undo_snapshot(entry);
            return;
        }
        let selection = self.state.selection.clone();
        let next_id = self.next_id;
        self.restore_history_before_snapshot(&entry);
        self.state.selection = selection;
        self.next_id = next_id;
    }

    pub(super) fn selection_move_preview_document(&self) -> Option<crate::ChemSemaDocument> {
        let drag = self
            .selection_drag
            .as_ref()
            .filter(|drag| drag.transient_only)?;
        let point = drag.preview_point?;
        let delta_x = point.x - drag.start.x;
        let delta_y = point.y - drag.start.y;
        let mut document = self.state.document.clone();
        for original in &drag.text_originals {
            let Some(object) = document.find_scene_object_mut(&original.object_id) else {
                continue;
            };
            *object = translated_scene_object(&original.object, delta_x, delta_y);
        }
        Some(document)
    }

    fn build_selection_rotate_drag(&self, start: Point) -> Option<SelectionRotateDrag> {
        if self.state.selection.is_empty() {
            return None;
        }
        if selection_contains_native_annotation(self) {
            return None;
        }
        if self
            .state
            .document
            .scene_objects()
            .into_iter()
            .any(|object| {
                object.object_type == "spectrum"
                    && self.state.selection.arrow_objects.contains(&object.id)
            })
        {
            return None;
        }
        let mut node_ids = selected_movable_node_ids(self);
        let text_ids = self.selected_transform_object_ids();
        if node_ids.is_empty() && text_ids.is_empty() {
            return None;
        }

        let center = self.selection_rotation_bounds().map(|bounds| {
            Point::new(
                (bounds.min_x + bounds.max_x) * 0.5,
                (bounds.min_y + bounds.max_y) * 0.5,
            )
        })?;
        node_ids.sort();
        let node_originals = node_move_originals_for_ids(&self.state.document, &node_ids);

        let mut text_originals = Vec::new();
        for object in self.state.document.scene_objects() {
            if text_ids.contains(&object.id) {
                text_originals.push(TextMoveOriginal {
                    object_id: object.id.clone(),
                    object: object.clone(),
                });
            }
        }

        if node_originals.is_empty() && text_originals.is_empty() {
            return None;
        }

        Some(SelectionRotateDrag {
            center,
            start_angle: angle_between(center, start),
            node_originals,
            text_originals,
            before: None,
            changed: false,
        })
    }

    fn apply_selection_rotate_drag(&mut self, point: Point, alt_key: bool) {
        let Some(mut drag) = self.selection_rotate_drag.take() else {
            return;
        };
        let angle = selection_rotate_delta_degrees(&drag, point, alt_key);
        let changed = angle.abs() > crate::EPSILON;
        if changed && drag.before.is_none() {
            drag.before = Some(self.capture_undo_snapshot());
        }
        if changed {
            apply_selection_rotation_to_document(self, &drag, angle);
        } else if let Some(entry) = drag.before.take() {
            self.end_selection_transform_preview(entry, false);
        }
        drag.changed = changed;
        self.selection_rotate_drag = Some(drag);
    }

    fn build_selection_resize_drag(
        &self,
        handle: SelectionResizeHandle,
        _start: Point,
    ) -> Option<SelectionResizeDrag> {
        if self.state.selection.is_empty() {
            return None;
        }
        if selection_contains_native_annotation(self) {
            return None;
        }
        let bounds = self.selection_rotation_bounds()?;
        if bounds.width() <= crate::EPSILON || bounds.height() <= crate::EPSILON {
            return None;
        }

        let mut node_ids = selected_movable_node_ids(self);
        let selected_objects = self.selected_transform_object_ids();
        if node_ids.is_empty() && selected_objects.is_empty() {
            return None;
        }

        node_ids.sort();
        let node_originals = node_move_originals_for_ids(&self.state.document, &node_ids);

        let object_originals = self
            .state
            .document
            .scene_objects()
            .into_iter()
            .filter(|object| selected_objects.contains(&object.id))
            .cloned()
            .map(|object| ObjectResizeOriginal { object })
            .collect::<Vec<_>>();

        if node_originals.is_empty() && object_originals.is_empty() {
            return None;
        }

        Some(SelectionResizeDrag {
            handle,
            bounds,
            node_originals,
            object_originals,
            before: None,
            changed: false,
        })
    }

    fn apply_selection_resize_drag(&mut self, point: Point) {
        let Some(mut drag) = self.selection_resize_drag.take() else {
            return;
        };
        let (scale_x, scale_y) = selection_resize_scale(&drag, point);
        let changed =
            (scale_x - 1.0).abs() > crate::EPSILON || (scale_y - 1.0).abs() > crate::EPSILON;
        if changed && drag.before.is_none() {
            drag.before = Some(self.capture_undo_snapshot());
        }
        if changed {
            apply_selection_resize_to_document(self, &drag, scale_x, scale_y);
        } else if let Some(entry) = drag.before.take() {
            self.end_selection_transform_preview(entry, false);
        }
        drag.changed = changed;
        self.selection_resize_drag = Some(drag);
    }

    pub(super) fn selected_transform_object_ids(&self) -> BTreeSet<String> {
        selected_text_object_ids(self)
    }

    pub(super) fn selection_render_list(&self) -> Vec<RenderPrimitive> {
        if self.state.selection.is_empty() || self.selection_rotate_drag.is_some() {
            return Vec::new();
        }
        if self
            .selection_drag
            .as_ref()
            .is_some_and(|drag| !drag.preserve_selection_after_drag)
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        let overlay = group_selection_overlay(self);
        render_selected_text_boxes(self, &overlay, &mut out);
        render_selected_arrow_handles(self, &overlay, &mut out);
        render_selected_fragment_content(self, &overlay, &mut out);
        let behavior = self.selection_overlay_behavior();
        if self.selection_drag.is_none() && self.selection_resize_drag.is_none() {
            if behavior.show_resize_handles {
                render_selection_resize_handles(&mut out, behavior.use_global_bounds_only);
            }
            self.render_selection_transform_adornments(&mut out, behavior);
        }
        out
    }

    fn selection_overlay_behavior(&self) -> SelectionOverlayBehavior {
        let base = SelectionOverlayBehavior::default();
        let selection = &self.state.selection;
        if self
            .state
            .document
            .scene_objects()
            .into_iter()
            .any(|object| {
                object.object_type == "spectrum" && selection.arrow_objects.contains(&object.id)
            })
        {
            return SelectionOverlayBehavior {
                show_rotate_handle: false,
                show_rotate_glyph: false,
                use_global_bounds_only: true,
                ..base
            };
        }
        let only_single_graphic = selection.arrow_objects.len() == 1
            && selection.text_objects.is_empty()
            && selection.nodes.is_empty()
            && selection.bonds.is_empty()
            && selection.label_nodes.is_empty();
        if !only_single_graphic {
            return base;
        }
        let Some(object) = self
            .state
            .document
            .scene_objects()
            .into_iter()
            .find(|object| object.id == selection.arrow_objects[0])
        else {
            return base;
        };
        let kind = object
            .payload
            .extra
            .get("kind")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        if matches!(
            object.kind(),
            crate::SceneObjectKind::Geometry | crate::SceneObjectKind::Constraint
        ) {
            return SelectionOverlayBehavior {
                show_resize_handles: false,
                show_rotate_handle: false,
                show_rotate_glyph: false,
                use_global_bounds_only: true,
                ..base
            };
        }
        if object.object_type == "line" {
            return SelectionOverlayBehavior {
                show_resize_handles: false,
                show_rotate_handle: false,
                show_rotate_glyph: false,
                use_global_bounds_only: true,
                ..base
            };
        }
        if object.object_type == "shape" && kind == "orbital" {
            return SelectionOverlayBehavior {
                show_rotate_handle: false,
                show_rotate_glyph: false,
                show_center_cross: true,
                use_global_bounds_only: true,
                ..base
            };
        }
        if object.object_type == "shape" && matches!(kind, "tlcPlate" | "gelPlate") {
            return SelectionOverlayBehavior {
                rotate_handle_shape: SelectionRotateHandleShape::Square,
                show_rotate_glyph: false,
                show_center_cross: true,
                use_global_bounds_only: true,
                ..base
            };
        }
        if object.object_type == "table" {
            return SelectionOverlayBehavior {
                show_rotate_handle: false,
                show_rotate_glyph: false,
                use_global_bounds_only: true,
                ..base
            };
        }
        base
    }

    fn render_selection_transform_adornments(
        &self,
        out: &mut Vec<RenderPrimitive>,
        behavior: SelectionOverlayBehavior,
    ) {
        let Some(bounds) = self.selection_rotation_bounds() else {
            return;
        };
        if behavior.show_center_cross {
            let center = bounds.center();
            let half = SELECTION_CENTER_CROSS_HALF_SIZE;
            out.push(RenderPrimitive::Line {
                role: RenderRole::SelectionCenterCross,
                object_id: None,
                bond_id: None,
                from: Point::new(center.x - half, center.y),
                to: Point::new(center.x + half, center.y),
                stroke: "rgba(47,111,237,0.9)".to_string(),
                stroke_width: SELECTION_BOX_STROKE_WIDTH,
                dash_array: Vec::new(),
            });
            out.push(RenderPrimitive::Line {
                role: RenderRole::SelectionCenterCross,
                object_id: None,
                bond_id: None,
                from: Point::new(center.x, center.y - half),
                to: Point::new(center.x, center.y + half),
                stroke: "rgba(47,111,237,0.9)".to_string(),
                stroke_width: SELECTION_BOX_STROKE_WIDTH,
                dash_array: Vec::new(),
            });
        }
        if !behavior.show_rotate_handle {
            return;
        }
        let handle = Point::new(
            bounds.center_x(),
            bounds.min_y - SELECTION_ROTATE_HANDLE_OFFSET,
        );
        let top_center = Point::new(bounds.center_x(), bounds.min_y);
        out.push(RenderPrimitive::Line {
            role: RenderRole::SelectionRotateStem,
            object_id: None,
            bond_id: None,
            from: top_center,
            to: Point::new(handle.x, handle.y + SELECTION_ROTATE_HANDLE_RADIUS),
            stroke: "rgba(47,111,237,0.9)".to_string(),
            stroke_width: SELECTION_BOX_STROKE_WIDTH,
            dash_array: Vec::new(),
        });
        match behavior.rotate_handle_shape {
            SelectionRotateHandleShape::Circle => out.push(RenderPrimitive::Circle {
                role: RenderRole::SelectionRotateHandle,
                object_id: Some("rotate".to_string()),
                node_id: None,
                center: handle,
                radius: SELECTION_ROTATE_HANDLE_RADIUS,
                fill: "#ffffff".to_string(),
                stroke: "rgba(47,111,237,0.9)".to_string(),
                stroke_width: SELECTION_BOX_STROKE_WIDTH,
            }),
            SelectionRotateHandleShape::Square => {
                let size = SELECTION_ROTATE_HANDLE_RADIUS * 1.25;
                out.push(RenderPrimitive::Rect {
                    role: RenderRole::SelectionRotateHandle,
                    object_id: Some("rotate".to_string()),
                    node_id: None,
                    x: handle.x - size * 0.5,
                    y: handle.y - size * 0.5,
                    width: size,
                    height: size,
                    fill: Some("#ffffff".to_string()),
                    stroke: Some("rgba(47,111,237,0.9)".to_string()),
                    stroke_width: SELECTION_BOX_STROKE_WIDTH,
                    rx: None,
                    ry: None,
                    dash_array: Vec::new(),
                    fill_gradient: None,
                });
            }
        }
        if behavior.show_rotate_glyph {
            out.push(RenderPrimitive::Path {
                role: RenderRole::SelectionRotateGlyph,
                object_id: None,
                bond_id: None,
                d: format!(
                    "M {} {} A {} {} 0 1 1 {} {}",
                    handle.x - SELECTION_ROTATE_HANDLE_RADIUS * 0.55,
                    handle.y,
                    SELECTION_ROTATE_HANDLE_RADIUS * 0.55,
                    SELECTION_ROTATE_HANDLE_RADIUS * 0.55,
                    handle.x + SELECTION_ROTATE_HANDLE_RADIUS * 0.35,
                    handle.y + SELECTION_ROTATE_HANDLE_RADIUS * 0.42
                ),
                points: Vec::new(),
                stroke: "rgba(47,111,237,0.9)".to_string(),
                stroke_width: SELECTION_BOX_STROKE_WIDTH,
                dash_array: Vec::new(),
                line_cap: None,
                line_join: None,
                rotate: 0.0,
                rotate_center: None,
            });
        }
    }

    fn selection_rotation_bounds(&self) -> Option<AxisBounds> {
        let overlay = group_selection_overlay(self);
        let mut out = None;
        for object in self.state.document.scene_objects() {
            if self
                .state
                .document
                .scene_object_is_effectively_locked(&object.id)
            {
                continue;
            }
            if overlay.hides_object(&object.id) {
                continue;
            }
            if !self.state.selection.text_objects.contains(&object.id) {
                continue;
            }
            let Some(bounds) = text_object_arrange_bounds(&self.state.document, object) else {
                continue;
            };
            include_optional_bounds(&mut out, AxisBounds::from_array(bounds));
        }
        for object in self.state.document.scene_objects() {
            if self
                .state
                .document
                .scene_object_is_effectively_locked(&object.id)
            {
                continue;
            }
            if overlay.hides_object(&object.id) {
                continue;
            }
            if object.object_type == "group" {
                if !overlay.group_is_complete(&object.id) {
                    continue;
                }
            } else if !self.state.selection.arrow_objects.contains(&object.id) {
                continue;
            }
            if let Some(bounds) = scene_object_selection_bounds(&self.state.document, object) {
                include_optional_bounds(&mut out, bounds);
            }
        }
        for entry in self.state.document.editable_fragments() {
            if self
                .state
                .document
                .scene_object_is_effectively_locked(&entry.object.id)
            {
                continue;
            }
            if overlay.hides_object(&entry.object.id) {
                continue;
            }
            for component in selected_component_summaries_for_entry(self, &entry) {
                for item in component_selection_items(&self.state.document, &entry, &component) {
                    include_optional_bounds(&mut out, item.bounds);
                }
            }
        }
        out
    }
}

fn selection_from_command_targets(
    document: &crate::ChemSemaDocument,
    targets: &CommandTargetSet,
) -> SelectionState {
    let mut selection = SelectionState {
        nodes: targets.nodes.clone(),
        bonds: targets.bonds.clone(),
        label_nodes: targets.label_nodes.clone(),
        ..SelectionState::default()
    };
    for object_id in &targets.objects {
        if document
            .find_scene_object(object_id)
            .is_some_and(|object| object.object_type == "text")
        {
            push_unique(&mut selection.text_objects, object_id.clone());
        } else {
            push_unique(&mut selection.arrow_objects, object_id.clone());
        }
    }
    selection
}

fn arrow_edit_mode_name(mode: ArrowEditMode) -> &'static str {
    match mode {
        ArrowEditMode::Head => "move-head",
        ArrowEditMode::Tail => "move-tail",
        ArrowEditMode::HeadStyle => "set-head-style",
        ArrowEditMode::TailStyle => "set-tail-style",
        ArrowEditMode::Curve => "set-curve",
    }
}

#[derive(Clone, Copy)]
enum ColorTarget {
    Text,
    Graphic,
    Molecule,
}

fn collect_bracket_descendant_ids(object: &SceneObject, ids: &mut BTreeSet<String>) {
    for child in &object.children {
        if child.object_type == "bracket" {
            ids.insert(child.id.clone());
        }
        collect_bracket_descendant_ids(child, ids);
    }
}

fn normalize_selection_color(color: &str) -> String {
    let trimmed = color.trim();
    if trimmed.starts_with('#') && trimmed.len() == 7 {
        trimmed.to_ascii_lowercase()
    } else {
        "#000000".to_string()
    }
}

fn set_style_string(
    style: &mut serde_json::Map<String, JsonValue>,
    key: &str,
    value: &str,
) -> bool {
    if style.get(key).and_then(JsonValue::as_str) == Some(value) {
        return false;
    }
    style.insert(key.to_string(), JsonValue::String(value.to_string()));
    true
}

fn set_payload_string(payload: &mut BTreeMap<String, JsonValue>, key: &str, value: &str) -> bool {
    if payload.get(key).and_then(JsonValue::as_str) == Some(value) {
        return false;
    }
    payload.insert(key.to_string(), JsonValue::String(value.to_string()));
    true
}

fn node_move_originals_for_ids(
    document: &crate::ChemSemaDocument,
    node_ids: &[String],
) -> Vec<NodeMoveOriginal> {
    let selected_node_ids: BTreeSet<&str> = node_ids.iter().map(String::as_str).collect();
    let mut originals = Vec::new();
    for entry in document.editable_fragments() {
        for node in &entry.fragment.nodes {
            if !selected_node_ids.contains(node.id.as_str()) {
                continue;
            }
            originals.push(NodeMoveOriginal {
                object_id: entry.object.id.clone(),
                node_id: node.id.clone(),
                position: node.position,
                label: node.label.clone(),
            });
        }
    }
    originals
}


#[cfg(test)]
mod invert_selection_tests {
    use super::*;

    #[test]
    fn partial_bond_complement_does_not_select_the_whole_molecule() {
        let mut engine = Engine::new();
        engine.execute_command(EditorCommand::PasteSmiles {
            smiles: "CCO".into(),
            x: 100.0,
            y: 100.0,
        }).unwrap();
        engine.select_all();
        let bonds = engine.state.selection.bonds.clone();
        assert_eq!(bonds.len(), 2);
        engine.state.selection = SelectionState {
            bonds: vec![bonds[0].clone()],
            ..SelectionState::default()
        };
        let initial = engine.state.selection.clone();
        assert!(engine.invert_selection());
        assert_eq!(engine.state.selection.bonds, vec![bonds[1].clone()]);
        assert!(engine.state.selection.molecule_objects.is_empty());
        assert!(engine.invert_selection());
        assert_eq!(engine.state.selection, initial);
        engine.select_all();
        let object_id = engine.state.selection.molecule_objects[0].clone();
        engine.clear_selection();
        engine.state.document.objects.iter_mut().find(|o| o.id == object_id).unwrap().locked = true;
        assert!(!engine.invert_selection());
        assert!(engine.state.selection.is_empty());
    }
}

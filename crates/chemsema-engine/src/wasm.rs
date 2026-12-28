use crate::{
    ArrowCurve, ArrowEndpointStyle, ArrowHeadSize, ArrowNoGo, ArrowStylePatch, ArrowVariant,
    BioDrawKind, BioShapeFillType, BioShapeLineType, BondVariant, BracketKind, Engine,
    OrbitalPhase, OrbitalStyle, OrbitalTemplate, Point, PointerEvent, RenderBoundsScope,
    RenderPrimitive, ShapeKind, ShapeStyle, Tool, ToolState, WorldPoint, WorldPt,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderBoundsJson {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl From<[f64; 4]> for RenderBoundsJson {
    fn from([min_x, min_y, max_x, max_y]: [f64; 4]) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderListWithBounds {
    primitives: Vec<RenderPrimitive>,
    document_bounds: Option<RenderBoundsJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenderTargetsRequest {
    #[serde(default)]
    nodes: BTreeSet<String>,
    #[serde(default)]
    bonds: BTreeSet<String>,
    #[serde(default)]
    objects: BTreeSet<String>,
}

#[wasm_bindgen]
pub struct WasmEngine {
    inner: Engine,
}

#[wasm_bindgen]
impl WasmEngine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            inner: Engine::new(),
        }
    }

    #[wasm_bindgen(js_name = setTool)]
    pub fn set_tool(&mut self, active_tool: &str, bond_variant: &str) {
        let current = self.inner.state().tool.clone();
        self.inner.set_tool_state(ToolState {
            active_tool: parse_tool(active_tool),
            bond_variant: parse_bond_variant(bond_variant),
            arrow_variant: current.arrow_variant,
            arrow_head_size: current.arrow_head_size,
            arrow_curve: current.arrow_curve,
            arrow_head_style: current.arrow_head_style,
            arrow_tail_style: current.arrow_tail_style,
            arrow_head: current.arrow_head,
            arrow_tail: current.arrow_tail,
            arrow_bold: current.arrow_bold,
            arrow_no_go: current.arrow_no_go,
            shape_kind: current.shape_kind,
            bio_draw_kind: current.bio_draw_kind,
            bio_shape_fill_type: current.bio_shape_fill_type,
            bio_shape_line_type: current.bio_shape_line_type,
            shape_style: current.shape_style,
            shape_color: current.shape_color,
            orbital_template: current.orbital_template,
            orbital_style: current.orbital_style,
            orbital_phase: current.orbital_phase,
            orbital_color: current.orbital_color,
            bracket_kind: current.bracket_kind,
            symbol_kind: current.symbol_kind,
            element_symbol: current.element_symbol,
            element_atomic_number: current.element_atomic_number,
            template: current.template,
        });
    }

    #[wasm_bindgen(js_name = setShapeOptions)]
    pub fn set_shape_options(&mut self, kind: &str, style: &str, color: &str) {
        let mut tool = self.inner.state().tool.clone();
        tool.shape_kind = parse_shape_kind(kind);
        tool.shape_style = parse_shape_style(style);
        tool.shape_color = color.to_string();
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = setBioDrawOptions)]
    pub fn set_bio_draw_options(
        &mut self,
        kind: &str,
        fill_type: &str,
        line_type: &str,
        color: &str,
    ) -> Result<(), JsValue> {
        let mut tool = self.inner.state().tool.clone();
        tool.bio_draw_kind = kind
            .parse::<BioDrawKind>()
            .map_err(|error| JsValue::from_str(&error))?;
        tool.bio_shape_fill_type =
            parse_bio_shape_fill_type(fill_type).map_err(|error| JsValue::from_str(&error))?;
        tool.bio_shape_line_type =
            parse_bio_shape_line_type(line_type).map_err(|error| JsValue::from_str(&error))?;
        tool.shape_color = color.to_string();
        if tool.bio_draw_kind == BioDrawKind::PlasmidMap {
            tool.shape_kind = ShapeKind::PlasmidMap;
        }
        self.inner.set_tool_state(tool);
        Ok(())
    }

    #[wasm_bindgen(js_name = setTemplate)]
    pub fn set_template(&mut self, template: &str) {
        let mut tool = self.inner.state().tool.clone();
        tool.template = template.to_string();
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = setOrbitalOptions)]
    pub fn set_orbital_options(&mut self, template: &str, style: &str, phase: &str, color: &str) {
        let mut tool = self.inner.state().tool.clone();
        tool.orbital_template = parse_orbital_template(template);
        tool.orbital_style = parse_orbital_style(style);
        tool.orbital_phase = parse_orbital_phase(phase);
        tool.orbital_color = color.to_string();
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = setBracketOptions)]
    pub fn set_bracket_options(&mut self, kind: &str) {
        let mut tool = self.inner.state().tool.clone();
        tool.bracket_kind = parse_bracket_kind(kind);
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = setSymbolOptions)]
    pub fn set_symbol_options(&mut self, kind: &str) {
        let mut tool = self.inner.state().tool.clone();
        tool.symbol_kind = parse_bracket_kind(kind);
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = setElementOptions)]
    pub fn set_element_options(&mut self, symbol: &str, atomic_number: u8) {
        let mut tool = self.inner.state().tool.clone();
        tool.element_symbol = symbol.to_string();
        tool.element_atomic_number = atomic_number;
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = setDocumentStylePreset)]
    pub fn set_document_style_preset(&mut self, preset: &str) {
        self.inner.set_document_style_preset(preset);
    }

    #[wasm_bindgen(js_name = documentStylePreset)]
    pub fn document_style_preset(&self) -> String {
        self.inner.document_style_preset().to_string()
    }

    #[wasm_bindgen(js_name = objectSettingsDialogJson)]
    pub fn object_settings_dialog_json(&self) -> String {
        self.inner.object_settings_dialog_json()
    }

    #[wasm_bindgen(js_name = documentLayoutDialogJson)]
    pub fn document_layout_dialog_json(&self) -> String {
        self.inner.document_layout_dialog_json()
    }

    #[wasm_bindgen(js_name = toolbarColorPaletteJson)]
    pub fn toolbar_color_palette_json(&self, custom_colors_json: &str) -> String {
        self.inner.toolbar_color_palette_json(custom_colors_json)
    }

    #[wasm_bindgen(js_name = colorDialogPaletteJson)]
    pub fn color_dialog_palette_json(
        &self,
        current_color: &str,
        custom_colors_json: &str,
    ) -> String {
        self.inner
            .color_dialog_palette_json(current_color, custom_colors_json)
    }

    #[wasm_bindgen(js_name = textSymbolPaletteJson)]
    pub fn text_symbol_palette_json(&self) -> String {
        self.inner.text_symbol_palette_json()
    }

    #[wasm_bindgen(js_name = elementPaletteJson)]
    pub fn element_palette_json(&self) -> String {
        self.inner.element_palette_json()
    }

    #[wasm_bindgen(js_name = templateLibraryPaletteJson)]
    pub fn template_library_palette_json(
        &self,
        library_id: &str,
        library_name: &str,
        cdxml: &str,
    ) -> Result<String, JsValue> {
        self.inner
            .template_library_palette_json(library_id, library_name, cdxml)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = templateLibraryLayoutJson)]
    pub fn template_library_layout_json(&self, cdxml: &str) -> Result<String, JsValue> {
        self.inner
            .template_library_layout_json(cdxml)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = templateLibraryLayoutDialogJson)]
    pub fn template_library_layout_dialog_json(&self, cdxml: &str) -> Result<String, JsValue> {
        self.inner
            .template_library_layout_dialog_json(cdxml)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = applyTemplateLibraryLayoutJson)]
    pub fn apply_template_library_layout_json(
        &self,
        cdxml: &str,
        layout_json: &str,
    ) -> Result<String, JsValue> {
        self.inner
            .apply_template_library_layout_json(cdxml, layout_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = templatePreviewIconSvg)]
    pub fn template_preview_icon_svg(&self, cdxml: &str) -> Result<String, JsValue> {
        self.inner
            .template_preview_icon_svg(cdxml)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = bondToolIconSvg)]
    pub fn bond_tool_icon_svg(&self, variant: &str, stroke_width: f64, bold_width: f64) -> String {
        Engine::bond_tool_icon_svg(parse_bond_variant(variant), stroke_width, bold_width)
    }

    #[wasm_bindgen(js_name = arrowToolIconSvg)]
    pub fn arrow_tool_icon_svg(&self, kind: &str) -> String {
        Engine::arrow_tool_icon_svg(kind)
    }

    #[wasm_bindgen(js_name = shapeToolIconSvg)]
    pub fn shape_tool_icon_svg(&self, kind: &str, style: &str) -> String {
        Engine::shape_tool_icon_svg(parse_shape_kind(kind), parse_shape_style(style))
    }

    #[wasm_bindgen(js_name = bioDrawToolIconSvg)]
    pub fn bio_draw_tool_icon_svg(
        &self,
        kind: &str,
        fill_type: &str,
        line_type: &str,
    ) -> Result<String, JsValue> {
        Ok(Engine::bio_draw_tool_icon_svg(
            kind.parse::<BioDrawKind>()
                .map_err(|error| JsValue::from_str(&error))?,
            parse_bio_shape_fill_type(fill_type).map_err(|error| JsValue::from_str(&error))?,
            parse_bio_shape_line_type(line_type).map_err(|error| JsValue::from_str(&error))?,
        ))
    }

    #[wasm_bindgen(js_name = symbolToolIconSvg)]
    pub fn symbol_tool_icon_svg(&self, kind: &str) -> String {
        Engine::symbol_tool_icon_svg(parse_bracket_kind(kind))
    }

    #[wasm_bindgen(js_name = orbitalToolIconSvg)]
    pub fn orbital_tool_icon_svg(&self, template: &str, style: &str, phase: &str) -> String {
        Engine::orbital_tool_icon_svg(
            parse_orbital_template(template),
            parse_orbital_style(style),
            parse_orbital_phase(phase),
        )
    }

    #[wasm_bindgen(js_name = chainToolIconSvg)]
    pub fn chain_tool_icon_svg(&self, stroke_width: f64) -> String {
        Engine::chain_tool_icon_svg(stroke_width)
    }

    #[wasm_bindgen(js_name = textFormatIconSvg)]
    pub fn text_format_icon_svg(&self, kind: &str) -> String {
        Engine::text_format_icon_svg(kind)
    }

    #[wasm_bindgen(js_name = selectionChemistrySummaryJson)]
    pub fn selection_chemistry_summary_json(&self) -> String {
        self.inner.selection_chemistry_summary_json()
    }

    #[wasm_bindgen(js_name = applyElementPaletteJson)]
    pub fn apply_element_palette_json(&mut self, selection_json: &str) -> Result<bool, JsValue> {
        self.inner
            .apply_element_palette_json(selection_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = applyObjectSettingsDialogJson)]
    pub fn apply_object_settings_dialog_json(
        &mut self,
        settings_json: &str,
    ) -> Result<bool, JsValue> {
        self.inner
            .apply_object_settings_dialog_json(settings_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = setArrowOptions)]
    pub fn set_arrow_options(
        &mut self,
        variant: &str,
        head_size: &str,
        head: bool,
        tail: bool,
        bold: bool,
    ) {
        let mut tool = self.inner.state().tool.clone();
        tool.arrow_variant = parse_arrow_variant(variant);
        tool.arrow_head_size = parse_arrow_head_size(head_size);
        tool.arrow_curve = ArrowCurve::Arc270;
        tool.arrow_head_style = if head {
            ArrowEndpointStyle::Full
        } else {
            ArrowEndpointStyle::None
        };
        tool.arrow_tail_style = if tail {
            ArrowEndpointStyle::Full
        } else {
            ArrowEndpointStyle::None
        };
        tool.arrow_head = head;
        tool.arrow_tail = tail;
        tool.arrow_bold = bold;
        tool.arrow_no_go = ArrowNoGo::None;
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = applyArrowOptionsToSelection)]
    pub fn apply_arrow_options_to_selection(
        &mut self,
        variant: &str,
        head_size: &str,
        head: bool,
        tail: bool,
        bold: bool,
    ) -> bool {
        self.inner.apply_arrow_options_to_selection(
            parse_arrow_variant(variant),
            parse_arrow_head_size(head_size),
            ArrowCurve::Arc270,
            if head {
                ArrowEndpointStyle::Full
            } else {
                ArrowEndpointStyle::None
            },
            if tail {
                ArrowEndpointStyle::Full
            } else {
                ArrowEndpointStyle::None
            },
            head,
            tail,
            bold,
            ArrowNoGo::None,
        )
    }

    #[wasm_bindgen(js_name = setArrowEndpointOptions)]
    pub fn set_arrow_endpoint_options(
        &mut self,
        variant: &str,
        head_size: &str,
        curve: &str,
        head_style: &str,
        tail_style: &str,
        no_go: &str,
        bold: bool,
    ) {
        let mut tool = self.inner.state().tool.clone();
        tool.arrow_variant = parse_arrow_variant(variant);
        tool.arrow_head_size = parse_arrow_head_size(head_size);
        tool.arrow_curve = parse_arrow_curve(curve);
        tool.arrow_head_style = parse_arrow_endpoint_style(head_style);
        tool.arrow_tail_style = parse_arrow_endpoint_style(tail_style);
        tool.arrow_head = tool.arrow_head_style != ArrowEndpointStyle::None;
        tool.arrow_tail = tool.arrow_tail_style != ArrowEndpointStyle::None;
        tool.arrow_no_go = parse_arrow_no_go(no_go);
        tool.arrow_bold = bold;
        self.inner.set_tool_state(tool);
    }

    #[wasm_bindgen(js_name = applyArrowEndpointOptionsToSelection)]
    pub fn apply_arrow_endpoint_options_to_selection(
        &mut self,
        variant: &str,
        head_size: &str,
        curve: &str,
        head_style: &str,
        tail_style: &str,
        no_go: &str,
        bold: bool,
    ) -> bool {
        let head_style = parse_arrow_endpoint_style(head_style);
        let tail_style = parse_arrow_endpoint_style(tail_style);
        self.inner.apply_arrow_options_to_selection(
            parse_arrow_variant(variant),
            parse_arrow_head_size(head_size),
            parse_arrow_curve(curve),
            head_style,
            tail_style,
            head_style != ArrowEndpointStyle::None,
            tail_style != ArrowEndpointStyle::None,
            bold,
            parse_arrow_no_go(no_go),
        )
    }

    #[wasm_bindgen(js_name = applyArrowEndpointPatchToSelection)]
    pub fn apply_arrow_endpoint_patch_to_selection(
        &mut self,
        head_style: &str,
        tail_style: &str,
    ) -> bool {
        self.inner.apply_arrow_endpoints_to_selection(
            (!head_style.is_empty()).then(|| parse_arrow_endpoint_style(head_style)),
            (!tail_style.is_empty()).then(|| parse_arrow_endpoint_style(tail_style)),
        )
    }

    #[wasm_bindgen(js_name = applyArrowStylePatchToSelection)]
    pub fn apply_arrow_style_patch_to_selection(&mut self, patch_json: &str) -> bool {
        let Ok(patch) = serde_json::from_str::<ArrowStylePatch>(patch_json) else {
            return false;
        };
        self.inner.apply_arrow_style_patch_to_selection(patch)
    }

    #[wasm_bindgen(js_name = pointerMove)]
    pub fn pointer_move(&mut self, x: f64, y: f64, alt_key: bool) {
        self.inner.pointer_move(PointerEvent::from_world_point(
            WorldPoint::new(WorldPt(x), WorldPt(y)),
            None,
            alt_key,
        ));
    }

    #[wasm_bindgen(js_name = pointerDown)]
    pub fn pointer_down(&mut self, x: f64, y: f64, alt_key: bool) {
        self.inner.pointer_down(PointerEvent::from_world_point(
            WorldPoint::new(WorldPt(x), WorldPt(y)),
            Some(0),
            alt_key,
        ));
    }

    #[wasm_bindgen(js_name = pointerUp)]
    pub fn pointer_up(&mut self, x: f64, y: f64, alt_key: bool) {
        self.inner.pointer_up(PointerEvent::from_world_point(
            WorldPoint::new(WorldPt(x), WorldPt(y)),
            Some(0),
            alt_key,
        ));
    }

    #[wasm_bindgen(js_name = selectAtPoint)]
    pub fn select_at_point(&mut self, x: f64, y: f64, additive: bool) {
        self.inner.select_at_point(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            additive,
        );
    }

    #[wasm_bindgen(js_name = selectComponentAtPoint)]
    pub fn select_component_at_point(&mut self, x: f64, y: f64, additive: bool) -> bool {
        self.inner.select_component_at_point(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            additive,
        )
    }

    #[wasm_bindgen(js_name = selectLinkedAtPoint)]
    pub fn select_linked_at_point(&mut self, x: f64, y: f64, additive: bool) -> bool {
        self.inner.select_linked_at_point(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            additive,
        )
    }

    #[wasm_bindgen(js_name = selectInRect)]
    pub fn select_in_rect(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, additive: bool) {
        self.inner.select_in_rect(
            Point::from_world(WorldPoint::new(WorldPt(x1), WorldPt(y1))),
            Point::from_world(WorldPoint::new(WorldPt(x2), WorldPt(y2))),
            additive,
        );
    }

    #[wasm_bindgen(js_name = selectInPolygon)]
    pub fn select_in_polygon(&mut self, points_json: &str, additive: bool) -> Result<(), JsValue> {
        let raw_points: Vec<[f64; 2]> = serde_json::from_str(points_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let points = raw_points
            .into_iter()
            .map(|point| Point::from_world(WorldPoint::new(WorldPt(point[0]), WorldPt(point[1]))))
            .collect();
        self.inner.select_in_polygon(points, additive);
        Ok(())
    }

    #[wasm_bindgen(js_name = selectAll)]
    pub fn select_all(&mut self) -> bool {
        self.inner.select_all()
    }

    #[wasm_bindgen(js_name = suggestChromatographyValue)]
    pub fn suggest_chromatography_value(
        &self,
        kind: &str,
        draft: &str,
        lane_index: usize,
    ) -> Option<f64> {
        let data = serde_json::from_str(draft).ok()?;
        Engine::suggest_chromatography_value(kind, &data, lane_index)
    }

    #[wasm_bindgen(js_name = beginTlcSpotDragJson)]
    pub fn begin_tlc_spot_drag_json(&mut self, x: f64, y: f64) -> Result<Option<String>, JsValue> {
        let hit = self
            .inner
            .begin_tlc_spot_drag(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))));
        hit.map(|value| {
            serde_json::to_string(&value).map_err(|error| JsValue::from_str(&error.to_string()))
        })
        .transpose()
    }

    #[wasm_bindgen(js_name = tlcSpotHitTestJson)]
    pub fn tlc_spot_hit_test_json(&self, x: f64, y: f64) -> Result<Option<String>, JsValue> {
        let hit = self
            .inner
            .tlc_spot_hit_test(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))));
        hit.map(|value| {
            serde_json::to_string(&value).map_err(|error| JsValue::from_str(&error.to_string()))
        })
        .transpose()
    }

    #[wasm_bindgen(js_name = tlcLaneGuideHitTestJson)]
    pub fn tlc_lane_guide_hit_test_json(&self, x: f64, y: f64) -> Result<Option<String>, JsValue> {
        let hit = self
            .inner
            .tlc_lane_guide_hit_test(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))));
        hit.map(|value| {
            serde_json::to_string(&value).map_err(|error| JsValue::from_str(&error.to_string()))
        })
        .transpose()
    }

    #[wasm_bindgen(js_name = updateTlcSpotDragJson)]
    pub fn update_tlc_spot_drag_json(&mut self, x: f64, y: f64) -> Result<Option<String>, JsValue> {
        let hit = self
            .inner
            .update_tlc_spot_drag(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))));
        hit.map(|value| {
            serde_json::to_string(&value).map_err(|error| JsValue::from_str(&error.to_string()))
        })
        .transpose()
    }

    #[wasm_bindgen(js_name = finishTlcSpotDragJson)]
    pub fn finish_tlc_spot_drag_json(&mut self, x: f64, y: f64) -> Result<Option<String>, JsValue> {
        let hit = self
            .inner
            .finish_tlc_spot_drag(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))));
        hit.map(|value| {
            serde_json::to_string(&value).map_err(|error| JsValue::from_str(&error.to_string()))
        })
        .transpose()
    }

    #[wasm_bindgen(js_name = clearSelection)]
    pub fn clear_selection(&mut self) -> bool {
        self.inner.clear_selection()
    }

    #[wasm_bindgen(js_name = contextHitTestJson)]
    pub fn context_hit_test_json(&self, x: f64, y: f64) -> String {
        self.inner
            .context_hit_test_json(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
    }

    #[wasm_bindgen(js_name = contextMenuJson)]
    pub fn context_menu_json(&self, hit_json: &str, has_paste: bool) -> String {
        self.inner.context_menu_json(hit_json, has_paste)
    }

    #[wasm_bindgen(js_name = logicalObjectsJson)]
    pub fn logical_objects_json(&self) -> Result<String, JsValue> {
        self.inner
            .logical_objects_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = logicalObjectsDialogJson)]
    pub fn logical_objects_dialog_json(&self) -> Result<String, JsValue> {
        self.inner
            .logical_objects_dialog_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = setLogicalObjectJson)]
    pub fn set_logical_object_json(
        &mut self,
        kind: &str,
        value_json: &str,
    ) -> Result<bool, JsValue> {
        self.inner
            .set_logical_object_json(kind, value_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = deleteLogicalObject)]
    pub fn delete_logical_object(&mut self, kind: &str, id: &str) -> Result<bool, JsValue> {
        self.inner
            .delete_logical_object(kind, id)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = reorderLogicalObject)]
    pub fn reorder_logical_object(
        &mut self,
        kind: &str,
        id: &str,
        index: usize,
    ) -> Result<bool, JsValue> {
        self.inner
            .reorder_logical_object(kind, id, index)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = nmrResultDocumentJson)]
    pub fn nmr_result_document_json(&self, response_json: &str) -> Result<String, JsValue> {
        self.inner
            .nmr_result_document_json(response_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = nmrPredictionRequestJson)]
    pub fn nmr_prediction_request_json(&self, nucleus: &str) -> Result<String, JsValue> {
        self.inner
            .nmr_prediction_request_json(nucleus)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = chemicalGraphV2Json)]
    pub fn chemical_graph_v2_json(&self) -> Result<String, JsValue> {
        self.inner
            .chemical_graph_v2_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = nomenclatureRequestJson)]
    pub fn nomenclature_request_json(&self) -> Result<String, JsValue> {
        self.inner
            .nomenclature_request_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = selectionContainsPoint)]
    pub fn selection_contains_point(&self, x: f64, y: f64) -> bool {
        self.inner
            .selection_contains_point(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
    }

    #[wasm_bindgen(js_name = hoverArrowAction)]
    pub fn hover_arrow_action(&self, x: f64, y: f64) -> String {
        self.inner
            .hover_arrow_action_at_point(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
            .to_string()
    }

    #[wasm_bindgen(js_name = beginHoverArrowEdit)]
    pub fn begin_hover_arrow_edit(&mut self, x: f64, y: f64) -> String {
        self.inner
            .begin_hover_arrow_edit(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
            .to_string()
    }

    #[wasm_bindgen(js_name = updateHoverArrowEdit)]
    pub fn update_hover_arrow_edit(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.update_hover_arrow_edit(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = finishHoverArrowEdit)]
    pub fn finish_hover_arrow_edit(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.finish_hover_arrow_edit(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = hoverShapeAction)]
    pub fn hover_shape_action(&self, x: f64, y: f64) -> String {
        self.inner
            .hover_shape_action_at_point(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
            .to_string()
    }

    #[wasm_bindgen(js_name = beginHoverShapeEdit)]
    pub fn begin_hover_shape_edit(&mut self, x: f64, y: f64) -> String {
        self.inner
            .begin_hover_shape_edit(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
            .to_string()
    }

    #[wasm_bindgen(js_name = updateHoverShapeEdit)]
    pub fn update_hover_shape_edit(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.update_hover_shape_edit(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = finishHoverShapeEdit)]
    pub fn finish_hover_shape_edit(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.finish_hover_shape_edit(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = activeArrowEditDegrees)]
    pub fn active_arrow_edit_degrees(&self) -> f64 {
        self.inner.active_arrow_edit_degrees()
    }

    #[wasm_bindgen(js_name = beginSelectionMove)]
    pub fn begin_selection_move(&mut self, x: f64, y: f64, additive: bool, alt_key: bool) -> bool {
        self.inner.begin_selection_move_at_point(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            additive,
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = updateSelectionMove)]
    pub fn update_selection_move(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.update_selection_move(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = finishSelectionMove)]
    pub fn finish_selection_move(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.finish_selection_move(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = beginSelectionRotate)]
    pub fn begin_selection_rotate(&mut self, x: f64, y: f64) -> bool {
        self.inner
            .begin_selection_rotate(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
    }

    #[wasm_bindgen(js_name = updateSelectionRotate)]
    pub fn update_selection_rotate(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.update_selection_rotate(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = finishSelectionRotate)]
    pub fn finish_selection_rotate(&mut self, x: f64, y: f64, alt_key: bool) -> bool {
        self.inner.finish_selection_rotate(
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
            alt_key,
        )
    }

    #[wasm_bindgen(js_name = beginSelectionResize)]
    pub fn begin_selection_resize(&mut self, handle: &str, x: f64, y: f64) -> bool {
        self.inner.begin_selection_resize(
            handle,
            Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))),
        )
    }

    #[wasm_bindgen(js_name = updateSelectionResize)]
    pub fn update_selection_resize(&mut self, x: f64, y: f64) -> bool {
        self.inner
            .update_selection_resize(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
    }

    #[wasm_bindgen(js_name = finishSelectionResize)]
    pub fn finish_selection_resize(&mut self, x: f64, y: f64) -> bool {
        self.inner
            .finish_selection_resize(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
    }

    #[wasm_bindgen(js_name = applySelectionArrangeCommand)]
    pub fn apply_selection_arrange_command(&mut self, command: &str) -> bool {
        self.inner.apply_selection_arrange_command(command)
    }

    #[wasm_bindgen(js_name = scaleSelection)]
    pub fn scale_selection(&mut self, percent: f64) -> bool {
        self.inner.scale_selection(percent)
    }

    #[wasm_bindgen(js_name = rotateSelectionDegrees)]
    pub fn rotate_selection_degrees(&mut self, degrees: f64) -> bool {
        self.inner.rotate_selection_degrees(degrees)
    }

    #[wasm_bindgen(js_name = selectionNumericDialogJson)]
    pub fn selection_numeric_dialog_json(&self, kind: &str) -> String {
        self.inner.selection_numeric_dialog_json(kind)
    }

    #[wasm_bindgen(js_name = atomPropertyDialogJson)]
    pub fn atom_property_dialog_json(&self, property: &str) -> String {
        self.inner.atom_property_dialog_json(property)
    }

    #[wasm_bindgen(js_name = annotationDialogJson)]
    pub fn annotation_dialog_json(&self, annotation: &str) -> String {
        self.inner.annotation_dialog_json(annotation)
    }

    #[wasm_bindgen(js_name = applySelectionNumericDialogJson)]
    pub fn apply_selection_numeric_dialog_json(
        &mut self,
        payload_json: &str,
    ) -> Result<bool, JsValue> {
        self.inner
            .apply_selection_numeric_dialog_json(payload_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = applySelectionOrderCommand)]
    pub fn apply_selection_order_command(&mut self, command: &str) -> bool {
        self.inner.apply_selection_order_command(command)
    }

    #[wasm_bindgen(js_name = groupSelection)]
    pub fn group_selection(&mut self) -> bool {
        self.inner.group_selection()
    }

    #[wasm_bindgen(js_name = ungroupSelection)]
    pub fn ungroup_selection(&mut self) -> bool {
        self.inner.ungroup_selection()
    }

    #[wasm_bindgen(js_name = linkSelection)]
    pub fn link_selection(&mut self) -> bool {
        self.inner.link_selection()
    }

    #[wasm_bindgen(js_name = unlinkSelection)]
    pub fn unlink_selection(&mut self) -> bool {
        self.inner.unlink_selection()
    }

    #[wasm_bindgen(js_name = setLinkPolicyForSelection)]
    pub fn set_link_policy_for_selection(&mut self, policy: &str) -> Result<bool, JsValue> {
        let policy = serde_json::from_value(serde_json::Value::String(policy.to_string()))
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(self.inner.set_link_policy_for_selection(policy))
    }

    #[wasm_bindgen(js_name = selectionCanLinkBracketText)]
    pub fn selection_can_link_bracket_text(&self) -> bool {
        self.inner.selection_can_link()
    }

    #[wasm_bindgen(js_name = selectionCanUnlinkBracketText)]
    pub fn selection_can_unlink_bracket_text(&self) -> bool {
        self.inner.selection_can_unlink()
    }

    #[wasm_bindgen(js_name = selectionHasRepeatUnitGroups)]
    pub fn selection_has_repeat_unit_groups(&self) -> bool {
        self.inner.selection_has_repeat_unit_groups()
    }

    #[wasm_bindgen(js_name = pasteSelectionAnalysisCaption)]
    pub fn paste_selection_analysis_caption(&mut self, digits: u8) -> bool {
        self.inner.paste_selection_analysis_caption(digits)
    }

    #[wasm_bindgen(js_name = chemicalPropertyDialogJson)]
    pub fn chemical_property_dialog_json(&self) -> String {
        self.inner.chemical_property_dialog_json()
    }

    #[wasm_bindgen(js_name = applyChemicalPropertyDialogJson)]
    pub fn apply_chemical_property_dialog_json(
        &mut self,
        payload_json: &str,
    ) -> Result<bool, JsValue> {
        self.inner
            .apply_chemical_property_dialog_json(payload_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = deleteSelectedChemicalProperty)]
    pub fn delete_selected_chemical_property(&mut self) -> bool {
        self.inner.delete_selected_chemical_property()
    }

    #[wasm_bindgen(js_name = chemicalPropertyRequestsJson)]
    pub fn chemical_property_requests_json(&self) -> Result<String, JsValue> {
        self.inner
            .chemical_property_requests_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = applyChemicalPropertyResultJson)]
    pub fn apply_chemical_property_result_json(
        &mut self,
        payload_json: &str,
    ) -> Result<bool, JsValue> {
        self.inner
            .apply_chemical_property_result_json(payload_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = takePendingDialogJson)]
    pub fn take_pending_dialog_json(&mut self) -> String {
        self.inner.take_pending_dialog_json()
    }

    #[wasm_bindgen(js_name = joinSelection)]
    pub fn join_selection(&mut self) -> bool {
        self.inner.join_selection()
    }

    #[wasm_bindgen(js_name = applyColorToSelection)]
    pub fn apply_color_to_selection(&mut self, color: &str) -> bool {
        self.inner.apply_color_to_selection(color)
    }

    #[wasm_bindgen(js_name = applyShapeStyleToSelection)]
    pub fn apply_shape_style_to_selection(&mut self, style: &str) -> bool {
        self.inner.apply_shape_style_to_selection(style)
    }

    #[wasm_bindgen(js_name = applyOrbitalTemplateToSelection)]
    pub fn apply_orbital_template_to_selection(&mut self, template: &str) -> bool {
        self.inner.apply_orbital_template_to_selection(template)
    }

    #[wasm_bindgen(js_name = applyOrbitalStyleToSelection)]
    pub fn apply_orbital_style_to_selection(&mut self, style: &str) -> bool {
        self.inner.apply_orbital_style_to_selection(style)
    }

    #[wasm_bindgen(js_name = applyOrbitalPhaseToSelection)]
    pub fn apply_orbital_phase_to_selection(&mut self, phase: &str) -> bool {
        self.inner.apply_orbital_phase_to_selection(phase)
    }

    #[wasm_bindgen(js_name = applyBracketKindToSelection)]
    pub fn apply_bracket_kind_to_selection(&mut self, kind: &str) -> bool {
        self.inner.apply_bracket_kind_to_selection(kind)
    }

    #[wasm_bindgen(js_name = applyLineStyleToSelection)]
    pub fn apply_line_style_to_selection(&mut self, style: &str) -> bool {
        self.inner.apply_line_style_to_selection(style)
    }

    #[wasm_bindgen(js_name = applyBondStyleToSelection)]
    pub fn apply_bond_style_to_selection(&mut self, style: &str) -> bool {
        self.inner.apply_bond_style_to_selection(style)
    }

    #[wasm_bindgen(js_name = applyHoveredBondStyle)]
    pub fn apply_hovered_bond_style(&mut self, style: &str) -> bool {
        self.inner.apply_hovered_bond_style(style)
    }

    #[wasm_bindgen(js_name = applyTextStyleToSelection)]
    pub fn apply_text_style_to_selection(&mut self, command: &str, value: &str) -> bool {
        self.inner.apply_text_style_to_selection(command, value)
    }

    #[wasm_bindgen(js_name = setChemicalCheckForSelection)]
    pub fn set_chemical_check_for_selection(&mut self, enabled: bool) -> bool {
        self.inner.set_chemical_check_for_selection(enabled)
    }

    #[wasm_bindgen(js_name = expandLabelsInSelection)]
    pub fn expand_labels_in_selection(&mut self) -> bool {
        self.inner.expand_labels_in_selection()
    }

    #[wasm_bindgen(js_name = centerSelectionOnPage)]
    pub fn center_selection_on_page(&mut self) -> bool {
        self.inner.center_selection_on_page()
    }

    #[wasm_bindgen(js_name = executeCommandJson)]
    pub fn execute_command_json(&mut self, command_json: &str) -> Result<String, JsValue> {
        self.inner
            .execute_command_json(command_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = clearInteraction)]
    pub fn clear_interaction(&mut self) {
        self.inner.clear_interaction();
    }

    #[wasm_bindgen(js_name = loadDocumentJson)]
    pub fn load_document_json(&mut self, json: &str) -> Result<(), JsValue> {
        // Large CCJS trees contain many small allocations. Give the WASM
        // allocator a reusable span up front to avoid repeated memory.grow
        // and JS garbage collection while the previous drawing is still live.
        // Drop it before parsing and keep the normal path on reserve failure.
        if json.len() >= 1024 * 1024 {
            let bytes = json.len().saturating_mul(4).min(128 * 1024 * 1024);
            let mut reusable = Vec::<u8>::new();
            if reusable.try_reserve_exact(bytes).is_ok() {
                std::hint::black_box(reusable);
            }
        }
        self.inner
            .load_document_json(json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = hydrateDocumentJson)]
    pub fn hydrate_document_json(&mut self, json: &str) -> Result<usize, JsValue> {
        self.inner
            .hydrate_document_json(json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = loadDocumentCdxml)]
    pub fn load_document_cdxml(&mut self, cdxml: &str) -> Result<(), JsValue> {
        self.inner
            .load_cdxml_document(cdxml)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = loadDocumentCdx)]
    pub fn load_document_cdx(&mut self, cdx: &[u8]) -> Result<(), JsValue> {
        self.inner
            .load_cdx_document(cdx)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = loadDocumentSdf)]
    pub fn load_document_sdf(&mut self, sdf: &str) -> Result<(), JsValue> {
        self.inner
            .load_sdf_document(sdf)
            .map_err(|error| JsValue::from_str(&error))
    }

    pub fn undo(&mut self) -> bool {
        self.inner.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.inner.redo()
    }

    #[wasm_bindgen(js_name = deleteSelection)]
    pub fn delete_selection(&mut self) -> bool {
        self.inner.delete_selection()
    }

    #[wasm_bindgen(js_name = copySelection)]
    pub fn copy_selection(&mut self) -> bool {
        self.inner.copy_selection()
    }

    #[wasm_bindgen(js_name = hasClipboard)]
    pub fn has_clipboard(&self) -> bool {
        self.inner.has_clipboard()
    }

    #[wasm_bindgen(js_name = clipboardSelectionJson)]
    pub fn clipboard_selection_json(&self) -> Result<Option<String>, JsValue> {
        self.inner
            .clipboard_selection_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = clipboardDocumentJson)]
    pub fn clipboard_document_json(&self) -> Result<Option<String>, JsValue> {
        self.inner
            .clipboard_document_json()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = clipboardCdxml)]
    pub fn clipboard_cdxml(&self) -> Option<String> {
        self.inner.clipboard_cdxml()
    }

    #[wasm_bindgen(js_name = cutSelection)]
    pub fn cut_selection(&mut self) -> bool {
        self.inner.cut_selection()
    }

    #[wasm_bindgen(js_name = pasteClipboard)]
    pub fn paste_clipboard(&mut self) -> bool {
        self.inner.paste_clipboard()
    }

    #[wasm_bindgen(js_name = pasteClipboardJson)]
    pub fn paste_clipboard_json(&mut self, json: &str) -> Result<bool, JsValue> {
        self.inner
            .paste_clipboard_json(json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = pasteDocumentJson)]
    pub fn paste_document_json(&mut self, json: &str) -> Result<bool, JsValue> {
        self.inner
            .paste_document_json(json)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = insertDocumentTemplateJsonAt)]
    pub fn insert_document_template_json_at(
        &mut self,
        template_id: &str,
        json: &str,
        x: f64,
        y: f64,
    ) -> Result<bool, JsValue> {
        self.inner
            .insert_document_template_json_at(template_id, json, x, y)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = pasteCdxml)]
    pub fn paste_cdxml(&mut self, cdxml: &str) -> Result<bool, JsValue> {
        self.inner
            .paste_cdxml(cdxml)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = pasteSdf)]
    pub fn paste_sdf(&mut self, sdf: &str) -> Result<bool, JsValue> {
        self.inner
            .paste_sdf(sdf)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = pasteCdx)]
    pub fn paste_cdx(&mut self, cdx: &[u8]) -> Result<bool, JsValue> {
        self.inner
            .paste_cdx(cdx)
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = replaceHoveredEndpointLabel)]
    pub fn replace_hovered_endpoint_label(&mut self, label: &str) -> bool {
        self.inner.replace_hovered_endpoint_label(label)
    }

    #[wasm_bindgen(js_name = beginTextEdit)]
    pub fn begin_text_edit(&mut self, x: f64, y: f64) -> Result<String, JsValue> {
        let session = self
            .inner
            .begin_text_edit(Point::from_world(WorldPoint::new(WorldPt(x), WorldPt(y))))
            .ok_or_else(|| JsValue::from_str("No text edit target"))?;
        serde_json::to_string(&session).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = applyTextEdit)]
    pub fn apply_text_edit(&mut self, session_json: &str) -> Result<bool, JsValue> {
        let session: crate::TextEditSession = serde_json::from_str(session_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(self.inner.apply_text_edit(session))
    }

    #[wasm_bindgen(js_name = applyBracketLabelText)]
    pub fn apply_bracket_label_text(
        &mut self,
        bracket_id: &str,
        session_json: &str,
    ) -> Result<bool, JsValue> {
        let session: crate::TextEditSession = serde_json::from_str(session_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(self.inner.apply_bracket_label_text(bracket_id, session))
    }

    #[wasm_bindgen(js_name = pendingGraphicObjectId)]
    pub fn pending_graphic_object_id(&self) -> String {
        self.inner
            .pending_graphic_object_id()
            .unwrap_or_default()
            .to_string()
    }

    #[wasm_bindgen(js_name = previewTextRuns)]
    pub fn preview_text_runs(&self, session_json: &str) -> Result<String, JsValue> {
        let session: crate::TextEditSession = serde_json::from_str(session_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let (source_runs, display_runs) = self.inner.preview_text_runs(&session);
        serde_json::to_string(&serde_json::json!({
            "sourceRuns": source_runs,
            "displayRuns": display_runs,
        }))
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = previewTextEditLayout)]
    pub fn preview_text_edit_layout(&self, request_json: &str) -> Result<String, JsValue> {
        let request: crate::TextEditLayoutRequest = serde_json::from_str(request_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        serde_json::to_string(&self.inner.preview_text_edit_layout(&request))
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        self.inner.can_undo()
    }

    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        self.inner.can_redo()
    }

    #[wasm_bindgen(js_name = revision)]
    pub fn revision(&self) -> u64 {
        self.inner.revision()
    }

    #[wasm_bindgen(js_name = lastCommandResultJson)]
    pub fn last_command_result_json(&self) -> Result<String, JsValue> {
        self.inner
            .last_command_result_json()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = historyJson)]
    pub fn history_json(&self) -> Result<String, JsValue> {
        self.inner
            .history_json()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = stateJson)]
    pub fn state_json(&self) -> Result<String, JsValue> {
        self.inner
            .state_json()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = documentJson)]
    pub fn document_json(&self) -> Result<String, JsValue> {
        self.inner
            .document_json()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = documentPatchJson)]
    pub fn document_patch_json(&self) -> Result<String, JsValue> {
        self.inner
            .document_patch_json()
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = spatialQueryJson)]
    pub fn spatial_query_json(&self, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> String {
        self.inner
            .spatial_query_json([min_x, min_y, max_x, max_y])
            .unwrap_or_else(|_| "{\"entityIds\":[]}".to_string())
    }

    #[wasm_bindgen(js_name = documentCdxml)]
    pub fn document_cdxml(&self) -> String {
        self.inner.document_cdxml()
    }

    #[wasm_bindgen(js_name = documentCdx)]
    pub fn document_cdx(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .document_cdx()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = documentSdf)]
    pub fn document_sdf(&self) -> Result<String, JsValue> {
        self.inner
            .document_sdf()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = documentMol)]
    pub fn document_mol(&self) -> Result<String, JsValue> {
        self.inner
            .document_mol()
            .map_err(|error| JsValue::from_str(&error))
    }

    #[wasm_bindgen(js_name = documentSvg)]
    pub fn document_svg(&self) -> String {
        self.inner.document_svg()
    }

    #[wasm_bindgen(js_name = documentColorsJson)]
    pub fn document_colors_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.inner.document_colors())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = renderListJson)]
    pub fn render_list_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.inner.render_list())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = renderListWithDocumentBoundsJson)]
    pub fn render_list_with_document_bounds_json(&self) -> Result<String, JsValue> {
        let primitives = self.inner.render_list();
        let document_bounds =
            Engine::render_bounds_for_primitives(&primitives, RenderBoundsScope::Document)
                .map(RenderBoundsJson::from);
        serde_json::to_string(&RenderListWithBounds {
            primitives,
            document_bounds,
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = interactionRenderListJson)]
    pub fn interaction_render_list_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.inner.interaction_render_list())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = renderTargetsJson)]
    pub fn render_targets_json(&self, request_json: &str) -> Result<String, JsValue> {
        let request: RenderTargetsRequest = serde_json::from_str(request_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        serde_json::to_string(&self.inner.render_targets(
            &request.nodes,
            &request.bonds,
            &request.objects,
        ))
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = previewRenderTargetsJson)]
    pub fn preview_render_targets_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.inner.preview_render_targets())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(js_name = renderBoundsJson)]
    pub fn render_bounds_json(&self, scope: &str) -> String {
        let scope = match scope {
            "document" => RenderBoundsScope::Document,
            "selection" => RenderBoundsScope::Selection,
            _ => RenderBoundsScope::All,
        };
        serde_json::to_string(&self.inner.render_bounds(scope).map(RenderBoundsJson::from))
            .unwrap_or_else(|_| "null".to_owned())
    }

    #[wasm_bindgen(js_name = selectionBoundsJson)]
    pub fn selection_bounds_json(&self) -> String {
        match self.inner.selection_bounds() {
            Some([min_x, min_y, max_x, max_y]) => serde_json::json!({
                "minX": min_x,
                "minY": min_y,
                "maxX": max_x,
                "maxY": max_y,
            })
            .to_string(),
            None => "null".to_string(),
        }
    }
}

impl Default for WasmEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_tool(value: &str) -> Tool {
    match value {
        "bond" => Tool::Bond,
        "arrow" => Tool::Arrow,
        "bracket" => Tool::Bracket,
        "symbol" => Tool::Symbol,
        "element" => Tool::Element,
        "delete" => Tool::Delete,
        "text" => Tool::Text,
        "shape" => Tool::Shape,
        "table" => Tool::Table,
        "tlc-plate" | "tlcPlate" => Tool::TlcPlate,
        "biodraw" | "bio-draw" => Tool::BioDraw,
        "orbital" => Tool::Orbital,
        "templates" | "chain" => Tool::Templates,
        _ => Tool::Select,
    }
}

fn parse_orbital_template(value: &str) -> OrbitalTemplate {
    match value {
        "p" => OrbitalTemplate::P,
        "dxy" => OrbitalTemplate::Dxy,
        "oval" => OrbitalTemplate::Oval,
        "hybrid" => OrbitalTemplate::Hybrid,
        "dz2" => OrbitalTemplate::Dz2,
        "lobe" => OrbitalTemplate::Lobe,
        _ => OrbitalTemplate::S,
    }
}

fn parse_orbital_style(value: &str) -> OrbitalStyle {
    match value {
        "filled" => OrbitalStyle::Filled,
        "shaded" => OrbitalStyle::Shaded,
        _ => OrbitalStyle::Hollow,
    }
}

fn parse_orbital_phase(value: &str) -> OrbitalPhase {
    match value {
        "minus" => OrbitalPhase::Minus,
        _ => OrbitalPhase::Plus,
    }
}

fn parse_bracket_kind(value: &str) -> BracketKind {
    crate::parse_bracket_tool_value(value)
}

fn parse_arrow_variant(value: &str) -> ArrowVariant {
    match value {
        "curved" => ArrowVariant::Curved,
        "curved-mirror" => ArrowVariant::CurvedMirror,
        "hollow" => ArrowVariant::Hollow,
        "open" => ArrowVariant::Open,
        "equilibrium" => ArrowVariant::Equilibrium,
        "unequal-equilibrium" => ArrowVariant::UnequalEquilibrium,
        _ => ArrowVariant::Solid,
    }
}

fn parse_shape_kind(value: &str) -> ShapeKind {
    match value {
        "ellipse" => ShapeKind::Ellipse,
        "round-rect" | "roundRect" => ShapeKind::RoundRect,
        "rect" => ShapeKind::Rect,
        "tlc-plate" | "tlcPlate" => ShapeKind::TlcPlate,
        "gel-plate" | "gelPlate" => ShapeKind::GelPlate,
        "plasmid-map" | "plasmidMap" => ShapeKind::PlasmidMap,
        _ => ShapeKind::Circle,
    }
}

fn parse_bio_shape_fill_type(value: &str) -> Result<BioShapeFillType, String> {
    match value {
        "unspecified" => Ok(BioShapeFillType::Unspecified),
        "none" => Ok(BioShapeFillType::None),
        "solid" | "filled" => Ok(BioShapeFillType::Solid),
        "shaded" => Ok(BioShapeFillType::Shaded),
        _ => Err(format!("Unsupported BioShape fill type '{value}'")),
    }
}

fn parse_bio_shape_line_type(value: &str) -> Result<BioShapeLineType, String> {
    match value {
        "solid" => Ok(BioShapeLineType::Solid),
        "dashed" => Ok(BioShapeLineType::Dashed),
        "bold" => Ok(BioShapeLineType::Bold),
        "wavy" => Ok(BioShapeLineType::Wavy),
        _ => Err(format!("Unsupported BioShape line type '{value}'")),
    }
}

fn parse_shape_style(value: &str) -> ShapeStyle {
    match value {
        "dashed" => ShapeStyle::Dashed,
        "shaded" => ShapeStyle::Shaded,
        "filled" => ShapeStyle::Filled,
        "shadowed" | "shadow" => ShapeStyle::Shadowed,
        _ => ShapeStyle::Solid,
    }
}

fn parse_arrow_curve(value: &str) -> ArrowCurve {
    match value {
        "180" | "arc-180" | "arc180" => ArrowCurve::Arc180,
        "120" | "arc-120" | "arc120" => ArrowCurve::Arc120,
        "90" | "arc-90" | "arc90" => ArrowCurve::Arc90,
        _ => ArrowCurve::Arc270,
    }
}

fn parse_arrow_head_size(value: &str) -> ArrowHeadSize {
    match value {
        "large" => ArrowHeadSize::Large,
        "medium" => ArrowHeadSize::Medium,
        "small" => ArrowHeadSize::Small,
        _ => ArrowHeadSize::Small,
    }
}

fn parse_arrow_endpoint_style(value: &str) -> ArrowEndpointStyle {
    match value {
        "full" => ArrowEndpointStyle::Full,
        "left" | "top" | "half-left" => ArrowEndpointStyle::Left,
        "right" | "bottom" | "half-right" => ArrowEndpointStyle::Right,
        _ => ArrowEndpointStyle::None,
    }
}

fn parse_arrow_no_go(value: &str) -> ArrowNoGo {
    match value {
        "cross" => ArrowNoGo::Cross,
        "hash" => ArrowNoGo::Hash,
        _ => ArrowNoGo::None,
    }
}

fn parse_bond_variant(value: &str) -> BondVariant {
    crate::parse_bond_tool_value(value)
}

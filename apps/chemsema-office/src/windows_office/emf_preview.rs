use std::f64::consts::PI;
// Windows metafile preview generation for OLE and Office hosts.
//
// This module owns the EMF/WMF/OlePres containers and delegates actual GDI
// drawing to `renderer`, so future ChemDraw-matching work can evolve there
// without touching the COM and storage plumbing in `windows_office.rs`.

use std::ffi::c_void;
use std::mem::zeroed;
use std::ptr::{null, null_mut};

use chemsema_engine::{
    parse_document_json, render_document, render_primitives_bounds, Point as CorePoint,
    RenderPrimitive, RenderRole,
};
use serde_json::json;
use windows_sys::Win32::Foundation::{GlobalFree, COLORREF, HGLOBAL, POINT, RECT, SIZE};
use windows_sys::Win32::Globalization::WideCharToMultiByte;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPath, CloseEnhMetaFile, CloseFigure, CreateEnhMetaFileW, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteEnhMetaFile, DeleteMetaFile, DeleteObject, Ellipse, EndPath,
    ExtCreatePen, ExtTextOutW, FillPath, GetDeviceCaps, GetEnhMetaFileBits, GetMetaFileBitsEx,
    GetStockObject, GetTextExtentExPointW, GetTextExtentPoint32W, LineTo, MoveToEx, PolyBezier,
    PolyBezierTo, Polygon, Polyline, Rectangle, RestoreDC, SaveDC, SelectClipPath, SelectObject,
    SetBkMode, SetGraphicsMode, SetMapMode, SetMiterLimit, SetPolyFillMode, SetTextAlign,
    SetTextColor, SetViewportExtEx, SetWindowExtEx, SetWorldTransform, StretchDIBits, StrokePath,
    TextOutA, TextOutW, ALTERNATE, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BS_SOLID, DIB_RGB_COLORS, GM_ADVANCED, HDC, HGDIOBJ, LOGBRUSH, MM_ANISOTROPIC, NULL_BRUSH,
    NULL_PEN, PS_ENDCAP_FLAT, PS_ENDCAP_ROUND, PS_ENDCAP_SQUARE, PS_GEOMETRIC, PS_JOIN_BEVEL,
    PS_JOIN_MITER, PS_JOIN_ROUND, PS_SOLID, PS_USERSTYLE, RGN_AND, SRCCOPY, TA_BASELINE, TA_LEFT,
    TRANSPARENT, XFORM,
};
use windows_sys::Win32::System::Com::DVASPECT_CONTENT;
use windows_sys::Win32::System::DataExchange::METAFILEPICT;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_ENHMETAFILE, CF_METAFILEPICT};

use super::{
    wide_null, OleObjectPayload, DOCUMENT_DISPLAY_NAME, DV_E_FORMATETC,
    EMF_LOGICAL_UNITS_PER_CSS_PX, E_FAIL, E_OUTOFMEMORY, GMEM_MOVEABLE_FLAG,
    MIN_OBJECT_EXTENT_HIMETRIC,
};

mod renderer;

use renderer::{
    draw_payload_compatible_vector_preview_with_source_bounds,
    draw_payload_emf_vector_preview_with_source_bounds, office_preview_primitive_visible,
};

unsafe extern "system" {
    fn GetWinMetaFileBits(
        hemf: *mut c_void,
        cb_data16: u32,
        data16: *mut u8,
        map_mode: i32,
        ref_dc: HDC,
    ) -> u32;
    fn SetMetaFileBitsEx(cb_buffer: u32, data: *const u8) -> *mut c_void;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: *mut c_void) -> HDC;
    fn ReleaseDC(hwnd: *mut c_void, hdc: HDC) -> i32;
}

const DEFAULT_DEVICE_HIMETRIC_PER_PIXEL: f64 = 2540.0 / 240.0;
const HIMETRIC_PER_PT: f64 = 2540.0 / 72.0;
const USE_GDIPLUS_DUAL_PREVIEW: bool = true;
const PREVIEW_MARGIN_PT: f64 = 2.5;
const PREVIEW_SOURCE_RIGHT_PADDING_PT: f64 = 0.0;
const ENV_PREVIEW_MARGIN_PT: &str = "CHEMSEMA_PREVIEW_MARGIN_PT";
const ENV_PREVIEW_SOURCE_RIGHT_PADDING_PT: &str = "CHEMSEMA_PREVIEW_SOURCE_RIGHT_PADDING_PT";
const ENV_PREVIEW_SOURCE_BOUNDS_SIDES: &str = "CHEMSEMA_PREVIEW_SOURCE_BOUNDS_SIDES";
const ENV_PREVIEW_SOURCE_BOUNDS_MODE: &str = "CHEMSEMA_PREVIEW_SOURCE_BOUNDS_MODE";
const ENV_PREVIEW_FRAME_BOUNDS_MODE: &str = "CHEMSEMA_PREVIEW_FRAME_BOUNDS_MODE";
const ENV_PREVIEW_FRAME_OFFSETS_PT: &str = "CHEMSEMA_PREVIEW_FRAME_OFFSETS_PT";
const DEFAULT_PREVIEW_FRAME_OFFSETS_PT: PreviewFrameOffsetsPt = PreviewFrameOffsetsPt {
    left: 0.0,
    top: 0.0,
    right: 0.0,
    bottom: 0.0,
};
const OFFICE_TEXT_DESCENT_TRIM_EM: f64 = 0.4;
const GDI_HORZSIZE: i32 = 4;
const GDI_VERTSIZE: i32 = 6;
const GDI_HORZRES: i32 = 8;
const GDI_VERTRES: i32 = 10;
const GDI_LOGPIXELSX: i32 = 88;
const GDI_LOGPIXELSY: i32 = 90;
const GDI_DESKTOPVERTRES: i32 = 117;
const GDI_DESKTOPHORZRES: i32 = 118;

#[derive(Clone, Copy, Debug)]
enum PreviewSourceBoundsMode {
    Current,
    Visible,
    VisiblePad,
    Svg,
    SvgPadRight,
    Union,
    UnionPadRight,
}

#[derive(Clone, Copy, Debug)]
enum PreviewFrameBoundsMode {
    Source,
    Visible,
    MixedSourceBottom,
    MixedVisibleBottom,
}

#[derive(Clone, Copy, Debug)]
struct PreviewSourceBoundsSides {
    left_from_svg: bool,
    top_from_svg: bool,
    right_from_svg: bool,
    bottom_from_svg: bool,
}

#[derive(Clone, Copy, Debug)]
struct PreviewFrameOffsetsPt {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

#[derive(Clone, Copy, Debug)]
struct BottomVisiblePrimitiveStats {
    text_bottom: Option<f64>,
    non_text_bottom: Option<f64>,
    bottom_text_font_size: f64,
    bottom_is_text: bool,
}

pub(super) unsafe fn draw_payload_preview(
    dc: HDC,
    bounds: &RECT,
    payload: &OleObjectPayload,
) -> bool {
    renderer::draw_payload_preview(dc, bounds, payload)
}

pub(super) unsafe fn draw_placeholder_preview(dc: HDC, bounds: &RECT) {
    renderer::draw_placeholder_preview(dc, bounds)
}

pub(super) fn extent_himetric_for_payload(payload: &OleObjectPayload) -> Option<SIZE> {
    let bounds =
        preview_frame_source_bounds(payload).or_else(|| visible_payload_bounds(payload))?;
    let frame = office_preview_frame_bounds(bounds);
    let width = (frame.right - frame.left).max(1);
    let height = (frame.bottom - frame.top).max(1);
    if width <= 0 || height <= 0 {
        return None;
    }

    let cx = width.max(MIN_OBJECT_EXTENT_HIMETRIC);
    let cy = height.max(MIN_OBJECT_EXTENT_HIMETRIC);
    Some(SIZE { cx, cy })
}

fn visible_payload_bounds(payload: &OleObjectPayload) -> Option<[f64; 4]> {
    if let Some(primitives) = payload_render_primitives(payload) {
        let primitive_bounds = render_primitives_bounds(
            primitives
                .iter()
                .filter(|primitive| office_preview_primitive_visible(primitive)),
        );
        if let Some(bounds) = primitive_bounds {
            return Some(bounds);
        }
        if let Ok(document) = parse_document_json(&payload.chemsema_document_json) {
            if let Some(bounds) = clipboard_selection_bounds(&document.document.meta) {
                return Some(bounds);
            }
        }
    } else if let Ok(document) = parse_document_json(&payload.chemsema_document_json) {
        let clipboard_bounds = clipboard_selection_bounds(&document.document.meta);
        let primitives = render_document(&document);
        let primitive_bounds = render_primitives_bounds(
            primitives
                .iter()
                .filter(|primitive| office_preview_primitive_visible(primitive)),
        );
        if let Some(bounds) = primitive_bounds {
            return Some(bounds);
        }
        if let Some(bounds) = clipboard_bounds {
            return Some(bounds);
        }
    }
    svg_viewbox_bounds(&payload.svg)
}

fn document_clipboard_bounds(payload: &OleObjectPayload) -> Option<[f64; 4]> {
    let document = parse_document_json(&payload.chemsema_document_json).ok()?;
    clipboard_selection_bounds(&document.document.meta)
}

pub(super) fn preview_source_bounds(payload: &OleObjectPayload) -> Option<[f64; 4]> {
    let right_padding = std::env::var(ENV_PREVIEW_SOURCE_RIGHT_PADDING_PT)
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .unwrap_or(PREVIEW_SOURCE_RIGHT_PADDING_PT);
    let margin_pt = preview_margin_pt();
    let visible = visible_payload_bounds(payload).or_else(|| {
        (!payload.svg_was_supplied)
            .then(|| document_clipboard_bounds(payload))
            .flatten()
    });
    let svg = payload
        .svg_was_supplied
        .then(|| svg_viewbox_bounds(&payload.svg))
        .flatten();
    if let Some(sides) = preview_source_bounds_sides_override() {
        return match (visible, svg) {
            (Some(visible), Some(svg)) => Some([
                if sides.left_from_svg {
                    svg[0]
                } else {
                    visible[0]
                },
                if sides.top_from_svg {
                    svg[1]
                } else {
                    visible[1]
                },
                if sides.right_from_svg {
                    svg[2] + right_padding
                } else {
                    visible[2] + right_padding
                },
                if sides.bottom_from_svg {
                    svg[3]
                } else {
                    visible[3]
                },
            ]),
            (Some(visible), None) => Some([
                visible[0],
                visible[1],
                visible[2] + right_padding,
                visible[3],
            ]),
            (None, Some(svg)) => Some([svg[0], svg[1], svg[2] + right_padding, svg[3]]),
            (None, None) => None,
        };
    }
    match preview_source_bounds_mode() {
        PreviewSourceBoundsMode::Current => match (visible, svg) {
            (Some(visible), Some(svg)) => Some([
                visible[0],
                visible[1],
                visible[2].max(svg[2]) + right_padding,
                visible[3],
            ]),
            (Some(visible), None) => Some([
                visible[0],
                visible[1],
                visible[2] + right_padding,
                visible[3],
            ]),
            (None, Some(svg)) => Some([svg[0], svg[1], svg[2] + right_padding, svg[3]]),
            (None, None) => None,
        },
        PreviewSourceBoundsMode::Visible => visible,
        PreviewSourceBoundsMode::VisiblePad => {
            visible.map(|bounds| pad_bounds_by_margin_pt(bounds, margin_pt))
        }
        PreviewSourceBoundsMode::Svg => svg,
        PreviewSourceBoundsMode::SvgPadRight => {
            svg.map(|svg| [svg[0], svg[1], svg[2] + right_padding, svg[3]])
        }
        PreviewSourceBoundsMode::Union => match (visible, svg) {
            (Some(visible), Some(svg)) => Some(union_bounds(visible, svg)),
            (Some(visible), None) => Some(visible),
            (None, Some(svg)) => Some(svg),
            (None, None) => None,
        },
        PreviewSourceBoundsMode::UnionPadRight => match (visible, svg) {
            (Some(visible), Some(svg)) => {
                let union = union_bounds(visible, svg);
                Some([union[0], union[1], union[2] + right_padding, union[3]])
            }
            (Some(visible), None) => Some([
                visible[0],
                visible[1],
                visible[2] + right_padding,
                visible[3],
            ]),
            (None, Some(svg)) => Some([svg[0], svg[1], svg[2] + right_padding, svg[3]]),
            (None, None) => None,
        },
    }
}

fn preview_frame_source_bounds(payload: &OleObjectPayload) -> Option<[f64; 4]> {
    let visible = visible_payload_bounds(payload);
    let source = preview_source_bounds(payload);
    let bounds = match preview_frame_bounds_mode() {
        PreviewFrameBoundsMode::Source => source.or(visible),
        PreviewFrameBoundsMode::Visible => visible.or(source),
        PreviewFrameBoundsMode::MixedSourceBottom => match (visible, source) {
            (Some(visible), Some(source)) => Some([visible[0], visible[1], source[2], source[3]]),
            (Some(visible), None) => Some(visible),
            (None, Some(source)) => Some(source),
            (None, None) => None,
        },
        PreviewFrameBoundsMode::MixedVisibleBottom => match (visible, source) {
            (Some(visible), Some(source)) => Some([visible[0], visible[1], source[2], visible[3]]),
            (Some(visible), None) => Some(visible),
            (None, Some(source)) => Some(source),
            (None, None) => None,
        },
    };
    bounds.map(|bounds| apply_preview_frame_offsets(bounds, preview_frame_offsets_pt(payload)))
}

pub(super) fn preview_bounds_debug_report(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> serde_json::Value {
    let visible_bounds = visible_payload_bounds(payload);
    let svg_bounds = payload
        .svg_was_supplied
        .then(|| svg_viewbox_bounds(&payload.svg))
        .flatten();
    let source_bounds = preview_source_bounds(payload);
    let frame_source_bounds = preview_frame_source_bounds(payload);
    let source_bounds_mode = preview_source_bounds_mode();
    let frame_bounds_mode = preview_frame_bounds_mode();
    let source_bounds_sides_override = std::env::var(ENV_PREVIEW_SOURCE_BOUNDS_SIDES).ok();
    let right_padding = std::env::var(ENV_PREVIEW_SOURCE_RIGHT_PADDING_PT)
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .unwrap_or(PREVIEW_SOURCE_RIGHT_PADDING_PT);
    let margin_pt = preview_margin_pt();
    let source_padding_pt = source_padding_pt_for_report(margin_pt);
    let (frame_bounds, draw_bounds, use_logical_preview_coords) =
        if let Some(visible) = visible_bounds {
            let draw_source_bounds = source_bounds.unwrap_or(visible);
            let display_scale = display_extent_scale_for_payload(payload, extent);
            (
                preview_frame_bounds_for_extent(extent),
                scale_rect_size(
                    office_preview_logical_size_bounds(draw_source_bounds),
                    display_scale,
                ),
                true,
            )
        } else {
            let bounds = preview_frame_bounds_for_extent(extent);
            (bounds, bounds, false)
        };
    json!({
        "sourceBoundsMode": format!("{source_bounds_mode:?}"),
        "frameBoundsMode": format!("{frame_bounds_mode:?}"),
        "sourceBoundsSidesOverride": source_bounds_sides_override,
        "sourceMarginPt": margin_pt,
        "sourcePaddingPt": source_padding_pt,
        "bottomPrimitiveStats": bottom_visible_primitive_stats(payload).map(|stats| json!({
            "textBottom": stats.text_bottom,
            "nonTextBottom": stats.non_text_bottom,
            "bottomTextFontSize": stats.bottom_text_font_size,
            "bottomIsText": stats.bottom_is_text,
        })),
        "frameOffsetsPt": preview_frame_offsets_pt(payload).map(|offsets| json!({
            "left": offsets.left,
            "top": offsets.top,
            "right": offsets.right,
            "bottom": offsets.bottom,
        })),
        "extentHimetric": {
            "width": extent.cx,
            "height": extent.cy,
        },
        "rightPaddingPt": right_padding,
        "visibleBoundsPt": visible_bounds,
        "svgViewBoxBoundsPt": svg_bounds,
        "sourceBoundsPt": source_bounds,
        "frameSourceBoundsPt": frame_source_bounds,
        "useLogicalPreviewCoords": use_logical_preview_coords,
        "frameBoundsHimetric": rect_debug_json(frame_bounds),
        "drawBoundsLogical": rect_debug_json(draw_bounds),
    })
}

fn payload_render_primitives(payload: &OleObjectPayload) -> Option<Vec<RenderPrimitive>> {
    if document_clipboard_bounds(payload).is_some() {
        return None;
    }
    payload
        .render_list_json
        .as_deref()
        .and_then(|json| serde_json::from_str::<Vec<RenderPrimitive>>(json).ok())
        .filter(|primitives| !primitives.is_empty())
}

fn clipboard_selection_bounds(meta: &serde_json::Value) -> Option<[f64; 4]> {
    let value = meta.pointer("/clipboard/selectionBounds")?;
    if let Some(array) = value.as_array() {
        if array.len() == 4 {
            return valid_bounds([
                array[0].as_f64()?,
                array[1].as_f64()?,
                array[2].as_f64()?,
                array[3].as_f64()?,
            ]);
        }
    }
    valid_bounds([
        value.get("minX")?.as_f64()?,
        value.get("minY")?.as_f64()?,
        value.get("maxX")?.as_f64()?,
        value.get("maxY")?.as_f64()?,
    ])
}

fn valid_bounds(bounds: [f64; 4]) -> Option<[f64; 4]> {
    let [min_x, min_y, max_x, max_y] = bounds;
    if min_x.is_finite()
        && min_y.is_finite()
        && max_x.is_finite()
        && max_y.is_finite()
        && max_x > min_x
        && max_y > min_y
    {
        Some(bounds)
    } else {
        None
    }
}

fn union_bounds(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn apply_preview_frame_offsets(
    bounds: [f64; 4],
    offsets: Option<PreviewFrameOffsetsPt>,
) -> [f64; 4] {
    if let Some(offsets) = offsets {
        [
            bounds[0] + offsets.left,
            bounds[1] + offsets.top,
            bounds[2] + offsets.right,
            bounds[3] + offsets.bottom,
        ]
    } else {
        bounds
    }
}

fn pad_bounds_by_margin_pt(bounds: [f64; 4], margin_pt: f64) -> [f64; 4] {
    if !margin_pt.is_finite() || margin_pt <= 0.0 {
        return bounds;
    }
    [
        bounds[0] - margin_pt,
        bounds[1] - margin_pt,
        bounds[2] + margin_pt,
        bounds[3] + margin_pt,
    ]
}

fn svg_viewbox_bounds(svg: &str) -> Option<[f64; 4]> {
    let marker = "viewBox=\"";
    let start = svg.find(marker)? + marker.len();
    let end = svg[start..].find('"')? + start;
    let values: Vec<f64> = svg[start..end]
        .split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<f64>().ok())
        .collect();
    let [x, y, width, height] = values.as_slice() else {
        return None;
    };
    if !x.is_finite()
        || !y.is_finite()
        || !width.is_finite()
        || !height.is_finite()
        || *width <= 0.0
        || *height <= 0.0
    {
        return None;
    }
    Some([*x, *y, *x + *width, *y + *height])
}

pub(super) fn hglobal_for_metafile_pict(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<HGLOBAL, i32> {
    unsafe {
        let metafile = windows_metafile_for_payload(payload, extent)?;

        let handle = GlobalAlloc(GMEM_MOVEABLE_FLAG, std::mem::size_of::<METAFILEPICT>());
        if handle.is_null() {
            DeleteMetaFile(metafile);
            return Err(E_OUTOFMEMORY);
        }
        let target = GlobalLock(handle).cast::<METAFILEPICT>();
        if target.is_null() {
            GlobalFree(handle);
            DeleteMetaFile(metafile);
            return Err(E_FAIL);
        }
        (*target).mm = MM_ANISOTROPIC;
        (*target).xExt = extent.cx;
        (*target).yExt = extent.cy;
        (*target).hMF = metafile;
        GlobalUnlock(handle);
        Ok(handle)
    }
}

unsafe fn windows_metafile_for_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<*mut c_void, i32> {
    let enhanced_metafile =
        enhanced_metafile_for_payload_with_options(payload, extent, false, false, true)?;
    let reference_dc = GetDC(null_mut());
    let size = GetWinMetaFileBits(
        enhanced_metafile,
        0,
        null_mut(),
        MM_ANISOTROPIC,
        reference_dc,
    );
    if size == 0 {
        if !reference_dc.is_null() {
            ReleaseDC(null_mut(), reference_dc);
        }
        DeleteEnhMetaFile(enhanced_metafile);
        return Err(E_FAIL);
    }
    let mut bytes = vec![0u8; size as usize];
    let written = GetWinMetaFileBits(
        enhanced_metafile,
        size,
        bytes.as_mut_ptr(),
        MM_ANISOTROPIC,
        reference_dc,
    );
    if !reference_dc.is_null() {
        ReleaseDC(null_mut(), reference_dc);
    }
    DeleteEnhMetaFile(enhanced_metafile);
    if written == 0 {
        return Err(E_FAIL);
    }
    bytes.truncate(written as usize);

    let metafile = SetMetaFileBitsEx(written, bytes.as_ptr());
    if metafile.is_null() {
        return Err(E_FAIL);
    }
    Ok(metafile)
}

pub(super) fn enhanced_metafile_for_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<*mut c_void, i32> {
    enhanced_metafile_for_payload_with_options(payload, extent, true, true, false)
}

pub(super) fn enhanced_metafile_for_office_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<*mut c_void, i32> {
    enhanced_metafile_for_payload_with_options(payload, extent, true, true, true)
}

fn enhanced_metafile_for_payload_with_options(
    payload: &OleObjectPayload,
    extent: SIZE,
    allow_gdiplus_dual: bool,
    high_resolution_vectors: bool,
    office_presentation: bool,
) -> Result<*mut c_void, i32> {
    unsafe {
        let (frame_bounds, draw_bounds, source_bounds, use_logical_preview_coords) =
            if let Some(visible_bounds) = visible_payload_bounds(payload) {
                let draw_source_bounds = preview_source_bounds(payload).unwrap_or(visible_bounds);
                let display_scale = display_extent_scale_for_payload(payload, extent);
                // Word reports an EMF's "original size" from the EMF frame adjusted
                // by the metafile device DPI. Scale the frame and recorded
                // coordinates together so the visual size stays unchanged while
                // Word's original-size calculation matches the OOXML shape size.
                let word_scale = word_original_size_normalization_scale();
                (
                    scale_rect_size(preview_frame_bounds_for_extent(extent), word_scale),
                    scale_rect_size(
                        scale_rect_size(
                            office_preview_logical_size_bounds(draw_source_bounds),
                            display_scale,
                        ),
                        word_scale,
                    ),
                    Some(draw_source_bounds),
                    true,
                )
            } else {
                let bounds = preview_frame_bounds_for_extent(extent);
                (bounds, bounds, None, false)
            };
        // Default to EMF+ dual recording for smooth bond geometry. We still keep
        // a shared EMF playback path in IViewObject so Word's live redraw stays
        // closer to the packaged preview, while pure GDI remains available via env
        // for targeted investigation.
        let force_gdiplus_dual = std::env::var_os("CHEMSEMA_OFFICE_GDIPLUS_DUAL").is_some();
        let disable_gdiplus_dual =
            std::env::var_os("CHEMSEMA_OFFICE_DISABLE_GDIPLUS_DUAL").is_some();
        if allow_gdiplus_dual
            && (USE_GDIPLUS_DUAL_PREVIEW || force_gdiplus_dual)
            && !disable_gdiplus_dual
            && use_logical_preview_coords
        {
            if let Some(metafile) = renderer::enhanced_metafile_gdiplus_dual_preview(
                &frame_bounds,
                &draw_bounds,
                payload,
                source_bounds,
                office_presentation,
            ) {
                return Ok(metafile);
            }
        }
        let dc = CreateEnhMetaFileW(0 as HDC, null(), &frame_bounds, null());
        if dc.is_null() {
            return Err(E_FAIL);
        }
        if !use_logical_preview_coords {
            SetMapMode(dc, MM_ANISOTROPIC);
            SetWindowExtEx(dc, extent.cx.max(1), extent.cy.max(1), null_mut());
            SetViewportExtEx(dc, extent.cx.max(1), extent.cy.max(1), null_mut());
        }
        let drew_preview = if high_resolution_vectors {
            draw_payload_emf_vector_preview_with_source_bounds(
                dc,
                &draw_bounds,
                payload,
                source_bounds,
            )
        } else {
            draw_payload_compatible_vector_preview_with_source_bounds(
                dc,
                &draw_bounds,
                payload,
                source_bounds,
            )
        };
        if !drew_preview {
            draw_placeholder_preview(dc, &draw_bounds);
        }
        let metafile = CloseEnhMetaFile(dc);
        if metafile.is_null() {
            return Err(E_FAIL);
        }
        Ok(metafile)
    }
}

fn office_preview_frame_bounds(bounds: [f64; 4]) -> RECT {
    RECT {
        left: scaled_to_i32(bounds[0], HIMETRIC_PER_PT),
        top: scaled_to_i32(bounds[1], HIMETRIC_PER_PT),
        right: scaled_to_i32(bounds[2], HIMETRIC_PER_PT)
            .max(scaled_to_i32(bounds[0], HIMETRIC_PER_PT) + 1),
        bottom: scaled_to_i32(bounds[3], HIMETRIC_PER_PT)
            .max(scaled_to_i32(bounds[1], HIMETRIC_PER_PT) + 1),
    }
}

fn device_himetric_per_pixel_for_current_device() -> (f64, f64) {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return (
                DEFAULT_DEVICE_HIMETRIC_PER_PIXEL,
                DEFAULT_DEVICE_HIMETRIC_PER_PIXEL,
            );
        }
        let horz_res = positive_device_cap(dc, GDI_DESKTOPHORZRES)
            .unwrap_or_else(|| GetDeviceCaps(dc, GDI_HORZRES));
        let horz_size_mm = GetDeviceCaps(dc, GDI_HORZSIZE);
        let vert_res = positive_device_cap(dc, GDI_DESKTOPVERTRES)
            .unwrap_or_else(|| GetDeviceCaps(dc, GDI_VERTRES));
        let vert_size_mm = GetDeviceCaps(dc, GDI_VERTSIZE);
        ReleaseDC(null_mut(), dc);
        let scale_x = himetric_per_pixel_from_device_metrics(horz_res, horz_size_mm);
        let scale_y = himetric_per_pixel_from_device_metrics(vert_res, vert_size_mm);
        (
            scale_x.unwrap_or(DEFAULT_DEVICE_HIMETRIC_PER_PIXEL),
            scale_y.unwrap_or(DEFAULT_DEVICE_HIMETRIC_PER_PIXEL),
        )
    }
}

unsafe fn positive_device_cap(dc: HDC, index: i32) -> Option<i32> {
    let value = GetDeviceCaps(dc, index);
    (value > 0).then_some(value)
}

fn himetric_per_pixel_from_device_metrics(resolution_px: i32, size_mm: i32) -> Option<f64> {
    if resolution_px <= 0 || size_mm <= 0 {
        return None;
    }
    let dpi = resolution_px as f64 * 25.4 / size_mm as f64;
    dpi.is_finite()
        .then_some(2540.0 / dpi)
        .filter(|scale| *scale > 0.0)
}

fn preview_frame_bounds_for_extent(extent: SIZE) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: extent.cx.max(1),
        bottom: extent.cy.max(1),
    }
}

fn display_extent_scale_for_payload(payload: &OleObjectPayload, extent: SIZE) -> (f64, f64) {
    let Some(frame_source_bounds) = preview_frame_source_bounds(payload) else {
        return (1.0, 1.0);
    };
    let natural_frame = office_preview_frame_bounds(frame_source_bounds);
    let natural_width = (natural_frame.right - natural_frame.left).max(1) as f64;
    let natural_height = (natural_frame.bottom - natural_frame.top).max(1) as f64;
    (
        (extent.cx.max(1) as f64 / natural_width).max(0.01),
        (extent.cy.max(1) as f64 / natural_height).max(0.01),
    )
}

fn office_preview_logical_bounds(bounds: [f64; 4]) -> RECT {
    let (scale_x, scale_y) = office_preview_logical_units_per_pt();
    RECT {
        left: scaled_to_i32(bounds[0], scale_x),
        top: scaled_to_i32(bounds[1], scale_y),
        right: scaled_to_i32(bounds[2], scale_x).max(scaled_to_i32(bounds[0], scale_x) + 1),
        bottom: scaled_to_i32(bounds[3], scale_y).max(scaled_to_i32(bounds[1], scale_y) + 1),
    }
}

fn office_preview_logical_units_per_pt() -> (f64, f64) {
    let (himetric_per_pixel_x, himetric_per_pixel_y) =
        device_himetric_per_pixel_for_current_device();
    (
        logical_units_per_source_unit(HIMETRIC_PER_PT, himetric_per_pixel_x),
        logical_units_per_source_unit(HIMETRIC_PER_PT, himetric_per_pixel_y),
    )
}

fn logical_units_per_source_unit(
    himetric_per_source_unit: f64,
    himetric_per_device_pixel: f64,
) -> f64 {
    if himetric_per_source_unit.is_finite()
        && himetric_per_device_pixel.is_finite()
        && himetric_per_device_pixel > 0.0
    {
        return (himetric_per_source_unit / himetric_per_device_pixel).max(0.01);
    }
    EMF_LOGICAL_UNITS_PER_CSS_PX
}

fn office_preview_logical_size_bounds(bounds: [f64; 4]) -> RECT {
    let rect = office_preview_logical_bounds(bounds);
    RECT {
        left: 0,
        top: 0,
        right: (rect.right - rect.left).max(1),
        bottom: (rect.bottom - rect.top).max(1),
    }
}

fn word_original_size_normalization_scale() -> (f64, f64) {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return (1.0, 1.0);
        }
        let scale_x = word_original_size_axis_scale(dc, GDI_LOGPIXELSX, GDI_HORZRES, GDI_HORZSIZE);
        let scale_y = word_original_size_axis_scale(dc, GDI_LOGPIXELSY, GDI_VERTRES, GDI_VERTSIZE);
        ReleaseDC(null_mut(), dc);
        (scale_x.unwrap_or(1.0), scale_y.unwrap_or(1.0))
    }
}

unsafe fn word_original_size_axis_scale(
    dc: HDC,
    logical_dpi_cap: i32,
    logical_res_cap: i32,
    size_mm_cap: i32,
) -> Option<f64> {
    let logical_dpi = positive_device_cap(dc, logical_dpi_cap)? as f64;
    let logical_res = positive_device_cap(dc, logical_res_cap)? as f64;
    let size_mm = positive_device_cap(dc, size_mm_cap)? as f64;
    let scale = logical_dpi * size_mm / (logical_res * 25.4);
    scale
        .is_finite()
        .then_some(scale)
        .filter(|value| *value > 0.0 && *value <= 1.0)
}

fn scale_rect_size(rect: RECT, scale: (f64, f64)) -> RECT {
    let width = ((rect.right - rect.left).max(1) as f64 * scale.0)
        .round()
        .max(1.0) as i32;
    let height = ((rect.bottom - rect.top).max(1) as f64 * scale.1)
        .round()
        .max(1.0) as i32;
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.left.saturating_add(width),
        bottom: rect.top.saturating_add(height),
    }
}

fn scaled_to_i32(value: f64, scale: f64) -> i32 {
    (value * scale).round() as i32
}

fn rect_debug_json(rect: RECT) -> serde_json::Value {
    json!({
        "left": rect.left,
        "top": rect.top,
        "right": rect.right,
        "bottom": rect.bottom,
        "width": rect.right - rect.left,
        "height": rect.bottom - rect.top,
    })
}

fn preview_source_bounds_mode() -> PreviewSourceBoundsMode {
    match std::env::var(ENV_PREVIEW_SOURCE_BOUNDS_MODE)
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("current") => PreviewSourceBoundsMode::Current,
        Some("visible") => PreviewSourceBoundsMode::Visible,
        Some("visiblepad") | Some("visible-pad") | Some("padded-visible") => {
            PreviewSourceBoundsMode::VisiblePad
        }
        Some("svg") => PreviewSourceBoundsMode::Svg,
        Some("svgpad") => PreviewSourceBoundsMode::SvgPadRight,
        Some("union") => PreviewSourceBoundsMode::Union,
        Some("unionpad") => PreviewSourceBoundsMode::UnionPadRight,
        _ => PreviewSourceBoundsMode::VisiblePad,
    }
}

fn preview_margin_pt() -> f64 {
    std::env::var(ENV_PREVIEW_MARGIN_PT)
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap_or(PREVIEW_MARGIN_PT)
}

fn source_padding_pt_for_report(margin_pt: f64) -> serde_json::Value {
    json!({
        "x": margin_pt,
        "y": margin_pt,
    })
}

fn preview_frame_bounds_mode() -> PreviewFrameBoundsMode {
    match std::env::var(ENV_PREVIEW_FRAME_BOUNDS_MODE)
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("visible") => PreviewFrameBoundsMode::Visible,
        Some("mixed") | Some("mixedsourcebottom") | Some("visible-source-bottom") => {
            PreviewFrameBoundsMode::MixedSourceBottom
        }
        Some("mixed-tight-bottom") | Some("mixedvisiblebottom") | Some("visible-source-right") => {
            PreviewFrameBoundsMode::MixedVisibleBottom
        }
        _ => PreviewFrameBoundsMode::Source,
    }
}

fn preview_source_bounds_sides_override() -> Option<PreviewSourceBoundsSides> {
    let raw = std::env::var(ENV_PREVIEW_SOURCE_BOUNDS_SIDES).ok()?;
    let parts: Vec<&str> = raw
        .split(',')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    let [left, top, right, bottom] = parts.as_slice() else {
        return None;
    };
    Some(PreviewSourceBoundsSides {
        left_from_svg: matches!((*left).to_ascii_lowercase().as_str(), "svg" | "s"),
        top_from_svg: matches!((*top).to_ascii_lowercase().as_str(), "svg" | "s"),
        right_from_svg: matches!((*right).to_ascii_lowercase().as_str(), "svg" | "s"),
        bottom_from_svg: matches!((*bottom).to_ascii_lowercase().as_str(), "svg" | "s"),
    })
}

fn preview_frame_offsets_pt(payload: &OleObjectPayload) -> Option<PreviewFrameOffsetsPt> {
    let Some(raw) = std::env::var(ENV_PREVIEW_FRAME_OFFSETS_PT).ok() else {
        let mut offsets = DEFAULT_PREVIEW_FRAME_OFFSETS_PT;
        offsets.bottom = office_text_bottom_frame_offset_pt(payload);
        return Some(offsets);
    };
    if raw.trim().eq_ignore_ascii_case("none") {
        return None;
    }
    let parts: Vec<&str> = raw
        .split(',')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    let [left, top, right, bottom] = parts.as_slice() else {
        return Some(DEFAULT_PREVIEW_FRAME_OFFSETS_PT);
    };
    Some(PreviewFrameOffsetsPt {
        left: left
            .parse::<f64>()
            .ok()
            .unwrap_or(DEFAULT_PREVIEW_FRAME_OFFSETS_PT.left),
        top: top
            .parse::<f64>()
            .ok()
            .unwrap_or(DEFAULT_PREVIEW_FRAME_OFFSETS_PT.top),
        right: right
            .parse::<f64>()
            .ok()
            .unwrap_or(DEFAULT_PREVIEW_FRAME_OFFSETS_PT.right),
        bottom: bottom
            .parse::<f64>()
            .ok()
            .unwrap_or(DEFAULT_PREVIEW_FRAME_OFFSETS_PT.bottom),
    })
}

fn office_text_bottom_frame_offset_pt(payload: &OleObjectPayload) -> f64 {
    let Some(stats) = bottom_visible_primitive_stats(payload) else {
        return 0.0;
    };
    if !stats.bottom_is_text {
        return 0.0;
    }
    let metric_trim = stats.bottom_text_font_size * OFFICE_TEXT_DESCENT_TRIM_EM;
    let max_offset = if let (Some(text_bottom), Some(non_text_bottom)) =
        (stats.text_bottom, stats.non_text_bottom)
    {
        (text_bottom - non_text_bottom - preview_margin_pt()).max(0.0)
    } else {
        metric_trim
    };
    -metric_trim.min(max_offset)
}

fn bottom_visible_primitive_stats(
    payload: &OleObjectPayload,
) -> Option<BottomVisiblePrimitiveStats> {
    let primitives = payload_visible_primitives(payload)?;
    let mut text_bottom: Option<f64> = None;
    let mut non_text_bottom: Option<f64> = None;
    let mut bottom_text_font_size = 0.0;
    for primitive in primitives
        .iter()
        .filter(|primitive| office_preview_primitive_visible(primitive))
    {
        let Some(bounds) = render_primitives_bounds(std::iter::once(primitive)) else {
            continue;
        };
        if let RenderPrimitive::Text {
            role: RenderRole::DocumentText,
            font_size,
            ..
        } = primitive
        {
            let update_text = text_bottom
                .map(|bottom| bounds[3] > bottom + f64::EPSILON)
                .unwrap_or(true);
            if update_text {
                text_bottom = Some(bounds[3]);
                bottom_text_font_size = *font_size;
            } else if text_bottom
                .map(|bottom| (bounds[3] - bottom).abs() <= f64::EPSILON)
                .unwrap_or(false)
            {
                bottom_text_font_size = bottom_text_font_size.max(*font_size);
            }
        } else {
            non_text_bottom =
                Some(non_text_bottom.map_or(bounds[3], |bottom| bottom.max(bounds[3])));
        }
    }
    let bottom_is_text = match (text_bottom, non_text_bottom) {
        (Some(text), Some(non_text)) => text > non_text + f64::EPSILON,
        (Some(_), None) => true,
        _ => false,
    };
    if text_bottom.is_some() || non_text_bottom.is_some() {
        Some(BottomVisiblePrimitiveStats {
            text_bottom,
            non_text_bottom,
            bottom_text_font_size,
            bottom_is_text,
        })
    } else {
        None
    }
}

fn payload_visible_primitives(payload: &OleObjectPayload) -> Option<Vec<RenderPrimitive>> {
    if let Some(primitives) = payload_render_primitives(payload) {
        return Some(primitives);
    }
    parse_document_json(&payload.chemsema_document_json)
        .ok()
        .map(|document| render_document(&document))
        .filter(|primitives| !primitives.is_empty())
}

pub(super) fn ole_presentation_stream_for_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
    format: u16,
) -> Result<Vec<u8>, i32> {
    let data = match format {
        CF_METAFILEPICT => windows_metafile_bits_for_payload(payload, extent)?,
        CF_ENHMETAFILE => enhanced_metafile_bits_for_office_payload(payload, extent)?,
        _ => return Err(DV_E_FORMATETC),
    };
    Ok(ole_presentation_stream_bytes(format, extent, &data))
}

fn ole_presentation_stream_bytes(format: u16, extent: SIZE, data: &[u8]) -> Vec<u8> {
    let mut out =
        Vec::with_capacity(40 + data.len() + if format == CF_METAFILEPICT { 18 } else { 0 });
    write_u32_le(&mut out, 0xFFFF_FFFF);
    write_u32_le(&mut out, format as u32);
    write_u32_le(&mut out, 4);
    write_u32_le(&mut out, DVASPECT_CONTENT);
    write_u32_le(&mut out, 0xFFFF_FFFF);
    write_u32_le(&mut out, 2);
    write_u32_le(&mut out, 0);
    write_u32_le(&mut out, extent.cx.max(1) as u32);
    write_u32_le(&mut out, extent.cy.max(1) as u32);
    write_u32_le(&mut out, data.len().min(u32::MAX as usize) as u32);
    out.extend_from_slice(data);
    if format == CF_METAFILEPICT {
        out.extend_from_slice(&[0u8; 18]);
    }
    out
}

fn write_u32_le(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn windows_metafile_bits_for_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<Vec<u8>, i32> {
    unsafe {
        let metafile = windows_metafile_for_payload(payload, extent)?;
        let size = GetMetaFileBitsEx(metafile, 0, null_mut());
        if size == 0 {
            DeleteMetaFile(metafile);
            return Err(E_FAIL);
        }
        let mut bytes = vec![0u8; size as usize];
        let written = GetMetaFileBitsEx(metafile, size, bytes.as_mut_ptr().cast::<c_void>());
        DeleteMetaFile(metafile);
        if written == 0 {
            return Err(E_FAIL);
        }
        bytes.truncate(written as usize);
        Ok(bytes)
    }
}

pub(super) fn enhanced_metafile_bits_for_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<Vec<u8>, i32> {
    enhanced_metafile_bits_for_payload_with_profile(payload, extent, false)
}

pub(super) fn enhanced_metafile_bits_for_office_payload(
    payload: &OleObjectPayload,
    extent: SIZE,
) -> Result<Vec<u8>, i32> {
    enhanced_metafile_bits_for_payload_with_profile(payload, extent, true)
}

fn enhanced_metafile_bits_for_payload_with_profile(
    payload: &OleObjectPayload,
    extent: SIZE,
    office_presentation: bool,
) -> Result<Vec<u8>, i32> {
    unsafe {
        let metafile = if office_presentation {
            enhanced_metafile_for_office_payload(payload, extent)?
        } else {
            enhanced_metafile_for_payload(payload, extent)?
        };
        let size = GetEnhMetaFileBits(metafile, 0, null_mut());
        if size == 0 {
            DeleteEnhMetaFile(metafile);
            return Err(E_FAIL);
        }
        let mut bytes = vec![0u8; size as usize];
        let written = GetEnhMetaFileBits(metafile, size, bytes.as_mut_ptr());
        DeleteEnhMetaFile(metafile);
        if written == 0 {
            return Err(E_FAIL);
        }
        bytes.truncate(written as usize);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chemsema_engine::ChemSemaDocument;
    use serde_json::json;

    #[test]
    fn clipboard_selection_payload_ignores_stale_full_document_render_list() {
        let mut document = ChemSemaDocument::blank();
        document.document.meta = json!({
            "clipboard": {
                "selectionBounds": [10.0, 20.0, 30.0, 40.0]
            }
        });
        let stale_full_document_render_list = serde_json::to_string(&vec![RenderPrimitive::Rect {
            role: RenderRole::DocumentGraphic,
            object_id: Some("stale-full-document".to_string()),
            node_id: None,
            x: 0.0,
            y: 0.0,
            width: 10_000.0,
            height: 10_000.0,
            fill: Some("#000000".to_string()),
            stroke: None,
            stroke_width: 0.0,
            rx: None,
            ry: None,
            dash_array: Vec::new(),
            fill_gradient: None,
        }])
        .unwrap();
        let payload = OleObjectPayload {
            chemsema_fragment_json: Some("{\"nodes\":[],\"bonds\":[]}".to_string()),
            chemsema_document_json: serde_json::to_string(&document).unwrap(),
            document_was_supplied: true,
            render_list_json: Some(stale_full_document_render_list),
            cdxml: None,
            clipboard_cdx: None,
            svg: String::new(),
            svg_was_supplied: false,
            text: None,
        };

        assert!(
            payload_render_primitives(&payload).is_none(),
            "selection payloads must render from the clipboard document, not a stale full-document render list"
        );
        assert_eq!(
            visible_payload_bounds(&payload),
            Some([10.0, 20.0, 30.0, 40.0])
        );

        let extent = extent_himetric_for_payload(&payload).expect("selection needs an extent");
        let report = preview_bounds_debug_report(&payload, extent);
        assert_eq!(
            report
                .pointer("/extentHimetric/width")
                .and_then(|value| value.as_i64()),
            report
                .pointer("/frameBoundsHimetric/width")
                .and_then(|value| value.as_i64()),
            "OLE object extent and preview frame must use the same horizontal scale"
        );
        assert_eq!(
            report
                .pointer("/extentHimetric/height")
                .and_then(|value| value.as_i64()),
            report
                .pointer("/frameBoundsHimetric/height")
                .and_then(|value| value.as_i64()),
            "OLE object extent and preview frame must use the same vertical scale"
        );
    }

    #[test]
    fn preview_frame_honors_requested_display_extent() {
        let document = ChemSemaDocument::blank();
        let render_list_json = serde_json::to_string(&vec![RenderPrimitive::Rect {
            role: RenderRole::DocumentGraphic,
            object_id: Some("visible-content".to_string()),
            node_id: None,
            x: 10.0,
            y: 20.0,
            width: 20.0,
            height: 20.0,
            fill: Some("#000000".to_string()),
            stroke: None,
            stroke_width: 0.0,
            rx: None,
            ry: None,
            dash_array: Vec::new(),
            fill_gradient: None,
        }])
        .unwrap();
        let payload = OleObjectPayload {
            chemsema_fragment_json: None,
            chemsema_document_json: serde_json::to_string(&document).unwrap(),
            document_was_supplied: true,
            render_list_json: Some(render_list_json),
            cdxml: None,
            clipboard_cdx: None,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 400"></svg>"#
                .to_string(),
            svg_was_supplied: true,
            text: None,
        };

        let report = preview_bounds_debug_report(&payload, SIZE { cx: 400, cy: 200 });

        assert_eq!(
            report
                .pointer("/frameBoundsHimetric/width")
                .and_then(|value| value.as_i64()),
            Some(400),
            "Word-fitted previews must record the requested display width in the EMF frame"
        );
        assert_eq!(
            report
                .pointer("/frameBoundsHimetric/height")
                .and_then(|value| value.as_i64()),
            Some(200),
            "Word-fitted previews must record the requested display height in the EMF frame"
        );
    }

    #[test]
    fn pt_documents_use_point_sized_office_extents_with_fixed_margin() {
        let mut document = ChemSemaDocument::blank();
        document.document.meta = json!({
            "clipboard": {
                "selectionBounds": [0.0, 0.0, 100.0, 50.0]
            }
        });
        let payload = OleObjectPayload {
            chemsema_fragment_json: Some("{\"nodes\":[],\"bonds\":[]}".to_string()),
            chemsema_document_json: serde_json::to_string(&document).unwrap(),
            document_was_supplied: true,
            render_list_json: None,
            cdxml: None,
            clipboard_cdx: None,
            svg: String::new(),
            svg_was_supplied: false,
            text: None,
        };

        let source = preview_source_bounds(&payload).expect("selection bounds need padding");
        assert_eq!(source, [-2.5, -2.5, 102.5, 52.5]);

        let extent = extent_himetric_for_payload(&payload).expect("selection needs an extent");
        assert_eq!(
            extent.cx, 3704,
            "100 pt content plus 2.5 pt on both sides should stay in point units"
        );
        assert_eq!(
            extent.cy, 1940,
            "50 pt content plus 2.5 pt on both sides should stay in point units"
        );
    }
}

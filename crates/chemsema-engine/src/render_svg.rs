use std::fmt::Write;

use crate::{
    render_document, rotate_point_around, world_pt, ChemSemaDocument, LabelRun, Point,
    RenderPrimitive,
};

const EXPORT_MARGIN: f64 = 8.0;
const SVG_TEXT_INTERNAL_SCALE: f64 = 20.0;

pub fn document_to_svg(document: &ChemSemaDocument) -> String {
    let primitives = render_document(document);
    primitives_to_svg(
        &primitives,
        Some((document.document.page.width, document.document.page.height)),
    )
}

pub fn primitives_to_svg(
    primitives: &[RenderPrimitive],
    default_size: Option<(f64, f64)>,
) -> String {
    let bounds = primitives
        .iter()
        .filter(|primitive| visible_in_document_svg(primitive))
        .fold(None, extend_bounds_for_primitive)
        .unwrap_or_else(|| {
            let (width, height) = default_size.unwrap_or((100.0, 100.0));
            [0.0, 0.0, width.max(1.0), height.max(1.0)]
        });
    let min_x = bounds[0] - EXPORT_MARGIN;
    let min_y = bounds[1] - EXPORT_MARGIN;
    let width = (bounds[2] - bounds[0] + EXPORT_MARGIN * 2.0).max(1.0);
    let height = (bounds[3] - bounds[1] + EXPORT_MARGIN * 2.0).max(1.0);

    // Numeric root dimensions are CSS pixels; the viewBox stays in document points.
    let mut svg = String::new();
    writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {} {}">"#,
        fmt_num(world_pt(width).to_css_px().value()),
        fmt_num(world_pt(height).to_css_px().value()),
        fmt_num(min_x),
        fmt_num(min_y),
        fmt_num(width),
        fmt_num(height)
    )
    .expect("write svg root");

    let mut defs = SvgDefs::default();
    let mut body = String::new();
    for primitive in primitives {
        if visible_in_document_svg(primitive) {
            write_primitive_svg(&mut body, &mut defs, primitive);
        }
    }
    if !defs.body.is_empty() {
        svg.push_str("  <defs>\n");
        svg.push_str(&defs.body);
        svg.push_str("  </defs>\n");
    }
    svg.push_str(&body);
    svg.push_str("</svg>\n");
    svg
}

pub fn primitives_to_svg_viewbox(
    primitives: &[RenderPrimitive],
    view_box: [f64; 4],
    class_name: Option<&str>,
) -> String {
    let mut svg = String::new();
    let class_attr = class_name
        .map(|class_name| format!(r#" class="{}""#, escape_attr(class_name)))
        .unwrap_or_default();
    writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg"{} viewBox="{} {} {} {}" aria-hidden="true">"#,
        class_attr,
        fmt_num(view_box[0]),
        fmt_num(view_box[1]),
        fmt_num(view_box[2]),
        fmt_num(view_box[3])
    )
    .expect("write svg root");

    let mut defs = SvgDefs::default();
    let mut body = String::new();
    for primitive in primitives {
        if visible_in_document_svg(primitive) {
            write_primitive_svg(&mut body, &mut defs, primitive);
        }
    }
    if !defs.body.is_empty() {
        svg.push_str("  <defs>\n");
        svg.push_str(&defs.body);
        svg.push_str("  </defs>\n");
    }
    svg.push_str(&body);
    svg.push_str("</svg>\n");
    svg
}

#[derive(Default)]
struct SvgDefs {
    next_id: usize,
    body: String,
}

fn visible_in_document_svg(primitive: &RenderPrimitive) -> bool {
    if primitive.role() == crate::RenderRole::DocumentDiagnostic {
        return false;
    }
    !matches!(
        primitive,
        RenderPrimitive::Rect {
            role: crate::RenderRole::DocumentKnockout,
            ..
        } | RenderPrimitive::Polygon {
            role: crate::RenderRole::DocumentKnockout,
            node_id: Some(_),
            ..
        }
    )
}

fn extend_bounds_for_primitive(
    bounds: Option<[f64; 4]>,
    primitive: &RenderPrimitive,
) -> Option<[f64; 4]> {
    let mut bounds = bounds;
    match primitive {
        RenderPrimitive::Line {
            from,
            to,
            stroke_width,
            ..
        } => {
            extend_bounds_for_point(&mut bounds, *from, *stroke_width * 0.5);
            extend_bounds_for_point(&mut bounds, *to, *stroke_width * 0.5);
        }
        RenderPrimitive::Circle {
            center,
            radius,
            stroke_width,
            ..
        } => {
            extend_bounds_for_point(&mut bounds, *center, radius + stroke_width * 0.5);
        }
        RenderPrimitive::Polygon {
            points,
            stroke_width,
            ..
        }
        | RenderPrimitive::Polyline {
            points,
            stroke_width,
            ..
        } => {
            for point in points {
                extend_bounds_for_point(&mut bounds, *point, *stroke_width * 0.5);
            }
        }
        RenderPrimitive::Path {
            points,
            stroke_width,
            ..
        } => {
            for point in points {
                extend_bounds_for_point(&mut bounds, *point, *stroke_width * 0.5);
            }
        }
        RenderPrimitive::FilledPath { points, .. } => {
            for point in points {
                extend_bounds_for_point(&mut bounds, *point, 0.0);
            }
        }
        RenderPrimitive::Image {
            x,
            y,
            width,
            height,
            rotate,
            rotate_center,
            ..
        } => {
            let top_left = Point::new(*x, *y);
            let bottom_right = Point::new(*x + *width, *y + *height);
            if rotate.abs() > crate::EPSILON {
                let center =
                    rotate_center.unwrap_or(Point::new(*x + *width * 0.5, *y + *height * 0.5));
                for point in rotated_box_points(top_left, bottom_right, center, *rotate) {
                    extend_bounds_for_point(&mut bounds, point, 0.0);
                }
            } else {
                extend_bounds_for_point(&mut bounds, top_left, 0.0);
                extend_bounds_for_point(&mut bounds, bottom_right, 0.0);
            }
        }
        RenderPrimitive::Rect {
            x,
            y,
            width,
            height,
            stroke_width,
            ..
        } => {
            extend_bounds_for_point(&mut bounds, Point::new(*x, *y), *stroke_width * 0.5);
            extend_bounds_for_point(
                &mut bounds,
                Point::new(x + width, y + height),
                *stroke_width * 0.5,
            );
        }
        RenderPrimitive::Ellipse {
            center,
            rx,
            ry,
            stroke_width,
            ..
        } => {
            extend_bounds_for_point(
                &mut bounds,
                Point::new(center.x - rx, center.y - ry),
                *stroke_width * 0.5,
            );
            extend_bounds_for_point(
                &mut bounds,
                Point::new(center.x + rx, center.y + ry),
                *stroke_width * 0.5,
            );
        }
        RenderPrimitive::Text { .. } => {
            if let Some([min_x, min_y, max_x, max_y]) =
                crate::render::text_primitive_visual_bounds(primitive)
            {
                extend_bounds_for_point(&mut bounds, Point::new(min_x, min_y), 0.0);
                extend_bounds_for_point(&mut bounds, Point::new(max_x, max_y), 0.0);
            }
        }
    }
    bounds
}

fn extend_bounds_for_point(bounds: &mut Option<[f64; 4]>, point: Point, pad: f64) {
    let next = [point.x - pad, point.y - pad, point.x + pad, point.y + pad];
    *bounds = Some(match *bounds {
        Some([min_x, min_y, max_x, max_y]) => [
            min_x.min(next[0]),
            min_y.min(next[1]),
            max_x.max(next[2]),
            max_y.max(next[3]),
        ],
        None => next,
    });
}

fn rotated_box_points(
    top_left: Point,
    bottom_right: Point,
    center: Point,
    rotate: f64,
) -> [Point; 4] {
    [
        rotate_point_around(top_left, center, rotate),
        rotate_point_around(Point::new(bottom_right.x, top_left.y), center, rotate),
        rotate_point_around(bottom_right, center, rotate),
        rotate_point_around(Point::new(top_left.x, bottom_right.y), center, rotate),
    ]
}

fn rotate_transform_attr(rotate: f64, center: Option<&Point>) -> String {
    let Some(center) = center else {
        return String::new();
    };
    if rotate.abs() <= crate::EPSILON {
        return String::new();
    }
    format!(
        r#" transform="rotate({} {} {})""#,
        fmt_num(rotate),
        fmt_num(center.x),
        fmt_num(center.y)
    )
}

fn write_primitive_svg(out: &mut String, defs: &mut SvgDefs, primitive: &RenderPrimitive) {
    match primitive {
        RenderPrimitive::Line {
            from,
            to,
            stroke,
            stroke_width,
            dash_array,
            ..
        } => {
            writeln!(
                out,
                r#"  <line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}"{} />"#,
                fmt_num(from.x),
                fmt_num(from.y),
                fmt_num(to.x),
                fmt_num(to.y),
                escape_attr(stroke),
                fmt_num(*stroke_width),
                dash_attr(dash_array)
            )
            .expect("write line");
        }
        RenderPrimitive::Circle {
            center,
            radius,
            fill,
            stroke,
            stroke_width,
            ..
        } => {
            writeln!(
                out,
                r#"  <circle cx="{}" cy="{}" r="{}" fill="{}" stroke="{}" stroke-width="{}" />"#,
                fmt_num(center.x),
                fmt_num(center.y),
                fmt_num(*radius),
                escape_attr(fill),
                escape_attr(stroke),
                fmt_num(*stroke_width)
            )
            .expect("write circle");
        }
        RenderPrimitive::Polygon {
            points,
            fill,
            stroke,
            stroke_width,
            ..
        } => {
            writeln!(
                out,
                r#"  <polygon points="{}" fill="{}" stroke="{}" stroke-width="{}" />"#,
                points_attr(points),
                escape_attr(fill),
                if *stroke_width > 0.0 {
                    escape_attr(stroke)
                } else {
                    "none".to_string()
                },
                fmt_num(*stroke_width)
            )
            .expect("write polygon");
        }
        RenderPrimitive::Rect {
            x,
            y,
            width,
            height,
            fill,
            stroke,
            stroke_width,
            rx,
            ry,
            dash_array,
            fill_gradient,
            ..
        } => {
            let fill = gradient_fill(defs, fill_gradient)
                .unwrap_or_else(|| fill.clone().unwrap_or_else(|| "none".to_string()));
            writeln!(
                out,
                r#"  <rect x="{}" y="{}" width="{}" height="{}" fill="{}" stroke="{}" stroke-width="{}"{}{}{} />"#,
                fmt_num(*x),
                fmt_num(*y),
                fmt_num(*width),
                fmt_num(*height),
                escape_attr(&fill),
                escape_attr(stroke.as_deref().unwrap_or("none")),
                fmt_num(*stroke_width),
                optional_num_attr("rx", *rx),
                optional_num_attr("ry", *ry),
                dash_attr(dash_array)
            )
            .expect("write rect");
        }
        RenderPrimitive::Ellipse {
            center,
            rx,
            ry,
            rotate,
            fill,
            stroke,
            stroke_width,
            dash_array,
            fill_gradient,
            ..
        } => {
            let fill = gradient_fill(defs, fill_gradient)
                .unwrap_or_else(|| fill.clone().unwrap_or_else(|| "none".to_string()));
            let transform = if rotate.abs() > crate::EPSILON {
                format!(
                    r#" transform="rotate({} {} {})""#,
                    fmt_num(*rotate),
                    fmt_num(center.x),
                    fmt_num(center.y)
                )
            } else {
                String::new()
            };
            writeln!(
                out,
                r#"  <ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{}" stroke="{}" stroke-width="{}"{}{} />"#,
                fmt_num(center.x),
                fmt_num(center.y),
                fmt_num(*rx),
                fmt_num(*ry),
                escape_attr(&fill),
                escape_attr(stroke.as_deref().unwrap_or("none")),
                fmt_num(*stroke_width),
                dash_attr(dash_array),
                transform
            )
            .expect("write ellipse");
        }
        RenderPrimitive::Polyline {
            points,
            stroke,
            stroke_width,
            dash_array,
            line_cap,
            line_join,
            ..
        } => {
            writeln!(
                out,
                r#"  <polyline points="{}" fill="none" stroke="{}" stroke-width="{}"{}{}{} />"#,
                points_attr(points),
                escape_attr(stroke),
                fmt_num(*stroke_width),
                dash_attr(dash_array),
                optional_str_attr("stroke-linecap", line_cap.as_deref()),
                optional_str_attr("stroke-linejoin", line_join.as_deref())
            )
            .expect("write polyline");
        }
        RenderPrimitive::Path {
            d,
            stroke,
            stroke_width,
            dash_array,
            line_cap,
            line_join,
            rotate,
            rotate_center,
            ..
        } => {
            let transform = rotate_transform_attr(*rotate, rotate_center.as_ref());
            writeln!(
                out,
                r#"  <path d="{}" fill="none" stroke="{}" stroke-width="{}"{}{}{}{} />"#,
                escape_attr(d),
                escape_attr(stroke),
                fmt_num(*stroke_width),
                dash_attr(dash_array),
                optional_str_attr("stroke-linecap", line_cap.as_deref()),
                optional_str_attr("stroke-linejoin", line_join.as_deref()),
                transform
            )
            .expect("write path");
        }
        RenderPrimitive::FilledPath {
            d,
            fill,
            fill_rule,
            clip_path_d,
            clip_rule,
            rotate,
            rotate_center,
            ..
        } => {
            let clip_attr = clip_path_attr(defs, clip_path_d.as_deref(), clip_rule.as_deref());
            let transform = rotate_transform_attr(*rotate, rotate_center.as_ref());
            writeln!(
                out,
                r#"  <path d="{}" fill="{}" stroke="none"{}{}{} />"#,
                escape_attr(d),
                escape_attr(fill),
                optional_str_attr("fill-rule", fill_rule.as_deref()),
                clip_attr,
                transform
            )
            .expect("write filled path");
        }
        RenderPrimitive::Image {
            x,
            y,
            width,
            height,
            href,
            source_crop,
            source_width,
            source_height,
            opacity,
            preserve_aspect_ratio,
            rotate,
            rotate_center,
            ..
        } => {
            let center = rotate_center.unwrap_or(Point::new(*x + *width * 0.5, *y + *height * 0.5));
            let transform = rotate_transform_attr(*rotate, Some(&center));
            if let Some(crop) = source_crop {
                writeln!(
                    out,
                    r#"  <svg x="{}" y="{}" width="{}" height="{}" viewBox="{} {} {} {}" preserveAspectRatio="{}" overflow="hidden"{}><image x="0" y="0" width="{}" height="{}" href="{}" opacity="{}" preserveAspectRatio="none" /></svg>"#,
                    fmt_num(*x),
                    fmt_num(*y),
                    fmt_num(*width),
                    fmt_num(*height),
                    fmt_num(crop.x),
                    fmt_num(crop.y),
                    fmt_num(crop.width),
                    fmt_num(crop.height),
                    if *preserve_aspect_ratio { "xMidYMid meet" } else { "none" },
                    transform,
                    source_width,
                    source_height,
                    escape_attr(href),
                    fmt_num(*opacity),
                )
                .expect("write cropped image");
            } else {
                writeln!(
                    out,
                    r#"  <image x="{}" y="{}" width="{}" height="{}" href="{}" opacity="{}" preserveAspectRatio="{}"{} />"#,
                    fmt_num(*x),
                    fmt_num(*y),
                    fmt_num(*width),
                    fmt_num(*height),
                    escape_attr(href),
                    fmt_num(*opacity),
                    if *preserve_aspect_ratio { "xMidYMid meet" } else { "none" },
                    transform
                )
                .expect("write image");
            }
        }
        RenderPrimitive::Text {
            x,
            y,
            text,
            font_size,
            font_family,
            fill,
            text_anchor,
            dominant_baseline,
            runs,
            preserve_lines,
            rotate,
            rotate_center,
            ..
        } => {
            let center = rotate_center.unwrap_or(Point::new(*x, *y));
            let positioned_runs = (!runs.is_empty())
                .then(|| chemdraw_text_shape_runs(runs))
                .filter(|runs| runs.len() > 1);
            let (run_starts, line_advance) = positioned_runs
                .as_ref()
                .map(|positioned_runs| {
                    crate::glyph_kernel::chemdraw_text_run_position_metrics(
                        positioned_runs,
                        *font_size,
                        font_family.as_deref(),
                    )
                })
                .unwrap_or_default();
            let anchor_shift = match text_anchor.as_deref() {
                Some("middle") => -line_advance * 0.5,
                Some("end") => -line_advance,
                _ => 0.0,
            };
            if let Some(positioned_runs) = positioned_runs.as_ref() {
                for (run, start) in positioned_runs.iter().zip(&run_starts) {
                    let base_font_size = run.font_size.unwrap_or(*font_size);
                    let script_shift = crate::shared_script_baseline_shift_em_for_face(
                        run.script.as_deref(),
                        run.font_weight,
                        run.font_family.as_deref().or(font_family.as_deref()),
                        base_font_size,
                    ) * base_font_size;
                    let transform = scaled_text_transform_attr(
                        *x + anchor_shift + start,
                        *y + script_shift,
                        *rotate,
                        &center,
                    );
                    let plain_text_node = run.outline != Some(true)
                        && run.shadow != Some(true)
                        && run.underline != Some(true);
                    let positioned_font_size =
                        base_font_size * crate::shared_script_scale_factor(run.script.as_deref());
                    let positioned_font_weight =
                        run.font_weight
                            .map(|weight| if weight >= 600 { "bold" } else { "normal" });
                    let positioned_font_family = run
                        .font_family
                        .as_deref()
                        .or(font_family.as_deref())
                        .map(crate::resolved_chemdraw_font_family);
                    write!(
                        out,
                        r#"  <text x="0" y="0" font-size="{}px" dominant-baseline="{}" text-anchor="start" fill="{}"{}{}{}{}>"#,
                        fmt_num(positioned_font_size * SVG_TEXT_INTERNAL_SCALE),
                        escape_attr(dominant_baseline.as_deref().unwrap_or("alphabetic")),
                        escape_attr(run.fill.as_deref().or(fill.as_deref()).unwrap_or("#000000")),
                        optional_str_attr("font-family", positioned_font_family),
                        optional_str_attr("font-weight", positioned_font_weight),
                        optional_str_attr("font-style", run.font_style.as_deref()),
                        transform
                    )
                    .expect("write positioned text start");
                    if plain_text_node {
                        out.push_str(&escape_text(&run.text));
                    } else {
                        let mut positioned_run = run.clone();
                        positioned_run.font_size = Some(positioned_font_size);
                        positioned_run.script = Some("normal".to_string());
                        write_text_span(
                            out,
                            &positioned_run,
                            positioned_font_size,
                            SVG_TEXT_INTERNAL_SCALE,
                            None,
                        );
                    }
                    out.push_str("</text>\n");
                }
                return;
            }

            let transform = scaled_text_transform_attr(*x, *y, *rotate, &center);
            let resolved_font_family = font_family
                .as_deref()
                .map(crate::resolved_chemdraw_font_family);
            write!(
                out,
                r#"  <text x="0" y="0" font-size="{}" dominant-baseline="{}" text-anchor="{}" fill="{}"{}{}>"#,
                fmt_num(*font_size * SVG_TEXT_INTERNAL_SCALE),
                escape_attr(dominant_baseline.as_deref().unwrap_or("alphabetic")),
                escape_attr(text_anchor.as_deref().unwrap_or("start")),
                escape_attr(fill.as_deref().unwrap_or("#000000")),
                optional_str_attr("font-family", resolved_font_family),
                transform
            )
            .expect("write text start");
            if runs.is_empty() {
                out.push_str(&escape_text(text));
            } else {
                for run in runs {
                    write_text_run(
                        out,
                        run,
                        *font_size,
                        SVG_TEXT_INTERNAL_SCALE,
                        *preserve_lines,
                    );
                }
            }
            out.push_str("</text>\n");
        }
    }
}

fn scaled_text_transform_attr(x: f64, y: f64, rotate: f64, rotate_center: &Point) -> String {
    let scale = 1.0 / SVG_TEXT_INTERNAL_SCALE;
    let placement = format!(
        "matrix({} 0 0 {} {} {})",
        fmt_num(scale),
        fmt_num(scale),
        fmt_num(x),
        fmt_num(y)
    );
    if rotate.abs() <= crate::EPSILON {
        format!(r#" transform="{placement}""#)
    } else {
        format!(
            r#" transform="rotate({} {} {}) {}""#,
            fmt_num(rotate),
            fmt_num(rotate_center.x),
            fmt_num(rotate_center.y),
            placement
        )
    }
}

fn text_shape_segments(text: &str, split_at_whitespace: bool) -> Vec<&str> {
    if !split_at_whitespace || text.is_empty() {
        return vec![text];
    }
    let mut characters = text.char_indices();
    let Some((_, first)) = characters.next() else {
        return vec![text];
    };
    let mut segments = Vec::new();
    let mut start = 0;
    let mut previous_whitespace = first.is_whitespace();
    for (index, character) in characters {
        let whitespace = character.is_whitespace();
        if previous_whitespace && !whitespace {
            segments.push(&text[start..index]);
            start = index;
        }
        previous_whitespace = whitespace;
    }
    segments.push(&text[start..]);
    segments
}

fn chemdraw_text_shape_runs(runs: &[LabelRun]) -> Vec<LabelRun> {
    runs.iter()
        .flat_map(|run| {
            text_shape_segments(&run.text, true)
                .into_iter()
                .map(|segment| {
                    let mut shaped = run.clone();
                    shaped.text = segment.to_string();
                    shaped
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn write_text_run(
    out: &mut String,
    run: &LabelRun,
    default_font_size: f64,
    internal_scale: f64,
    split_at_whitespace: bool,
) {
    for segment in text_shape_segments(&run.text, split_at_whitespace) {
        let mut shaped = run.clone();
        shaped.text = segment.to_string();
        write_text_span(out, &shaped, default_font_size, internal_scale, None);
    }
}

fn write_text_span(
    out: &mut String,
    run: &LabelRun,
    default_font_size: f64,
    internal_scale: f64,
    x: Option<f64>,
) {
    let is_sub = run.script.as_deref() == Some("subscript");
    let is_super = run.script.as_deref() == Some("superscript");
    let font_size = run.font_size.unwrap_or(default_font_size)
        * if is_sub || is_super {
            crate::shared_script_scale_factor(run.script.as_deref())
        } else {
            1.0
        }
        * internal_scale;
    let baseline_shift = if is_sub || is_super {
        let base_font_size = run.font_size.unwrap_or(default_font_size);
        let shift = crate::shared_svg_script_baseline_shift_em_for_face(
            run.script.as_deref(),
            run.font_weight,
            run.font_family.as_deref(),
            base_font_size,
        );
        Some(base_font_size * shift * internal_scale)
    } else {
        None
    };
    let effect_color = run.fill.as_deref().unwrap_or("#000000");
    let outline = run.outline.unwrap_or(false);
    let effect_style = text_effect_style(
        run.underline.unwrap_or(false),
        run.shadow.unwrap_or(false),
        effect_color,
        internal_scale,
    );
    let resolved_font_family = run
        .font_family
        .as_deref()
        .map(crate::resolved_chemdraw_font_family);
    write!(
        out,
        r#"<tspan{}{}{}{}{}{}{}{}{}{}{}{}>{}</tspan>"#,
        optional_num_attr("x", x),
        optional_num_attr("font-size", Some(font_size)),
        optional_str_attr("font-family", resolved_font_family),
        optional_str_attr(
            "fill",
            if outline {
                Some("none")
            } else {
                run.fill.as_deref()
            }
        ),
        optional_u32_attr("font-weight", run.font_weight),
        optional_str_attr("font-style", run.font_style.as_deref()),
        optional_str_attr(
            "text-decoration",
            run.underline.filter(|value| *value).map(|_| "underline")
        ),
        optional_num_attr("baseline-shift", baseline_shift),
        optional_str_attr("stroke", outline.then_some(effect_color)),
        optional_num_attr(
            "stroke-width",
            outline.then_some((font_size * 0.045).max(0.35))
        ),
        optional_str_attr("paint-order", outline.then_some("stroke")),
        optional_str_attr("style", effect_style.as_deref()),
        escape_text(&run.text)
    )
    .expect("write text run segment");
}

fn text_effect_style(
    underline: bool,
    shadow: bool,
    effect_color: &str,
    internal_scale: f64,
) -> Option<String> {
    let mut declarations = Vec::new();
    // Document underlines are emitted as explicit geometry before SVG
    // serialization. Keep this branch for non-document callers that construct
    // a text primitive directly.
    if underline {
        declarations.push(format!(
            "text-decoration-thickness:{}px",
            fmt_num(0.4 * internal_scale)
        ));
        declarations.push(format!(
            "text-underline-offset:{}px",
            fmt_num(0.6 * internal_scale)
        ));
    }
    if shadow {
        declarations.push(format!(
            "filter:drop-shadow(0.08em 0.08em 0 {effect_color})"
        ));
    }
    (!declarations.is_empty()).then(|| declarations.join(";"))
}

fn clip_path_attr(
    defs: &mut SvgDefs,
    clip_path_d: Option<&str>,
    clip_rule: Option<&str>,
) -> String {
    let Some(clip_path_d) = clip_path_d else {
        return String::new();
    };
    let id = next_def_id(defs, "clip");
    writeln!(
        defs.body,
        r#"    <clipPath id="{}"><path d="{}" clip-rule="{}" /></clipPath>"#,
        id,
        escape_attr(clip_path_d),
        escape_attr(clip_rule.unwrap_or("nonzero"))
    )
    .expect("write clip path");
    format!(r#" clip-path="url(#{id})""#)
}

fn gradient_fill(defs: &mut SvgDefs, gradient: &Option<serde_json::Value>) -> Option<String> {
    let gradient = gradient.as_ref()?;
    let stops = gradient.get("stops")?.as_array()?;
    if stops.is_empty() {
        return None;
    }
    let id = next_def_id(defs, "gradient");
    writeln!(
        defs.body,
        r#"    <linearGradient id="{}" x1="{}" y1="{}" x2="{}" y2="{}">"#,
        id,
        escape_attr(
            gradient
                .get("x1")
                .and_then(|value| value.as_str())
                .unwrap_or("0%")
        ),
        escape_attr(
            gradient
                .get("y1")
                .and_then(|value| value.as_str())
                .unwrap_or("0%")
        ),
        escape_attr(
            gradient
                .get("x2")
                .and_then(|value| value.as_str())
                .unwrap_or("100%")
        ),
        escape_attr(
            gradient
                .get("y2")
                .and_then(|value| value.as_str())
                .unwrap_or("100%")
        ),
    )
    .expect("write gradient");
    for stop in stops {
        writeln!(
            defs.body,
            r#"      <stop offset="{}" stop-color="{}" />"#,
            escape_attr(
                stop.get("offset")
                    .and_then(|value| value.as_str())
                    .unwrap_or("0%")
            ),
            escape_attr(
                stop.get("color")
                    .and_then(|value| value.as_str())
                    .unwrap_or("#000000")
            ),
        )
        .expect("write gradient stop");
    }
    defs.body.push_str("    </linearGradient>\n");
    Some(format!("url(#{id})"))
}

fn next_def_id(defs: &mut SvgDefs, prefix: &str) -> String {
    defs.next_id += 1;
    format!("chemsema-{prefix}-{}", defs.next_id)
}

fn points_attr(points: &[Point]) -> String {
    points
        .iter()
        .map(|point| format!("{},{}", fmt_num(point.x), fmt_num(point.y)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn dash_attr(values: &[f64]) -> String {
    if values.is_empty() {
        String::new()
    } else {
        format!(
            r#" stroke-dasharray="{}""#,
            values
                .iter()
                .map(|value| fmt_num(*value))
                .collect::<Vec<_>>()
                .join(" ")
        )
    }
}

fn optional_str_attr(name: &str, value: Option<&str>) -> String {
    value
        .filter(|value| !value.is_empty())
        .map(|value| format!(r#" {name}="{}""#, escape_attr(value)))
        .unwrap_or_default()
}

fn optional_num_attr(name: &str, value: Option<f64>) -> String {
    value
        .map(|value| format!(r#" {name}="{}""#, fmt_num(value)))
        .unwrap_or_default()
}

fn optional_u32_attr(name: &str, value: Option<u32>) -> String {
    value
        .map(|value| format!(r#" {name}="{value}""#))
        .unwrap_or_default()
}

fn fmt_num(value: f64) -> String {
    let value = crate::round6(value);
    if value.fract().abs() <= crate::EPSILON {
        format!("{value:.0}")
    } else {
        let mut text = format!("{value:.6}");
        while text.contains('.') && text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
    }
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::{chemdraw_text_shape_runs, primitives_to_svg, text_effect_style};
    use crate::{LabelRun, RenderPrimitive, RenderRole};

    #[test]
    fn standalone_svg_keeps_document_points_at_intrinsic_size() {
        let svg = primitives_to_svg(&[], Some((74.0, 146.0)));

        assert_eq!(
            svg.lines().next(),
            Some(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="216" viewBox="-8 -8 90 162">"#
            )
        );
    }

    #[test]
    fn preserved_chemdraw_text_groups_trailing_spaces_with_the_word() {
        let runs = vec![LabelRun {
            text: "HATU (1.2 eq)".to_string(),
            font_family: Some("Arial".to_string()),
            font_size: Some(10.0),
            ..LabelRun::default()
        }];
        let shaped = chemdraw_text_shape_runs(&runs);
        assert_eq!(
            shaped
                .iter()
                .map(|run| run.text.as_str())
                .collect::<Vec<_>>(),
            vec!["HATU ", "(1.2 ", "eq)"]
        );
    }

    #[test]
    fn chemdraw_text_keeps_inter_run_space_as_an_explicit_shape() {
        let runs = vec![
            LabelRun {
                text: "+".to_string(),
                script: Some("superscript".to_string()),
                ..LabelRun::default()
            },
            LabelRun {
                text: " Cl".to_string(),
                ..LabelRun::default()
            },
        ];
        let shaped = chemdraw_text_shape_runs(&runs);
        assert_eq!(shaped.len(), 3);
        assert_eq!(shaped[0].text, "+");
        assert_eq!(shaped[1].text, " ");
        assert_eq!(shaped[2].text, "Cl");
        assert_eq!(shaped[0].script.as_deref(), Some("superscript"));
        assert_eq!(shaped[1].script, None);
    }

    #[test]
    fn centered_preserved_text_serializes_explicit_chemdraw_chunk_positions() {
        let runs = vec![LabelRun {
            text: "HATU (1.2 eq)".to_string(),
            font_family: Some("Arial".to_string()),
            font_size: Some(10.0),
            font_weight: Some(400),
            font_style: Some("normal".to_string()),
            ..LabelRun::default()
        }];
        let svg = primitives_to_svg(
            &[RenderPrimitive::Text {
                bond_id: None,
                role: RenderRole::DocumentText,
                object_id: Some("conditions".to_string()),
                node_id: None,
                x: 224.85,
                y: 313.1,
                baseline_offset: Some(8.2),
                dominant_baseline: None,
                text: String::new(),
                font_size: 10.0,
                font_family: Some("Arial".to_string()),
                fill: Some("#000000".to_string()),
                text_anchor: Some("middle".to_string()),
                line_height: None,
                preserve_lines: true,
                box_width: None,
                runs,
                rotate: 0.0,
                rotate_center: None,
            }],
            None,
        );
        assert_eq!(svg.matches(r#"text-anchor="start""#).count(), 3, "{svg}");
        assert!(
            svg.contains(r#"matrix(0.05 0 0 0.05 192.618555 313.1)"#),
            "first chunk must start at minus half the nominal GDI line advance: {svg}"
        );
        assert!(
            svg.contains(r#">HATU </text>"#)
                && svg.contains(r#"matrix(0.05 0 0 0.05 222.618555 313.1)"#),
            "the second chunk must start after the unkerned 30 pt HATU-space advance: {svg}"
        );
        assert!(
            svg.contains(r#">(1.2 </text>"#)
                && svg.contains(r#"matrix(0.05 0 0 0.05 242.62832 313.1)"#),
            "the final chunk must start after the Arial digit and whitespace advances: {svg}"
        );
    }

    #[test]
    fn underline_style_uses_chemdraw_fixed_rule_geometry() {
        assert_eq!(
            text_effect_style(true, false, "#000000", 1.0).as_deref(),
            Some("text-decoration-thickness:0.4px;text-underline-offset:0.6px")
        );
        assert_eq!(
            text_effect_style(true, true, "#123456", 1.0).as_deref(),
            Some(
                "text-decoration-thickness:0.4px;text-underline-offset:0.6px;filter:drop-shadow(0.08em 0.08em 0 #123456)"
            )
        );
    }
}

use super::*;

pub(crate) fn render_table_object(out: &mut Vec<RenderPrimitive>, object: &SceneObject) {
    let Some(table) = object.payload.table.as_ref() else {
        return;
    };
    let (Some(&left), Some(&right), Some(&top), Some(&bottom)) = (
        table.column_guides.first(),
        table.column_guides.last(),
        table.row_guides.first(),
        table.row_guides.last(),
    ) else {
        return;
    };
    let tx = object.transform.translate[0];
    let ty = object.transform.translate[1];
    for cell in &table.cells {
        if cell.row >= table.rows || cell.column >= table.columns {
            continue;
        }
        let x1 = tx + table.column_guides[cell.column];
        let x2 = tx + table.column_guides[cell.column + 1];
        let y1 = ty + table.row_guides[cell.row];
        let y2 = ty + table.row_guides[cell.row + 1];
        out.push(RenderPrimitive::Rect {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object.id.clone()),
            node_id: None,
            x: x1,
            y: y1,
            width: x2 - x1,
            height: y2 - y1,
            fill: Some("#ffffff".to_string()),
            stroke: None,
            stroke_width: 0.0,
            rx: None,
            ry: None,
            dash_array: Vec::new(),
            fill_gradient: None,
        });
        for (border, from, to) in [
            (
                cell.borders.top.as_ref().unwrap_or(&table.default_border),
                Point::new(x1, y1),
                Point::new(x2, y1),
            ),
            (
                cell.borders.left.as_ref().unwrap_or(&table.default_border),
                Point::new(x1, y1),
                Point::new(x1, y2),
            ),
            (
                cell.borders
                    .bottom
                    .as_ref()
                    .unwrap_or(&table.default_border),
                Point::new(x1, y2),
                Point::new(x2, y2),
            ),
            (
                cell.borders.right.as_ref().unwrap_or(&table.default_border),
                Point::new(x2, y1),
                Point::new(x2, y2),
            ),
        ] {
            if !border.visible || border.width <= crate::EPSILON {
                continue;
            }
            let points = if border.line_style == crate::TableLineStyle::Wavy {
                table_wavy_points(from, to, border.width)
            } else {
                vec![from, to]
            };
            let d = points
                .iter()
                .enumerate()
                .map(|(index, point)| {
                    format!(
                        "{} {:.4} {:.4}",
                        if index == 0 { "M" } else { "L" },
                        point.x,
                        point.y
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            out.push(RenderPrimitive::Path {
                role: RenderRole::DocumentGraphic,
                object_id: Some(object.id.clone()),
                bond_id: None,
                d,
                points,
                stroke: border.color.clone(),
                stroke_width: if border.line_style == crate::TableLineStyle::Bold {
                    border.width * 2.0
                } else {
                    border.width
                },
                dash_array: match border.line_style {
                    crate::TableLineStyle::Solid => Vec::new(),
                    crate::TableLineStyle::Dashed => vec![2.5, 2.5],
                    crate::TableLineStyle::Bold | crate::TableLineStyle::Wavy => Vec::new(),
                },
                line_cap: Some("butt".to_string()),
                line_join: Some("miter".to_string()),
                rotate: object.transform.rotate,
                rotate_center: (object.transform.rotate.abs() > crate::EPSILON).then_some(
                    Point::new(tx + (left + right) * 0.5, ty + (top + bottom) * 0.5),
                ),
            });
        }
    }
}

pub(crate) fn render_stoichiometry_grid_object(
    out: &mut Vec<RenderPrimitive>,
    object: &SceneObject,
) {
    let Some(grid) = object.payload.stoichiometry_grid.as_ref() else {
        return;
    };
    let tx = object.transform.translate[0];
    let ty = object.transform.translate[1];
    let label_width = grid
        .components
        .iter()
        .find(|component| component.is_header)
        .map(|component| component.width)
        .unwrap_or(86.0);
    let visible_components = grid
        .components
        .iter()
        .filter(|component| component.visible && !component.is_header)
        .collect::<Vec<_>>();
    let visible_rows = grid
        .rows
        .iter()
        .filter(|row| row.visible)
        .collect::<Vec<_>>();
    let header_height = 28.0;
    let total_width = label_width
        + visible_components
            .iter()
            .map(|component| component.width)
            .sum::<f64>();
    let total_height = header_height + visible_rows.iter().map(|row| row.height).sum::<f64>();
    if total_width <= crate::EPSILON || total_height <= crate::EPSILON {
        return;
    }
    out.push(RenderPrimitive::Rect {
        role: RenderRole::DocumentGraphic,
        object_id: Some(object.id.clone()),
        node_id: None,
        x: tx,
        y: ty,
        width: total_width,
        height: total_height,
        fill: Some("#ffffff".to_string()),
        stroke: Some(grid.style.color.clone()),
        stroke_width: grid.style.line_width,
        rx: None,
        ry: None,
        dash_array: Vec::new(),
        fill_gradient: None,
    });
    let mut x = tx + label_width;
    push_stoichiometry_line(
        out,
        object,
        Point::new(x, ty),
        Point::new(x, ty + total_height),
        grid,
    );
    for component in &visible_components {
        let center_x = x + component.width * 0.5;
        let title = component
            .reference_entity_id
            .as_deref()
            .or(component.unresolved_reference_id.as_deref())
            .unwrap_or_else(|| match component.role {
                crate::StoichiometryComponentRole::Product => "Product",
                crate::StoichiometryComponentRole::Reagent => "Reagent",
                crate::StoichiometryComponentRole::Condition => "Condition",
                _ => "Reactant",
            });
        push_stoichiometry_text(
            out,
            object,
            center_x,
            ty + header_height * 0.55,
            component.width,
            title,
            false,
            "middle",
            grid,
        );
        x += component.width;
        push_stoichiometry_line(
            out,
            object,
            Point::new(x, ty),
            Point::new(x, ty + total_height),
            grid,
        );
    }
    let mut y = ty + header_height;
    push_stoichiometry_line(
        out,
        object,
        Point::new(tx, y),
        Point::new(tx + total_width, y),
        grid,
    );
    for row in visible_rows {
        push_stoichiometry_text(
            out,
            object,
            tx + grid.style.margin_width,
            y + row.height * 0.55,
            label_width,
            &row.label,
            false,
            "start",
            grid,
        );
        let mut cell_x = tx + label_width;
        for component in &visible_components {
            if let Some(datum) = grid.data.iter().find(|datum| {
                datum.component_id == component.id
                    && datum.row_id == row.id
                    && datum.visible
                    && !datum.is_hidden
            }) {
                let text = if datum.value.display.is_empty() {
                    datum.value.canonical.as_str()
                } else {
                    datum.value.display.as_str()
                };
                // Keep the original quantity for editing and exchange. Imported
                // computed cells use the same precision on canvas as native ones.
                let compact = if datum.origin == crate::StoichiometryValueOrigin::Imported
                    && !datum.is_edited
                    && datum.value.unit.is_some()
                    && !datum.is_read_only
                {
                    datum
                        .value
                        .canonical
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .map(crate::stoichiometry::grid_number_display)
                } else {
                    None
                };
                let text = compact.as_deref().unwrap_or(text);
                let rendered = match datum.value.unit.as_deref() {
                    Some(unit) if !unit.is_empty() && !text.is_empty() => {
                        format!("{text} {unit}")
                    }
                    _ => text.to_string(),
                };
                push_stoichiometry_text(
                    out,
                    object,
                    cell_x + component.width * 0.5,
                    y + row.height * 0.55,
                    component.width,
                    &rendered,
                    datum.is_edited || datum.origin == crate::StoichiometryValueOrigin::Authored,
                    "middle",
                    grid,
                );
            }
            cell_x += component.width;
        }
        y += row.height;
        push_stoichiometry_line(
            out,
            object,
            Point::new(tx, y),
            Point::new(tx + total_width, y),
            grid,
        );
    }
}

fn push_stoichiometry_line(
    out: &mut Vec<RenderPrimitive>,
    object: &SceneObject,
    from: Point,
    to: Point,
    grid: &crate::StoichiometryGridData,
) {
    out.push(RenderPrimitive::Line {
        role: RenderRole::DocumentGraphic,
        object_id: Some(object.id.clone()),
        bond_id: None,
        from,
        to,
        stroke: grid.style.color.clone(),
        stroke_width: grid.style.line_width,
        dash_array: Vec::new(),
    });
}

#[allow(clippy::too_many_arguments)]
fn push_stoichiometry_text(
    out: &mut Vec<RenderPrimitive>,
    object: &SceneObject,
    x: f64,
    y: f64,
    width: f64,
    text: &str,
    bold: bool,
    anchor: &str,
    grid: &crate::StoichiometryGridData,
) {
    if text.is_empty() {
        return;
    }
    let mut runs = vec![crate::LabelRun {
        text: text.to_string(),
        font_family: Some(grid.style.label_font.clone()),
        font_size: Some(grid.style.label_size),
        fill: Some(grid.style.color.clone()),
        font_weight: Some(if bold { 700 } else { 400 }),
        font_style: Some("normal".to_string()),
        underline: Some(false),
        outline: Some(false),
        shadow: Some(false),
        script: Some("normal".to_string()),
    }];
    let size = grid.style.label_size;
    let (advance, ink) =
        crate::shared_text_advance_and_ink_bounds(text, &runs, size, Some(&grid.style.label_font));
    let extent = advance.max(ink[2]) - ink[0].min(0.0);
    let available = (width - 2.0 * grid.style.margin_width).max(1.0);
    let font_size = if extent > available {
        size * available / extent
    } else {
        size
    };
    runs[0].font_size = Some(font_size);
    out.push(RenderPrimitive::Text {
        role: RenderRole::DocumentText,
        object_id: Some(object.id.clone()),
        node_id: None,
        bond_id: None,
        x,
        y,
        baseline_offset: None,
        dominant_baseline: Some("central".to_string()),
        text: text.to_string(),
        font_size,
        font_family: Some(grid.style.label_font.clone()),
        fill: Some(grid.style.color.clone()),
        text_anchor: Some(anchor.to_string()),
        line_height: None,
        preserve_lines: false,
        box_width: None,
        runs,
        rotate: 0.0,
        rotate_center: None,
    });
}

fn table_wavy_points(from: Point, to: Point, width: f64) -> Vec<Point> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length <= crate::EPSILON {
        return vec![from, to];
    }
    let wavelength = 4.0_f64.max(width * 4.0);
    let wave_count = (length / wavelength).max(1.0).round() as usize;
    let steps = wave_count * 8;
    let nx = -dy / length;
    let ny = dx / length;
    let amplitude = (width * 1.5).max(0.75);
    (0..=steps)
        .map(|index| {
            let fraction = index as f64 / steps as f64;
            let offset = (fraction * wave_count as f64 * std::f64::consts::TAU).sin() * amplitude;
            Point::new(
                from.x + dx * fraction + nx * offset,
                from.y + dy * fraction + ny * offset,
            )
        })
        .collect()
}

pub(super) fn render_tlc_plate_shape_object(
    out: &mut Vec<RenderPrimitive>,
    document: &ChemSemaDocument,
    object: &SceneObject,
    style: ShapeStyleSpec,
) {
    let Some([x, y, width, height]) = object.payload.bbox else {
        return;
    };
    if width <= crate::EPSILON || height <= crate::EPSILON {
        return;
    }
    let tx = object.transform.translate[0] + x;
    let ty = object.transform.translate[1] + y;
    let rotate = object.transform.rotate;
    let rotate_center =
        (rotate.abs() > crate::EPSILON).then_some(Point::new(tx + width * 0.5, ty + height * 0.5));
    let stroke = style
        .stroke
        .clone()
        .unwrap_or_else(|| style.base_color().to_string());
    let stroke_width = if style.stroke_width > crate::EPSILON {
        style.stroke_width
    } else {
        px_to_pt(1.0)
    };
    let dash_spacing = payload_number(&object.payload, "dashSpacing")
        .unwrap_or(crate::DEFAULT_HASH_SPACING_PT.value());
    let editing_scale = (object.meta.get("source").and_then(JsonValue::as_str) == Some("cdxml"))
        .then(|| cdxml_editing_scale(document))
        .flatten()
        .unwrap_or(1.0);
    if payload_bool(&object.payload, "showBorders").unwrap_or(true) {
        let center = Point::new(tx + width * 0.5, ty + height * 0.5);
        let points = [
            Point::new(tx, ty),
            Point::new(tx + width, ty),
            Point::new(tx + width, ty + height),
            Point::new(tx, ty + height),
        ]
        .into_iter()
        .map(|point| crate::rotate_point_around(point, center, rotate))
        .collect();
        let transparent = payload_bool(&object.payload, "transparent").unwrap_or(false);
        let alpha = payload_number(&object.payload, "alpha").unwrap_or(1.0);
        out.push(RenderPrimitive::Polygon {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object.id.clone()),
            node_id: None,
            bond_id: None,
            points,
            fill: if transparent {
                "none".to_string()
            } else {
                color_with_alpha(style.fill.as_deref().unwrap_or("#ffffff"), alpha)
            },
            stroke: stroke.clone(),
            stroke_width,
        });
    }
    let origin_fraction = payload_number(&object.payload, "originFraction").unwrap_or(0.1);
    let solvent_fraction = payload_number(&object.payload, "solventFrontFraction").unwrap_or(0.1);
    let origin_y = ty + height * (1.0 - origin_fraction);
    let solvent_y = ty + height * solvent_fraction;
    if payload_bool(&object.payload, "showOrigin").unwrap_or(true) {
        push_tlc_graphic_line(
            out,
            object,
            Point::new(tx, origin_y),
            Point::new(tx + width, origin_y),
            &stroke,
            stroke_width,
            vec![dash_spacing],
            rotate,
            rotate_center,
        );
    }
    if payload_bool(&object.payload, "showSolventFront").unwrap_or(true) {
        push_tlc_graphic_line(
            out,
            object,
            Point::new(tx, solvent_y),
            Point::new(tx + width, solvent_y),
            &stroke,
            stroke_width,
            vec![dash_spacing],
            rotate,
            rotate_center,
        );
    }
    let show_side_ticks = payload_bool(&object.payload, "showSideTicks").unwrap_or(true);
    let tick_half = 3.0 * editing_scale;
    let lanes = object
        .payload
        .extra
        .get("lanes")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    for lane in lanes {
        if !lane
            .get("visible")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true)
        {
            continue;
        }
        let offset = lane
            .get("offset")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.5);
        let lane_x = tx + width * offset;
        if show_side_ticks {
            push_tlc_graphic_line(
                out,
                object,
                Point::new(lane_x, origin_y - tick_half),
                Point::new(lane_x, origin_y + tick_half),
                &stroke,
                stroke_width,
                Vec::new(),
                rotate,
                rotate_center,
            );
        }
        for spot in lane
            .get("spots")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if !spot
                .get("visible")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true)
            {
                continue;
            }
            let rf = spot
                .get("rf")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.15);
            let spot_y = origin_y - (origin_y - solvent_y) * rf;
            let default_diameter = (width.min(height) * 0.03).clamp(4.0, 10.0);
            let spot_width = spot
                .get("width")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(default_diameter)
                .max(0.1);
            let spot_height = spot
                .get("height")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(default_diameter)
                .max(0.1);
            let spot_color = spot
                .get("color")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&stroke);
            let spot_alpha = spot
                .get("alpha")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(1.0);
            let plate_center = Point::new(tx + width * 0.5, ty + height * 0.5);
            out.push(RenderPrimitive::Ellipse {
                role: RenderRole::DocumentGraphic,
                object_id: Some(object.id.clone()),
                center: crate::rotate_point_around(
                    Point::new(lane_x, spot_y),
                    plate_center,
                    rotate,
                ),
                rx: spot_width * 0.5,
                ry: spot_height * 0.5,
                rotate,
                fill: Some(color_with_alpha(spot_color, spot_alpha)),
                stroke: None,
                stroke_width: 0.0,
                dash_array: Vec::new(),
                fill_gradient: None,
            });
            if spot
                .get("showRf")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
            {
                let label_point = crate::rotate_point_around(
                    Point::new(lane_x + spot_width * 0.5 + 2.0, spot_y),
                    plate_center,
                    rotate,
                );
                out.push(RenderPrimitive::Text {
                    role: RenderRole::DocumentText,
                    object_id: Some(object.id.clone()),
                    node_id: None,
                    bond_id: None,
                    x: label_point.x,
                    y: label_point.y,
                    baseline_offset: None,
                    dominant_baseline: Some("central".to_string()),
                    text: crate::round2(rf).to_string(),
                    font_size: payload_number(&object.payload, "labelSize").unwrap_or(10.0),
                    font_family: Some("Arial".to_string()),
                    fill: Some(stroke.clone()),
                    text_anchor: Some("start".to_string()),
                    line_height: None,
                    preserve_lines: false,
                    box_width: None,
                    runs: Vec::new(),
                    rotate,
                    rotate_center: Some(label_point),
                });
            }
        }
    }
}

pub(super) fn render_gel_electrophoresis_object(
    out: &mut Vec<RenderPrimitive>,
    object: &SceneObject,
    style: ShapeStyleSpec,
) {
    let (Some([x, y, width, height]), Some(gel)) = (
        object.payload.bbox,
        object.payload.gel_electrophoresis.as_ref(),
    ) else {
        return;
    };
    if width <= crate::EPSILON || height <= crate::EPSILON {
        return;
    }
    let tx = object.transform.translate[0] + x;
    let ty = object.transform.translate[1] + y;
    let center = Point::new(tx + width * 0.5, ty + height * 0.5);
    let rotate = object.transform.rotate;
    let stroke = if gel.color.is_empty() {
        style.base_color().to_string()
    } else {
        gel.color.clone()
    };
    let stroke_width = gel.line_width.max(0.05);
    let corners = gel
        .corners
        .unwrap_or([[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]]);
    let native_contour = gel.uses_mass_scale();
    let plate_points = gel_plate_outline(gel, corners, width, height)
        .into_iter()
        .map(|point| {
            crate::rotate_point_around(Point::new(tx + point.x, ty + point.y), center, rotate)
        })
        .collect::<Vec<_>>();
    if gel.show_borders {
        out.push(RenderPrimitive::Polygon {
            role: RenderRole::DocumentGraphic,
            object_id: Some(object.id.clone()),
            node_id: None,
            bond_id: None,
            points: plate_points,
            fill: if gel.transparent {
                "none".to_string()
            } else {
                color_with_alpha(style.fill.as_deref().unwrap_or("#ffffff"), gel.alpha)
            },
            stroke: stroke.clone(),
            stroke_width,
        });
    }
    let lanes = &gel.lanes;
    let Some(axis) = crate::gel_electrophoresis::GelAxisLayout::new(gel, ty, height) else {
        return;
    };
    for (lane_index, lane) in lanes.iter().enumerate() {
        if !lane.visible {
            continue;
        }
        let lane_x = tx + gel.lane_center(width, lane_index);
        if !lane.label_text.is_empty() {
            let label_point = crate::rotate_point_around(
                Point::new(lane_x, ty - gel.margin_width.max(2.0)),
                center,
                rotate,
            );
            out.push(RenderPrimitive::Text {
                role: RenderRole::DocumentText,
                object_id: Some(object.id.clone()),
                node_id: None,
                bond_id: None,
                x: label_point.x,
                y: label_point.y,
                baseline_offset: None,
                dominant_baseline: Some("auto".to_string()),
                text: lane.label_text.clone(),
                font_size: gel.label_size,
                font_family: Some("Arial".to_string()),
                fill: Some(stroke.clone()),
                text_anchor: Some("middle".to_string()),
                line_height: None,
                preserve_lines: false,
                box_width: None,
                runs: Vec::new(),
                rotate: rotate + gel.labels_angle,
                rotate_center: Some(label_point),
            });
        }
        for band in lane.bands.iter().filter(|band| band.visible) {
            let band_y = axis.band_y(band.value);
            let (band_width, band_height) = gel.band_size(band, width, height);
            let (half_width, half_height) = (band_width * 0.5, band_height * 0.5);
            let radius = match band.curve_type {
                0 => 0.0,
                128 => half_height.min(half_width),
                _ => continue,
            };
            let left = lane_x - half_width;
            let right = lane_x + half_width;
            let top = band_y - half_height;
            let bottom = band_y + half_height;
            let d = if native_contour {
                gel_band_capsule(left, top, right, bottom)
            } else {
                format!(
                "M {:.4} {:.4} Q {:.4} {:.4} {:.4} {:.4} L {:.4} {:.4} Q {:.4} {:.4} {:.4} {:.4} L {:.4} {:.4} Q {:.4} {:.4} {:.4} {:.4} L {:.4} {:.4} Q {:.4} {:.4} {:.4} {:.4} Z",
                left + radius, top,
                left, top, left, top + radius,
                left, bottom - radius,
                left, bottom, left + radius, bottom,
                right - radius, bottom,
                right, bottom, right, bottom - radius,
                right, top + radius,
                right, top, right - radius, top,
            )
            };
            let points = vec![
                Point::new(left, top),
                Point::new(right, top),
                Point::new(right, bottom),
                Point::new(left, bottom),
            ];
            if native_contour && band.curve_type == 0 {
                out.push(RenderPrimitive::Path {
                    role: RenderRole::DocumentGraphic,
                    object_id: Some(object.id.clone()),
                    bond_id: None,
                    d,
                    points,
                    stroke: band.color.clone(),
                    stroke_width,
                    dash_array: Vec::new(),
                    line_cap: None,
                    line_join: None,
                    rotate,
                    rotate_center: Some(center),
                });
            } else {
                out.push(RenderPrimitive::FilledPath {
                    role: RenderRole::DocumentGraphic,
                    object_id: Some(object.id.clone()),
                    node_id: None,
                    bond_id: None,
                    d,
                    points,
                    fill: color_with_alpha(&band.color, band.alpha),
                    fill_rule: None,
                    clip_path_d: None,
                    clip_rule: None,
                    rotate,
                    rotate_center: Some(center),
                });
            }
            if band.show_value {
                push_gel_scale_text(
                    out,
                    object,
                    Point::new(
                        if native_contour {
                            right
                        } else {
                            right + gel.margin_width
                        },
                        band_y,
                    ),
                    center,
                    rotate,
                    axis.band_label(band.value),
                    gel.label_size,
                    if native_contour { &band.color } else { &stroke },
                    "start",
                );
            }
        }
    }
    if let Some(axis_title) = axis.axis_title().filter(|_| gel.show_scale) {
        if !gel.show_borders {
            push_tlc_graphic_line(
                out,
                object,
                Point::new(tx, axis.y_at_fraction(0.0)),
                Point::new(tx, axis.y_at_fraction(1.0)),
                &stroke,
                stroke_width,
                Vec::new(),
                rotate,
                Some(center),
            );
        }
        for tick in 0..=10 {
            let fraction = tick as f64 / 10.0;
            let y = axis.y_at_fraction(fraction);
            let major = tick % 2 == 0;
            let tick_size = if major { 3.8 } else { 2.3 };
            push_tlc_graphic_line(
                out,
                object,
                Point::new(tx, y),
                Point::new(tx - tick_size, y),
                &stroke,
                stroke_width,
                Vec::new(),
                rotate,
                Some(center),
            );
            if major {
                push_gel_scale_text(
                    out,
                    object,
                    Point::new(tx - 5.0, y),
                    center,
                    rotate,
                    axis.tick_label(fraction),
                    gel.label_size,
                    &stroke,
                    "end",
                );
            }
        }
        let position = crate::rotate_point_around(
            Point::new(tx - gel.label_size * 2.8, axis.y_at_fraction(0.5)),
            center,
            rotate,
        );
        push_gel_scale_text(
            out,
            object,
            position,
            position,
            rotate - 90.0,
            axis_title.to_string(),
            gel.label_size,
            &stroke,
            "middle",
        );
        return;
    }
    if gel.show_scale {
        let axis_x = tx + width + gel.margin_width.max(4.0);
        push_tlc_graphic_line(
            out,
            object,
            Point::new(axis_x, ty),
            Point::new(axis_x, ty + height),
            &stroke,
            stroke_width,
            Vec::new(),
            rotate,
            Some(center),
        );
        for index in 0..=4 {
            let fraction = index as f64 / 4.0;
            let axis_y = ty + height * fraction;
            push_tlc_graphic_line(
                out,
                object,
                Point::new(axis_x, axis_y),
                Point::new(axis_x + gel.margin_width.max(3.0), axis_y),
                &stroke,
                stroke_width,
                Vec::new(),
                rotate,
                Some(center),
            );
        }
    }
}

fn gel_plate_outline(
    gel: &crate::GelElectrophoresisData,
    corners: [[f64; 2]; 4],
    width: f64,
    height: f64,
) -> Vec<Point> {
    let [tl, tr, br, bl] = corners.map(|point| Point::new(point[0], point[1]));
    let mut points = vec![tl];
    if gel.uses_mass_scale() {
        const WELL_HALF_WIDTH: f64 = 15.0;
        let depth = 7.5_f64.min(height * 0.5) / height;
        for lane in 0..gel.lanes.len() {
            let center = gel.lane_center(width, lane);
            for (x, fraction) in [
                (center - WELL_HALF_WIDTH, 0.0),
                (center - WELL_HALF_WIDTH, depth),
                (center + WELL_HALF_WIDTH, depth),
                (center + WELL_HALF_WIDTH, 0.0),
            ] {
                let edge = (x / width).clamp(0.0, 1.0);
                let top = Point::new(tl.x + (tr.x - tl.x) * edge, tl.y + (tr.y - tl.y) * edge);
                let bottom = Point::new(bl.x + (br.x - bl.x) * edge, bl.y + (br.y - bl.y) * edge);
                points.push(Point::new(
                    top.x + (bottom.x - top.x) * fraction,
                    top.y + (bottom.y - top.y) * fraction,
                ));
            }
        }
    }
    points.extend([tr, br, bl]);
    points
}

fn gel_band_capsule(left: f64, top: f64, right: f64, bottom: f64) -> String {
    const QUARTER_ELLIPSE_CONTROL: f64 = 0.552_284_749_831;
    let x_radius = 4.0_f64.min((right - left) * 0.5);
    let y_radius = (bottom - top) * 0.5;
    let center_y = (top + bottom) * 0.5;
    let left_cap = left + x_radius;
    let right_cap = right - x_radius;
    let left_control = left_cap - x_radius * QUARTER_ELLIPSE_CONTROL;
    let right_control = right_cap + x_radius * QUARTER_ELLIPSE_CONTROL;
    let high_control = center_y - y_radius * QUARTER_ELLIPSE_CONTROL;
    let low_control = center_y + y_radius * QUARTER_ELLIPSE_CONTROL;
    format!(
        "M {left:.4} {center_y:.4} \
         C {left:.4} {high_control:.4} {left_control:.4} {top:.4} {left_cap:.4} {top:.4} \
         L {right_cap:.4} {top:.4} \
         C {right_control:.4} {top:.4} {right:.4} {high_control:.4} {right:.4} {center_y:.4} \
         C {right:.4} {low_control:.4} {right_control:.4} {bottom:.4} {right_cap:.4} {bottom:.4} \
         L {left_cap:.4} {bottom:.4} \
         C {left_control:.4} {bottom:.4} {left:.4} {low_control:.4} {left:.4} {center_y:.4} Z"
    )
}

fn color_with_alpha(color: &str, alpha: f64) -> String {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha >= 0.999 {
        return color.to_string();
    }
    let hex = color.strip_prefix('#').unwrap_or(color);
    if hex.len() == 6 {
        let parsed = u32::from_str_radix(hex, 16).ok();
        if let Some(value) = parsed {
            return format!(
                "rgba({},{},{},{:.4})",
                (value >> 16) & 0xff,
                (value >> 8) & 0xff,
                value & 0xff,
                alpha
            );
        }
    }
    color.to_string()
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn push_gel_scale_text(
    out: &mut Vec<RenderPrimitive>,
    object: &SceneObject,
    point: Point,
    center: Point,
    rotate: f64,
    text: String,
    font_size: f64,
    stroke: &str,
    anchor: &str,
) {
    let point = crate::rotate_point_around(point, center, rotate);
    out.push(RenderPrimitive::Text {
        role: RenderRole::DocumentText,
        object_id: Some(object.id.clone()),
        node_id: None,
        bond_id: None,
        x: point.x,
        y: point.y,
        baseline_offset: None,
        dominant_baseline: Some("central".to_string()),
        text,
        font_size,
        font_family: Some("Arial".to_string()),
        fill: Some(stroke.to_string()),
        text_anchor: Some(anchor.to_string()),
        line_height: None,
        preserve_lines: false,
        box_width: None,
        runs: Vec::new(),
        rotate,
        rotate_center: Some(point),
    });
}

pub(super) fn push_tlc_graphic_line(
    out: &mut Vec<RenderPrimitive>,
    object: &SceneObject,
    from: Point,
    to: Point,
    stroke: &str,
    stroke_width: f64,
    dash_array: Vec<f64>,
    rotate: f64,
    rotate_center: Option<Point>,
) {
    let points = vec![from, to];
    let d = format!("M {:.4} {:.4} L {:.4} {:.4}", from.x, from.y, to.x, to.y);
    out.push(RenderPrimitive::Path {
        role: RenderRole::DocumentGraphic,
        object_id: Some(object.id.clone()),
        bond_id: None,
        d,
        points,
        stroke: stroke.to_string(),
        stroke_width,
        dash_array,
        line_cap: Some("butt".to_string()),
        line_join: Some("miter".to_string()),
        rotate,
        rotate_center,
    });
}

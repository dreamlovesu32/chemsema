use super::*;

impl Engine {
    pub fn tlc_spot_hit_test(&self, point: Point) -> Option<TlcSpotHit> {
        let mut best: Option<(f64, TlcSpotHit)> = None;
        for object in self.state.document.visible_unlocked_scene_objects() {
            if let Some(geometry) = tlc_plate_geometry(object) {
                for (lane_index, lane_x) in geometry.lane_centers.iter().enumerate() {
                    let Some(Some(spots)) = geometry.spots.get(lane_index) else {
                        continue;
                    };
                    for (spot_index, rf) in spots.iter().enumerate() {
                        let Some(rf) = rf else {
                            continue;
                        };
                        let local_center = Point::new(
                            *lane_x,
                            geometry.origin_y - (geometry.origin_y - geometry.solvent_y) * *rf,
                        );
                        let center = crate::rotate_point_around(
                            local_center,
                            geometry.center,
                            geometry.rotate,
                        );
                        let distance = center.distance(point);
                        if distance > geometry.spot_radius + px_to_pt(6.0) {
                            continue;
                        }
                        let hit = TlcSpotHit {
                            object_id: object.id.clone(),
                            lane_index,
                            spot_index,
                            rf: round2(*rf),
                            value_kind: "rf".to_string(),
                            center,
                            guide_points: tlc_lane_guide_points(&geometry, lane_index),
                        };
                        match &best {
                            Some((best_distance, _)) if *best_distance <= distance => {}
                            _ => best = Some((distance, hit)),
                        }
                    }
                }
            }
            if let Some(geometry) = gel_plate_geometry(object) {
                for (lane_index, bands) in geometry.bands.iter().enumerate() {
                    let Some(bands) = bands else {
                        continue;
                    };
                    let Some(&lane_x) = geometry.lane_centers.get(lane_index) else {
                        continue;
                    };
                    for (spot_index, band) in bands.iter().enumerate() {
                        if !band.visible {
                            continue;
                        }
                        let local_center = Point::new(lane_x, geometry.axis.band_y(band.value));
                        let center = crate::rotate_point_around(
                            local_center,
                            geometry.center,
                            geometry.rotate,
                        );
                        let distance = center.distance(point);
                        if distance > band.width.max(band.height) * 0.5 + px_to_pt(6.0) {
                            continue;
                        }
                        let hit = TlcSpotHit {
                            object_id: object.id.clone(),
                            lane_index,
                            spot_index,
                            rf: round2(band.value),
                            value_kind: "band-value".to_string(),
                            center,
                            guide_points: gel_lane_guide_points(&geometry, lane_index),
                        };
                        match &best {
                            Some((best_distance, _)) if *best_distance <= distance => {}
                            _ => best = Some((distance, hit)),
                        }
                    }
                }
            }
        }
        best.map(|(_, hit)| hit)
    }

    pub fn begin_tlc_spot_drag(&mut self, point: Point) -> Option<TlcSpotHit> {
        let hit = self.tlc_spot_hit_test(point)?;
        self.tlc_spot_drag = Some(TlcSpotDragState {
            hit: hit.clone(),
            preview: None,
        });
        Some(hit)
    }

    pub fn update_tlc_spot_drag(&mut self, point: Point) -> Option<TlcSpotHit> {
        let drag = self.tlc_spot_drag.as_ref()?;
        let mut preview = self
            .state
            .document
            .find_scene_object(&drag.hit.object_id)?
            .clone();
        let hit = Self::update_tlc_spot_to_point(
            &mut preview,
            drag.hit.lane_index,
            drag.hit.spot_index,
            point,
        )?;
        self.tlc_spot_drag.as_mut()?.preview = Some(preview);
        Some(hit)
    }

    pub fn finish_tlc_spot_drag(&mut self, point: Point) -> Option<TlcSpotHit> {
        let hit = self.update_tlc_spot_drag(point);
        let drag = self.tlc_spot_drag.take()?;
        let hit = hit?;
        if hit.rf == drag.hit.rf {
            self.last_command_result = Some(self.unchanged_command_result());
            return Some(drag.hit);
        }
        let preview = drag.preview?;
        let command = EditorCommand::MoveChromatographyMark {
            object_id: hit.object_id.clone(),
            lane_index: hit.lane_index,
            spot_index: hit.spot_index,
            before_value: drag.hit.rf,
        };
        let changed = self.with_command(command, |engine| {
            engine.push_undo_snapshot();
            let Some(object) = engine.state.document.find_scene_object_mut(&hit.object_id) else {
                return false;
            };
            *object = preview;
            true
        });
        changed.then_some(hit)
    }

    pub(super) fn chromatography_preview_object(&self) -> Option<&SceneObject> {
        self.tlc_spot_drag.as_ref()?.preview.as_ref()
    }

    pub fn tlc_lane_guide_hit_test(&self, point: Point) -> Option<TlcSpotHit> {
        if self.tlc_spot_hit_test(point).is_some() {
            return None;
        }
        for object in self.state.document.visible_unlocked_scene_objects() {
            if let Some(geometry) = tlc_plate_geometry(object) {
                for (lane_index, spots) in geometry.spots.iter().enumerate() {
                    let Some(spots) = spots else {
                        continue;
                    };
                    let guide_points = tlc_lane_guide_points(&geometry, lane_index);
                    if !point_in_polygon(point, &guide_points) {
                        continue;
                    }
                    let rf = spots.iter().flatten().copied().next().unwrap_or(0.15);
                    let lane_x = *geometry.lane_centers.get(lane_index)?;
                    let local_center = Point::new(
                        lane_x,
                        geometry.origin_y - (geometry.origin_y - geometry.solvent_y) * rf,
                    );
                    return Some(TlcSpotHit {
                        object_id: object.id.clone(),
                        lane_index,
                        spot_index: 0,
                        rf: round2(rf),
                        value_kind: "rf".to_string(),
                        center: crate::rotate_point_around(
                            local_center,
                            geometry.center,
                            geometry.rotate,
                        ),
                        guide_points,
                    });
                }
            }
            if let Some(geometry) = gel_plate_geometry(object) {
                for (lane_index, bands) in geometry.bands.iter().enumerate() {
                    let Some(bands) = bands else {
                        continue;
                    };
                    let guide_points = gel_lane_guide_points(&geometry, lane_index);
                    if !point_in_polygon(point, &guide_points) {
                        continue;
                    }
                    let value = bands
                        .iter()
                        .find(|band| band.visible)
                        .map(|band| band.value)
                        .unwrap_or_else(|| {
                            geometry.axis.value_at_y(geometry.axis.y_at_fraction(0.5))
                        });
                    let local_center = Point::new(
                        *geometry.lane_centers.get(lane_index)?,
                        geometry.axis.band_y(value),
                    );
                    return Some(TlcSpotHit {
                        object_id: object.id.clone(),
                        lane_index,
                        spot_index: 0,
                        rf: round2(value),
                        value_kind: "band-value".to_string(),
                        center: crate::rotate_point_around(
                            local_center,
                            geometry.center,
                            geometry.rotate,
                        ),
                        guide_points,
                    });
                }
            }
        }
        None
    }

    fn update_tlc_spot_to_point(
        object: &mut SceneObject,
        lane_index: usize,
        spot_index: usize,
        point: Point,
    ) -> Option<TlcSpotHit> {
        if object.payload.gel_electrophoresis.is_some() {
            let geometry = gel_plate_geometry(object)?;
            let local_point = crate::rotate_point_around(point, geometry.center, -geometry.rotate);
            let value = geometry.axis.value_at_y(local_point.y);
            let lane_x = *geometry.lane_centers.get(lane_index)?;
            object
                .payload
                .gel_electrophoresis
                .as_mut()?
                .lanes
                .get_mut(lane_index)?
                .bands
                .get_mut(spot_index)?
                .value = round2(value);
            let local_center = Point::new(lane_x, geometry.axis.band_y(value));
            return Some(TlcSpotHit {
                object_id: object.id.clone(),
                lane_index,
                spot_index,
                rf: round2(value),
                value_kind: "band-value".to_string(),
                center: crate::rotate_point_around(local_center, geometry.center, geometry.rotate),
                guide_points: gel_lane_guide_points(&geometry, lane_index),
            });
        }
        let geometry = tlc_plate_geometry(object)?;
        let local_point = crate::rotate_point_around(point, geometry.center, -geometry.rotate);
        let denominator = (geometry.origin_y - geometry.solvent_y).abs();
        if denominator <= crate::EPSILON {
            return None;
        }
        let rf = ((geometry.origin_y - local_point.y) / (geometry.origin_y - geometry.solvent_y))
            .clamp(0.0, 1.0);
        let lanes = object.payload.extra.get_mut("lanes")?.as_array_mut()?;
        let lane = lanes.get_mut(lane_index)?.as_object_mut()?;
        let spots = lane.get_mut("spots")?.as_array_mut()?;
        let spot = spots.get_mut(spot_index)?.as_object_mut()?;
        spot.insert("rf".to_string(), json!(round2(rf)));
        let lane_x = *geometry.lane_centers.get(lane_index)?;
        let local_center = Point::new(
            lane_x,
            geometry.origin_y - (geometry.origin_y - geometry.solvent_y) * rf,
        );
        Some(TlcSpotHit {
            object_id: object.id.clone(),
            lane_index,
            spot_index,
            rf: round2(rf),
            value_kind: "rf".to_string(),
            center: crate::rotate_point_around(local_center, geometry.center, geometry.rotate),
            guide_points: tlc_lane_guide_points(&geometry, lane_index),
        })
    }
}

#[derive(Debug, Clone)]
struct GelBandGeometry {
    value: f64,
    width: f64,
    height: f64,
    visible: bool,
}

#[derive(Debug, Clone)]
struct GelPlateGeometry {
    center: Point,
    rotate: f64,
    left: f64,
    right: f64,
    top: f64,
    height: f64,
    axis: crate::gel_electrophoresis::GelAxisLayout,
    lane_centers: Vec<f64>,
    bands: Vec<Option<Vec<GelBandGeometry>>>,
}

fn gel_plate_geometry(object: &SceneObject) -> Option<GelPlateGeometry> {
    let [x, y, width, height] = object.payload.bbox?;
    let gel = object.payload.gel_electrophoresis.as_ref()?;
    if width <= crate::EPSILON || height <= crate::EPSILON {
        return None;
    }
    let left = object.transform.translate[0] + x;
    let top = object.transform.translate[1] + y;
    let axis = crate::gel_electrophoresis::GelAxisLayout::new(gel, top, height)?;
    let lane_centers = (0..gel.lanes.len())
        .map(|index| left + gel.lane_center(width, index))
        .collect();
    let bands = gel
        .lanes
        .iter()
        .map(|lane| {
            lane.visible.then(|| {
                lane.bands
                    .iter()
                    .map(|band| {
                        let (band_width, band_height) = gel.band_size(band, width, height);
                        GelBandGeometry {
                            value: band.value,
                            width: band_width,
                            height: band_height,
                            visible: band.visible,
                        }
                    })
                    .collect()
            })
        })
        .collect();
    Some(GelPlateGeometry {
        center: Point::new(left + width * 0.5, top + height * 0.5),
        rotate: object.transform.rotate,
        left,
        right: left + width,
        top,
        height,
        axis,
        lane_centers,
        bands,
    })
}

fn gel_lane_guide_points(geometry: &GelPlateGeometry, lane_index: usize) -> Vec<Point> {
    let Some(&lane_x) = geometry.lane_centers.get(lane_index) else {
        return Vec::new();
    };
    let left = if lane_index == 0 {
        (geometry.left + lane_x) * 0.5
    } else {
        (geometry.lane_centers[lane_index - 1] + lane_x) * 0.5
    };
    let right = if lane_index + 1 == geometry.lane_centers.len() {
        (lane_x + geometry.right) * 0.5
    } else {
        (lane_x + geometry.lane_centers[lane_index + 1]) * 0.5
    };
    [
        Point::new(left, geometry.top),
        Point::new(right, geometry.top),
        Point::new(right, geometry.top + geometry.height),
        Point::new(left, geometry.top + geometry.height),
    ]
    .into_iter()
    .map(|point| crate::rotate_point_around(point, geometry.center, geometry.rotate))
    .collect()
}

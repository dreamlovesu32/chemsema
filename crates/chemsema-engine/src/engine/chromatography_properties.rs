use super::*;
use serde_json::Map;

const TLC_FLAGS: [&str; 4] = [
    "showOrigin",
    "showSolventFront",
    "showBorders",
    "showSideTicks",
];
const TLC_FRACTIONS: [&str; 2] = ["originFraction", "solventFrontFraction"];

// Work in display fractions so log scales and descending axes use the same
// spacing rule. Do not move any existing experimental measurement.
fn free_mark_fraction(mut occupied: Vec<f64>) -> Option<f64> {
    if occupied.iter().any(|x| !x.is_finite()) {
        return None;
    }
    occupied.extend([0.0, 1.0]);
    occupied.sort_by(f64::total_cmp);
    let gap = occupied
        .windows(2)
        .filter(|p| p[0] >= 0.0 && p[1] <= 1.0)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))?;
    let middle = (gap[0] + gap[1]) * 0.5;
    (middle > gap[0] && middle < gap[1]).then_some(middle)
}

impl Engine {
    /// Suggest a position in an uncommitted property dialog. This operation
    /// never enters history and never relies on a stale document scale.
    pub fn suggest_chromatography_value(
        kind: &str,
        draft: &JsonValue,
        lane_index: usize,
    ) -> Option<f64> {
        let lane = draft.get("lanes")?.get(lane_index)?;
        match kind {
            "gel" => {
                let gel = crate::GelElectrophoresisData {
                    start_range: draft.get("startRange")?.as_f64()?,
                    end_range: draft.get("endRange")?.as_f64()?,
                    unit_id: draft.get("unitId")?.as_i64()?.try_into().ok()?,
                    ..Default::default()
                };
                let axis = crate::gel_electrophoresis::GelAxisLayout::new(&gel, 0.0, 1.0)?;
                let occupied = lane
                    .get("bands")?
                    .as_array()?
                    .iter()
                    .map(|band| Some(axis.band_fraction(band.get("value")?.as_f64()?)))
                    .collect::<Option<Vec<_>>>()?;
                let value = axis.value_at_band_fraction(free_mark_fraction(occupied)?);
                value.is_finite().then_some(value)
            }
            "tlc" => {
                let spots = lane.get("spots")?.as_array()?;
                if spots.is_empty() {
                    return Some(0.15);
                }
                free_mark_fraction(
                    spots
                        .iter()
                        .map(|s| s.get("rf")?.as_f64())
                        .collect::<Option<Vec<_>>>()?,
                )
            }
            _ => None,
        }
    }

    pub(super) fn chromatography_dialog_spec(&self, object: &SceneObject) -> Option<JsonValue> {
        let (kind, title, data, lane_template, mark_template) =
            if let Some(gel) = object.payload.gel_electrophoresis.as_ref() {
                let midpoint = crate::gel_electrophoresis::GelAxisLayout::new(gel, 0.0, 1.0)?
                    .value_at_band_fraction(0.5);
                (
                    "gel",
                    "Gel Electrophoresis Properties",
                    serde_json::to_value(gel).ok()?,
                    json!({"id": "", "labelText": "", "visible": true, "bands": []}),
                    json!({"id": "", "value": midpoint, "width": 12,
                        "height": 3, "color": gel.color, "visible": true}),
                )
            } else if is_tlc_plate(object) {
                (
                    "tlc",
                    "TLC Plate Properties",
                    JsonValue::Object(tlc_properties(object)),
                    json!({"offset": null, "visible": true, "spots": []}),
                    json!({"rf": 0.15, "visible": true, "showRf": false}),
                )
            } else {
                return None;
            };
        let style = object
            .style_ref
            .as_ref()
            .and_then(|id| self.state.document.styles.get(id));
        let default_color = mark_template
            .get("color")
            .and_then(JsonValue::as_str)
            .or_else(|| style?.get("stroke")?.as_str())
            .or_else(|| style?.get("fill")?.as_str())
            .unwrap_or("#000000");
        Some(
            json!({"defaultMarkColor": default_color, "kind": kind, "title": title, "objectId": object.id, "data": data,
            "laneTemplate": lane_template, "markTemplate": mark_template}),
        )
    }

    pub(super) fn set_chromatography_properties_direct(
        &mut self,
        object_id: &str,
        properties: JsonValue,
    ) -> bool {
        if !self
            .state
            .document
            .visible_unlocked_scene_objects()
            .iter()
            .any(|object| object.id == object_id)
        {
            return false;
        }
        let Some(object) = self.state.document.find_scene_object(object_id) else {
            return false;
        };
        // Both the dialog and external command callers use this boundary.
        // Reject invalid paint before assigning IDs or recording any history.
        let key = if object.payload.gel_electrophoresis.is_some() {
            "bands"
        } else {
            "spots"
        };
        for lane in properties
            .get("lanes")
            .and_then(JsonValue::as_array)
            .into_iter()
            .flatten()
        {
            for mark in lane
                .get(key)
                .and_then(JsonValue::as_array)
                .into_iter()
                .flatten()
            {
                if mark
                    .get("alpha")
                    .is_some_and(|v| !v.as_f64().is_some_and(|a| (0.0..=1.0).contains(&a)))
                    || mark.get("color").is_some_and(|v| {
                        !v.as_str().is_some_and(|c| {
                            c.strip_prefix('#').is_some_and(|hex| {
                                matches!(hex.len(), 3 | 6)
                                    && hex.bytes().all(|b| b.is_ascii_hexdigit())
                            })
                        })
                    })
                {
                    return false;
                }
            }
        }
        let mut payload = object.payload.clone();
        if let Some(original) = object.payload.gel_electrophoresis.as_ref() {
            let Ok(mut edited) =
                serde_json::from_value::<crate::GelElectrophoresisData>(properties)
            else {
                return false;
            };
            assign_gel_ids(&mut edited);
            if edited.validate().is_err()
                || edited
                    .lanes
                    .iter()
                    .flat_map(|lane| &lane.bands)
                    .any(|band| {
                        let range = edited.start_range.min(edited.end_range)
                            ..=edited.start_range.max(edited.end_range);
                        !range.contains(&band.value)
                            && !original
                                .lanes
                                .iter()
                                .flat_map(|lane| &lane.bands)
                                .any(|prior| {
                                    prior.id == band.id
                                        && prior.value == band.value
                                        && edited.start_range == original.start_range
                                        && edited.end_range == original.end_range
                                })
                    })
                || &edited == original
            {
                return false;
            }
            payload.gel_electrophoresis = Some(edited);
        } else if is_tlc_plate(object) {
            let JsonValue::Object(mut edited) = properties else {
                return false;
            };
            let current = tlc_properties(object);
            let Some(lanes) = edited.get_mut("lanes").and_then(JsonValue::as_array_mut) else {
                return false;
            };
            if !validate_tlc_lanes(lanes) {
                return false;
            }
            let fractions = TLC_FRACTIONS.map(|key| edited.get(key).and_then(JsonValue::as_f64));
            let [Some(origin), Some(front)] = fractions else {
                return false;
            };
            if origin < 0.0
                || front < 0.0
                || origin + front >= 1.0
                || TLC_FLAGS
                    .iter()
                    .any(|key| edited.get(*key).and_then(JsonValue::as_bool).is_none())
            {
                return false;
            }
            let mut changed = false;
            for key in TLC_FLAGS.into_iter().chain(TLC_FRACTIONS).chain(["lanes"]) {
                if edited.get(key) != current.get(key) {
                    if let Some(value) = edited.remove(key) {
                        payload.extra.insert(key.to_string(), value);
                        changed = true;
                    }
                }
            }
            if !changed {
                return false;
            }
        } else {
            return false;
        }
        self.push_undo_snapshot();
        self.state
            .document
            .find_scene_object_mut(object_id)
            .expect("validated chromatography object")
            .payload = payload;
        self.clear_interaction();
        true
    }
}

fn is_tlc_plate(object: &SceneObject) -> bool {
    object.payload.extra.get("kind").and_then(JsonValue::as_str) == Some("tlcPlate")
}

fn tlc_properties(object: &SceneObject) -> Map<String, JsonValue> {
    let extra = &object.payload.extra;
    TLC_FLAGS
        .into_iter()
        .map(|key| {
            (
                key.to_string(),
                json!(extra.get(key).and_then(JsonValue::as_bool).unwrap_or(true)),
            )
        })
        .chain(TLC_FRACTIONS.into_iter().map(|key| {
            (
                key.to_string(),
                json!(extra.get(key).and_then(JsonValue::as_f64).unwrap_or(0.1)),
            )
        }))
        .chain([(
            "lanes".to_string(),
            extra.get("lanes").cloned().unwrap_or_else(|| json!([])),
        )])
        .collect()
}

fn validate_tlc_lanes(lanes: &mut [JsonValue]) -> bool {
    let mut offsets = vec![0.0, 1.0];
    let mut automatic = Vec::new();
    for (index, lane) in lanes.iter().enumerate() {
        let Some(lane) = lane.as_object() else {
            return false;
        };
        match lane.get("offset") {
            None | Some(JsonValue::Null) => automatic.push(index),
            Some(value) => match value.as_f64() {
                Some(offset) if (0.0..=1.0).contains(&offset) => offsets.push(offset),
                _ => return false,
            },
        }
        if lane.get("visible").is_some_and(|value| !value.is_boolean()) {
            return false;
        }
        let Some(spots) = lane.get("spots").and_then(JsonValue::as_array) else {
            return false;
        };
        if spots.iter().any(|spot| {
            !spot
                .get("rf")
                .and_then(JsonValue::as_f64)
                .is_some_and(|rf| (0.0..=1.0).contains(&rf))
                || ["width", "height"].iter().any(|field| {
                    spot.get(*field)
                        .is_some_and(|value| !value.as_f64().is_some_and(|size| size > 0.0))
                })
                || ["visible", "showRf"]
                    .iter()
                    .any(|field| spot.get(*field).is_some_and(|value| !value.is_boolean()))
        }) {
            return false;
        }
    }
    offsets.sort_by(f64::total_cmp);
    for index in automatic {
        let Some((slot, gap)) = offsets
            .windows(2)
            .enumerate()
            .max_by(|(_, a), (_, b)| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        else {
            return false;
        };
        let offset = (gap[0] + gap[1]) * 0.5;
        lanes[index]["offset"] = json!(offset);
        offsets.insert(slot + 1, offset);
    }
    true
}

fn assign_gel_ids(gel: &mut crate::GelElectrophoresisData) {
    let mut used: BTreeSet<String> = gel
        .lanes
        .iter()
        .flat_map(|lane| std::iter::once(&lane.id).chain(lane.bands.iter().map(|band| &band.id)))
        .filter(|id| !id.is_empty())
        .cloned()
        .collect();
    let mut sequence = 1;
    let mut assign = |id: &mut String, prefix| {
        if id.is_empty() {
            loop {
                let candidate = format!("{prefix}_{sequence}");
                sequence += 1;
                if used.insert(candidate.clone()) {
                    *id = candidate;
                    break;
                }
            }
        }
    };
    for lane in &mut gel.lanes {
        assign(&mut lane.id, "lane");
        for band in &mut lane.bands {
            assign(&mut band.id, "band");
        }
    }
}

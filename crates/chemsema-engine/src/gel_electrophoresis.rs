use serde::{Deserialize, Serialize};

/// Native, editable gel-electrophoresis plate data. Geometry is local to the
/// owning scene object's `bbox`; `corners` preserves ChemDraw quadrilaterals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GelElectrophoresisData {
    #[serde(default)]
    pub lanes: Vec<GelLane>,
    #[serde(default)]
    pub start_range: f64,
    #[serde(default = "default_end_range")]
    pub end_range: f64,
    #[serde(default)]
    pub unit_id: i32,
    #[serde(default)]
    pub show_scale: bool,
    #[serde(default = "default_true")]
    pub show_borders: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_line_width")]
    pub line_width: f64,
    #[serde(default = "default_bold_width")]
    pub bold_width: f64,
    /// CDXML axis layout value retained for interchange.
    #[serde(default = "default_axis_width")]
    pub axis_width: f64,
    #[serde(default = "default_margin_width")]
    pub margin_width: f64,
    #[serde(default = "default_hash_spacing")]
    pub hash_spacing: f64,
    #[serde(default = "default_label_font")]
    pub label_font: i32,
    #[serde(default = "default_label_size")]
    pub label_size: f64,
    #[serde(default)]
    pub label_face: i32,
    #[serde(default)]
    pub labels_angle: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label_text: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_alpha")]
    pub alpha: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<[[f64; 2]; 4]>,
}

impl Default for GelElectrophoresisData {
    fn default() -> Self {
        Self {
            lanes: Vec::new(),
            start_range: 0.0,
            end_range: default_end_range(),
            unit_id: 0,
            show_scale: false,
            show_borders: true,
            transparent: false,
            line_width: default_line_width(),
            bold_width: default_bold_width(),
            axis_width: default_axis_width(),
            margin_width: default_margin_width(),
            hash_spacing: default_hash_spacing(),
            label_font: default_label_font(),
            label_size: default_label_size(),
            label_face: 0,
            labels_angle: 0.0,
            label_text: String::new(),
            color: default_color(),
            alpha: default_alpha(),
            corners: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GelLane {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label_text: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub bands: Vec<GelBand>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GelBand {
    pub id: String,
    pub value: f64,
    #[serde(default = "default_band_width")]
    pub width: f64,
    #[serde(default = "default_band_height")]
    pub height: f64,
    #[serde(default = "default_curve_type")]
    pub curve_type: i32,
    #[serde(default)]
    pub show_value: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_alpha")]
    pub alpha: f64,
    #[serde(default)]
    pub z_index: i32,
}

impl GelElectrophoresisData {
    pub(crate) fn uses_mass_scale(&self) -> bool {
        (1..=3).contains(&self.unit_id) && self.start_range > 0.0 && self.end_range > 0.0
    }

    pub(crate) fn lane_center(&self, width: f64, index: usize) -> f64 {
        const NATIVE_OUTER_MARGIN: f64 = 20.0;
        let count = self.lanes.len() as f64;
        if self.uses_mass_scale() && width > 2.0 * NATIVE_OUTER_MARGIN {
            NATIVE_OUTER_MARGIN + (index as f64 + 0.5) * (width - 2.0 * NATIVE_OUTER_MARGIN) / count
        } else {
            width * (index as f64 + 1.0) / (count + 1.0)
        }
    }

    pub(crate) fn band_size(&self, band: &GelBand, width: f64, height: f64) -> (f64, f64) {
        if self.uses_mass_scale() {
            (
                (band.width + 1.0).min(width),
                (band.height + 1.0).min(height),
            )
        } else {
            (
                band.width.min(width / (self.lanes.len() as f64 + 1.0)),
                band.height.min(height),
            )
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if ![
            self.start_range,
            self.end_range,
            self.line_width,
            self.bold_width,
            self.axis_width,
            self.margin_width,
            self.hash_spacing,
            self.label_size,
            self.labels_angle,
            self.alpha,
        ]
        .into_iter()
        .all(f64::is_finite)
            || self.line_width < 0.0
            || self.label_size <= 0.0
        {
            return Err("gel plate contains invalid numeric style values".to_string());
        }
        if (self.end_range - self.start_range).abs() <= crate::EPSILON {
            return Err("gel plate range must have non-zero extent".to_string());
        }
        let mut ids = std::collections::BTreeSet::new();
        for lane in &self.lanes {
            if lane.id.is_empty() || !ids.insert(lane.id.as_str()) {
                return Err("gel lane ids must be non-empty and unique".to_string());
            }
            for band in &lane.bands {
                if band.id.is_empty() || !ids.insert(band.id.as_str()) {
                    return Err("gel band ids must be non-empty and unique".to_string());
                }
                if ![band.value, band.width, band.height, band.alpha]
                    .into_iter()
                    .all(f64::is_finite)
                    || band.width <= 0.0
                    || band.height <= 0.0
                {
                    return Err(format!("gel band '{}' has invalid geometry", band.id));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GelAxisLayout {
    unit: i32,
    scale_start: f64,
    scale_end: f64,
    logarithmic: bool,
    top: f64,
    bottom: f64,
}

impl GelAxisLayout {
    pub(crate) fn new(gel: &GelElectrophoresisData, top: f64, height: f64) -> Option<Self> {
        let unit = gel.unit_id;
        if !(0..=3).contains(&unit) || (gel.end_range - gel.start_range).abs() <= crate::EPSILON {
            return None;
        }
        let logarithmic = gel.uses_mass_scale();
        let (scale_start, scale_end, top, bottom) = if logarithmic {
            let margin_scale = (height / 35.0).min(1.0);
            (
                gel.start_range.log10(),
                gel.end_range.log10(),
                top + 7.5 * margin_scale,
                top + height - 10.0 * margin_scale,
            )
        } else {
            (gel.start_range, gel.end_range, top, top + height)
        };
        if !scale_start.is_finite() || !scale_end.is_finite() || scale_start == scale_end {
            return None;
        }
        Some(Self {
            unit,
            scale_start,
            scale_end,
            logarithmic,
            top,
            bottom,
        })
    }

    pub(crate) fn band_fraction(self, value: f64) -> f64 {
        let scaled = if self.logarithmic {
            value.max(f64::MIN_POSITIVE).log10()
        } else {
            value
        };
        ((scaled - self.scale_start) / (self.scale_end - self.scale_start)).clamp(0.0, 1.0)
    }

    fn scale_at(self, fraction_from_top: f64) -> f64 {
        let fraction = self.axis_fraction(fraction_from_top);
        self.scale_start * (1.0 - fraction) + self.scale_end * fraction
    }

    fn axis_fraction(self, fraction_from_top: f64) -> f64 {
        if self.unit == 3 && !self.logarithmic {
            fraction_from_top
        } else {
            1.0 - fraction_from_top
        }
    }

    pub(crate) fn y_at_fraction(self, fraction_from_top: f64) -> f64 {
        self.top + (self.bottom - self.top) * fraction_from_top
    }

    pub(crate) fn band_y(self, value: f64) -> f64 {
        let fraction = self.band_fraction(value);
        self.y_at_fraction(self.axis_fraction(fraction))
    }

    pub(crate) fn value_at_band_fraction(self, fraction: f64) -> f64 {
        let scale = self.scale_start * (1.0 - fraction) + self.scale_end * fraction;
        if self.logarithmic {
            10.0_f64.powf(scale)
        } else {
            scale
        }
    }

    pub(crate) fn value_at_y(self, y: f64) -> f64 {
        let fraction = ((y - self.top) / (self.bottom - self.top)).clamp(0.0, 1.0);
        self.value_at_band_fraction(self.axis_fraction(fraction))
    }

    pub(crate) fn axis_title(self) -> Option<&'static str> {
        if !self.logarithmic {
            return None;
        }
        match self.unit {
            1 => Some("log(Mass/kDa)"),
            2 => Some("Mass(kDa)"),
            3 => Some("Distance"),
            _ => None,
        }
    }

    pub(crate) fn tick_label(self, fraction_from_top: f64) -> String {
        let scale = self.scale_at(fraction_from_top);
        match self.unit {
            1 => format!("{scale:.2}"),
            2 => {
                let value = 10.0_f64.powf(scale);
                if value >= 10.0 {
                    format!("{value:.0}")
                } else {
                    crate::round2(value).to_string()
                }
            }
            3 => format!("{fraction_from_top:.2}"),
            _ => String::new(),
        }
    }

    pub(crate) fn band_label(self, value: f64) -> String {
        let text = crate::round2(value).to_string();
        if !self.logarithmic || value <= 0.0 {
            return text;
        }
        match self.unit {
            1 => format!("{:.2}", value.log10()),
            2 => format!("{text} kDa"),
            3 => format!("{:.2}", 1.0 - self.band_fraction(value)),
            _ => text,
        }
    }
}

const fn default_true() -> bool {
    true
}
const fn default_end_range() -> f64 {
    1.0
}
const fn default_line_width() -> f64 {
    0.75
}
const fn default_bold_width() -> f64 {
    1.5
}
const fn default_axis_width() -> f64 {
    0.75
}
const fn default_margin_width() -> f64 {
    2.0
}
const fn default_hash_spacing() -> f64 {
    2.7
}
const fn default_label_font() -> i32 {
    3
}
const fn default_label_size() -> f64 {
    10.0
}
fn default_color() -> String {
    "#000000".to_string()
}
const fn default_alpha() -> f64 {
    1.0
}
const fn default_band_width() -> f64 {
    18.0
}
const fn default_band_height() -> f64 {
    3.0
}
const fn default_curve_type() -> i32 {
    128
}

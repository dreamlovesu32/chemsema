use super::*;
use crate::{SpectrumAxes, SpectrumXAxisType, SpectrumYAxisType};

impl Engine {
    pub(super) fn spectrum_axes_dialog_spec(object: &SceneObject) -> Option<JsonValue> {
        let spectrum = object.payload.spectrum.as_ref()?;
        let x_types = [
            (SpectrumXAxisType::Unknown, "Unknown"),
            (SpectrumXAxisType::Wavenumbers, "Wavenumbers"),
            (SpectrumXAxisType::Microns, "Microns"),
            (SpectrumXAxisType::Hertz, "Hertz"),
            (SpectrumXAxisType::MassUnits, "Mass units"),
            (SpectrumXAxisType::PartsPerMillion, "Parts per million"),
            (SpectrumXAxisType::Other, "Other"),
        ]
        .map(|(value, label)| json!({ "value": value, "label": label }));
        let y_types = [
            (SpectrumYAxisType::Unknown, "Unknown"),
            (SpectrumYAxisType::Absorbance, "Absorbance"),
            (SpectrumYAxisType::Transmittance, "Transmittance"),
            (
                SpectrumYAxisType::PercentTransmittance,
                "Percent transmittance",
            ),
            (SpectrumYAxisType::ArbitraryUnits, "Arbitrary units"),
            (SpectrumYAxisType::Other, "Other"),
        ]
        .map(|(value, label)| json!({ "value": value, "label": label }));
        Some(json!({
            "objectId": object.id,
            "axes": SpectrumAxes::from_spectrum(spectrum),
            "xTypes": x_types,
            "yTypes": y_types,
        }))
    }

    pub(super) fn set_spectrum_axes_direct(&mut self, object_id: &str, axes: SpectrumAxes) -> bool {
        let Some(spectrum) = self
            .state
            .document
            .visible_unlocked_scene_objects()
            .into_iter()
            .find(|object| object.id == object_id && object.object_type == "spectrum")
            .and_then(|object| object.payload.spectrum.as_ref())
        else {
            return false;
        };
        if axes == SpectrumAxes::from_spectrum(spectrum) || !axes.can_apply_to(spectrum) {
            return false;
        }
        self.push_undo_snapshot();
        let spectrum = self
            .state
            .document
            .find_scene_object_mut(object_id)
            .and_then(|object| object.payload.spectrum.as_mut())
            .expect("validated spectrum object");
        axes.apply_to(spectrum);
        true
    }

    pub(super) fn set_spectrum_data_direct(
        &mut self,
        object_id: &str,
        spectrum: crate::SpectrumData,
    ) -> bool {
        if spectrum.validate().is_err() {
            return false;
        }
        let Some(object) = self
            .state
            .document
            .find_scene_object(object_id)
            .filter(|object| object.object_type == "spectrum" && !object.locked)
        else {
            return false;
        };
        if object.payload.spectrum.as_ref() == Some(&spectrum) {
            return false;
        }
        self.push_undo_snapshot();
        self.state
            .document
            .find_scene_object_mut(object_id)
            .expect("validated spectrum object")
            .payload
            .spectrum = Some(spectrum);
        true
    }
}

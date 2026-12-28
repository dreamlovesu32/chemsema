use super::{EditorCommand, Engine};
use std::collections::BTreeSet;

impl Engine {
    pub(super) fn hideable_selection_ids(&self) -> BTreeSet<String> {
        let document = &self.state.document;
        let selection = &self.state.selection;
        let protected = document.protected_selection_ids(selection);
        let mut ids = super::groups::selected_scene_object_ids(document, selection);
        ids.retain(|id| !protected.contains(id));
        ids
    }

    pub(super) fn hide_selected_objects(&mut self, object_ids: Vec<String>) -> bool {
        // Store concrete targets so journal replay does not depend on transient selection.
        let ids = if object_ids.is_empty() {
            self.hideable_selection_ids()
        } else {
            object_ids.into_iter().collect()
        };
        let targets: Vec<_> = self.state.document.visible_unlocked_scene_objects()
            .into_iter()
            .filter(|object| ids.contains(&object.id) && !crate::document::contains_locked_object(&object.children))
            .map(|object| object.id.clone())
            .collect();
        if targets.is_empty() {
            return false;
        }
        self.with_command(EditorCommand::HideSelection { object_ids: targets.clone() }, |engine| {
            engine.push_undo_snapshot();
            fn hide(objects: &mut [crate::SceneObject], targets: &BTreeSet<String>) {
                for object in objects {
                    if targets.contains(&object.id) {
                        object.visible = false;
                    } else {
                        hide(&mut object.children, targets);
                    }
                }
            }
            hide(&mut engine.state.document.objects, &targets.into_iter().collect());
            engine.clear_selection();
            true
        })
    }

    pub(super) fn can_show_hidden_objects(&self) -> bool {
        fn has_hidden(objects: &[crate::SceneObject]) -> bool {
            objects.iter().any(|object| {
                !object.locked && (!object.visible || has_hidden(&object.children))
            })
        }
        has_hidden(&self.state.document.objects)
    }

    pub(super) fn show_all_objects(&mut self) -> bool {
        fn reveal(objects: &mut [crate::SceneObject]) {
            for object in objects.iter_mut().filter(|o| !o.locked) {
                object.visible = true;
                reveal(&mut object.children);
            }
        }
        if !self.can_show_hidden_objects() {
            return false;
        }
        self.with_command(EditorCommand::ShowAllObjects, |engine| {
            engine.push_undo_snapshot();
            reveal(&mut engine.state.document.objects);
            engine.clear_interaction();
            true
        })
    }

    pub(super) fn unlock_all_objects(&mut self) -> bool {
        let ids: Vec<_> = self.state.document.scene_objects().into_iter()
            .filter(|object| object.locked)
            .map(|object| object.id.clone())
            .collect();
        self.with_command(EditorCommand::UnlockAllObjects, |engine| {
            engine.set_objects_locked_direct(&ids, false)
        })
    }

    pub fn set_selection_locked(&mut self, locked: bool) -> bool {
        let object_ids = self
            .selection_lockable_object_ids()
            .into_iter()
            .collect::<Vec<_>>();
        if object_ids.is_empty() {
            return false;
        }
        self.with_command(
            EditorCommand::SetObjectsLocked {
                object_ids: object_ids.clone(),
                locked,
            },
            |engine| engine.set_objects_locked_direct(&object_ids, locked),
        )
    }

    pub(super) fn set_objects_locked_direct(
        &mut self,
        object_ids: &[String],
        locked: bool,
    ) -> bool {
        let changed_ids = object_ids
            .iter()
            .filter(|object_id| {
                self.state
                    .document
                    .find_scene_object(object_id)
                    .is_some_and(|object| object.locked != locked)
            })
            .cloned()
            .collect::<Vec<_>>();
        if changed_ids.is_empty() {
            return false;
        }
        self.push_undo_snapshot();
        for object_id in changed_ids {
            if let Some(object) = self.state.document.find_scene_object_mut(&object_id) {
                object.locked = locked;
            }
        }
        self.clear_interaction();
        true
    }

    pub(super) fn selection_lockable_object_ids(&self) -> BTreeSet<String> {
        let selection = &self.state.selection;
        let mut object_ids = selection
            .text_objects
            .iter()
            .chain(selection.arrow_objects.iter())
            .chain(selection.molecule_objects.iter())
            .cloned()
            .collect::<BTreeSet<_>>();
        let selected_nodes = selection
            .nodes
            .iter()
            .chain(selection.label_nodes.iter())
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let selected_bonds = selection
            .bonds
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        for entry in self.state.document.editable_fragments() {
            let owns_selected_node = entry
                .fragment
                .nodes
                .iter()
                .any(|node| selected_nodes.contains(node.id.as_str()));
            let owns_selected_bond = entry
                .fragment
                .bonds
                .iter()
                .any(|bond| selected_bonds.contains(bond.id.as_str()));
            if owns_selected_node || owns_selected_bond {
                object_ids.insert(entry.object.id.clone());
            }
        }
        object_ids
    }

    pub(super) fn selection_objects_are_all_locked(&self) -> Option<bool> {
        let object_ids = self.selection_lockable_object_ids();
        (!object_ids.is_empty()).then(|| {
            object_ids.iter().all(|object_id| {
                self.state
                    .document
                    .find_scene_object(object_id)
                    .is_some_and(|object| object.locked)
            })
        })
    }
}

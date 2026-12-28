use std::collections::VecDeque;
#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
use wasm_bindgen::prelude::*;

// This history belongs to one open text input. Its snapshots never enter the
// document. The enclosing document command is still a single ApplyTextEdit.
#[derive(Default)]
#[cfg_attr(all(feature = "wasm", target_arch = "wasm32"), wasm_bindgen)]
pub struct TextDraftHistory {
    entries: VecDeque<(String, String)>,
    position: usize,
    bytes: usize,
}

#[cfg_attr(all(feature = "wasm", target_arch = "wasm32"), wasm_bindgen)]
impl TextDraftHistory {
    #[cfg_attr(
        all(feature = "wasm", target_arch = "wasm32"),
        wasm_bindgen(constructor)
    )]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, before: String, after: String) {
        if before == after {
            return;
        }
        while self.entries.len() > self.position {
            let (a, b) = self.entries.pop_back().unwrap();
            self.bytes -= a.len() + b.len();
        }
        self.bytes += before.len() + after.len();
        self.entries.push_back((before, after));
        // Keep the latest operation reversible even for a single large paste.
        while self.entries.len() > 1 && (self.entries.len() > 128 || self.bytes > 8 * 1024 * 1024) {
            let (a, b) = self.entries.pop_front().unwrap();
            self.bytes -= a.len() + b.len();
        }
        self.position = self.entries.len();
    }

    pub fn can_undo(&self) -> bool {
        self.position > 0
    }

    pub fn can_redo(&self) -> bool {
        self.position < self.entries.len()
    }

    pub fn undo(&mut self) -> Option<String> {
        self.position = self.position.checked_sub(1)?;
        Some(self.entries[self.position].0.clone())
    }

    pub fn redo(&mut self) -> Option<String> {
        let after = self.entries.get(self.position)?.1.clone();
        self.position += 1;
        Some(after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_draft_branch_keeps_selections_and_ignores_empty_changes() {
        let mut history = TextDraftHistory::new();
        assert_eq!(history.undo(), None);
        history.record("甲α".into(), "你好".into());
        history.record("你好 selected".into(), "H₂O".into());
        assert!(history.can_undo());
        assert!(!history.can_redo());
        assert_eq!(history.undo().as_deref(), Some("你好 selected"));
        assert!(history.can_redo());
        history.record("x".into(), "x".into());
        assert_eq!(history.redo().as_deref(), Some("H₂O"));
        history.undo();
        history.record("你好".into(), "β".into());
        assert_eq!(history.redo(), None);
        assert_eq!(history.undo().as_deref(), Some("你好"));
        assert_eq!(history.undo().as_deref(), Some("甲α"));
        assert_eq!(history.undo(), None);
        assert_eq!(history.redo().as_deref(), Some("你好"));
        assert_eq!(history.redo().as_deref(), Some("β"));
        assert_eq!(history.redo(), None);
    }

    #[test]
    fn text_draft_eviction_preserves_latest_step() {
        let mut history = TextDraftHistory::new();
        for n in 0..150 {
            history.record(n.to_string(), (n + 1).to_string());
        }
        assert_eq!(history.entries.len(), 128);
        assert_eq!(history.undo().as_deref(), Some("149"));
        history.record("a".into(), "x".repeat(8 * 1024 * 1024));
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.undo().as_deref(), Some("a"));
        assert_eq!(history.undo(), None);
    }
}

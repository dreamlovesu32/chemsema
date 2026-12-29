import test from "node:test";
import assert from "node:assert/strict";
import { createDocumentTabStateHost } from "../../viewer/document_tab_state_host.js";
import { setChemSemaRuntimeRevision } from "../../viewer/engine_bridge.js";

function editor() {
  let revision = 0;
  const state = { currentDocument: { text: "A" }, editorEngine: { revision: () => revision } };
  const tab = { id: "left", ...state };
  const host = createDocumentTabStateHost({
    documentTabs: [tab], state, getActiveDocumentTabId: () => tab.id,
    tabStateKeys: ["currentDocument", "savedRevision", "savedDocumentJson", "unsavedDocument"],
    getActiveTextEditor: () => null, getZoomPercent: () => 100,
    syncWindowTitle() {}, refreshCommandAvailability() {}, scheduleDeferredDocumentSync() {},
  });
  host.markCurrentDocumentSaved();
  async function change(commandType, text, deferDocumentSync = false) {
    revision++;
    if (!deferDocumentSync) {
      state.currentDocument = { text };
      setChemSemaRuntimeRevision(state.currentDocument, revision);
    }
    await host.handleDocumentCommandCommitted({ commandType, revision, deferDocumentSync });
  }
  function dirty(expected) {
    assert.equal(host.currentDocumentIsDirty(), expected);
    assert.equal(host.documentTabIsDirty(tab), expected);
  }
  return { host, change, dirty };
}

test("undo and redo recognize the saved version on both the active document and its tab", async () => {
  const { host, change, dirty } = editor();
  await change("edit-text", "B");
  dirty(true);
  await change("undo", "A");
  dirty(false);
  await change("redo", "B");
  dirty(true);
  host.markCurrentDocumentSaved();
  await change("undo", "A");
  dirty(true);
  await change("redo", "B");
  dirty(false);
  await change("undo", "A");
  await change("edit-text", "C");
  dirty(true);
  await change("edit-text", "D");
  await change("undo", "C");
  dirty(true);
});

test("deferred pointer changes and recovered drafts stay dirty despite a matching cached document", async () => {
  const { host, change, dirty } = editor();
  await change("add-bond", "B", true);
  dirty(true);
  host.markCurrentDocumentRecovered();
  await change("undo", "A");
  dirty(true);
});

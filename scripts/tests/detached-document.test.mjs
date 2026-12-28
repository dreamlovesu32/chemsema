import assert from "node:assert/strict";
import test from "node:test";
import { createBrowserDocumentTabs } from "../../viewer/browser_document_tabs.js";
import { createEditorRuntimeHost } from "../../viewer/editor_runtime_host.js";

function makeDocument() {
  return {
    format: { name: "chemsema", version: "0.2" },
    document: { title: "Drawing" },
    entities: { scene: [] },
    hierarchy: { roots: [] },
    relations: [],
    objects: [],
    links: [],
  };
}

function makeTabs(detachDocumentWindow) {
  const tab = { id: "source", title: "Drawing", currentDocument: makeDocument(), zoomPercent: 85 };
  const documentTabs = [tab];
  const state = {};
  const calls = [];
  const tabs = createBrowserDocumentTabs({
    state,
    documentTabs,
    desktopFileHost: { detachDocumentWindow },
    isDesktopShell: () => true,
    appRuntimeReady: () => null,
    getActiveDocumentTabId: () => "other-tab",
    documentTabIsDirty: () => true,
    closeDocumentTab: async (...args) => { calls.push(args); },
    loadJsonDocumentIntoEditor: async (...args) => { calls.push(args); },
    refreshCommandAvailability() {},
    saveActiveDocumentTabState() {},
    renderDocumentTabs() {},
  });
  return { tab, state, tabs, calls };
}

test("a detached editor receives the canonical document and keeps its unsaved state", async () => {
  const loadConfirmation = Promise.withResolvers();
  const transfer = Promise.withResolvers();
  const fixture = makeTabs(snapshot => {
    transfer.resolve(snapshot);
    return loadConfirmation.promise;
  });
  const task = fixture.tabs.detachDocumentTab("source");
  const snapshot = await transfer.promise;
  const document = JSON.parse(snapshot.documentJson);
  assert.equal(document.document.title, "Drawing");
  assert.deepEqual(document.relations, []);
  assert.equal(Object.hasOwn(document, "objects"), false);
  assert.equal(Object.hasOwn(document, "links"), false);
  assert.equal(snapshot.dirty, true);
  assert.equal(snapshot.zoomPercent, 85);
  assert.deepEqual(fixture.calls, []);

  loadConfirmation.resolve();
  assert.equal(await task, true);
  assert.deepEqual(fixture.calls, [["source", { skipUnsavedPrompt: true }]]);
  assert.equal(await fixture.tabs.loadDetachedDocumentPayload(snapshot), true);
  assert.deepEqual(fixture.calls[1], [document, null, null, { restoreRecovery: false }]);
  assert.equal(fixture.state.unsavedDocument, true);
});

test("an inactive source tab transfers its engine snapshot before deferred viewer sync", async () => {
  let transferred;
  const fixture = makeTabs(async snapshot => { transferred = JSON.parse(snapshot.documentJson); });
  const liveDocument = makeDocument();
  liveDocument.document.title = "Last edit";
  delete liveDocument.objects;
  delete liveDocument.links;
  fixture.tab.editorEngine = { documentJson: () => JSON.stringify(liveDocument) };
  assert.equal(await fixture.tabs.detachDocumentTab("source"), true);
  assert.deepEqual(transferred, liveDocument);
  assert.equal(fixture.tab.currentDocument.document.title, "Drawing");
});

test("a failed or superseded detached load keeps the source tab", async () => {
  const failed = makeTabs(async () => { throw new Error("The new window could not load"); });
  await assert.rejects(failed.tabs.detachDocumentTab("source"), /could not load/);
  assert.deepEqual(failed.calls, []);

  const changed = makeTabs(async () => { changed.tab.currentDocument.document.title = "Newer drawing"; });
  assert.equal(await changed.tabs.detachDocumentTab("source"), true);
  assert.deepEqual(changed.calls, []);
});

test("the new editor only acknowledges the transfer after loading the snapshot", async () => {
  const confirmations = [];
  const snapshot = { documentJson: "{}" };
  const host = createEditorRuntimeHost({
    desktopFileHost: {
      takeDetachedDocument: async () => snapshot,
      finishDetachedDocument: async loaded => { confirmations.push(loaded); },
    },
    ensureDocumentTab() {},
    renderDocumentTabs() {},
    loadDetachedDocumentPayload: async () => { throw new Error("Malformed transfer"); },
  });
  await assert.rejects(host.loadInitialDocumentTabs(), /Malformed transfer/);
  assert.deepEqual(confirmations, [false]);
});

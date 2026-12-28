import {createEditorDocumentRenderer} from "../../viewer/editor_document_renderer.js";
import test from "node:test";
import assert from "node:assert/strict";

test("deleting the last visible bond does not redraw a stale molecule from the scene cache", () => {
  const id = "second";
  const object = { id, type: "molecule", visible: true };
  const layer = { children: [], querySelectorAll: () => [], querySelector: () => null };
  const state = {
    currentDocument: {objects: [object]},
    coreRenderList: [{objectId:id, bondId:"b2"}],
    editorEngine: {renderTargetsJson: () => "[]"},
  };
  const renderer = createEditorDocumentRenderer({
    state,
    viewerSvg: {querySelector: () => layer, querySelectorAll: () => []},
    viewerStats: {},
    sceneRenderer: {renderSceneObject: () => assert.fail("reused stale molecule")},
    makeSvgNode: () => ({childNodes: [], append() {}}),
    parseEngineJson: JSON.parse,
    isEditingRustDocument: () => true,
    renderEditorOverlay() {},
    positionActiveTextEditor() {},
    syncViewerStats() {},
  });
  const mocks = { window: {}, CSS: { escape: String }, Node: { ELEMENT_NODE: 1 } };
  const previous = Object.getOwnPropertyDescriptors(globalThis);
  Object.assign(globalThis, mocks);
  try {
    assert.equal(renderer.renderDocumentChange({changed:true, updated:{objects:[id]}}),true);
  } finally {
    for (const name of Object.keys(mocks)) {
      if (previous[name]) Object.defineProperty(globalThis, name, previous[name]);
      else delete globalThis[name];
    }
  }
});

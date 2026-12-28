import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { initSync, WasmEngine } from "../../viewer/engine/chemsema_engine.js";
import { parseEngineJson } from "../../viewer/engine_bridge.js";
import { createEditorReadHost } from "../../viewer/editor_read_host.js";

test("a complete editor render supplies document bounds for the same revision", (context) => {
  context.after(() => { delete globalThis.window; });
  globalThis.window = {};
  initSync({
    module: readFileSync(new URL("../../viewer/engine/chemsema_engine_bg.wasm", import.meta.url)),
  });
  const engine = new WasmEngine();
  context.after(() => engine.free());
  const rawList = engine.renderListJson.bind(engine);
  const rawBounds = engine.renderBoundsJson.bind(engine);
  const renderFrame = context.mock.method(engine, "renderListWithDocumentBoundsJson");
  const legacyList = context.mock.method(engine, "renderListJson");
  const legacyBounds = context.mock.method(engine, "renderBoundsJson");
  const reads = createEditorReadHost({
    state: { editorEngine: engine },
    editorEngineReadCache: {},
    parseEngineJson,
  });

  assert.deepEqual(reads.currentEditorRenderList(), JSON.parse(rawList()));
  assert.equal(reads.currentEditorRenderBounds("document"), null);
  assert.equal(renderFrame.mock.callCount(), 1);
  assert.equal(legacyList.mock.callCount(), 0);
  assert.equal(legacyBounds.mock.callCount(), 0);

  engine.setTool("bond", "single");
  engine.pointerDown(40, 50, false);
  engine.pointerMove(65, 50, false);
  engine.pointerUp(65, 50, false);
  const documentBounds = JSON.parse(rawBounds("document"));
  assert(documentBounds?.minX < documentBounds?.maxX);
  assert.deepEqual(reads.currentEditorRenderList(), JSON.parse(rawList()));
  assert.deepEqual(reads.currentEditorRenderBounds("document"), documentBounds);
  assert.equal(renderFrame.mock.callCount(), 2);
  assert.equal(legacyList.mock.callCount(), 0);
  assert.equal(legacyBounds.mock.callCount(), 0);
  assert.deepEqual(reads.currentEditorRenderBounds("all"), JSON.parse(rawBounds("all")));
  assert.equal(legacyBounds.mock.callCount(), 1);
});


test("transient invalidation reuses only the displayed document frame's exact bounds", (context) => {
  context.after(() => { delete globalThis.window; });
  globalThis.window = {};
  let revision = 3;
  let calls = 0;
  const engine = {
    revision: () => revision,
    renderListWithDocumentBoundsJson: () => JSON.stringify({ primitives: [{}], documentBounds: [1, 2, 3, 4] }),
    renderBoundsJson: () => { calls += 1; return "[5,6,7,8]"; },
  };
  const state = { editorEngine: engine };
  const cache = {};
  const reads = createEditorReadHost({ state, editorEngineReadCache: cache, parseEngineJson });
  state.coreRenderList = reads.currentEditorRenderList();
  cache.engine = null;
  assert.deepEqual(reads.currentEditorRenderBounds("document"), [1, 2, 3, 4]);
  assert.equal(calls, 0);
  assert.deepEqual(reads.currentEditorRenderBounds("selection"), [5, 6, 7, 8]);
  assert.equal(calls, 1);
  revision++;
  assert.deepEqual(reads.currentEditorRenderBounds("document"), [5, 6, 7, 8]);
  state.coreRenderList = reads.currentEditorRenderList();
  state.editorEngine = { ...engine };
  assert.deepEqual(reads.currentEditorRenderBounds("document"), [5, 6, 7, 8]);
  state.coreRenderList = reads.currentEditorRenderList().slice();
  cache.engine = null;
  assert.deepEqual(reads.currentEditorRenderBounds("document"), [5, 6, 7, 8]);
  assert.equal(calls, 4);
});

import assert from "node:assert/strict";
import { test } from "node:test";
import { createEditorViewportHost } from "../../viewer/editor_viewport_host.js";

test("SMILES insertion scrolls only enough to expose new primitives", (t) => {
  const previous = globalThis.window;
  globalThis.window = { setTimeout, clearTimeout };
  const state = {};
  t.after(() => {
    clearTimeout(state.programmaticScrollTimer);
    if (previous === undefined) delete globalThis.window;
    else globalThis.window = previous;
  });
  const viewerContainer = {
    clientWidth: 800, clientHeight: 600, scrollLeft: 120, scrollTop: 240,
    getBoundingClientRect: () => ({ left: 50, top: 90 }),
  };
  const viewport = createEditorViewportHost({ state, viewerContainer });
  const primitive = (left, top, width, height) => ({
    getBoundingClientRect: () => ({ left, top, right: left + width, bottom: top + height, width, height }),
  });
  const position = () => [viewerContainer.scrollLeft, viewerContainer.scrollTop];
  viewport.revealInsertedStructure(new Set([primitive(200, 200, 20, 14), primitive(0, 0, 0, 0)]));
  assert.deepEqual(position(), [120, 240]);
  assert.equal(state.expectedProgrammaticScroll, undefined);
  viewport.revealInsertedStructure(new Set([primitive(200, 300, 0, 300), primitive(305, 680, 18, 27)]));
  assert.deepEqual(position(), [120, 273]);
  assert.equal(viewport.isExpectedProgrammaticScroll(), true);
  viewport.revealInsertedStructure(new Set([primitive(770, 290, 117, 0)]));
  assert.deepEqual(position(), [173, 273]);
  viewport.revealInsertedStructure(new Set([primitive(120, 180, 990, 730)]));
  assert.deepEqual(position(), [227, 347]);
});

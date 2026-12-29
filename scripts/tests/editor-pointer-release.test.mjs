import assert from "node:assert/strict";
import test from "node:test";

import { createEditorPointerController } from "../../viewer/editor_pointer_controller.js";

const start = { x: 0, y: 0 };
const preview = { x: 11.25, y: -13.5 };
const release = { x: 15, y: -18 };

test("selection handles outside the ink bounds still start transforms, while empty canvas starts selection", async () => {
  const bounds = { minX: 20, minY: 30, maxX: 160, maxY: 180 };
  for (const kind of ["resize", "rotate", "select"]) {
    const point = kind === "rotate" ? { x: 90, y: 12 } : { x: kind === "resize" ? 160 : 400, y: 180 };
    let gesture;
    let moves = 0;
    const editorEngine = {
      pointerMove() { moves++; },
      beginSelectionResize: name => name === "se",
      beginSelectionRotate: () => true,
    };
    const controller = createEditorPointerController({
      routeEditorPointerEvents: () => true,
      editorState: () => ({ activeTool: "select" }),
      state: () => ({ editorEngine }),
      svgPointFromEvent: () => point,
      viewerSvg: () => ({ querySelector: () => null }),
      documentBoundsContainsPoint: () => false,
      currentRenderBounds: () => bounds,
      selectionResizeHandleHit: () => kind === "resize" ? { name: "se" } : null,
      selectionRotateHandleHit: () => kind === "rotate" ? { bounds } : null,
      setActiveSelectionGesture: next => { gesture = next; },
      activeSelectionGesture: () => gesture,
      parseEngineJson: () => null,
      angleBetweenPoints: () => -Math.PI / 2,
      setLastEditFocusPoint() {},
      syncSelectCursorForPoint() {},
      currentEditorOverlayRenderList: () => [],
      renderEditorOverlay() {},
    });
    await controller.handleEditorPointerDown({ button: 0, pointerId: 1, preventDefault() {} });
    assert.equal(gesture.kind, kind);
    assert.equal(moves, kind === "select" ? 0 : 1);
  }
});

async function commit({ dragged, localPreview, end }) {
  let gesture = {
    kind: "move",
    start,
    current: dragged ? preview : start,
    dragged,
    localDocumentPreviewActive: localPreview,
  };
  let previewPoint = localPreview ? preview : null;
  let modelPoint;
  let payload;
  let paintPoint;
  let clicked = false;
  const controller = createEditorPointerController({
    editorState: () => ({ activeTool: "select" }),
    activeSelectionGesture: () => gesture,
    setActiveSelectionGesture: (next) => { gesture = next; },
    routeEditorPointerEvents: () => true,
    svgPointFromEvent: () => end,
    setLastEditFocusPoint: () => {},
    viewerSvg: () => ({ querySelector: () => null }),
    state: () => ({
      editorEngine: {
        finishSelectionMove(x, y, altKey) {
          modelPoint = { x, y, altKey };
          return true;
        },
      },
    }),
    commandEngine: {
      executeEngineCommand(command, apply) {
        payload = command.payload;
        return { changed: apply() };
      },
    },
    pointDistance: (first, second) => Math.hypot(first.x - second.x, first.y - second.y),
    cssPxToPt: (value) => value * 0.75,
    applyDocumentObjectPreviewTransform() {
      previewPoint = gesture.current;
      return true;
    },
    canCommitDocumentObjectPreviewTransform: ({ current } = {}) => Boolean(
      previewPoint && current?.x === previewPoint.x && current.y === previewPoint.y
    ),
    commitDocumentObjectPreviewTransform: () => { paintPoint = previewPoint; },
    clearDocumentObjectPreviewTransform: () => { previewPoint = null; },
    renderDocumentChange: () => true,
    renderSelectionOnlyUpdate: () => {},
    selectClickTarget: () => { clicked = true; },
  });
  await controller.handleEditorPointerUp({ altKey: true, preventDefault() {} });
  assert.equal(gesture, null);
  assert.equal(previewPoint, null);
  return { modelPoint, payload, paintPoint, clicked };
}

test("selection moves commit the pointer release and synchronize a stale local preview", async (t) => {
  const oldWindow = globalThis.window;
  globalThis.window = {};
  t.after(() => { globalThis.window = oldWindow; });
  for (const localPreview of [false, true]) {
    const result = await commit({ dragged: true, localPreview, end: release });
    assert.deepEqual(result.modelPoint, { ...release, altKey: true });
    assert.deepEqual(result.payload, { start, end: release, altKey: true });
    assert.equal(result.clicked, false);
    if (localPreview) assert.deepEqual(result.paintPoint, release);
  }
  const skippedMove = await commit({ dragged: false, localPreview: false, end: release });
  assert.deepEqual(skippedMove.modelPoint, { ...release, altKey: true });
  assert.equal(skippedMove.clicked, false);
  const click = await commit({ dragged: false, localPreview: false, end: start });
  assert.equal(click.modelPoint, undefined);
  assert.equal(click.clicked, true);
});

function interruptionFixture() {
  const events = [];
  const pointer = (pointerId) => ({
    pointerId, button: 0, preventDefault() { events.push("prevent:" + pointerId); },
  });
  const controller = createEditorPointerController({
    editorState: () => ({ activeTool: "bond" }),
    routeEditorPointerEvents: () => false,
    noteEditorPointerActivity: () => events.push("activity"),
    activeSelectionGesture: () => null,
    setActiveSelectionGesture: (value) => assert.equal(value, null),
    clearDocumentObjectPreviewTransform: () => events.push("transform"),
    clearDragCapturePreview: () => events.push("preview"),
    setCanvasPointerShieldActive: (value) => assert.equal(value, false),
    state: () => ({ editorEngine: { clearInteraction: () => events.push("clear") } }),
    syncCanvasCursor: () => events.push("cursor"),
  });
  return { controller, events, pointer };
}

test("capture loss only cancels the active pointer and drops its late release", async () => {
  const { controller, events, pointer } = interruptionFixture();
  await controller.handleEditorPointerDown(pointer(7));
  assert.equal(controller.cancelActivePointerGesture(8), null);
  await controller.cancelActivePointerGesture(7);
  assert.equal(controller.cancelActivePointerGesture(7), null);
  await controller.handleEditorPointerUp(pointer(8));
  await controller.handleEditorPointerUp(pointer(7));
  assert.deepEqual(events, ["activity", "transform", "preview", "clear", "cursor", "prevent:7"]);
});

test("implicit release after up cannot clear the next queued gesture", async () => {
  const { controller, events, pointer } = interruptionFixture();
  const down = controller.handleEditorPointerDown(pointer(3));
  const up = controller.handleEditorPointerUp(pointer(3));
  assert.equal(controller.cancelActivePointerGesture(3), null);
  const next = controller.handleEditorPointerDown(pointer(4));
  await Promise.all([down, up, next]);
  assert.equal(controller.cancelActivePointerGesture(3), null);
  await controller.cancelActivePointerGesture(4);
  assert.equal(events.filter(event => event === "clear").length, 1);
});

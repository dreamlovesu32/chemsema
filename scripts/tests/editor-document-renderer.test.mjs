import assert from "node:assert/strict";
import test from "node:test";

import { orderedPrimitivePatches, selectedUnlockedDocumentPreviewObjectIds } from "../../viewer/editor_document_renderer.js";

test("object patches keep a table behind its cells and below unchanged foreground objects", () => {
  const child = objectId => ({ dataset: { objectId } });
  const label = child("label");
  const front = child("front");
  const layer = { children: [child("table"), child("table"), label, child("note"), front] };
  const order = ["table", "label", "note", "front"];
  assert.deepEqual(orderedPrimitivePatches(layer, ["note", "table", "new"], order), [
    { objectId: "table", anchor: label },
    { objectId: "note", anchor: front },
    { objectId: "new", anchor: null },
  ]);
  assert.deepEqual(orderedPrimitivePatches(layer, ["label", "table"], order), [
    { objectId: "table", anchor: layer.children[3] },
    { objectId: "label", anchor: layer.children[3] },
  ]);
});

test("document move preview excludes objects locked directly or by an ancestor", () => {
  const document = {
    objects: [
      { id: "editable", locked: false, children: [] },
      { id: "locked", locked: true, children: [] },
      {
        id: "locked-group",
        locked: true,
        children: [{ id: "locked-child", locked: false, children: [] }],
      },
    ],
  };
  const selection = {
    arrowObjects: ["editable", "locked", "locked-child"],
    textObjects: ["editable"],
  };

  assert.deepEqual(
    selectedUnlockedDocumentPreviewObjectIds(document, selection),
    ["editable"],
  );
});

test("document move preview preserves selected objects absent from a stale document snapshot", () => {
  assert.deepEqual(
    selectedUnlockedDocumentPreviewObjectIds(
      { objects: [] },
      { arrow_objects: ["not-yet-synced"] },
    ),
    ["not-yet-synced"],
  );
});

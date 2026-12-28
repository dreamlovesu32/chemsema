import test from "node:test";
import assert from "node:assert/strict";
import { createDocumentFlow } from "../../viewer/document_flow.js";
import { createDocumentRecoveryManager, recoveryDocumentKey } from "../../viewer/document_recovery.js";

for (const mode of ["saved", "cancelled", "failed", "changed"]) {
  test("Save As keeps recovery tied to the correct document when " + mode, async () => {
    const files = new Map();
    const manager = createDocumentRecoveryManager({
      get: key => files.get(key),
      put: (key, data) => files.set(key, data),
      delete: key => files.delete(key),
    });
    const source = "C:/qa/原图.ccjs";
    const destination = "C:/qa/副本.ccjs";
    let revision = 1;
    const state = {
      currentFileName: "原图.ccjs", currentFilePath: source,
      editorEngine: { revision: () => revision, documentJson: () => '{"name":"edited"}' },
    };
    const key = () => recoveryDocumentKey(null, state.currentFilePath);
    const original = key();
    await manager.append(original, {}, { beforeRevision: 0, revision: 1, deletedEntityIds: ["x"] });
    files.set("unrelated", "preserve");
    const output = [];
    const flow = createDocumentFlow({
      state, viewerTitle: {}, finishActiveTextEditor() {},
      desktopFileHost: {
        available: true,
        chooseSavePath: async () => mode === "cancelled" ? null : destination,
        writePath: async (path, data) => {
          if (mode === "failed") throw new Error("Disk full");
          if (mode === "changed") revision++;
          output.push([path, JSON.parse(data)]);
          return { path };
        },
      },
      currentRecoveryDocumentKey: key,
      compactRecoveryJournal: (target = key()) => manager.compact(target),
    });
    if (mode === "failed") await assert.rejects(flow.saveCurrentDocumentAs(), /Disk full/);
    else assert.equal(await flow.saveCurrentDocumentAs(), mode === "saved");
    const recovered = await manager.recover(original, () => ({}));
    assert.equal(recovered.patches.length, mode === "saved" ? 0 : 1);
    assert.equal(files.get("unrelated"), "preserve");
    assert.equal(state.currentFilePath, mode === "saved" ? destination : source);
    if (mode === "saved") assert.deepEqual(output, [[destination, { name: "edited" }]]);
  });
}

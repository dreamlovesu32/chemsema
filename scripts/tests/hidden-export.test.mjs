import test from "node:test";
import assert from "node:assert/strict";
import { createDocumentFlow } from "../../viewer/document_flow.js";

for (const route of ["desktop", "picker", "cdxml"]) {
  for (const format of route === "cdxml" ? ["cdxml"] : ["cdxml", "cdx", "ccjs"]) {
    test(`hidden content warning protects ${route} ${format} writes`, async t => {
      const previous = globalThis.window;
      t.after(() => {
        if (previous === undefined) delete globalThis.window;
        else globalThis.window = previous;
      });
      const name = "drawing." + format;
      let writes = 0, saved = 0, prompts = 0, checkpoints = 0;
      let allow = false;
      const obj = { id: "child", type: "group", visible: false };
      const current = { entities: { scene: [obj] } };
      globalThis.window = {
        confirm(message) {
          assert.match(message, /ChemDraw/);
          assert.match(message, /hidden/i);
          prompts++;
          return allow;
        },
        showSaveFilePicker: async () => ({
          name,
          createWritable: async () => ({ write() { writes++; }, close() {} }),
        }),
      };
      const flow = createDocumentFlow({
        state: {
          currentFileName: name,
          currentFilePath: route === "desktop" ? name : null,
          currentDocument: { document: {}, entities: { scene: [] } },
          editorEngine: {
            documentJson: () => JSON.stringify(current),
            documentCdxml: () => "<CDXML/>",
            documentCdx: () => new Uint8Array([1]),
          },
        },
        desktopFileHost: {
          available: route === "desktop",
          writePath() { writes++; return { path: name }; },
        },
        finishActiveTextEditor() {},
        currentRecoveryDocumentKey: () => "draft",
        compactRecoveryJournal() { checkpoints++; },
        markCurrentDocumentSaved() { saved++; },
        viewerTitle: {},
      });
      const save = route === "cdxml" ? flow.saveCurrentDocumentCdxml : flow.saveCurrentDocument;
      if (format !== "ccjs") {
        assert.equal(await save(), false);
        assert.deepEqual([prompts, writes, saved, checkpoints], [1, 0, 0, 0]);
        allow = true;
      }
      assert.equal(await save(), true);
      assert.equal(writes, 1);
      obj.visible = true;
      allow = false;
      assert.equal(await save(), true);
      assert.equal(writes, 2);
      assert.equal(prompts, format === "ccjs" ? 0 : 2);
    });
  }
}

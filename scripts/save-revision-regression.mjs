import assert from "node:assert/strict";
import { createDocumentFlow } from "../viewer/document_flow.js";

// Hold the file service response after it has received the serialized content.
for (const ole of [true, false]) {
  for (const mode of ["switch", "newer", "draft", "failure", "duplicate", "normal"]) {
    const path = ole ? "C:/QA/chemsema-ole-edit-A.ccjs" : "C:/QA/A.ccjs";
    let revision = 1;
    let draft = "H₂O 中文";
    let text = "";
    let active = { id: "A" };
    const writes = [];
    const effects = [];
    const engine = {
      revision: () => revision,
      documentJson: () => JSON.stringify({ text }),
      documentCdxml: () => "<CDXML><t>" + text + "</t></CDXML>",
      renderListJson: () => JSON.stringify([text]),
    };
    const state = { editorEngine: engine, currentFilePath: path, currentFileName: "A.ccjs" };
    const started = Promise.withResolvers();
    const completion = Promise.withResolvers();
    const write = async (destination, content) => {
      writes.push({ destination, content });
      started.resolve();
      if (mode === "failure" && writes.length === 1) throw new Error("write denied");
      await completion.promise;
      return { path: destination, fileName: "A.ccjs" };
    };
    const flow = createDocumentFlow({
      state,
      activeDocumentTab: () => active,
      activeTextEditorIsDirty: () => Boolean(draft),
      viewerTitle: {},
      finishActiveTextEditor: async () => {
        if (!draft) return;
        text = draft;
        draft = "";
        revision++;
      },
      desktopFileHost: { available: true, writeOleEditPayload: write, writePath: write },
      markCurrentDocumentOfficeSynced: () => effects.push("office"),
      markCurrentDocumentSaved: () => effects.push("saved"),
      compactRecoveryJournal: () => effects.push("compact"),
    });
    let pending = flow.saveCurrentDocument();
    await started.promise;
    assert.equal(writes[0].destination, path);
    const payload = writes[0].content;
    assert.deepEqual(JSON.parse(ole ? payload.chemsemaDocumentJson : payload), { text: "H₂O 中文" });
    if (ole) {
      assert.equal(payload.cdxml, "<CDXML><t>H₂O 中文</t></CDXML>");
      assert.deepEqual(JSON.parse(payload.renderListJson), ["H₂O 中文"]);
    }
    if (mode === "failure") {
      await assert.rejects(pending, /write denied/);
      assert.deepEqual(effects, []);
      pending = flow.saveCurrentDocument();
    }
    if (mode === "switch") {
      active = { id: "B" };
      state.editorEngine = { ...engine };
      state.currentFilePath = "C:/QA/B.ccjs";
      state.currentFileName = "B.ccjs";
    }
    if (mode === "newer") revision++;
    if (mode === "draft") draft = "更多文字";
    if (mode === "duplicate") assert.equal(await flow.saveCurrentDocument(), false);
    completion.resolve();
    const stale = ["switch", "newer", "draft"].includes(mode);
    assert.equal(await pending, !stale);
    assert.equal(writes.length, mode === "failure" ? 2 : 1);
    assert.deepEqual(effects, stale ? [] : ole ? ["office", "saved", "compact"] : ["saved", "compact"]);
    if (mode === "switch") {
      assert.equal(state.currentFileName, "B.ccjs");
      assert.equal(state.currentFilePath, "C:/QA/B.ccjs");
    }
    console.log(ole ? "OLE" : "CCJS", mode, "passed");
  }
}

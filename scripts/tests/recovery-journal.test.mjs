import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import {
  appendRecoveryPatch,
  createRecoveryJournal,
  DurableRecoveryJournalStore,
  documentSha256,
  parseRecoveryJournal,
  recoveryJournalJsonl,
} from "../../viewer/recovery_journal.js";
import { createDocumentFlow } from "../../viewer/document_flow.js";
import { createDocumentRecoveryManager, discardDocumentRecovery, recoverLoadedDocument, recoveryDocumentKey } from "../../viewer/document_recovery.js";
import initEngine, { WasmEngine } from "../../viewer/engine/chemsema_engine.js";

test("browser recovery journal verifies its hash chain", async () => {
  const journal = await createRecoveryJournal("ab".repeat(32));
  await appendRecoveryPatch(journal, { beforeRevision: 0, revision: 1, upsertEntities: [] });
  await appendRecoveryPatch(journal, { beforeRevision: 1, revision: 2, deletedEntityIds: ["a"] });
  const jsonl = recoveryJournalJsonl(journal);
  assert.deepEqual((await parseRecoveryJournal(jsonl)).journal, journal);
  await assert.rejects(
    () => parseRecoveryJournal(jsonl.replace("deletedEntityIds", "deletedEntityIxs")),
    /hash mismatch/,
  );
});

test("browser recovery ignores only an unterminated final record", async () => {
  const journal = await createRecoveryJournal("cd".repeat(32));
  await appendRecoveryPatch(journal, { beforeRevision: 0, revision: 1 });
  const truncated = `${recoveryJournalJsonl(journal)}{\"schema\":`;
  const recovered = await parseRecoveryJournal(truncated, { recoverTruncatedTail: true });
  assert.equal(recovered.journal.records.length, 1);
  assert.equal(recovered.ignoredTruncatedTail, true);
  await assert.rejects(() => parseRecoveryJournal(`${truncated}\n`, { recoverTruncatedTail: true }), /Invalid journal/);
});

test("document recovery manager compacts only after an explicit checkpoint", async () => {
  const values = new Map();
  const store = {
    get: async (key) => values.get(key) || null,
    put: async (key, value) => values.set(key, value),
    delete: async (key) => values.delete(key),
  };
  const manager = createDocumentRecoveryManager(store);
  const base = { format: { name: "chemsema", version: "0.2" }, document: { id: "doc" } };
  await manager.append("id:doc", base, { beforeRevision: 0, revision: 1 });
  assert.equal((await manager.recover("id:doc", () => base)).patches.length, 1);
  assert.equal((await manager.recover("id:doc", () => ({ ...base, changed: true }))).baseMismatch, true);
  await manager.compact("id:doc");
  assert.equal(values.has("id:doc"), false);
});

test("discarding a dirty saved tab removes the exact path recovery journal", async () => {
  const values = new Map();
  const store = {
    get: async (key) => values.get(key) || null,
    put: async (key, value) => values.set(key, value),
    delete: async (key) => values.delete(key),
  };
  const manager = createDocumentRecoveryManager(store);
  const base = { format: { name: "chemsema", version: "0.2" }, document: { id: "doc" } };
  const tab = { currentDocument: base, currentFilePath: "C:\\work\\roundtrip.ccjs", currentFileName: "roundtrip.ccjs" };
  const key = recoveryDocumentKey(base, tab.currentFilePath, tab.currentFileName);
  await manager.append(key, base, { beforeRevision: 0, revision: 1 });
  assert.equal((await manager.recover(key, () => base)).patches.length, 1);
  assert.equal(await discardDocumentRecovery(manager, tab), true);
  assert.deepEqual(await manager.recover(key, () => base), { patches: [], ignoredTruncatedTail: false });
});

test("reopening a normalized engine document restores the journal twice across revision resets", async () => {
  const binary = await readFile(new URL("../../viewer/engine/chemsema_engine_bg.wasm", import.meta.url));
  await initEngine({ module_or_path: binary });
  const path = "C:/qa/original.ccjs";
  const key = recoveryDocumentKey(null, path);
  const writer = new WasmEngine();
  const onDisk = JSON.parse(writer.documentJson());
  delete onDisk.document.layout;
  let journal;
  const manager = createDocumentRecoveryManager({
    get: async () => journal,
    put: async (_, data) => { journal = data; },
  });
  writer.loadDocumentJson(JSON.stringify(onDisk));
  const base = JSON.parse(writer.documentJson());
  assert.notEqual(await documentSha256(onDisk), await documentSha256(base));

  const state = {};
  let markedRecovered = 0;
  const flow = createDocumentFlow({
    state,
    engineHost: { createEngineSession: () => new WasmEngine() },
    finishActiveTextEditor() {},
    clearZoomHandoffs() {},
    syncEngineToolState() {},
    syncDocumentFromEngine() { state.currentDocument = JSON.parse(state.editorEngine.documentJson()); },
    viewerTitle: {},
    fitView() {},
    renderDocument() {},
    recoverDocument: (_, fileName, filePath, engine) => (
      recoverLoadedDocument(manager, recoveryDocumentKey(null, filePath, fileName), engine)
    ),
    markCurrentDocumentRecovered() { markedRecovered += 1; },
  });
  function drawBond(engine, x) {
    engine.setTool("bond", "single");
    engine.pointerDown(x, 100, false);
    engine.pointerMove(x + 30, 100, false);
    engine.pointerUp(x + 30, 100, false);
    return JSON.parse(engine.documentPatchJson());
  }
  const bondCount = () => Object.values(state.currentDocument.resources)
    .flatMap((resource) => resource.data?.bonds || []).length;
  try {
    await manager.append(key, base, drawBond(writer, 100));
    await flow.loadJsonDocumentIntoEditor(onDisk, "original.ccjs", path);
    assert.equal(bondCount(), 1);

    const recovered = state.currentDocument;
    await manager.append(key, recovered, drawBond(state.editorEngine, 200));
    await flow.loadJsonDocumentIntoEditor(onDisk, "original.ccjs", path);
    assert.equal(bondCount(), 2);
    assert.equal(markedRecovered, 2);

    const changedOnDisk = { ...onDisk, document: { ...onDisk.document, title: "External edit" } };
    await flow.loadJsonDocumentIntoEditor(changedOnDisk, "original.ccjs", path);
    assert.equal(state.currentDocument.document.title, "External edit");
    assert.equal(bondCount(), 0);
    assert.equal(markedRecovered, 2);
  } finally {
    writer.free();
    state.editorEngine?.free();
  }
});

test("recovery replays unsaved layout edits and their undo", async () => {
  const binary = await readFile(new URL("../../viewer/engine/chemsema_engine_bg.wasm", import.meta.url));
  await initEngine({ module_or_path: binary });
  const key = recoveryDocumentKey(null, "C:/qa/layout.ccjs");
  const writer = new WasmEngine();
  const base = JSON.parse(writer.documentJson());
  const layout = structuredClone(base.document.layout);
  layout.margins[0] += 9;
  layout.header = "&lResearch notes";
  let journal;
  const manager = createDocumentRecoveryManager({
    get: async () => journal,
    put: async (_, data) => { journal = data; },
  });
  for (const [command, expected] of [
    [{ type: "set-document-layout", layout }, layout],
    [{ type: "undo" }, base.document.layout],
  ]) {
    const result = JSON.parse(writer.executeCommandJson(JSON.stringify(command)));
    assert.equal(result.changed, true);
    await manager.append(key, base, JSON.parse(writer.documentPatchJson()));
    const reopened = new WasmEngine();
    reopened.loadDocumentJson(JSON.stringify(base));
    const recovery = await recoverLoadedDocument(manager, key, reopened);
    assert.equal(recovery.recovered, true);
    reopened.loadDocumentJson(JSON.stringify(recovery.document));
    assert.deepEqual(JSON.parse(reopened.documentJson()).document.layout, expected);
  }
});

test("desktop recovery uses a same-document sidecar while browser documents use IndexedDB", async () => {
  const sidecars = new Map();
  const browser = new Map();
  const desktop = {
    available: true,
    readRecoveryJournal: async (path) => sidecars.get(path) || null,
    writeRecoveryJournal: async (path, value) => sidecars.set(path, value),
    deleteRecoveryJournal: async (path) => sidecars.delete(path),
  };
  const browserStore = {
    get: async (key) => browser.get(key) || null,
    put: async (key, value) => browser.set(key, value),
    delete: async (key) => browser.delete(key),
  };
  const store = new DurableRecoveryJournalStore(desktop, browserStore);
  const pathKey = recoveryDocumentKey({ document: { id: "doc" } }, "D:\\Data\\sample.ccjz");
  assert.equal(pathKey, "path:D:/Data/sample.ccjz");
  await store.put(pathKey, "desktop journal");
  await store.put("id:untitled", "browser journal");
  assert.equal(sidecars.get("D:/Data/sample.ccjz"), "desktop journal");
  assert.equal(browser.get("id:untitled"), "browser journal");
  await store.delete(pathKey);
  assert.equal(sidecars.size, 0);
});

test("file hosts with missing or incomplete journal support use one browser store", async () => {
  for (const host of [
    { available: true },
    { available: true, readRecoveryJournal: async () => assert.fail("mixed journal stores") },
  ]) {
    const browser = new Map();
    const store = new DurableRecoveryJournalStore(host, {
      get: async (key) => browser.get(key) ?? null,
      put: async (key, value) => browser.set(key, value),
      delete: async (key) => browser.delete(key),
    });
    const key = "path:/files/diagram.ccjs";
    assert.equal(await store.get(key), null);
    await store.put(key, "saved edit");
    assert.equal(await store.get(key), "saved edit");
    await store.delete(key);
    assert.equal(await store.get(key), null);
  }
});

test("imported drawings recover first edits and undo without overwriting changed originals", async () => {
  const binary = await readFile(new URL("../../viewer/engine/chemsema_engine_bg.wasm", import.meta.url));
  await initEngine({ module_or_path: binary });
  for (const format of ["cdxml", "cdx", "sdf"]) {
    await checkImportedRecovery(format);
  }
});

async function checkImportedRecovery(format) {
  const name = "drawing." + format;
  const path = "C:/qa/" + name;
  const key = recoveryDocumentKey(null, path);
  let journal;
  const manager = createDocumentRecoveryManager({
    get: async () => journal,
    put: async (_, data) => { journal = data; },
  });
  const state = {};
  let markedRecovered = 0;
  const flow = createDocumentFlow({
    state,
    engineHost: { createEngineSession: () => new WasmEngine() },
    finishActiveTextEditor() {},
    clearZoomHandoffs() {},
    syncEngineToolState() {},
    syncDocumentFromEngine() { state.currentDocument = JSON.parse(state.editorEngine.documentJson()); },
    viewerTitle: {},
    fitView() {},
    renderDocument() {},
    recoverDocument: (_, fileName, filePath, engine) => (
      recoverLoadedDocument(manager, recoveryDocumentKey(null, filePath, fileName), engine)
    ),
    markCurrentDocumentRecovered() { markedRecovered += 1; },
  });
  function drawBond(engine, x) {
    engine.setTool("bond", "single");
    engine.pointerDown(x, 100, false);
    engine.pointerMove(x + 30, 100, false);
    engine.pointerUp(x + 30, 100, false);
    return JSON.parse(engine.documentPatchJson());
  }
  const bondCount = () => Object.values(state.currentDocument.resources)
    .flatMap((resource) => resource.data?.bonds || []).length;
  const writer = new WasmEngine();
  const open = data => format === "cdx"
    ? flow.loadCdxDocumentIntoEditor(data, name, path)
    : flow.openDocumentText(data, name, path, format);
  const encode = () => format === "cdx" ? writer.documentCdx()
    : format === "sdf" ? writer.documentSdf() : writer.documentCdxml();
  try {
    if (format === "sdf") drawBond(writer, 20);
    else writer.loadDocumentCdxml('<CDXML><page><t id="1" p="45 45"><s>Sample</s></t></page></CDXML>');
    const original = encode();
    await open(original);
    const base = state.currentDocument;
    const initial = bondCount();
    writer.loadDocumentJson(JSON.stringify(base));
    await manager.append(key, base, drawBond(writer, 180));
    await open(original);
    assert.equal(markedRecovered, 1, format);
    assert.equal(bondCount(), initial + 1, format);
    assert.equal(writer.undo(), true);
    await manager.append(key, base, JSON.parse(writer.documentPatchJson()));
    await open(original);
    assert.equal(markedRecovered, 2, format);
    assert.deepEqual(state.currentDocument.resources, base.resources, format);
    assert.equal(writer.redo(), true);
    await manager.append(key, base, JSON.parse(writer.documentPatchJson()));
    await open(original);
    assert.equal(markedRecovered, 3, format);
    assert.equal(bondCount(), initial + 1);
    drawBond(writer, 320);
    const savedJournal = journal;
    await open(encode());
    assert.equal(markedRecovered, 3, format);
    assert.equal(bondCount(), initial + 2);
    assert.equal(journal, savedJournal);
  } finally {
    writer.free();
    state.editorEngine?.free();
  }
}

test("a full recovery volume does not interrupt a committed edit or create a journal gap", async () => {
  let full = true;
  const stored = new Map();
  const errors = [];
  const manager = createDocumentRecoveryManager({
    get: key => stored.get(key),
    put: (key, text) => {
      if (full) throw new Error("disk full");
      stored.set(key, text);
    },
    delete: key => stored.delete(key),
  }, { onAppendError: error => errors.push(error.message) });
  const key = "path:D:/original.ccjs";
  const edit = revision => manager.append(key, { revision: revision - 1 }, {
    beforeRevision: revision - 1, revision, upsertEntities: [],
  });
  assert.equal(await edit(1), false);
  full = false;
  assert.equal(await edit(2), false);
  assert.deepEqual(errors, ["disk full"]);
  assert.equal(stored.has(key), false);
  assert.equal(await manager.append("path:C:/other.ccjs", {}, {
    beforeRevision: 0, revision: 1, upsertEntities: [],
  }), true);
  await manager.compact(key);
  assert.equal(await edit(3), true);
  const { journal } = await parseRecoveryJournal(stored.get(key));
  assert.equal(journal.records.length, 1);
  assert.equal(journal.records[0].patch.beforeRevision, 2);
});

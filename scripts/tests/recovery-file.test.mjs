import assert from "node:assert/strict";
import test from "node:test";
import { createDocumentRecoveryManager, recoverLoadedDocument, recoveryDocumentKey } from "../../viewer/document_recovery.js";
import { createDocumentFlow } from "../../viewer/document_flow.js";
import { createBrowserDocumentTabs } from "../../viewer/browser_document_tabs.js";
import { chemsemaOpenAcceptString, chemsemaOpenAcceptTypes } from "../../viewer/file_io.js";

const base = {
  format: { name: "chemsema", version: "0.2" },
  document: { id: "template" },
  entities: { scene: [] }, hierarchy: { roots: [], children: {} }, resources: {},
};
const patch = {
  beforeRevision: 0, revision: 1,
  upsertEntities: [{ entity: { id: "text", type: "text", payload: { text: "unsaved" } } }],
};
const path = "D:/图纸.ccjs";
const sidecar = "path:" + path;

function fixture() {
  const rows = new Map();
  const manager = createDocumentRecoveryManager({
    get: k => rows.get(k),
    put: (k, text) => rows.set(k, text),
    delete: k => rows.delete(k),
    sessionKeys: prefix => [...rows.keys()].filter(k => k.startsWith(prefix)),
  });
  return { rows, manager };
}

test("a replacement file never appends to or compacts the other drawing's journal", async () => {
  const { rows, manager } = fixture();
  await manager.append(sidecar, base, patch);
  const before = rows.get(sidecar);
  const replacement = { ...base, document: { id: "replacement" } };
  const engine = { documentJson: () => JSON.stringify(replacement) };
  const result = await recoverLoadedDocument(manager, sidecar, engine);
  assert.ok(result.baseMismatch);
  const fresh = recoveryDocumentKey(replacement, path, "图纸.ccjs", engine);
  await manager.append(fresh, replacement, patch);
  assert.equal(rows.get(sidecar), before);
  await manager.compact(fresh);
  assert.equal(rows.get(sidecar), before);
  assert.equal(recoveryDocumentKey(replacement, "D:/other.ccjs", "other.ccjs", engine), "path:D:/other.ccjs");
});

test("explicit journal import is independent, checked against the base digest, and remains recoverable", async () => {
  const { rows, manager } = fixture();
  await manager.append(sidecar, base, patch);
  const source = rows.get(sidecar);
  const engine = {};
  const result = await manager.importJournal(source + "{", doc => {
    assert.equal(doc.entities.scene[0].payload.text, "unsaved");
    return engine;
  });
  assert.ok(result.ignoredTruncatedTail);
  const draft = recoveryDocumentKey(base, null, null, engine);
  assert.match(draft, /^draft:/);
  assert.equal(rows.get(draft), source);
  await manager.compact(draft);
  assert.equal(rows.get(sidecar), source);
  await assert.rejects(manager.importJournal(source.replace("template", "other"), assert.fail), /different base/);
  await assert.rejects(manager.importJournal(source.replace("unsaved", "wrong"), assert.fail), /hash/i);
  assert.equal(rows.size, 1);
});

test("desktop Open forwards only the selected journal and never requests the missing source", async () => {
  const opened = [];
  const options = {
    state: {}, documentTabs: [], isDesktopShell: () => true, appRuntimeReady: () => Promise.resolve(),
    desktopFileHost: {
      available: true, chooseOpenPath: () => path + ".journal",
      readRecoveryJournal: p => { assert.equal(p.replaceAll("\\", "/"), path); return "snapshot"; },
      readPath: assert.fail,
    },
    finishActiveTextEditor: () => {}, saveActiveDocumentTabState: () => {},
    openRecoveryFile: text => opened.push(text),
  };
  const flow = createDocumentFlow(options);
  const tabs = createBrowserDocumentTabs({ ...options, openDocumentPath: flow.openDocumentPath });
  await tabs.chooseAndOpenDocumentTab();
  assert.deepEqual(opened, ["snapshot"]);
  assert.ok(chemsemaOpenAcceptString().split(",").includes(".journal"));
  assert.ok(chemsemaOpenAcceptTypes().some(t => Object.values(t.accept).flat().includes(".journal")));
});

test("failed journal open cleans only the temporary imported copy", async () => {
  const { rows, manager } = fixture();
  await manager.append(sidecar, base, patch);
  const original = new Map(rows);
  await assert.rejects(manager.importJournal(rows.get(sidecar), async () => {
    throw new Error("Document validation failed");
  }), /validation failed/);
  assert.deepEqual(rows, original);
  await assert.rejects(manager.discardDraft({ key: sidecar, text: rows.get(sidecar) }), /safely discard/);
  assert.deepEqual(rows, original);
});

test("dropped journals bypass browser tab handoff and are never opened as drawings", async () => {
  const imported = [];
  const tabs = createBrowserDocumentTabs({
    state: {}, documentTabs: [], isDesktopShell: () => false, appRuntimeReady: () => Promise.resolve(),
    openRecoveryFile: text => imported.push(text),
    openDocumentFile: assert.fail,
  });
  await tabs.openDroppedDocumentFilesInTabs([{ name: "test.ccjs.JOURNAL", text: async () => "journal" }]);
  assert.deepEqual(imported, ["journal"]);
});

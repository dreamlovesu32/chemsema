import test from "node:test";
import assert from "node:assert/strict";
import { createDocumentRecoveryManager, recoveryDocumentKey } from "../../viewer/document_recovery.js";

const base = {
  format: { name: "chemsema", version: "0.2" },
  document: { id: "template" },
  entities: { scene: [{ id: "existing", type: "text", payload: { text: "original" } }] },
  hierarchy: { roots: ["existing"], children: {} },
};
const patch = {
  beforeRevision: 0, revision: 1,
  upsertEntities: [{ entity: { id: "added", type: "text", payload: { text: "new" } } }],
};
const draftKey = engine => recoveryDocumentKey(base, null, null, engine);
const noBlank = async () => { throw new Error("Unexpected fallback to blank"); };

async function fixture(t) {
  const rows = new Map();
  const store = {
    get: key => rows.get(key),
    put: (key, text) => rows.set(key, text),
    delete: key => rows.delete(key),
    sessionKeys: prefix => [...rows.keys()].filter(key => key.startsWith(prefix)),
    transferSession: (from, to, expected, text) => {
      if (rows.get(from) !== expected || rows.has(to)) return false;
      rows.set(to, text);
      return true;
    },
  };
  const first = createDocumentRecoveryManager(store);
  const next = createDocumentRecoveryManager(store);
  const key = draftKey({});
  await first.append(key, base, patch);
  if (globalThis.navigator?.locks) assert.deepEqual(await next.availableDraftKeys(), []);
  const text = rows.get(key);
  await first.compact(key);
  rows.set(key, text);
  t.after(async () => { for (const k of rows.keys()) await next.compact(k); });
  return { rows, key, next, text };
}

test("untitled template survives replay, second edit and cancelled close", async t => {
  const { rows, key, next } = await fixture(t);
  const [entry] = await next.listDrafts(noBlank);
  const engine = {};
  await next.restoreDraft(entry, doc => {
    assert.deepEqual(doc.entities.scene.map(e => e.payload.text), ["original", "new"]);
    return engine;
  });
  const target = draftKey(engine);
  if (globalThis.navigator?.locks) assert.equal(target, key);
  await next.append(target, {}, patch);
  const saved = rows.get(target);
  const undo = await next.discardForClose(target);
  assert.equal(rows.has(target), false);
  await undo();
  assert.equal(rows.get(target), saved);
  assert.equal((await next.recover(target, async () => base)).patches.length, 2);
});

test("failed open releases claim and changed draft cannot be replayed", async t => {
  const { rows, key, next, text } = await fixture(t);
  const [entry] = await next.listDrafts(noBlank);
  await assert.rejects(next.restoreDraft(entry, () => { throw new Error("load failed"); }), /load failed/);
  assert.deepEqual(await next.availableDraftKeys(), [key]);
  assert.equal(rows.get(key), text);
  rows.set(key, "updated");
  await assert.rejects(next.restoreDraft(entry, () => assert.fail()), /Draft changed/);
  assert.equal(rows.get(key), "updated");
});

test("mismatched embedded snapshot is skipped without removal", async t => {
  const { rows, key, next, text } = await fixture(t);
  const record = JSON.parse(text);
  record.draftBase.document.id = "wrong";
  const corrupt = JSON.stringify(record);
  rows.set(key, corrupt);
  assert.deepEqual(await next.listDrafts(noBlank), []);
  assert.equal(rows.get(key), corrupt);
});

test("pointer commits retain consecutive deltas without a full document refresh", async () => {
  const { createEditorCommandEngine } = await import("../../viewer/editor_command_engine.js");
  let revision = 0;
  const engine = {
    documentPatchJson: () => JSON.stringify({ beforeRevision: revision - 1, revision }),
    lastCommandResultJson: () => JSON.stringify({ changed: true, revision }),
  };
  const captured = [];
  const commands = createEditorCommandEngine({
    engine,
    syncDocumentFromEngine: () => assert.fail("unexpected full snapshot"),
    commitDeferredPatch: (delta, owner) => {
      assert.equal(owner, engine);
      captured.push(delta);
    },
  });
  const deferred = { sync: false, deferDocumentSync: true };
  for (const type of ["draw-bond", "add-arrow"]) {
    await commands.executeEngineCommand({ type }, () => { revision++; }, deferred);
  }
  await commands.executeEngineCommand({ type: "select" }, () => false, deferred);
  assert.deepEqual(captured, [{ beforeRevision: 0, revision: 1 }, { beforeRevision: 1, revision: 2 }]);
});

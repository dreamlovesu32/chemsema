import assert from "node:assert/strict";
import test from "node:test";
import { createDocumentRecoveryManager } from "../../viewer/document_recovery.js";

function fixture() {
  const files = new Map();
  const entered = Promise.withResolvers();
  const release = Promise.withResolvers();
  let first = true;
  const manager = createDocumentRecoveryManager({
    get: async key => files.get(key),
    put: async (key, text) => {
      if (first) {
        first = false;
        entered.resolve();
        await release.promise;
      }
      files.set(key, text);
    },
    delete: async key => files.delete(key),
  });
  const edit = (revision, key = "A") => manager.append(key, {}, {
    beforeRevision: revision - 1, revision, deletedEntityIds: ["entity-" + revision],
  });
  return { manager, edit, files, entered, release };
}

test("a slower first journal write cannot erase the next edit", async () => {
  const f = fixture();
  const first = f.edit(1);
  await f.entered.promise;
  const second = f.edit(2);
  await f.edit(1, "B");
  assert.ok(f.files.has("B"));
  f.release.resolve();
  await Promise.all([first, second]);
  const data = await f.manager.recover("A", () => ({}));
  assert.deepEqual(data.patches.map(p => p.deletedEntityIds), [["entity-1"], ["entity-2"]]);
});

test("an in-flight append cannot resurrect a discarded journal", async () => {
  const f = fixture();
  const first = f.edit(1);
  await f.entered.promise;
  const discard = f.manager.compact("A");
  f.release.resolve();
  await Promise.all([first, discard]);
  assert.equal(f.files.has("A"), false);
});

test("reopening a copy never inherits another file's edits without approval", async () => {
  const { recoveryDocumentKey } = await import("../../viewer/document_recovery.js");
  const doc = { document: { id: "doc_editor_untitled" } };
  const a = recoveryDocumentKey(doc, null, "原图甲.ccjs");
  const b = recoveryDocumentKey(doc, null, "原图乙.ccjs");
  assert.notEqual(a, b);
  assert.notEqual(recoveryDocumentKey(doc, null, null, {}), recoveryDocumentKey(doc, null, null, {}));
  const legacy = recoveryDocumentKey(doc);
  const f = fixture();
  f.release.resolve();
  await f.edit(1, legacy);
  const before = f.files.get(legacy);
  assert.equal(await f.manager.claimLegacy(b, legacy, () => ({}), () => false), false);
  assert.equal(f.files.get(legacy), before);
  assert.equal(await f.manager.claimLegacy(b, legacy, () => ({ other: true }), () => assert.fail()), false);
  assert.equal(await f.manager.claimLegacy(a, legacy, () => ({}), () => true), true);
  assert.equal(f.files.get(a), before);
  assert.equal(f.files.has(b), false);
  assert.equal(f.files.has(legacy), false);
});

test("rollback restores only an absent journal and keeps newer edits", async () => {
  const f = fixture();
  f.release.resolve();
  await f.edit(1);
  const data = f.files.get("A");
  const restore = await f.manager.discardForClose("A");
  assert.equal(f.files.has("A"), false);
  await restore();
  assert.equal(f.files.get("A"), data);
  const rollback = await f.manager.discardForClose("A");
  await f.edit(2);
  const newer = f.files.get("A");
  await rollback();
  assert.equal(f.files.get("A"), newer);
  assert.notEqual(newer, data);
});

import assert from "node:assert/strict";
import test from "node:test";
import { createDocumentRecoveryManager, recoveryDocumentKey } from "../../viewer/document_recovery.js";

const doc = { document: { id: "template" } };
const key = engine => recoveryDocumentKey(doc, null, "drawing.ccjs", engine);
const prefix = key();
const legacy = recoveryDocumentKey(doc);
const read = async () => doc;
const patch = { beforeRevision: 0, revision: 1, upsertEntities: [{ entity: { type: "text", payload: { text: "A" } } }] };

function fixture() {
  const rows = new Map();
  const manager = createDocumentRecoveryManager({
    get: k => rows.get(k),
    put: (k, v) => rows.set(k, v),
    delete: k => rows.delete(k),
    sessionKeys: p => [...rows.keys()].filter(k => k.startsWith(p)),
    transferSession(source, target, expected, text, keep) {
      if (rows.has(target) || rows.get(source) !== expected) return false;
      rows.set(target, text);
      if (!keep) rows.delete(source);
      return true;
    },
  });
  return { rows, manager };
}

test("browser sessions isolate same-name templates and preserve native paths", () => {
  const engine = {};
  assert.equal(key(engine), key(engine));
  assert.notEqual(key(engine), key({}));
  assert.ok(key(engine).startsWith(prefix + ":"));
  assert.equal(recoveryDocumentKey(doc, "D:/A", "drawing.ccjs", engine), "path:D:/A");
});

test("opening original leaves all sessions intact and duplicate previews collapse", async t => {
  const { rows, manager } = fixture();
  const source = key({}), target = key({});
  t.after(() => Promise.all([source, target].map(k => manager.compact(k))));
  await manager.append(source, doc, patch);
  rows.set(prefix, rows.get(source));
  await manager.append(legacy, {}, patch);
  const before = new Map(rows);
  const choose = fn => manager.chooseSession(target, prefix, legacy, read, fn);
  assert.equal(await choose(items => { assert.equal(items.length, 1); return null; }), false);
  assert.deepEqual(rows, before);
  assert.equal(await choose(() => 0), true);
  assert.equal(rows.get(source), before.get(source));
  assert.deepEqual((await manager.recover(target, read)).patches, [patch]);
  await manager.compact(target);
  assert.deepEqual(rows, before);
});

test("explicit legacy selection refuses a stale or missing journal", async t => {
  const { rows, manager } = fixture();
  const target = key({});
  t.after(() => manager.compact(target));
  await manager.append(legacy, doc, patch);
  const original = rows.get(legacy);
  for (const value of [undefined, "newer"]) {
    rows.set(legacy, original);
    await assert.rejects(manager.chooseSession(target, prefix, legacy, read, () => {
      rows.set(legacy, value);
      return 0;
    }), /entry changed/);
    assert.equal(rows.has(target), false);
    assert.equal(rows.get(legacy), value);
  }
  rows.set(legacy, original);
  assert.equal(await manager.chooseSession(target, prefix, legacy, read, () => 0), true);
  assert.equal(rows.get(target), original);
});

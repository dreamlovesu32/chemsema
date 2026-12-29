import {
  applyChemSemaDocumentPatch,
  canonicalChemSemaDocumentForSave,
  inflateChemSemaDocument,
  setChemSemaRuntimeRevision,
} from "./engine_bridge.js";
import {
  appendRecoveryPatch,
  createRecoveryJournal,
  documentSha256,
  parseRecoveryJournal,
  recoveryJournalJsonl,
} from "./recovery_journal.js";

const draftKeys = new WeakMap();
const restoredKeys = new WeakMap();
const unmatchedPaths = new WeakMap();

export function recoveryDocumentKey(document, filePath = null, fileName = null, engine = null) {
  const path = String(filePath || "").trim().replace(/\\/g, "/");
  // Do not mix new edits into a sidecar belonging to a previous file
  // at this path, or remove it when the replacement is saved.
  if (path && unmatchedPaths.get(engine) !== path.toLowerCase()) return `path:${path}`;
  const id = String(document?.document?.id || "").trim();
  const name = String(fileName || "");
  // Native IDs can be identical across copies of a template.
  if (name) {
    const prefix = `file:${JSON.stringify([name, id])}`;
    if (!engine) return prefix;
    if (!draftKeys.has(engine)) draftKeys.set(engine, Date.now() + ":" + crypto.randomUUID());
    return prefix + ":" + draftKeys.get(engine);
  }
  if (engine) {
    if (restoredKeys.has(engine)) return restoredKeys.get(engine);
    if (!draftKeys.has(engine)) draftKeys.set(engine, Date.now() + ":" + crypto.randomUUID());
    return "draft:" + draftKeys.get(engine);
  }
  return id ? `id:${id}` : null;
}

export async function discardDocumentRecovery(manager, tab) {
  if (!manager || !tab) return false;
  return manager.compact(recoveryDocumentKey(tab.currentDocument, tab.currentFilePath, tab.currentFileName, tab.editorEngine));
}

export function createDocumentRecoveryManager(store, { onAppendError } = {}) {
  const owned = new Map();
  const paused = new Set();
  const locks = globalThis.navigator?.locks;
  const lockName = key => "chemsema-recovery-" + key.slice(key.lastIndexOf(":") + 1);
  function release(key) {
    paused.delete(key);
    owned.get(key)?.();
    owned.delete(key);
  }
  async function own(key) {
    if (!locks || (!key.startsWith("file:") && !key.startsWith("draft:")) || owned.has(key)) return;
    await new Promise((resolve, reject) => {
      locks.request(lockName(key), () => new Promise(release => {
        owned.set(key, release);
        resolve();
      })).catch(reject);
    });
  }

  async function append(documentKey, baseDocument, patch) {
    if (!documentKey || paused.has(documentKey)) return false;
    try {
      return await persistPatch(documentKey, baseDocument, patch);
    } catch (error) {
      if (!onAppendError) throw error;
      // The engine already committed. Keep Save As and undo available, but
      // never append a later patch across a missing revision.
      paused.add(documentKey);
      onAppendError(error, documentKey);
      return false;
    }
  }

  async function persistPatch(documentKey, baseDocument, patch) {
    await own(documentKey);
    const existing = await store.get(documentKey);
    const journal = existing
      ? (await parseRecoveryJournal(existing, { recoverTruncatedTail: true })).journal
      : await createRecoveryJournal(await documentSha256(baseDocument));
    // A fresh engine restarts its revision counter after replay. Keep the
    // journal's revisions continuous across engine sessions.
    const beforeRevision = journal.records.at(-1)?.patch.revision;
    const journalPatch = beforeRevision === undefined ? patch : {
      ...patch,
      beforeRevision,
      revision: beforeRevision + (patch.revision - patch.beforeRevision),
    };
    // A named file can move, disappear or be replaced. Its first record
    // must carry the exact base needed to replay edits without the original.
    const firstDraft = !existing && /^(draft|file|path):/.test(documentKey);
    const record = await appendRecoveryPatch(journal, journalPatch);
    if (firstDraft) record.draftBase = baseDocument;
    await store.put(documentKey, recoveryJournalJsonl(journal));
    return true;
  }

  async function recover(documentKey, readBaseDocument) {
    if (!documentKey) return { patches: [], ignoredTruncatedTail: false };
    const jsonl = await store.get(documentKey);
    if (!jsonl) return { patches: [], ignoredTruncatedTail: false };
    const recovered = await parseRecoveryJournal(jsonl, { recoverTruncatedTail: true });
    const baseHash = await documentSha256(await readBaseDocument());
    if (recovered.journal.baseDocumentSha256 !== baseHash) {
      return { patches: [], ignoredTruncatedTail: false, baseMismatch: true };
    }
    if (recovered.ignoredTruncatedTail) {
      await store.put(documentKey, recoveryJournalJsonl(recovered.journal));
    }
    return {
      patches: recovered.journal.records.map((record) => record.patch),
      ignoredTruncatedTail: recovered.ignoredTruncatedTail,
      baseMismatch: false,
    };
  }

  async function compact(documentKey) {
    if (!documentKey) return false;
    await store.delete(documentKey);
    release(documentKey);
    return true;
  }

  // Reading a journal and writing its next record form a single operation.
  // A different document can still make progress during slow disk writes.
  const pending = new Map();
  function ordered(operation) {
    return async (key, ...args) => {
      const previous = pending.get(key);
      const run = () => operation(key, ...args);
      const task = previous ? previous.then(run, run) : Promise.resolve().then(run);
      pending.set(key, task);
      try {
        return await task;
      } finally {
        if (pending.get(key) === task) pending.delete(key);
      }
    };
  }

  const restore = ordered(async (key, original) => {
    await own(key);
    if (!await store.get(key)) await store.put(key, original);
  });
  const discardForClose = ordered(async key => {
    if (!key) return null;
    const original = await store.get(key);
    if (original) await store.delete(key);
    release(key);
    return original ? () => restore(key, original) : null;
  });
  // Older browser journals did not identify the file. Only migrate a
  // validated journal after the user has explicitly identified its owner.
  const claimLegacy = ordered(async (key, oldKey, readBase, confirm) => {
    if (!key || !oldKey || key === oldKey || await store.get(key)) return false;
    const text = await store.get(oldKey);
    if (!text) return false;
    const { journal } = await parseRecoveryJournal(text, { recoverTruncatedTail: true });
    if (!journal.records.length || journal.baseDocumentSha256 !== await documentSha256(await readBase())) return false;
    if (!await confirm()) return false;
    if (await store.get(key) || await store.get(oldKey) !== text) return false;
    await store.put(key, recoveryJournalJsonl(journal));
    if (await store.get(oldKey) === text) await store.delete(oldKey);
    return true;
  });
  const chooseSession = ordered(async (key, prefix, legacyKey, readBase, choose) => {
    const sources = await store.sessionKeys(prefix + ":");
    const candidates = [];
    const seen = new Set();
    let hash;
    for (const source of [...sources.sort().reverse(), prefix, legacyKey]) {
      if (!source || source === key) continue;
      const text = await store.get(source);
      if (!text) continue;
      let journal;
      try {
        ({ journal } = await parseRecoveryJournal(text, { recoverTruncatedTail: true }));
      } catch (error) {
        console.warn("Skipped unreadable recovery entry", error);
        continue;
      }
      hash ??= await documentSha256(await readBase());
      if (!journal.records.length || journal.baseDocumentSha256 !== hash) continue;
      const last = journal.records.at(-1);
      if (seen.has(last.recordSha256)) continue;
      seen.add(last.recordSha256);
      const changes = Array.isArray(last.patch.upsertEntities) ? last.patch.upsertEntities : [];
      const detail = changes.map(item => item?.entity?.payload?.text || item?.entity?.name || item?.entity?.type)
        .filter(Boolean).join(", ").slice(0, 100);
      const started = source.startsWith(prefix + ":") ? Number(source.slice(prefix.length + 1).split(":")[0]) : null;
      candidates.push({ source, text, journal, info: {
        started, detail, count: journal.records.length, legacy: source === legacyKey,
      } });
    }
    if (!candidates.length) return false;
    const index = await choose(candidates.map(item => item.info));
    if (!Number.isInteger(index) || !candidates[index]) return false;
    const { source, text, journal } = candidates[index];
    await own(key);
    const transfer = lock => store.transferSession(source, key, text, recoveryJournalJsonl(journal), !lock);
    // An active editor retains its journal. The new tab receives an independent copy.
    try {
      const moved = locks ? await locks.request(lockName(source), { ifAvailable: true }, transfer) : await transfer(null);
      if (!moved) throw new Error("The recovery entry changed while opening. Reopen the file to review the latest version.");
    } catch (error) {
      release(key);
      throw error;
    }
    return true;
  });

  async function availableDraftKeys() {
    const keys = [
      ...await store.sessionKeys("draft:"),
      ...await store.sessionKeys("file:"),
    ];
    if (!keys.length) return [];
    const held = new Set((await locks?.query())?.held.map(lock => lock.name));
    return keys.filter(key => !owned.has(key) && !held.has(lockName(key))).sort().reverse();
  }

  async function listDrafts(readBlank) {
    const entries = [];
    let blank;
    for (const key of await availableDraftKeys()) {
      const text = await store.get(key);
      if (!text) continue;
      try {
        const { journal } = await parseRecoveryJournal(text, { recoverTruncatedTail: true });
        const named = key.startsWith("file:");
        const split = named ? key.lastIndexOf("]:") + 1 : "draft".length;
        if (named && (!split || !journal.records[0].draftBase)) continue;
        const sourceName = named ? JSON.parse(key.slice(5, split))[0] : null;
        const base = journal.records[0].draftBase ?? (blank ??= await readBlank());
        if (await documentSha256(base) !== journal.baseDocumentSha256) {
          throw new Error("The original draft snapshot does not match.");
        }
        const patch = journal.records.at(-1).patch;
        const detail = (patch.upsertEntities || []).map(item => item?.entity?.payload?.text
          || item?.entity?.name || item?.entity?.type).filter(Boolean).join(", ").slice(0, 100);
        entries.push({
          key, text, base, journal, detail, sourceName, count: journal.records.length,
          started: Number(key.slice(split + 1).split(":")[0]),
        });
      } catch (error) {
        console.warn("Skipped unreadable draft", error);
      }
    }
    return entries.sort((a, b) => b.started - a.started);
  }

  // Opening a journal explicitly must never bind the tab to its source
  // file. Keep the imported edits under a separate, unsaved draft key.
  async function importJournal(text, open) {
    const { journal, ignoredTruncatedTail } = await parseRecoveryJournal(text, { recoverTruncatedTail: true });
    const base = journal.records[0].draftBase;
    if (!base) throw new Error("This older recovery file needs the original drawing. Open the original with its journal alongside it.");
    if (await documentSha256(base) !== journal.baseDocumentSha256) {
      throw new Error("The recovery file contains a different base drawing.");
    }
    const document = replayRecovery(inflateChemSemaDocument(structuredClone(base)), journal.records.map(record => record.patch));
    const key = recoveryDocumentKey(document, null, null, {});
    await own(key);
    let stored = false;
    try {
      await store.put(key, recoveryJournalJsonl(journal));
      stored = true;
      const engine = await open(document);
      restoredKeys.set(engine, key);
    } catch (error) {
      try {
        if (stored) await store.delete(key);
      } finally {
        release(key);
      }
      throw error;
    }
    return { ignoredTruncatedTail };
  }

  async function discardDraft({ key, text }) {
    if (!locks || !/^(draft|file):/.test(key)) throw new Error("Cannot safely discard this entry.");
    const removed = await locks.request(lockName(key), { ifAvailable: true }, lock =>
      lock && store.discardSession(key, text));
    if (!removed) throw new Error("Draft changed or already open. Please review the list again.");
  }

  async function restoreDraft(entry, open) {
    const { key, text, journal, base } = entry;
    const changed = () => new Error("Draft changed or already open. Please review the list again.");
    if (locks) {
      await new Promise((resolve, reject) => {
        locks.request(lockName(key), { ifAvailable: true }, lock => {
          if (!lock) return reject(changed());
          return new Promise(done => {
            owned.set(key, done);
            resolve();
          });
        }).catch(reject);
      });
    }
    try {
      if (await store.get(key) !== text) throw changed();
      const document = replayRecovery(inflateChemSemaDocument(structuredClone(base)), journal.records.map(record => record.patch));
      const engine = await open(document);
      if (locks) {
        restoredKeys.set(engine, key);
      } else {
        // Without cross-window locks retain the original as a fallback.
        const target = recoveryDocumentKey(document, null, null, engine);
        if (!await store.transferSession(key, target, text, recoveryJournalJsonl(journal), true)) throw changed();
      }
    } catch (error) {
      release(key);
      throw error;
    }
  }

  return { availableDraftKeys, listDrafts, restoreDraft, discardDraft, importJournal, append: ordered(append), recover: ordered(recover), compact: ordered(compact), discardForClose, claimLegacy, chooseSession };
}

export async function recoverLoadedDocument(manager, documentKey, engine, options = null) {
  let base;
  const readBase = async () => {
    // Journal patches are based on the engine snapshot after loading, which
    // can differ from the on-disk JSON even when the document is unchanged.
    base = inflateChemSemaDocument(JSON.parse(await engine.documentJson()));
    return canonicalChemSemaDocumentForSave(base);
  };
  if (options?.choose) await manager.chooseSession(documentKey, options.prefix, options.key, readBase, options.choose);
  else if (options) await manager.claimLegacy(documentKey, options.key, readBase, options.confirm);
  const recovery = await manager.recover(documentKey, readBase);
  if (recovery.baseMismatch && documentKey?.startsWith("path:")) {
    unmatchedPaths.set(engine, documentKey.slice(5).toLowerCase());
  }
  if (recovery.baseMismatch || !recovery.patches.length) return recovery;

  return {
    document: replayRecovery(base, recovery.patches),
    recovered: true,
    patchCount: recovery.patches.length,
    ignoredTruncatedTail: recovery.ignoredTruncatedTail,
  };
}

function replayRecovery(base, patches) {
  setChemSemaRuntimeRevision(base, patches[0].beforeRevision);
  for (const patch of patches) {
    if (!applyChemSemaDocumentPatch(base, patch)) {
      throw new Error(`Recovery patch revision gap at ${patch.beforeRevision} -> ${patch.revision}.`);
    }
  }
  return canonicalChemSemaDocumentForSave(base);
}

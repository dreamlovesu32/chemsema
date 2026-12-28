import assert from "node:assert/strict";
import { createDocumentTabStateHost } from "../viewer/document_tab_state_host.js";

for (const mode of ["delayed-read", "delayed-write", "replaced-path", "retry"]) {
  let version = 1;
  let once = true;
  const writes = [];
  const gate = Promise.withResolvers();
  const started = Promise.withResolvers();
  const path = "C:/QA/chemsema-ole-edit-session.ccjs";
  const tab = {
    id: "A", currentFilePath: path, currentDocument: { version },
    editorEngine: {
      revision: () => version,
      documentJson: async () => {
        const json = JSON.stringify({ version });
        if (once && (mode === "delayed-read" || mode === "replaced-path")) {
          once = false;
          started.resolve();
          await gate.promise;
        }
        return json;
      },
      documentCdxml: () => "<CDXML version='" + version + "'/>",
      renderListJson: () => JSON.stringify([version]),
    },
  };
  const state = {};
  const host = createDocumentTabStateHost({
    state, getActiveDocumentTabId: () => "A", documentTabs: [tab],
    refreshCommandAvailability() {},
    desktopFileHost: {
      async writeOleEditPayload(destination, payload) {
        if (once && mode === "retry") {
          once = false;
          throw new Error("read only");
        }
        if (once && mode === "delayed-write") {
          once = false;
          started.resolve();
          await gate.promise;
        }
        writes.push({ destination, version: JSON.parse(payload.chemsemaDocumentJson).version,
          preview: JSON.parse(payload.renderListJson)[0], cdxml: payload.cdxml });
      },
    },
  });
  const sync = () => host.syncOleEditDocumentTabToOffice(tab);
  const first = sync();
  if (mode === "retry") {
    await assert.rejects(first, /read only/);
    assert.equal(tab.oleSyncedRevision, undefined);
    await sync();
  } else {
    await started.promise;
    if (mode === "replaced-path") {
      tab.currentFilePath = "C:/QA/unrelated.ccjs";
      gate.resolve();
      await first;
      assert.deepEqual(writes, []);
      assert.equal(tab.oleSyncedRevision, undefined);
      console.log(mode, "passed");
      continue;
    }
    version++;
    tab.currentDocument = { version };
    const second = sync();
    await new Promise(resolve => setImmediate(resolve));
    gate.resolve();
    await Promise.all([first, second]);
  }
  console.log(mode, JSON.stringify({ writes, synced: state.oleSyncedRevision }));
  assert.equal(writes.at(-1).version, version);
  assert.equal(tab.oleSyncedRevision, version);
  assert.equal(state.oleSyncedRevision, version);
  for (const item of writes) {
    assert.equal(item.destination, path);
    assert.equal(item.preview, item.version);
    assert.equal(item.cdxml, "<CDXML version='" + item.version + "'/>");
  }
}

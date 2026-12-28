import assert from "node:assert/strict";
import test from "node:test";
import { createAppWindowLifecycleHost } from "../../viewer/app_window_lifecycle.js";
import { createDocumentFlow } from "../../viewer/document_flow.js";

function fixture(source = "source.ccjs") {
  let dirty = true;
  let choice = null;
  let accept = true;
  const effects = [];
  const prompts = [];
  const state = {
    currentFileName: source,
    currentFilePath: "C:/lab/" + source,
    editorEngine: {
      revision: () => 9,
      documentJson: () => '{"text":"中文","arrow":true}',
      documentMol: () => "single molecule",
      documentSdf: () => "structure only",
      documentSvg: () => "<svg/>",
    },
  };
  const tab = { id: "original" };
  const desktopFileHost = {
    available: true,
    chooseSavePath: async name => { prompts.push(name); return choice; },
    writePath: async (path, content, format) => {
      effects.push({ path, content, format });
      return { path };
    },
  };
  const noop = () => {};
  const flow = createDocumentFlow({
    state, desktopFileHost, viewerTitle: {}, activeDocumentTab: () => tab,
    currentDocumentIsDirty: () => dirty, finishActiveTextEditor: noop,
    refreshCommandAvailability: noop,
    markCurrentDocumentSaved: () => { dirty = false; effects.push("saved"); },
    compactRecoveryJournal: () => effects.push("compact"),
  });
  const lifecycle = createAppWindowLifecycleHost({
    state, desktopFileHost, documentTabs: [tab], getActiveDocumentTabId: () => tab.id,
    isDesktopShell: () => true, documentTabIsDirty: () => dirty,
    saveCurrentDocument: flow.saveCurrentDocumentForClose, isAbortError: () => false,
    saveActiveDocumentTabState: noop, renderDocumentTabs: noop, syncWindowTitle: noop,
  });
  globalThis.window = {
    confirm: () => accept,
    alert: message => assert.fail(message),
  };
  return {
    state, effects, prompts, flow, dirty: () => dirty,
    choose: path => { choice = path; },
    rejectExport: () => { accept = false; },
    close: () => lifecycle.saveDocumentTabBeforeClose(tab),
  };
}

for (const extension of ["sdf", "SD", "MoL", "svg"]) {
  test(extension + " export keeps the editable path and cannot satisfy save on close", async t => {
    t.after(() => { delete globalThis.window; });
    const f = fixture();
    const path = "C:/lab/copy." + extension;
    f.choose(path);
    assert.equal(await f.flow.saveCurrentDocumentAs(), true);
    assert.equal(f.effects.length, 1);
    assert.equal(f.effects[0].path, path);
    if (extension === "MoL") {
      assert.equal(f.effects[0].format, "mol");
      assert.equal(f.effects[0].content, "single molecule");
    }
    assert.equal(f.dirty(), true);
    assert.equal(f.state.currentFileName, "source.ccjs");
    assert.equal(f.state.currentFilePath, "C:/lab/source.ccjs");
    assert.equal(await f.flow.saveCurrentDocument(), true);
    assert.equal(f.effects[1].path, "C:/lab/source.ccjs");
    assert.deepEqual(JSON.parse(f.effects[1].content), { text: "中文", arrow: true });
    assert.deepEqual(f.effects.slice(2), ["saved", "compact"]);

    const untitled = fixture();
    untitled.state.currentFileName = null;
    untitled.state.currentFilePath = null;
    untitled.choose(path);
    assert.equal(await untitled.close(), false);
    assert.equal(untitled.effects.length, 1);
    assert.equal(untitled.effects[0].path, path);
    assert.equal(untitled.dirty(), true);
    assert.equal(untitled.state.currentFilePath, null);
  });
}
test("SDF source on close offers a complete editable copy and supports cancel", async t => {
  t.after(() => { delete globalThis.window; });
  const f = fixture("sample.sdf");
  assert.equal(await f.close(), false);
  assert.deepEqual(f.prompts, ["sample.ccjz"]);
  assert.deepEqual(f.effects, []);
  f.choose("C:/lab/sample.ccjz");
  assert.equal(await f.close(), true);
  assert.equal(f.effects[0].format, "ccjz");
  assert.equal(f.dirty(), false);
});
test("rejecting loss with an SD source does not write or compact", async t => {
  t.after(() => { delete globalThis.window; });
  const f = fixture("sample.sd");
  f.rejectExport();
  assert.equal(await f.flow.saveCurrentDocument(), false);
  assert.deepEqual(f.effects, []);
  assert.equal(f.dirty(), true);
});

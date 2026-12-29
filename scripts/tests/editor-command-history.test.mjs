import { createEditorCommandEngine } from "../../viewer/editor_command_engine.js";
import assert from "node:assert/strict";
import test from "node:test";
import { createEditorCommandController } from "../../viewer/editor_command_controller.js";

test("only native file drops can paste image paths and never duplicate their preview", async () => {
  const calls = [];
  let payload = { imageFilePaths: ["C:\\QA\\示例.png"], imageMimeType: "image/png", imageDataBase64: "preview" };
  const controller = createEditorCommandController({
    state: () => ({ editorEngine: { pasteClipboardJson: () => true } }),
    isEditingRustDocument: () => true,
    renderDocumentChange: () => { throw new Error("re-rendered an applied image patch"); },
    desktopFileHost: { available: true, readClipboard: () => payload },
    insertClipboardImagePaths: (paths) => { calls.push(paths); },
    insertClipboardImage: () => { throw new Error("duplicate preview"); },
  });
  await controller.pasteFromSystemClipboard({ imageFilePaths: payload.imageFilePaths });
  assert.deepEqual(calls, []);
  assert.equal(await controller.runEditorCommand("paste", { requireChange: true }), true);
  assert.deepEqual(calls, [payload.imageFilePaths]);
  await controller.pasteFromSystemClipboard({ ...payload, chemsemaFragmentJson: "{}" });
  const comment = btoa(JSON.stringify({ chemsemaDocumentJson: "{}", imageFilePaths: ["C:\\QA\\other.jpg"] }));
  payload = { text: `plain\n<!--ChemSemaClipboardPayload:v1:${comment}-->` };
  await controller.pasteFromSystemClipboard();
  assert.equal(calls.length, 1);
});

for (const command of ["undo", "redo"]) {
  test(`${command} uses the versioned command pipeline instead of a stale direct mutation result`, async () => {
    const calls = [];
    const editorEngine = {
      [command]: () => { throw new Error(`direct ${command} must not run`); },
    };
    const controller = createEditorCommandController({
      state: () => ({ editorEngine }),
      isEditingRustDocument: () => true,
      commandEngine: {
        executeEngineCommand: async (receivedCommand, apply) => {
          calls.push({ receivedCommand, apply });
          return { changed: true, command: { type: receivedCommand } };
        },
      },
      renderDocumentChange: (result) => calls.push({ rendered: result.command.type }),
      renderDocument: () => { throw new Error("full render fallback must not run"); },
    });

    assert.equal(await controller.runEditorCommand(command), true);
    assert.equal(calls[0].receivedCommand, command);
    assert.equal(calls[0].apply, undefined);
    assert.deepEqual(calls[1], { rendered: command });
  });
}

test("history retains the direct fallback when no command engine exists", async () => {
  let undoCalls = 0;
  const controller = createEditorCommandController({
    state: () => ({ editorEngine: { undo: () => { undoCalls += 1; return true; } } }),
    isEditingRustDocument: () => true,
    syncDocumentFromEngine: async () => {},
    renderDocumentChange: () => true,
  });
  assert.equal(await controller.runEditorCommand("undo"), true);
  assert.equal(undoCalls, 1);
});

test("select all invalidates the revision-stable interaction cache before rendering", async () => {
  const calls = [];
  const controller = createEditorCommandController({
    state: () => ({ editorEngine: { selectAll: () => { calls.push("select"); return true; } } }),
    isEditingRustDocument: () => true,
    activateEditorTool: async () => calls.push("activate"),
    invalidateEditorEngineReadCache: () => calls.push("invalidate"),
    renderEditorOverlay: () => calls.push("render"),
    refreshCommandAvailability: () => calls.push("refresh"),
  });

  assert.equal(await controller.runEditorCommand("select-all"), true);
  assert.deepEqual(calls, ["activate", "select", "invalidate", "render", "refresh"]);
});

test("a failed system clipboard write leaves the selected drawing and history unchanged", async (context) => {
  context.mock.method(console, "warn", () => {});
  const calls = [];
  const engine = {
    clipboardSelectionJson: () => '{"bond":"selected"}',
    clipboardDocumentJson: () => '{"document":"selected"}',
    clipboardCdxml: () => "<CDXML/>",
    cutSelection: () => { calls.push("cut"); return true; },
  };
  const controller = createEditorCommandController({
    state: () => ({ editorEngine: engine }),
    isEditingRustDocument: () => true,
    desktopFileHost: {
      available: true,
      async writeClipboard() {
        calls.push("publish");
        throw new Error("Clipboard is occupied.");
      },
    },
    syncDocumentFromEngine: () => calls.push("sync"),
    renderDocumentChange: () => calls.push("render"),
    renderEditorOverlay() {},
    refreshCommandAvailability() {},
  });

  const handled = await controller.runEditorCommand("cut");
  assert.deepEqual(calls, ["publish"]);
  assert.equal(handled, false);
});

test("cut publishes the original selection and leaves any later selection in place", async () => {
  for (const changeSelection of [false, true]) {
    const calls = [];
    let fragment = '{"bond":"original"}';
    const engine = {
      clipboardSelectionJson: () => fragment,
      clipboardCdxml: () => "<CDXML/>",
      cutSelection: () => { calls.push("cut"); return true; },
    };
    const controller = createEditorCommandController({
      state: () => ({ editorEngine: engine }),
      isEditingRustDocument: () => true,
      desktopFileHost: {
        available: true,
        async writeClipboard(payload) {
          calls.push("publish");
          assert.equal(payload.chemsemaFragmentJson, '{"bond":"original"}');
          assert.equal(payload.cdxml, "<CDXML/>");
          if (changeSelection) fragment = '{"bond":"later"}';
        },
      },
      syncDocumentFromEngine: () => {},
      renderDocumentChange: () => true,
      renderEditorOverlay() {},
      refreshCommandAvailability() {},
    });
    assert.equal(await controller.runEditorCommand("cut"), !changeSelection);
    assert.deepEqual(calls, changeSelection ? ["publish"] : ["publish", "cut"]);
  }
});

test("an unrelated system clipboard does not paste a stale selection", async (context) => {
  context.mock.method(console, "warn", () => {});
  context.mock.method(console, "error", () => {});
  const calls = [];
  const fragment = '{"bond":"original"}';
  const engine = {
    copySelection: () => true,
    clipboardSelectionJson: () => fragment,
    pasteClipboardJson: (selection) => { calls.push(selection); return true; },
    pasteClipboard: () => { calls.push("internal"); return true; },
  };
  let clipboardUnavailable = false;
  let clipboardPayload = { text: "Unrelated text" };
  const controller = createEditorCommandController({
    state: () => ({ editorEngine: engine }),
    isEditingRustDocument: () => true,
    desktopFileHost: {
      available: true,
      writeClipboard: () => {},
      readClipboard: () => {
        if (clipboardUnavailable) throw new Error("Clipboard is occupied.");
        return clipboardPayload;
      },
    },
    insertClipboardImage: () => { throw new Error("Image cannot be decoded."); },
    syncDocumentFromEngine: () => {},
    renderDocumentChange: () => true,
    renderEditorOverlay() {},
    refreshCommandAvailability() {},
  });

  await controller.runEditorCommand("copy");
  await controller.runEditorCommand("paste");
  await controller.runEditorCommand("paste", { clipboardPayload: { text: "" } });
  clipboardPayload = { imageMimeType: "image/png", imageDataBase64: "invalid-image-data" };
  await assert.rejects(controller.runEditorCommand("paste"), /Image cannot be decoded/);
  assert.deepEqual(calls, []);

  clipboardUnavailable = true;
  await controller.runEditorCommand("paste");
  assert.deepEqual(calls, [fragment]);
});

test("browser toolbar paste prefers the current HTML fragment and respects plain text replacements", async (t) => {
  const calls = [];
  const fragment = '{"condition":"加热回流 2 h"}';
  const text = "<CDXML><page/></CDXML>";
  const encoded = Buffer.from(JSON.stringify({ chemsemaFragmentJson: fragment })).toString("base64");
  const html = `<div data-chemsema-payload-base64="${encoded}"></div>`;
  let data = { "text/html": html, "text/plain": text };
  const clipboard = {
    read: async () => [{
      types: Object.keys(data),
      getType: async (type) => new Blob([data[type]], { type }),
    }],
    readText: async () => data["text/plain"],
  };
  const prior = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard } });
  t.after(() => {
    if (prior) Object.defineProperty(globalThis, "navigator", prior);
    else delete globalThis.navigator;
  });
  const engine = {
    pasteClipboardJson: (value) => { calls.push(value); return true; },
    pasteCdxml: (value) => { calls.push(value); return true; },
  };
  const controller = createEditorCommandController({
    state: () => ({ editorEngine: engine }),
    isEditingRustDocument: () => true,
    syncDocumentFromEngine() {},
    renderDocumentChange: () => true,
    renderEditorOverlay() {},
    refreshCommandAvailability() {},
  });
  await controller.runEditorCommand("paste");
  data = { "text/plain": "unrelated" };
  await controller.runEditorCommand("paste");
  data = { "text/plain": text, "text/html": "<p>other</p>" };
  await controller.runEditorCommand("paste");
  clipboard.read = async () => { throw new Error("text only"); };
  await controller.runEditorCommand("paste");
  assert.deepEqual(calls, [fragment, text, text]);
});

test("native CDXML text pastes the complete portable clipboard fragment first", async () => {
  const calls = [];
  const controller = createEditorCommandController({
    state: () => ({
      editorEngine: {
        pasteClipboardJson: (fragment) => { calls.push(fragment); return true; },
        pasteCdxml: () => { throw new Error("CDXML must remain the fallback"); },
      },
    }),
  });
  const fragment = JSON.stringify({ label: "测试 δ" });
  const encoded = Buffer.from(JSON.stringify({ chemsemaFragmentJson: fragment }), "utf8").toString("base64");
  const text = "<CDXML/>\r\n<!--ChemSemaClipboardPayload:v1:" + encoded + "-->\r\n";

  assert.deepEqual(await controller.pasteFromNativeClipboard({ text }), { changed: true });
  assert.deepEqual(calls, [fragment]);
});

test("invalid native clipboard comment does not block editable CDXML paste", async () => {
  const calls = [];
  const controller = createEditorCommandController({
    state: () => ({
      editorEngine: {
        pasteClipboardJson: () => { throw new Error("Invalid metadata must not be used"); },
        pasteCdxml: (text) => { calls.push(text); return true; },
      },
    }),
  });
  const text = "<CDXML/>\n<!--ChemSemaClipboardPayload:v1:?-->\n";

  assert.deepEqual(await controller.pasteFromNativeClipboard({ text }), { changed: true });
  assert.deepEqual(calls, [text]);
});

test("chromatography hit data uses the engine commit result and preserves the document patch", async () => {
  const engineResult = { changed: true, beforeRevision: 1, revision: 2, targets: { objects: ["plate"] } };
  const patch = { replaceObjects: ["plate"] };
  const rawHit = JSON.stringify({ objectId: "plate", laneIndex: 0, spotIndex: 0, rf: 0.7 });
  const applied = [];
  const committed = [];
  const commandEngine = createEditorCommandEngine({
    engine: {
      revision: () => 2,
      lastCommandResultJson: () => JSON.stringify(engineResult),
      documentPatchJson: () => JSON.stringify(patch),
    },
    applyDocumentPatch: (value) => {
      applied.push(value);
      return true;
    },
    onDocumentCommitted: (result) => committed.push(result),
  });

  const result = await commandEngine.executeEngineCommand("set-tlc-spot-position", () => rawHit);

  assert.equal(result.rawResult, rawHit);
  assert.equal(result.changed, true);
  assert.equal(result.revision, 2);
  assert.deepEqual(applied, [patch]);
  assert.deepEqual(committed, [result]);
});

test("paste routes whole MOL and SDF blocks to the engine without trimming empty titles", async () => {
  const calls = [];
  const notices = [];
  const controller = createEditorCommandController({
    state: () => ({
      editorEngine: {
        pasteClipboardJson: () => false,
        pasteSdf(text) {
          calls.push(text);
          if (!text.includes("M  END")) throw new Error("Missing terminator");
          return true;
        },
      },
    }),
    transientNotificationHost: { show: (text) => notices.push(text) },
  });
  const mol = "\r\n  Test\r\n\r\n  1  0  0  0  0  0  0  0  0  0999 V2000\r\n    0.0000    0.0000    0.0000 O   0  0\r\nM  END\r\n";
  const sdf = "sample\n  Test\n\n  0  0  0     0  0            999 V3000\nM  V30 BEGIN CTAB\nM  V30 END CTAB\nM  END\n$$$$\n";
  for (const text of [mol, sdf]) {
    assert.deepEqual(await controller.pasteFromNativeClipboard({ text }), { changed: true });
  }
  for (const text of ["V2000", "a note about M  END", "x\ny\nz\nV3000"]) {
    assert.equal(await controller.pasteFromNativeClipboard({ text }), false);
  }
  const broken = mol.split("M  END")[0];
  assert.equal(await controller.pasteFromNativeClipboard({ text: broken }), false);
  assert.deepEqual(calls, [mol, sdf, broken]);
  assert.match(notices[0], /Missing terminator/);
});

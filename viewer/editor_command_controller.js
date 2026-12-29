let portableClipboardPayload = null;

function portableClipboardHtml(payload) {
  const fragmentBytes = new TextEncoder().encode(payload.chemsemaFragmentJson || "");
  let fragmentBinary = "";
  for (let offset = 0; offset < fragmentBytes.length; offset += 0x8000) {
    fragmentBinary += String.fromCharCode(...fragmentBytes.subarray(offset, offset + 0x8000));
  }
  const fragmentBase64 = btoa(fragmentBinary);
  const payloadBytes = new TextEncoder().encode(JSON.stringify(payload));
  let payloadBinary = "";
  for (let offset = 0; offset < payloadBytes.length; offset += 0x8000) {
    payloadBinary += String.fromCharCode(...payloadBytes.subarray(offset, offset + 0x8000));
  }
  const payloadBase64 = btoa(payloadBinary);
  const encoded = encodeURIComponent(JSON.stringify(payload))
    .replace(/&/g, "&amp;")
    .replace(/"/g, "&quot;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
  return `<div data-chemsema-clipboard-v1="${encoded}" data-chemsema-payload-base64="${payloadBase64}" data-chemsema-clipboard-base64="${fragmentBase64}"></div>`;
}

function clipboardPayloadFromUnicodeText(text) {
  if (typeof text !== "string") {
    return null;
  }
  const marker = "\n<!--ChemSemaClipboardPayload:v1:";
  const trimmed = text.trimEnd();
  const start = trimmed.lastIndexOf(marker);
  if (start < 0 || !trimmed.endsWith("-->")) {
    return null;
  }
  try {
    const bytes = Uint8Array.from(atob(trimmed.slice(start + marker.length, -3)),
      (value) => value.charCodeAt(0));
    const payload = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
    if (typeof payload?.chemsemaFragmentJson !== "string"
      && typeof payload?.chemsemaDocumentJson !== "string") {
      return null;
    }
    return { ...payload, text };
  } catch {
    return null;
  }
}

export function structuredClipboardPayload(clipboardData) {
  if (!clipboardData) {
    return null;
  }
  const portable = clipboardData.getData("application/x-chemsema-clipboard+json");
  if (portable) {
    try {
      const payload = JSON.parse(portable);
      if (typeof payload?.chemsemaFragmentJson === "string"
        || typeof payload?.chemsemaDocumentJson === "string") {
        return payload;
      }
    } catch {
      // Other applications may also supply a fragment or CDXML fallback.
    }
  }
  const custom = clipboardData.getData("application/x-chemsema-fragment+json");
  if (custom) {
    return { chemsemaFragmentJson: custom };
  }
  const html = clipboardData.getData("text/html");
  const payloadBase64Match = html.match(/data-chemsema-payload-base64=(?:"([^"]+)"|'([^']+)')/i);
  if (payloadBase64Match) {
    try {
      const bytes = Uint8Array.from(atob(payloadBase64Match[1] || payloadBase64Match[2]), (value) => value.charCodeAt(0));
      return JSON.parse(new TextDecoder().decode(bytes));
    } catch (error) {
      console.warn("Failed to decode ChemSema clipboard payload", error);
    }
  }
  const base64Match = html.match(/data-chemsema-clipboard-base64=(?:"([^"]+)"|'([^']+)')/i);
  if (base64Match) {
    try {
      const bytes = Uint8Array.from(atob(base64Match[1] || base64Match[2]), (value) => value.charCodeAt(0));
      return { chemsemaFragmentJson: new TextDecoder().decode(bytes) };
    } catch (error) {
      console.warn("Failed to decode ChemSema clipboard fragment", error);
    }
  }
  const match = html.match(/data-chemsema-clipboard-v1=(?:"([^"]+)"|'([^']+)')/i);
  if (match) {
    try {
      const encoded = (match[1] || match[2])
        .replace(/&quot;/g, "\"")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&amp;/g, "&");
      return JSON.parse(decodeURIComponent(encoded));
    } catch (error) {
      console.warn("Failed to decode ChemSema clipboard HTML", error);
    }
  }
  const text = clipboardData.getData("text/plain");
  const sdf = clipboardData.getData("chemical/x-mdl-molfile")
    || clipboardData.getData("chemical/x-mdl-sdfile");
  return sdf ? { text, sdf } : { text };
}

async function readBrowserClipboard(clipboard) {
  if (clipboard.read) {
    try {
      const items = await clipboard.read();
      for (const item of items) {
        const data = new Map();
        for (const type of ["text/html", "text/plain"]) {
          if (item.types.includes(type)) {
            data.set(type, await (await item.getType(type)).text());
          }
        }
        if (data.size) {
          return structuredClipboardPayload({ getData: (type) => data.get(type) || "" });
        }
      }
      return { text: "" };
    } catch (error) {
      if (!clipboard.readText) throw error;
    }
  }
  return { text: await clipboard.readText() };
}

async function writeBrowserClipboard(payload) {
  portableClipboardPayload = payload;
  if (!navigator.clipboard?.write || typeof ClipboardItem === "undefined") {
    return false;
  }
  const values = {
    "text/plain": new Blob([payload.cdxml || ""], { type: "text/plain" }),
    "text/html": new Blob([portableClipboardHtml(payload)], { type: "text/html" }),
  };
  await navigator.clipboard.write([new ClipboardItem(values)]);
  return true;
}

export function createEditorCommandController(options) {
  let commandOperation = Promise.resolve();

  function reportCommandFailure(command, error) {
    const normalized = error instanceof Error ? error : new Error(String(error));
    console.error(`[chemsema] editor command '${command}' failed`, normalized);
    options.transientNotificationHost?.show?.(
      `Command failed: ${normalized.message}`,
      { error: true, duration: 3600 },
    );
  }

  async function writeClipboardFromSelection(fragmentJson = null, documentJson = undefined) {
    const state = options.state();
    if (!state.editorEngine) {
      return false;
    }
    try {
      const resolvedFragmentJson = fragmentJson || await state.editorEngine.clipboardSelectionJson?.() || null;
      const resolvedDocumentJson = documentJson === undefined
        ? await state.editorEngine.clipboardDocumentJson?.() || null
        : documentJson;
      if (!resolvedFragmentJson && !resolvedDocumentJson) {
        return false;
      }
      const cdxml = await state.editorEngine.clipboardCdxml?.() || null;
      const svg = null;
      const payload = {
        chemsemaFragmentJson: resolvedFragmentJson,
        chemsemaDocumentJson: resolvedDocumentJson,
        renderListJson: resolvedDocumentJson ? null : state.editorEngine.renderListJson?.() || null,
        cdxml,
        svg,
        text: cdxml,
      };
      if (options.desktopFileHost?.available) {
        await options.desktopFileHost.writeClipboard(payload);
      } else {
        await writeBrowserClipboard(payload);
      }
      portableClipboardPayload = payload;
      return true;
    } catch (error) {
      console.warn("Failed to write native clipboard", error);
    }
    return false;
  }

  async function pasteStructuredPayload(payload, source = "system") {
    const state = options.state();
    if (!state.editorEngine?.pasteClipboardJson || !payload) {
      return false;
    }
    // Only the native file list can authorize a file read. Decoded clipboard
    // comments and browser payloads may carry arbitrary JSON fields.
    const imagePaths = source === "native" ? payload.imageFilePaths : null;
    if (!payload.chemsemaFragmentJson && !payload.chemsemaDocumentJson) {
      payload = clipboardPayloadFromUnicodeText(payload.text) || payload;
    }
    const command = { type: "paste-clipboard", payload: { source } };
    if (payload.chemsemaFragmentJson) {
      try {
        const result = await executeDocumentCommand(command, () => (
          state.editorEngine.pasteClipboardJson(payload.chemsemaFragmentJson)
        ));
        if (result?.changed ?? result) {
          return result;
        }
      } catch (error) {
        console.warn("ChemSema clipboard fragment was not readable", error);
      }
    }
    if (payload.chemsemaDocumentJson && state.editorEngine.pasteDocumentJson) {
      try {
        const result = await executeDocumentCommand(command, () => (
          state.editorEngine.pasteDocumentJson(payload.chemsemaDocumentJson)
        ));
        if (result?.changed ?? result) {
          return result;
        }
      } catch (error) {
        console.warn("ChemSema clipboard document was not readable", error);
      }
    }
    const cdxml = payload.cdxml
      || (String(payload.text || "").includes("<CDXML") ? payload.text : null);
    if (cdxml && state.editorEngine.pasteCdxml) {
      try {
        const result = await executeDocumentCommand(
          command,
          () => state.editorEngine.pasteCdxml(cdxml),
        );
        if (result?.changed ?? result) {
          return result;
        }
      } catch (error) {
        console.warn("Chemical clipboard interchange was not readable", error);
      }
    }
    // Match only the counts line in the fourth row. A blank title is significant.
    // The engine validates the full connection table before changing the drawing.
    const block = payload.sdf || payload.text;
    if (typeof block === "string" && state.editorEngine.pasteSdf
      && /^(?:[^\r\n]*\r?\n){3}[ \t]*\d{1,6}[ \t]+\d+[^\r\n]*\bV[23]000[ \t]*(?:\r?\n|$)/i.test(block)) {
      try {
        const result = await executeDocumentCommand(command, () => state.editorEngine.pasteSdf(block));
        return (result?.changed ?? result) ? result : false;
      } catch (error) {
        options.transientNotificationHost?.show?.(
          `MOL/SDF paste failed: ${error instanceof Error ? error.message : String(error)}`,
          { error: true, duration: 3600 },
        );
        return false;
      }
    }
    if (imagePaths?.length && options.insertClipboardImagePaths) {
      await options.insertClipboardImagePaths(imagePaths);
      return { changed: true, rendered: true };
    }
    if (payload.imageDataBase64 && payload.imageMimeType && options.insertClipboardImage) {
      const result = await options.insertClipboardImage({
        fileName: "Clipboard image",
        mimeType: payload.imageMimeType,
        dataBase64: payload.imageDataBase64,
        pixelWidth: payload.imagePixelWidth,
        pixelHeight: payload.imagePixelHeight,
      });
      return result?.changed ? { ...result, rendered: true } : result;
    }
    return false;
  }

  async function pasteFromSystemClipboard(eventPayload = null) {
    let payload = eventPayload;
    let source = "browser";
    if (!eventPayload) {
      try {
        if (options.desktopFileHost?.available) {
          source = "native";
          payload = await options.desktopFileHost.readClipboard();
        } else if (navigator.clipboard?.read || navigator.clipboard?.readText) {
          payload = await readBrowserClipboard(navigator.clipboard);
        } else {
          return null;
        }
      } catch (error) {
        console.warn("Failed to read system clipboard", error);
        return null;
      }
    }
    const result = await pasteStructuredPayload(payload, source);
    if (eventPayload && (result?.changed ?? result)) portableClipboardPayload = eventPayload;
    return result;
  }

  async function executeDocumentCommand(command, apply, executeOptions = {}) {
    if (options.commandEngine?.executeEngineCommand) {
      const result = await options.commandEngine.executeEngineCommand(command, apply, executeOptions);
      return result;
    }
    const changed = !!(await apply());
    if (changed) {
      await options.syncDocumentFromEngine?.();
    }
    return { changed };
  }

  function runEditorCommand(command, commandPayload = null) {
    const task = commandOperation.then(() => executeEditorCommand(command, commandPayload));
    commandOperation = task.then(
      () => undefined,
      (error) => reportCommandFailure(command, error),
    );
    return task;
  }

  async function executeEditorCommand(command, commandPayload = null) {
    const state = options.state();
    if (!options.isEditingRustDocument()) {
      return false;
    }
    let changed = false;
    const commandChanged = (value) => value?.changed ?? Boolean(value);
    if (command === "undo") {
      changed = await executeDocumentCommand(
        "undo",
        options.commandEngine?.executeEngineCommand ? undefined : () => state.editorEngine.undo(),
      );
    } else if (command === "redo") {
      changed = await executeDocumentCommand(
        "redo",
        options.commandEngine?.executeEngineCommand ? undefined : () => state.editorEngine.redo(),
      );
    } else if (command === "copy") {
      const fragmentJson = await state.editorEngine.clipboardSelectionJson?.() || null;
      const documentJson = await state.editorEngine.clipboardDocumentJson?.() || null;
      changed = !!(await state.editorEngine.copySelection?.());
      changed = await writeClipboardFromSelection(fragmentJson, documentJson) || changed;
      options.renderEditorOverlay();
      options.refreshCommandAvailability();
      return changed;
    } else if (command === "cut") {
      const engine = state.editorEngine;
      const fragmentJson = await engine.clipboardSelectionJson?.() || null;
      const documentJson = await engine.clipboardDocumentJson?.() || null;
      if ((!fragmentJson && !documentJson) || options.state().editorEngine !== engine) {
        return false;
      }
      if (!await writeClipboardFromSelection(fragmentJson, documentJson)) {
        options.transientNotificationHost?.show?.("Could not cut the selection. Clipboard access is unavailable.", { error: true, duration: 3600 });
        return false;
      }
      // Native publication may wait on another application. Keep the
      // original objects if the user changed the document or selection.
      if (options.state().editorEngine !== engine) return false;
      const sameSelection = fragmentJson
        ? await engine.clipboardSelectionJson?.() === fragmentJson
        : await engine.clipboardDocumentJson?.() === documentJson;
      if (options.state().editorEngine !== engine || !sameSelection) return false;
      changed = await executeDocumentCommand("cut-selection", () => engine.cutSelection?.());
    } else if (command === "paste") {
      changed = await pasteFromSystemClipboard(commandPayload?.clipboardPayload || null);
      // An accessible system clipboard is authoritative, even when its
      // contents have no supported format. Use the local clipboard only
      // when access to the system clipboard was unavailable.
      if (changed === null) {
        changed = await pasteStructuredPayload(portableClipboardPayload, "portable");
        if (!commandChanged(changed)) {
          changed = await executeDocumentCommand(
            { type: "paste-clipboard", payload: { source: "internal" } },
            () => state.editorEngine.pasteClipboard?.(),
          );
        }
      }
    } else if (command === "duplicate-selection") {
      changed = await executeDocumentCommand(
        "duplicate-selection",
        options.commandEngine?.executeEngineCommand ? undefined : async () => {
          const raw = await state.editorEngine.executeCommandJson(JSON.stringify({ type: command }));
          return (typeof raw === "string" ? JSON.parse(raw) : raw)?.changed;
        },
      );
    } else if (command === "delete") {
      changed = await executeDocumentCommand("delete-selection", () => state.editorEngine.deleteSelection());
    } else if (["select-all", "select-by-type", "invert-selection"].includes(command)) {
      await options.activateEditorTool("select");
      if (command !== "select-all") {
        const raw = await state.editorEngine.executeCommandJson(JSON.stringify({
          type: command, ...(command === "select-by-type" ? { kind: commandPayload.kind } : {}),
        }));
        const result = typeof raw === "string" ? JSON.parse(raw) : raw;
        changed = { changed: !!result?.output?.selectionChanged };
      } else {
        changed = { changed: !!(await state.editorEngine.selectAll?.()) };
      }
      options.invalidateEditorEngineReadCache?.();
      options.renderEditorOverlay();
      options.refreshCommandAvailability();
      return changed.changed;
    } else if (command === "nudge-selection") {
      const { command: nudge } = commandPayload;
      changed = await executeDocumentCommand(
        { type: "move-selection", payload: { command: nudge } },
        () => state.editorEngine.applySelectionArrangeCommand?.(nudge),
      );
    } else if (command === "group-selection") {
      changed = await executeDocumentCommand("group-selection", () => state.editorEngine.groupSelection?.());
    } else if (command === "ungroup-selection") {
      changed = await executeDocumentCommand("ungroup-selection", () => state.editorEngine.ungroupSelection?.());
    } else if (command === "link-selection") {
      changed = await executeDocumentCommand("link-selection", () => state.editorEngine.linkSelection?.());
    } else if (command === "set-link-policy") {
      changed = await executeDocumentCommand(
        { type: "set-link-policy", payload: { policy: commandPayload?.policy || "auto" } },
        () => state.editorEngine.setLinkPolicyForSelection?.(commandPayload?.policy || "auto"),
      );
    } else if (command === "unlink-selection") {
      changed = await executeDocumentCommand("unlink-selection", () => state.editorEngine.unlinkSelection?.());
    } else if (command === "join-selection") {
      changed = await executeDocumentCommand("join-selection", () => state.editorEngine.joinSelection?.());
    } else if (command === "bring-front" || command === "send-back") {
      changed = await executeDocumentCommand(
        { type: "apply-selection-order", payload: { command } },
        () => state.editorEngine.applySelectionOrderCommand?.(command),
      );
    } else {
      return false;
    }
    // Image import already applied the engine patch. A full render here
    // would replace it with the pre-import document during deferred sync.
    if (command === "paste" && changed?.rendered) return true;
    if (commandChanged(changed)) {
      options.renderDocumentChange?.(changed) || options.renderDocument();
    } else {
      options.renderEditorOverlay();
      options.refreshCommandAvailability();
    }
    if (command === "paste" && commandPayload?.requireChange) return commandChanged(changed);
    return true;
  }

  return {
    writeClipboardFromSelection,
    pasteFromSystemClipboard,
    writeNativeClipboardFromSelection: writeClipboardFromSelection,
    pasteFromNativeClipboard: pasteFromSystemClipboard,
    hasPortableClipboard: () => Boolean(portableClipboardPayload),
    runEditorCommand,
  };
}

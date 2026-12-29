import { bindWorkspace, currentStyle } from "./workspace.js";
import {
  SHAPE_TOOL_ICON_STYLES,
  SHAPE_TOOL_STYLE_KINDS,
  arrowTypeSupportsHeadSize,
} from "./toolbar.js";
import { normalizeHexColor } from "./color_utils.js";

const SELECTION_NUDGE_COMMANDS = {
  ArrowLeft: "nudge-left",
  ArrowRight: "nudge-right",
  ArrowUp: "nudge-up",
  ArrowDown: "nudge-down",
};

const HOVER_ENDPOINT_SHORTCUT_LABELS = {
  h: "H",
  n: "N",
  o: "O",
  s: "S",
  P: "P",
  p: "Ph",
  f: "F",
  l: "Cl",
  b: "Br",
  i: "I",
  m: "Me",
  S: "Si",
  N: "Na",
  B: "B",
  d: "D",
};

const TOOL_SHORTCUTS = {
  " ": { tool: "select" },
  x: { tool: "bond", secondaryValue: "bond-single" },
  e: { tool: "arrow" },
  t: { tool: "text" },
  g: { tool: "tlc-plate" },
};

const BOND_TOOL_SHORTCUTS = {
  "1": "bond-single",
  "2": "bond-double",
  "3": "bond-triple",
  d: "bond-dashed",
  b: "bond-bold",
  w: "bond-wavy",
  y: "bond-wedge",
  h: "bond-hashed-wedge",
};

const HOVER_BOND_SHORTCUT_STYLES = {
  "1": "single-plain",
  "2": "double-center",
  "3": "triple-plain",
  d: "single-dashed",
  b: "single-bold",
  w: "single-wavy",
  y: "single-bold-wedged",
  h: "single-hashed-wedged",
};

export function bindEditorControls(options) {
  const runCommand = bindCommandButtons(options);
  bindFileInput(options);
  bindBrowserFileDrop(options);
  bindBrowserImagePaste(options);
  bindZoomInput(options);
  bindKeyboard(options);
  bindDesktopCommands(options, runCommand);
  bindDesktopRecentFiles(options);
  bindToolButtons(options);
  bindToolRailToggle(options);
  bindDocumentStylePreset(options);
  bindSecondaryToolbar(options);
  bindWorkspace(options, runCommand, (value) => handleSecondaryToolbarValue(value, options));
}

function bindDesktopRecentFiles(options) {
  const host = options.desktopFileHost;
  const trigger = document.getElementById("recent-files-button");
  const dialog = document.getElementById("recent-files-dialog");
  if (!trigger || !dialog || !host?.supportsRecentFiles) {
    return;
  }
  const list = dialog.querySelector("#recent-files-list");
  const status = dialog.querySelector("#recent-files-status");
  const close = dialog.querySelector("#recent-files-close");
  trigger.hidden = false;
  close.addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => trigger.focus());
  dialog.addEventListener("keydown", (event) => event.stopPropagation());
  trigger.addEventListener("click", options.uiActions.listener("file-command.recent-list", async () => {
    if (trigger.getAttribute("aria-busy") === "true" || dialog.open) {
      return;
    }
    trigger.setAttribute("aria-busy", "true");
    try {
      const files = await host.recentFiles();
      const items = files.map((file) => {
        const item = document.createElement("li");
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = file.exists ? file.fileName : file.fileName + " (missing)";
        button.title = file.path;
        button.addEventListener("click", options.uiActions.listener("file-command.recent-open", async () => {
          if (!file.exists) {
            status.textContent = "File moved or removed. Use Open file to locate it.";
            status.hidden = false;
            return;
          }
          dialog.close();
          await options.openDocumentPathInTab(file.path);
        }));
        item.append(button);
        return item;
      });
      list.replaceChildren(...items);
      status.textContent = items.length ? "" : "No recent files.";
      status.hidden = items.length > 0;
      dialog.showModal();
    } finally {
      trigger.removeAttribute("aria-busy");
    }
  }));
}

function bindCommandButtons(options) {
  document.querySelectorAll("[data-command]").forEach((button) => {
    button.addEventListener("mousedown", (event) => {
      if (options.getActiveTextEditor?.() && ["undo", "redo", "cut", "copy", "paste"].includes(button.dataset.command)) {
        event.preventDefault();
      }
    });
    button.addEventListener("click", () => runCommand(button.dataset.command));
  });
  return runCommand;

  async function runCommand(command) {
    if (command === "open") {
      await runSafe(options.chooseAndOpenDocumentTab, "Open failed", "Failed to open document");
      return;
    }
    if (command === "insert-image") {
      if (options.openImageFilePicker) {
        options.openImageFilePicker();
      } else {
        options.imageFileInput?.click();
      }
      return;
    }
    if (command === "new") {
      await runSafe(options.newDocumentTab, "New failed", "Failed to create document tab");
      return;
    }
    if (command === "save") {
      await runSafe(options.saveCurrentDocument, "Save failed", "Failed to save document");
      return;
    }
    if (command === "save-as") {
      await runSafe(options.saveCurrentDocumentAs, "Save failed", "Failed to save document");
      return;
    }
    if (command === "save-cdxml") {
      await runSafe(options.saveCurrentDocumentCdxml, "Save CDXML failed", "Failed to save CDXML");
      return;
    }
    if (command === "save-svg") {
      await runSafe(options.saveCurrentDocumentSvg, "Save SVG failed", "Failed to save SVG");
      return;
    }
    if (command === "save-pdf") {
      await runSafe(options.saveCurrentDocumentPdf, "Save PDF failed", "Failed to save PDF");
      return;
    }
    if (command === "save-emf") {
      await runSafe(options.saveCurrentDocumentEmf, "Save EMF failed", "Failed to save EMF");
      return;
    }
    if (await options.runEditorCommand(command)) {
      return;
    }
    if (command === "zoom-in") {
      options.setZoomPercent(options.nextZoomStep(1));
    } else if (command === "zoom-out") {
      options.setZoomPercent(options.nextZoomStep(-1));
    } else if (command === "fit") {
      options.fitView();
    }
  }

  async function runSafe(action, alertPrefix, logMessage) {
    return options.uiActions.start(`file-command.${alertPrefix}`, action, {
      metadata: { logMessage },
    });
  }
}

function bindDesktopCommands(options, runCommand) {
  if (!options.desktopFileHost?.available) {
    return;
  }
  const runSafe = async (action, alertPrefix, logMessage) => {
    return options.uiActions.start(`desktop-command.${alertPrefix}`, action, {
      metadata: { logMessage },
    });
  };
  options.desktopFileHost.listenMenu(runCommand);
  options.desktopFileHost.listenOpenPaths(async (paths, payload) => {
    await options.desktopFileHost?.traceEvent?.("editorBindings.openPaths.begin", { paths });
    const imagePaths = paths.filter((path) => isImageFileName(path));
    const documentPaths = paths.filter((path) => !isImageFileName(path));
    if (imagePaths.length && options.insertDroppedImagePaths) {
      const physical = payload?.dropPositionPhysical;
      const ratio = Math.max(1, Number(window.devicePixelRatio) || 1);
      await options.insertDroppedImagePaths(imagePaths, physical ? {
        clientX: Number(physical[0]) / ratio,
        clientY: Number(physical[1]) / ratio,
      } : null);
    }
    for (const path of documentPaths) {
      if (path) {
        await runSafe(() => options.openDocumentPathInTab(path), "Open failed", "Failed to open dropped document");
      }
    }
    await options.desktopFileHost?.traceEvent?.("editorBindings.openPaths.done", { count: paths.length });
  });
}

function bindFileInput(options) {
  options.openFileInput.addEventListener("change", async () => {
    const [file] = Array.from(options.openFileInput.files || []);
    options.openFileInput.value = "";
    try {
      await options.openDocumentFileInTab(file);
    } catch (error) {
      console.error("Failed to open document", error);
      window.alert?.(`Open failed: ${error.message || error}`);
    }
  });
  options.imageFileInput?.addEventListener("change", async () => {
    const worldPoint = options.consumeImageInsertWorldPoint?.() || null;
    const files = Array.from(options.imageFileInput.files || []).filter((file) => isImageFile(file));
    options.imageFileInput.value = "";
    if (!files.length) {
      return;
    }
    try {
      await options.insertDroppedImageFiles?.(
        files,
        worldPoint ? { worldPoint } : null,
        "file-picker",
      );
    } catch (error) {
      console.error("Failed to insert image", error);
      window.alert?.(`Image insert failed: ${error.message || error}`);
    }
  });
  options.imageFileInput?.addEventListener("cancel", () => {
    options.consumeImageInsertWorldPoint?.();
  });
}

function bindBrowserFileDrop(options) {
  if (!options.openDocumentFileInTab) {
    return;
  }
  const hasFiles = (event) => {
    const transfer = event.dataTransfer;
    if (!transfer) {
      return false;
    }
    if (transfer.files?.length) {
      return true;
    }
    if (Array.from(transfer.items || []).some((item) => item.kind === "file")) {
      return true;
    }
    if (typeof transfer.types?.contains === "function" && transfer.types.contains("Files")) {
      return true;
    }
    if (typeof transfer.types?.includes === "function" && transfer.types.includes("Files")) {
      return true;
    }
    return Array.from(transfer.types || []).some((type) => String(type).toLowerCase() === "files");
  };
  const droppedFiles = (transfer) => {
    const files = Array.from(transfer?.files || []);
    if (files.length) {
      return files;
    }
    return Array.from(transfer?.items || [])
      .filter((item) => item.kind === "file")
      .map((item) => item.getAsFile?.())
      .filter(Boolean);
  };
  const preventFileNavigation = (event) => {
    if (!hasFiles(event)) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.dataTransfer) {
      event.dataTransfer.dropEffect = "copy";
    }
  };
  const openDroppedFiles = options.openDroppedDocumentFilesInTabs;
  const openDroppedFile = options.openDroppedDocumentFileInTab || options.openDocumentFileInTab;
  const bindTargets = [window, document, document.documentElement, document.body, options.viewerContainer]
    .filter(Boolean);
  const captureOptions = { capture: true };
  for (const target of bindTargets) {
    target.addEventListener("dragover", preventFileNavigation, captureOptions);
    target.addEventListener("dragenter", preventFileNavigation, captureOptions);
  }
  const handleDrop = async (event) => {
    if (!hasFiles(event)) {
      return;
    }
    const files = droppedFiles(event.dataTransfer);
    preventFileNavigation(event);
    window.__chemsemaDebug = window.__chemsemaDebug || {};
    window.__chemsemaDebug.lastFileDrop = {
      count: files.length,
      names: files.map((file) => file.name || ""),
      timestamp: Date.now(),
      types: Array.from(event.dataTransfer?.types || []),
    };
    console.info("[chemsema] file drop", window.__chemsemaDebug.lastFileDrop);
    if (!files.length) {
      return;
    }
    const imageFiles = files.filter((file) => isImageFile(file));
    const documentFiles = files.filter((file) => !isImageFile(file));
    if (imageFiles.length && options.insertDroppedImageFiles) {
      try {
        await options.insertDroppedImageFiles(imageFiles, {
          clientX: event.clientX,
          clientY: event.clientY,
        });
      } catch (error) {
        console.error("Failed to insert dropped images", error);
        window.alert?.(`Image insert failed: ${error.message || error}`);
      }
    }
    if (!documentFiles.length) {
      return;
    }
    if (openDroppedFiles) {
      try {
        await openDroppedFiles(documentFiles);
      } catch (error) {
        if (!options.isAbortError(error)) {
          console.error("Failed to open dropped documents", error);
          void options.desktopFileHost?.traceEvent?.("editorBindings.browserDrop.error", {
            fileNames: documentFiles.map((file) => file.name || null),
            error,
          });
          window.alert?.(`Open failed: ${error.message || error}`);
        }
      }
      return;
    }
    for (const file of documentFiles) {
      try {
        await openDroppedFile(file);
      } catch (error) {
        if (!options.isAbortError(error)) {
          console.error("Failed to open dropped document", error);
          void options.desktopFileHost?.traceEvent?.("editorBindings.browserDrop.error", {
            fileName: file.name || null,
            error,
          });
          window.alert?.(`Open failed: ${error.message || error}`);
        }
      }
    }
  };
  for (const target of bindTargets) {
    target.addEventListener("drop", handleDrop, captureOptions);
  }
}

function isImageFileName(value) {
  return /\.(?:png|jpe?g|gif|bmp)$/i.test(String(value || ""));
}

function isImageFile(file) {
  return /^(?:image\/(?:png|jpeg|gif|bmp))$/i.test(String(file?.type || ""))
    || isImageFileName(file?.name);
}

function bindBrowserImagePaste(options) {
  if (options.desktopFileHost?.available) {
    return;
  }
  document.addEventListener("paste", async (event) => {
    const target = event.target;
    if (options.getActiveTextEditor()?.root?.contains?.(target)
      || target instanceof HTMLInputElement
      || target instanceof HTMLSelectElement
      || target instanceof HTMLTextAreaElement) {
      return;
    }
    // A structure can travel alongside its bitmap preview. Keep it editable.
    const payload = options.isEditingRustDocument()
      ? structuredClipboardPayload(event.clipboardData)
      : null;
    if (payload?.sdf || payload?.chemsemaFragmentJson || payload?.chemsemaDocumentJson) {
      event.preventDefault();
      await options.runEditorCommand("paste", { clipboardPayload: payload });
      return;
    }
    const files = Array.from(event.clipboardData?.items || [])
      .filter((item) => item.kind === "file" && /^image\//i.test(item.type || ""))
      .map((item) => item.getAsFile?.())
      .filter((file) => file && isImageFile(file));
    if (files.length && options.insertDroppedImageFiles) {
      event.preventDefault();
      try {
        await options.insertDroppedImageFiles(files, null);
      } catch (error) {
        console.error("Failed to paste image", error);
        window.alert?.(`Image paste failed: ${error.message || error}`);
      }
      return;
    }
    if (options.isEditingRustDocument()) {
      event.preventDefault();
      await options.runEditorCommand("paste", {
        clipboardPayload: payload,
      });
    }
  });
}

function structuredClipboardPayload(clipboardData) {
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

function bindZoomInput(options) {
  options.zoomInput?.addEventListener("change", () => {
    const parsed = Number.parseInt(String(options.zoomInput.value || ""), 10);
    options.setZoomPercent(Number.isFinite(parsed) ? parsed : options.getZoomPercent());
  });
}

function bindKeyboard(options) {
  document.addEventListener("keydown", options.uiActions.listener("keyboard.command", async (event) => {
    if (event.defaultPrevented || event.isComposing) return;
    const target = event.target;
    if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === "p"
      && options.openDocumentPrintPreview && !document.querySelector("dialog[open]")) {
      event.preventDefault();
      if (!event.repeat) {
        await options.openDocumentPrintPreview();
      }
      return;
    }
    if (options.getActiveTextEditor()?.root?.contains?.(target)) {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "s") {
        event.preventDefault();
        if (!event.repeat && !event.isComposing && !options.getActiveTextEditor()?.composition?.active &&
            !document.querySelector("dialog[open]")) {
          await runGlobalFileShortcut(event, options);
        }
        return;
      }
      if (event.key === "Escape") {
        await options.finishActiveTextEditor(false);
        event.preventDefault();
      }
      if (shouldSuppressBrowserShortcut(event)) {
        event.preventDefault();
      }
      return;
    }
    if (target instanceof HTMLInputElement || target instanceof HTMLSelectElement || target instanceof HTMLTextAreaElement) {
      return;
    }
    if (event.key === "Escape") {
      const cancellation = options.cancelActivePointerGesture?.();
      if (cancellation) {
        event.preventDefault();
        await cancellation;
        return;
      }
    }
    if (event.ctrlKey && event.altKey && !event.metaKey && event.key.toLowerCase() === "p") {
      if (event.defaultPrevented || event.isComposing || event.getModifierState?.("AltGraph")
        || !options.isEditingRustDocument() || document.querySelector("dialog[open], .smiles-dialog")
        || target?.closest?.('[contenteditable], [role="textbox"]')) {
        return;
      }
      event.preventDefault();
      if (!event.repeat) await options.pasteSpecial(event.shiftKey ? "paste-structure-text" : "paste-smiles");
      return;
    }
    if (event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey && event.key.toLowerCase() === "i") {
      if (event.defaultPrevented || event.isComposing || !options.isEditingRustDocument()
        || document.querySelector("dialog[open], .smiles-dialog")
        || target?.closest?.('[contenteditable], [role="textbox"], [role="menu"]')) {
        return;
      }
      event.preventDefault();
      if (!event.repeat) await options.runEditorCommand("invert-selection");
      return;
    }
    // Check before the generic copy command. AltGr must remain available for text input.
    if (event.ctrlKey && event.altKey && !event.metaKey && !event.shiftKey && event.key.toLowerCase() === "c") {
      if (event.defaultPrevented || event.isComposing || event.getModifierState?.("AltGraph")
        || !options.isEditingRustDocument() || !options.currentSelectionItemCount?.()
        || document.querySelector("dialog[open]") || target?.closest?.('[contenteditable], [role="textbox"]')) {
        return;
      }
      event.preventDefault();
      if (!event.repeat) {
        await options.copySmiles();
      }
      return;
    }
    const command = keyboardCommand(event);
    if (command && options.isEditingRustDocument()) {
      if (command === "paste" && !options.desktopFileHost?.available) {
        return;
      }
      event.preventDefault();
      await options.runEditorCommand(command);
      return;
    }
    const nudge = SELECTION_NUDGE_COMMANDS[event.key];
    if (nudge && !event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey && !event.isComposing
      && !event.defaultPrevented && options.isEditingRustDocument() && options.currentSelectionItemCount?.() > 0
      && !document.querySelector("dialog[open]")
      && !target?.closest?.('[contenteditable], [role="menu"], [role="listbox"], [role="tablist"]')) {
      event.preventDefault();
      await options.runEditorCommand("nudge-selection", { command: nudge });
      return;
    }
    if (await runGlobalFileShortcut(event, options)) {
      return;
    }
    if (shouldSuppressBrowserShortcut(event)) {
      event.preventDefault();
      return;
    }
    if (await runHoverEndpointShortcut(event, options)) {
      event.preventDefault();
      return;
    }
    if (await runHoverBondShortcut(event, options)) {
      event.preventDefault();
      return;
    }
    if (await runEditorToolShortcut(event, options)) {
      event.preventDefault();
    }
  }));
}

async function runGlobalFileShortcut(event, options) {
  const commandKey = event.ctrlKey || event.metaKey;
  if (!commandKey || event.altKey) {
    return false;
  }
  const key = event.key.toLowerCase();
  const run = async (action, label) => {
    event.preventDefault();
    try {
      await action();
    } catch (error) {
      if (!options.isAbortError(error)) {
        console.error(`${label} failed`, error);
        window.alert?.(`${label} failed: ${error.message || error}`);
      }
    }
  };
  if (key === "n") {
    await run(options.newDocumentTab, "New");
    return true;
  }
  if (key === "o") {
    await run(options.chooseAndOpenDocumentTab, "Open");
    return true;
  }
  if (key === "s") {
    await run(event.shiftKey ? options.saveCurrentDocumentAs : options.saveCurrentDocument, "Save");
    return true;
  }
  return false;
}

function keyboardCommand(event) {
  const commandKey = event.ctrlKey || event.metaKey;
  if (commandKey && event.key.toLowerCase() === "z" && !event.shiftKey) {
    return "undo";
  }
  if ((commandKey && event.key.toLowerCase() === "y") || (commandKey && event.shiftKey && event.key.toLowerCase() === "z")) {
    return "redo";
  }
  if (commandKey && !event.shiftKey && !event.altKey && event.key.toLowerCase() === "d") {
    return "duplicate-selection";
  }
  if (commandKey && event.key.toLowerCase() === "c") {
    return "copy";
  }
  if (commandKey && event.key.toLowerCase() === "x") {
    return "cut";
  }
  if (commandKey && event.key.toLowerCase() === "v") {
    return "paste";
  }
  if (commandKey && event.key.toLowerCase() === "a") {
    return "select-all";
  }
  if (commandKey && !event.shiftKey && event.key.toLowerCase() === "g") {
    return "group-selection";
  }
  if (commandKey && event.shiftKey && event.key.toLowerCase() === "g") {
    return "ungroup-selection";
  }
  if (commandKey && !event.shiftKey && event.key.toLowerCase() === "l") {
    return "link-selection";
  }
  if (commandKey && event.shiftKey && event.key.toLowerCase() === "l") {
    return "unlink-selection";
  }
  if (commandKey && !event.shiftKey && event.key.toLowerCase() === "j") {
    return "join-selection";
  }
  if (!commandKey && !event.altKey && event.key === "F2") {
    return "bring-front";
  }
  if (!commandKey && !event.altKey && event.key === "F3") {
    return "send-back";
  }
  if (event.key === "Delete" || event.key === "Backspace") {
    return "delete";
  }
  return null;
}

function shouldSuppressBrowserShortcut(event) {
  if (event.key === "F5") {
    return true;
  }
  const commandKey = event.ctrlKey || event.metaKey;
  if (!commandKey || event.altKey) {
    return false;
  }
  const key = event.key.toLowerCase();
  return ["l", "r", "f", "p", "d", "h", "e", "+", "=", "-", "0"].includes(key);
}

function hoverEndpointShortcutLabelForEvent(event, options) {
  if (!options.isEditingRustDocument()) {
    return null;
  }
  if (event.ctrlKey || event.metaKey || event.altKey) {
    return null;
  }
  if (event.key === "c") {
    return "C";
  }
  return HOVER_ENDPOINT_SHORTCUT_LABELS[event.key] || null;
}

async function runHoverEndpointShortcut(event, options) {
  const label = hoverEndpointShortcutLabelForEvent(event, options);
  if (!label) {
    return false;
  }
  const result = options.commandEngine?.executeEngineCommand
    ? await options.commandEngine.executeEngineCommand(
      {
        type: "replace-endpoint-label",
        payload: { label },
      },
      () => options.state.editorEngine?.replaceHoveredEndpointLabel?.(label),
    )
    : { changed: await options.state.editorEngine?.replaceHoveredEndpointLabel?.(label) };
  const changed = !!result.changed;
  if (!changed) {
    return false;
  }
  options.renderDocumentChange?.(result) || options.renderDocument();
  return true;
}

async function runHoverBondShortcut(event, options) {
  if (!options.isEditingRustDocument() || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || event.repeat) {
    return false;
  }
  const style = HOVER_BOND_SHORTCUT_STYLES[event.key.toLowerCase()];
  if (!style) {
    return false;
  }
  const usesCommandEngine = Boolean(options.commandEngine?.executeEngineCommand);
  const result = usesCommandEngine
    ? await options.commandEngine.executeEngineCommand(
      {
        type: "apply-bond-style",
        payload: { source: "hover", style },
      },
      () => options.state.editorEngine?.applyHoveredBondStyle?.(style),
    )
    : { changed: await options.state.editorEngine?.applyHoveredBondStyle?.(style) };
  const changed = !!result.changed;
  if (!changed) {
    return false;
  }
  if (!usesCommandEngine) {
    await options.syncDocumentFromEngine?.();
  }
  options.renderDocumentChange?.(result) || options.renderDocument();
  return true;
}

async function runEditorToolShortcut(event, options) {
  if (!options.isEditingRustDocument() || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || event.repeat) {
    return false;
  }
  const key = event.key === " " ? " " : event.key.toLowerCase();
  const bondValue = BOND_TOOL_SHORTCUTS[key];
  const shortcut = TOOL_SHORTCUTS[key];
  if (!bondValue && !shortcut) return false;
  if (shortcut?.tool !== "select" && options.editorState.toolRailMode !== "main") {
    await options.switchToolRailMode?.();
  }
  if (bondValue) {
    await options.cancelActivePointerGesture?.();
    await options.activateEditorTool?.("bond");
    await handleSecondaryToolbarValue(bondValue, options);
    return true;
  }
  await options.cancelActivePointerGesture?.();
  await options.activateEditorTool?.(shortcut.tool);
  if (shortcut.secondaryValue) {
    await handleSecondaryToolbarValue(shortcut.secondaryValue, options);
  }
  return true;
}

function bindToolButtons(options) {
  for (const group of [document.querySelector("#bond-tools"), document.querySelector(".tool-rail")]) {
    group?.addEventListener("click", options.uiActions.listener("toolbar.choose-variant", async (event) => {
      const button = event.target.closest(group.id === "bond-tools" ? "[data-bond-type]" : "[data-select-mode]");
      if (!button) return;
      const tool = button.dataset.selectMode ? "select" : "bond";
      await options.cancelActivePointerGesture?.();
      if (tool === "bond") options.editorState.bondType = button.dataset.bondType;
      else options.editorState.selectMode = button.dataset.selectMode;
      if (!await options.activateEditorTool(tool)) {
        await options.syncEngineToolState();
        options.renderSecondaryToolbar();
        options.syncCanvasCursor();
      }
    }));
  }
  document.querySelectorAll("[data-tool]:not([data-select-mode]):not([data-tool=bond])").forEach((button) => {
    button.addEventListener("click", options.uiActions.listener("toolbar.select-tool", async () => {
      await setActiveTool(button, options);
    }));
  });
}

function bindToolRailToggle(options) {
  const toggle = document.querySelector("[data-tool-rail-toggle]");
  toggle?.addEventListener("click", options.uiActions.listener("toolbar.switch-tool-rail", async () => {
    await options.switchToolRailMode?.();
  }));
}

async function setActiveTool(toolButton, options) {
  await options.cancelActivePointerGesture?.();
  const { editorState } = options;
  const nextTool = toolButton?.dataset?.tool || editorState.activeTool;
  const elementPaletteWasOpen = Boolean(document.querySelector('.quick-palette.is-open[data-mode="element"]'));
  if (nextTool === "element") {
    document.dispatchEvent(new CustomEvent(
      elementPaletteWasOpen ? "chemsema:quick-palette-toggle" : "chemsema:quick-palette-open-mode",
      { detail: { mode: "element" } },
    ));
    return;
  }
  const bioFamily = toolButton?.dataset?.bioFamily;
  if (nextTool === "biodraw" && bioFamily) {
    editorState.bioDrawFamily = bioFamily;
    const rememberedKind = editorState.bioDrawKindByFamily?.[bioFamily];
    if (rememberedKind) {
      editorState.bioDrawKind = rememberedKind;
    }
  }
  await options.activateEditorTool?.(nextTool);
  if (nextTool === "biodraw" && bioFamily) {
    await options.syncEngineToolState?.();
    options.renderSecondaryToolbar?.();
  }
}

function bindDocumentStylePreset(options) {
  const button = options.documentStyleButton;
  const menu = options.documentStyleMenu;
  if (!button || !menu) {
    return;
  }

  const menuItems = () => [...menu.querySelectorAll('[role="menuitem"]:not(:disabled)')];
  const closeMenu = (restoreFocus = false) => {
    menu.hidden = true;
    button.setAttribute("aria-expanded", "false");
    if (restoreFocus) button.focus();
  };
  const openMenu = (focusLast = false) => {
    menu.hidden = false;
    button.setAttribute("aria-expanded", "true");
    const items = menuItems();
    (focusLast ? items.at(-1) : items[0])?.focus();
  };

  button.addEventListener("click", (event) => {
    event.preventDefault();
    if (menu.hidden) openMenu();
    else closeMenu(true);
  });

  button.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    openMenu(event.key === "ArrowUp");
  });

  menu.addEventListener("keydown", (event) => {
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    const items = menuItems();
    if (!items.length) return;
    event.preventDefault();
    const current = items.indexOf(document.activeElement);
    if (event.key === "Home") items[0].focus();
    else if (event.key === "End") items.at(-1).focus();
    else {
      const offset = event.key === "ArrowDown" ? 1 : -1;
      items[(current + offset + items.length) % items.length].focus();
    }
  });

  menu.addEventListener("click", options.uiActions.listener("document-style.apply", async (event) => {
    const item = event.target.closest("[data-document-style-preset], [data-reapply-style]");
    if (!item) {
      return;
    }
    event.preventDefault();
    const current = currentStyle(options.state);
    const preset = item.dataset.documentStylePreset || current;
    closeMenu(true);
    if (item.dataset.documentStylePreset === current || preset === "custom") return;
    await options.finishActiveTextEditor(true);
    const confirmed = await options.confirmApplyDocumentStylePreset?.(preset);
    if (!confirmed) {
      return;
    }
    const result = options.commandEngine?.executeEngineCommand
      ? await options.commandEngine.executeEngineCommand(
        {
          type: "apply-document-style",
          payload: {
            preset,
            scope: "document",
          },
        },
        () => options.state.editorEngine?.setDocumentStylePreset?.(preset),
        { compareDocument: true },
      )
      : { changed: await options.state.editorEngine?.setDocumentStylePreset?.(preset) };
    await options.syncEngineToolState();
    if (options.isEditingRustDocument() && result.changed !== false) {
      // A document-wide preset changes the geometry embedded in the render list.
      await options.syncDocumentFromEngine();
      options.renderDocument();
    }
  }));

  document.addEventListener("pointerdown", (event) => {
    if (menu.hidden || button.contains(event.target) || menu.contains(event.target)) {
      return;
    }
    closeMenu();
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !menu.hidden) {
      closeMenu(menu.contains(document.activeElement));
    }
  });
}

function bindSecondaryToolbar(options) {
  bindToolbarColorPickers(options);

  options.secondaryToolbar?.addEventListener("click", options.uiActions.listener("secondary-toolbar.command", async (event) => {
    if (await handleColorPickerClick(event, options)) {
      return;
    }
    const button = event.target.closest("[data-secondary-value]");
    if (!button) {
      return;
    }
    await handleSecondaryToolbarValue(button.dataset.secondaryValue, options);
  }));

  options.secondaryToolbar?.addEventListener("change", (event) => {
    const target = event.target;
    if (!(target instanceof HTMLInputElement || target instanceof HTMLSelectElement)) {
      return;
    }
    const control = target.dataset.textControl;
    if (control === "font") {
      options.editorState.textFontFamily = target.value || options.editorState.textFontFamily;
      options.applyTextInlineStyle({ fontFamily: options.editorState.textFontFamily });
    } else if (control === "size") {
      const size = Number(target.value || options.editorState.textFontSize);
      if (Number.isFinite(size) && size > 0) {
        options.setTextFontSize(size);
        options.applyTextInlineStyle({ fontSize: `${options.editorState.textFontSize}px` });
      }
    }
    options.renderSecondaryToolbar();
    options.focusActiveTextEditor();
  });

}

let suppressColorPickerClickUntil = 0;

async function restoreSecondaryToolbarToolIfDeleteIsTemporary(options) {
  const nextTool = options.editorState?.secondaryToolbarTool;
  if (options.editorState?.activeTool !== "delete" || !nextTool || nextTool === "delete") {
    return false;
  }
  await options.activateEditorTool?.(nextTool);
  return true;
}

function bindToolbarColorPickers(options) {
  let drag = null;
  const stopDragListeners = () => {
    window.removeEventListener("pointermove", handleDragMove);
    window.removeEventListener("pointerup", finishDrag);
    window.removeEventListener("pointercancel", cancelDrag);
  };
  const clearHovered = () => {
    document.querySelectorAll(".color-panel-swatch.is-hovered, .color-panel-other.is-hovered")
      .forEach((node) => node.classList.remove("is-hovered"));
  };
  const openPicker = (picker, pointerX = null) => {
    if (!picker) {
      return;
    }
    closeColorPickers(picker);
    const rect = picker.getBoundingClientRect();
    const left = Math.max(4, Math.min(window.innerWidth - 138, (pointerX ?? rect.left) - 5));
    picker.style.setProperty("--color-panel-left", `${left}px`);
    picker.style.setProperty("--color-panel-top", `${Math.min(window.innerHeight - 150, rect.bottom + 6)}px`);
    picker.classList.add("is-open");
  };
  const targetAtPointer = (event) => {
    const element = document.elementFromPoint(event.clientX, event.clientY);
    return element?.closest?.("[data-color-swatch-value], [data-color-other]") || null;
  };
  const updateDragHover = (event) => {
    clearHovered();
    const target = targetAtPointer(event);
    target?.classList?.add("is-hovered");
    return target;
  };
  const handleDragMove = (event) => {
    if (!drag || drag.pointerId !== event.pointerId || !drag.opened) {
      return;
    }
    updateDragHover(event);
    event.preventDefault();
  };
  const finishDrag = async (event) => {
    if (!drag || drag.pointerId !== event.pointerId) {
      return;
    }
    window.clearTimeout(drag.timer);
    const activeDrag = drag;
    drag = null;
    stopDragListeners();
    if (!activeDrag.opened) {
      return;
    }
    suppressColorPickerClickUntil = performance.now() + 450;
    const target = updateDragHover(event);
    clearHovered();
    if (target?.dataset?.colorSwatchValue) {
      await applyToolbarColor(activeDrag.picker?.dataset?.colorPrefix, target.dataset.colorSwatchValue, options);
    } else if (target?.hasAttribute?.("data-color-other")) {
      openColorDialog(currentColorForPrefix(activeDrag.picker?.dataset?.colorPrefix, options), async (color) => {
        await applyToolbarColor(activeDrag.picker?.dataset?.colorPrefix, color, options);
      }, options);
    }
    closeColorPickers();
    event.preventDefault();
  };
  const cancelDrag = (event) => {
    if (!drag || drag.pointerId !== event.pointerId) {
      return;
    }
    window.clearTimeout(drag.timer);
    drag = null;
    stopDragListeners();
    clearHovered();
    closeColorPickers();
  };

  options.secondaryToolbar?.addEventListener("pointerdown", (event) => {
    const button = event.target.closest(".color-picker-button");
    if (!button) {
      return;
    }
    const picker = button.closest(".color-picker");
    drag = {
      picker,
      pointerId: event.pointerId,
      opened: false,
      timer: window.setTimeout(() => {
        drag.opened = true;
        openPicker(picker, event.clientX);
      }, 360),
    };
    button.setPointerCapture?.(event.pointerId);
    window.addEventListener("pointermove", handleDragMove);
    window.addEventListener("pointerup", finishDrag);
    window.addEventListener("pointercancel", cancelDrag);
  });

  document.addEventListener("pointerdown", (event) => {
    if (!event.target.closest?.(".color-picker")) {
      closeColorPickers();
    }
  });
}

async function handleColorPickerClick(event, options) {
  if (performance.now() < suppressColorPickerClickUntil) {
    event.preventDefault();
    event.stopPropagation();
    return true;
  }
  const swatch = event.target.closest("[data-color-swatch-value]");
  if (swatch) {
    const picker = swatch.closest(".color-picker");
    await applyToolbarColor(picker?.dataset?.colorPrefix, swatch.dataset.colorSwatchValue, options);
    closeColorPickers();
    event.preventDefault();
    return true;
  }
  const other = event.target.closest("[data-color-other]");
  if (other) {
    const picker = other.closest(".color-picker");
    openColorDialog(currentColorForPrefix(picker?.dataset?.colorPrefix, options), async (color) => {
      await applyToolbarColor(picker?.dataset?.colorPrefix, color, options);
    }, options);
    closeColorPickers();
    event.preventDefault();
    return true;
  }
  return false;
}

function closeColorPickers(except = null) {
  document.querySelectorAll(".color-picker.is-open").forEach((picker) => {
    if (picker !== except) {
      picker.classList.remove("is-open");
    }
  });
}

async function handleSecondaryToolbarValue(value, options) {
  const { editorState } = options;
  let arrowOptionChanged = false;
  let arrowPropertyPatch = null;
  await restoreSecondaryToolbarToolIfDeleteIsTemporary(options);
  if (editorState.elementPlacementActive && !value?.startsWith("element-symbol-")) {
    editorState.elementPlacementActive = false;
  }
  if (value?.startsWith("text-align-")) {
    editorState.textAlign = value.replace("text-align-", "");
    options.applyTextAlignment(editorState.textAlign);
  } else if (value === "text-bold") {
    editorState.textBold = !editorState.textBold;
    options.applyTextFormatCommand("bold");
  } else if (value === "text-italic") {
    editorState.textItalic = !editorState.textItalic;
    options.applyTextFormatCommand("italic");
  } else if (value === "text-underline") {
    editorState.textUnderline = !editorState.textUnderline;
    options.applyTextFormatCommand("underline");
  } else if (value === "text-outline") {
    editorState.textOutline = !editorState.textOutline;
    options.applyTextFormatCommand("outline");
  } else if (value === "text-shadow") {
    editorState.textShadow = !editorState.textShadow;
    options.applyTextFormatCommand("shadow");
  } else if (value === "text-chemical") {
    if (editorState.textScript === "chemical") {
      editorState.textScript = "normal";
      options.applyTextScript("normal");
    } else {
      editorState.textScript = "chemical";
      options.applyChemicalFormat();
    }
  } else if (value === "text-subscript" || value === "text-superscript") {
    options.applyTextScript(value.slice("text-".length));
  } else if (value === "text-color-apply") {
    await applyToolbarColor("text-color", editorState.textColor, options);
  } else if (value?.startsWith("text-color-")) {
    const color = colorFromToolbarValue(value, "text-color-");
    if (color) {
      await applyToolbarColor("text-color", color, options);
    }
  } else if (value === "selection-color-apply") {
    await applyToolbarColor("selection-color", editorState.selectionColor || editorState.textColor, options);
  } else if (value?.startsWith("selection-color-")) {
    const color = colorFromToolbarValue(value, "selection-color-");
    if (color) {
      await applyToolbarColor("selection-color", color, options);
    }
  } else if (value === "select-free" || value === "select-box") {
    editorState.selectMode = value.replace("select-", "");
  } else if (/^(align-|distribute-|flip-)/.test(value || "")) {
    await options.applySelectionArrangeCommand(value);
  } else if (value?.startsWith("bond-")) {
    editorState.bondType = value.replace("bond-", "");
  } else if (value === "arrow-type-nogo-cross" || value === "arrow-type-nogo-hash") {
    editorState.arrowType = "solid";
    editorState.arrowHeadSize = "small";
    editorState.arrowCurve = "270";
    editorState.arrowHeadStyle = "full";
    editorState.arrowTailStyle = "none";
    editorState.arrowHead = true;
    editorState.arrowTail = false;
    editorState.arrowNoGo = value === "arrow-type-nogo-cross" ? "cross" : "hash";
    editorState.arrowBold = false;
    arrowPropertyPatch = arrowStylePatchFromState(editorState);
    arrowOptionChanged = true;
  } else if (value?.startsWith("arrow-type-")) {
    const previousArrowType = editorState.arrowType;
    editorState.arrowType = value.replace("arrow-type-", "");
    if (isOpenArrowType(editorState.arrowType) && !isOpenArrowType(previousArrowType)) {
      editorState.arrowHeadSize = "large";
    }
    if (isEquilibriumArrowType(editorState.arrowType) && !isEquilibriumArrowType(previousArrowType)) {
      editorState.arrowHeadSize = "small";
    }
    normalizeArrowToolbarStyle(editorState);
    arrowPropertyPatch = arrowStylePatchFromState(editorState);
    arrowOptionChanged = true;
  } else if (value?.startsWith("arrow-size-")) {
    editorState.arrowHeadSize = value.replace("arrow-size-", "");
    normalizeArrowToolbarStyle(editorState);
    arrowPropertyPatch = { headSize: editorState.arrowHeadSize };
    arrowOptionChanged = true;
  } else if (value?.startsWith("arrow-curve-")) {
    editorState.arrowCurve = value.replace("arrow-curve-", "");
    normalizeCurvedArrowStyle(editorState);
    arrowPropertyPatch = { curve: editorState.arrowCurve };
    arrowOptionChanged = true;
  } else if (value === "arrow-line") {
    editorState.arrowHeadStyle = "none";
    editorState.arrowTailStyle = "none";
    editorState.arrowHead = false;
    editorState.arrowTail = false;
    arrowPropertyPatch = { headStyle: "none", tailStyle: "none" };
    arrowOptionChanged = true;
  } else if (value === "arrow-head") {
    editorState.arrowHeadStyle = editorState.arrowHeadStyle === "full" ? "none" : "full";
    editorState.arrowHead = editorState.arrowHeadStyle !== "none";
    arrowPropertyPatch = { headStyle: editorState.arrowHeadStyle };
    arrowOptionChanged = true;
  } else if (value === "arrow-tail") {
    editorState.arrowTailStyle = editorState.arrowTailStyle === "full" ? "none" : "full";
    editorState.arrowTail = editorState.arrowTailStyle !== "none";
    arrowPropertyPatch = { tailStyle: editorState.arrowTailStyle };
    arrowOptionChanged = true;
  } else if (value === "arrow-head-left" || value === "arrow-head-right") {
    const next = value === "arrow-head-left" ? "left" : "right";
    const shouldCancel = editorState.arrowHeadStyle === next;
    editorState.arrowHeadStyle = shouldCancel ? "full" : next;
    normalizeArrowToolbarStyle(editorState);
    arrowPropertyPatch = { headStyle: editorState.arrowHeadStyle };
    arrowOptionChanged = true;
  } else if (value === "arrow-tail-left" || value === "arrow-tail-right") {
    const next = value === "arrow-tail-left" ? "left" : "right";
    editorState.arrowTailStyle = editorState.arrowTailStyle === next ? "none" : next;
    editorState.arrowTail = editorState.arrowTailStyle !== "none";
    arrowPropertyPatch = { tailStyle: editorState.arrowTailStyle };
    arrowOptionChanged = true;
  } else if (value === "arrow-head-full") {
    editorState.arrowHeadStyle = "full";
    normalizeArrowToolbarStyle(editorState);
    arrowPropertyPatch = { headStyle: "full" };
    arrowOptionChanged = true;
  } else if (value === "arrow-nogo-cross" || value === "arrow-nogo-hash") {
    const next = value === "arrow-nogo-cross" ? "cross" : "hash";
    editorState.arrowNoGo = editorState.arrowNoGo === next ? "none" : next;
    arrowPropertyPatch = { noGo: editorState.arrowNoGo };
    arrowOptionChanged = true;
  } else if (value === "arrow-bold") {
    editorState.arrowBold = !editorState.arrowBold;
    arrowPropertyPatch = { bold: editorState.arrowBold };
    arrowOptionChanged = true;
  } else if (value?.startsWith("bracket-kind-")) {
    editorState.bracketKind = value.replace("bracket-kind-", "");
  } else if (value?.startsWith("symbol-kind-")) {
    editorState.symbolKind = value.replace("symbol-kind-", "");
  } else if (value?.startsWith("element-symbol-")) {
    const [, symbol, atomicNumber] = value.match(/^element-symbol-([A-Za-z]{1,2})-(\d{1,3})$/) || [];
    if (symbol) {
      await options.applyElementPaletteSelection?.(symbol);
      editorState.elementSymbol = symbol;
      editorState.elementAtomicNumber = Number(atomicNumber) || editorState.elementAtomicNumber || 15;
      if (options.getActiveTextEditor?.()) {
        options.insertElementSymbol?.(symbol);
      }
    }
  } else if (value?.startsWith("shape-kind-")) {
    const nextShapeKind = value.replace("shape-kind-", "");
    const nextShapeStyle = shapeStyleForKind(editorState, nextShapeKind);
    editorState.shapeKind = nextShapeKind;
    editorState.shapeStyle = nextShapeStyle;
  } else if (value === "chromatography-kind-tlc-plate" || value === "chromatography-kind-gel-plate") {
    editorState.chromatographyKind = value.replace("chromatography-kind-", "");
  } else if (value?.startsWith("biodraw-kind-")) {
    editorState.bioDrawKind = value.replace("biodraw-kind-", "");
    editorState.bioDrawKindByFamily = {
      ...(editorState.bioDrawKindByFamily || {}),
      [editorState.bioDrawFamily]: editorState.bioDrawKind,
    };
  } else if (value?.startsWith("bio-fill-")) {
    editorState.bioDrawFillType = value.replace("bio-fill-", "");
  } else if (value?.startsWith("bio-line-")) {
    editorState.bioDrawLineType = value.replace("bio-line-", "");
  } else if (value?.startsWith("shape-style-")) {
    const shapeSelection = shapeSelectionFromToolbarValue(value);
    if (shapeSelection) {
      editorState.shapeKind = shapeSelection.kind;
      editorState.shapeStyle = shapeSelection.style;
      setShapeStyleForKind(editorState, shapeSelection.kind, shapeSelection.style);
    } else {
      editorState.shapeStyle = value.replace("shape-style-", "");
      setShapeStyleForKind(editorState, editorState.shapeKind, editorState.shapeStyle);
    }
  } else if (value?.startsWith("orbital-combo-")) {
    const [, template, style, phase] = value.match(/^orbital-combo-([a-z0-9]+)-([a-z]+)-([a-z]+)$/) || [];
    if (template && style && phase) {
      editorState.orbitalTemplate = template;
      editorState.orbitalStyle = style;
      editorState.orbitalPhase = phase;
    }
  } else if (value?.startsWith("orbital-template-")) {
    editorState.orbitalTemplate = value.replace("orbital-template-", "");
  } else if (value?.startsWith("orbital-style-")) {
    editorState.orbitalStyle = value.replace("orbital-style-", "");
  } else if (value?.startsWith("orbital-phase-")) {
    editorState.orbitalPhase = value.replace("orbital-phase-", "");
  } else if (value?.startsWith("ring-") || value?.startsWith("chair-") || value === "benzene") {
    editorState.template = value;
  } else if (value === "shape-color-apply") {
    await applyToolbarColor("shape-color", editorState.shapeColor, options);
  } else if (value?.startsWith("shape-color-")) {
    const color = colorFromToolbarValue(value, "shape-color-");
    if (color) {
      await applyToolbarColor("shape-color", color, options);
    }
  } else if (value === "orbital-color-apply") {
    await applyToolbarColor("orbital-color", editorState.orbitalColor || editorState.shapeColor, options);
  } else if (value?.startsWith("orbital-color-")) {
    const color = colorFromToolbarValue(value, "orbital-color-");
    if (color) {
      await applyToolbarColor("orbital-color", color, options);
    }
  }
  await options.syncEngineToolState();
  if (arrowOptionChanged) {
    await options.applyArrowOptionsToSelection(arrowPropertyPatch);
  }
  options.renderSecondaryToolbar();
  options.syncCanvasCursor();
  options.focusActiveTextEditor();
}

function arrowStylePatchFromState(editorState) {
  return {
    variant: editorState.arrowType,
    headSize: editorState.arrowHeadSize,
    curve: editorState.arrowCurve,
    headStyle: editorState.arrowHeadStyle,
    tailStyle: editorState.arrowTailStyle,
    noGo: editorState.arrowNoGo,
    bold: editorState.arrowBold,
  };
}

function shapeSelectionFromToolbarValue(value) {
  const prefix = "shape-style-";
  if (!value?.startsWith(prefix)) {
    return null;
  }
  const body = value.slice(prefix.length);
  for (const kind of SHAPE_TOOL_STYLE_KINDS) {
    const style = body.startsWith(`${kind}-`) ? body.slice(kind.length + 1) : null;
    if (SHAPE_TOOL_ICON_STYLES.includes(style)) {
      return { kind, style };
    }
  }
  return null;
}

function shapeStyleForKind(editorState, kind) {
  if (!SHAPE_TOOL_STYLE_KINDS.includes(kind)) {
    return "solid";
  }
  const saved = editorState.shapeStyleByKind?.[kind];
  if (SHAPE_TOOL_ICON_STYLES.includes(saved)) {
    return saved;
  }
  if (editorState.shapeKind === kind && SHAPE_TOOL_ICON_STYLES.includes(editorState.shapeStyle)) {
    return editorState.shapeStyle;
  }
  return "solid";
}

function setShapeStyleForKind(editorState, kind, style) {
  if (!SHAPE_TOOL_STYLE_KINDS.includes(kind) || !SHAPE_TOOL_ICON_STYLES.includes(style)) {
    return;
  }
  editorState.shapeStyleByKind = {
    ...(editorState.shapeStyleByKind || {}),
    [kind]: style,
  };
}

function currentColorForPrefix(prefix, options) {
  if (prefix === "orbital-color") {
    return options.editorState.orbitalColor || options.editorState.shapeColor;
  }
  if (prefix === "shape-color") {
    return options.editorState.shapeColor;
  }
  if (prefix === "selection-color") {
    return options.editorState.selectionColor || options.editorState.textColor;
  }
  return options.editorState.textColor;
}

async function applyToolbarColor(prefix, color, options) {
  const normalized = normalizeHexColor(color) || "#000000";
  const { editorState } = options;
  await restoreSecondaryToolbarToolIfDeleteIsTemporary(options);
  if (prefix === "orbital-color") {
    editorState.orbitalColor = normalized;
    await options.syncEngineToolState();
    await options.applySelectionColor?.(normalized);
  } else if (prefix === "shape-color") {
    editorState.shapeColor = normalized;
    await options.syncEngineToolState();
    await options.applySelectionColor?.(normalized);
  } else if (prefix === "selection-color") {
    editorState.selectionColor = normalized;
    editorState.textColor = normalized;
    editorState.shapeColor = normalized;
    await options.applySelectionColor?.(normalized);
  } else {
    editorState.textColor = normalized;
    if (options.getActiveTextEditor?.()) {
      options.applyTextInlineStyle({ color: normalized });
    } else {
      await options.applySelectionColor?.(normalized);
    }
  }
  options.renderSecondaryToolbar();
  options.focusActiveTextEditor();
}

function colorFromToolbarValue(value, prefix) {
  const hex = String(value || "").slice(prefix.length);
  return /^[0-9a-fA-F]{6}$/.test(hex) ? `#${hex.toLowerCase()}` : null;
}

export function openColorDialog(currentColor, onPick, options) {
  const selected = normalizeHexColor(currentColor) || "#000000";
  if (typeof options.colorHost?.chooseColor !== "function") {
    return;
  }
  options.colorHost.chooseColor(selected, colorDialogCustomColors(options))
    .then((color) => {
      const normalized = normalizeHexColor(color);
      if (normalized) {
        onPick(normalized);
      }
    })
    .catch((error) => {
      console.warn("[chemsema] color host failed to choose a color", error);
    });
}

function colorDialogCustomColors(options) {
  const colors = (options.getDocumentColors?.() || []).map(normalizeHexColor).filter(Boolean);
  return colors.filter((color, index) => colors.indexOf(color) === index).slice(0, 16);
}

function rgbToHex(r, g, b) {
  return `#${[r, g, b].map((value) => clampRgb(value).toString(16).padStart(2, "0")).join("")}`;
}

function clampRgb(value) {
  return Math.max(0, Math.min(255, Number.parseInt(String(value || 0), 10) || 0));
}

function normalizeSolidArrowStyle(editorState) {
  editorState.arrowType = "solid";
  editorState.arrowHeadSize = normalizedArrowHeadSize(editorState.arrowHeadSize);
  editorState.arrowHeadStyle = normalizedArrowHeadStyle(editorState.arrowHeadStyle);
  editorState.arrowTailStyle = "none";
  editorState.arrowHead = true;
  editorState.arrowTail = false;
  editorState.arrowNoGo = "none";
  editorState.arrowBold = false;
}

function normalizedArrowHeadSize(size) {
  return size === "large" || size === "medium" || size === "small" ? size : "small";
}

function normalizeArrowToolbarStyle(editorState) {
  if (editorState.arrowType === "solid") {
    normalizeSolidArrowStyle(editorState);
    return;
  }
  if (isEquilibriumArrowType(editorState.arrowType)) {
    normalizeEquilibriumArrowStyle(editorState);
    return;
  }
  if (editorState.arrowType === "curved" || editorState.arrowType === "curved-mirror") {
    normalizeCurvedArrowStyle(editorState);
    return;
  }
  if (isOpenArrowType(editorState.arrowType)) {
    normalizeOpenArrowStyle(editorState);
    return;
  }
  normalizeArrowEndpointOptions(editorState);
}

function normalizeCurvedArrowStyle(editorState) {
  editorState.arrowType = editorState.arrowType === "curved-mirror" ? "curved-mirror" : "curved";
  editorState.arrowHeadSize = "small";
  editorState.arrowCurve = normalizedArrowCurve(editorState.arrowCurve);
  editorState.arrowHeadStyle = normalizedArrowHeadStyle(editorState.arrowHeadStyle);
  editorState.arrowTailStyle = "none";
  editorState.arrowHead = true;
  editorState.arrowTail = false;
  editorState.arrowNoGo = "none";
  editorState.arrowBold = false;
}

function normalizeEquilibriumArrowStyle(editorState) {
  editorState.arrowType = editorState.arrowType === "unequal-equilibrium" ? "unequal-equilibrium" : "equilibrium";
  editorState.arrowHeadSize = normalizedArrowHeadSize(editorState.arrowHeadSize);
  editorState.arrowCurve = "270";
  editorState.arrowHeadStyle = editorState.arrowHeadStyle === "right" ? "right" : "left";
  editorState.arrowTailStyle = editorState.arrowHeadStyle;
  editorState.arrowHead = true;
  editorState.arrowTail = true;
  editorState.arrowNoGo = "none";
  editorState.arrowBold = false;
}

function normalizedArrowHeadStyle(style) {
  return style === "left" || style === "right" ? style : "full";
}

function normalizedArrowCurve(curve) {
  return curve === "270" || curve === "180" || curve === "120" || curve === "90" ? curve : "270";
}

function normalizeOpenArrowStyle(editorState) {
  editorState.arrowHeadSize = normalizedOpenArrowHeadSize(editorState.arrowHeadSize);
  editorState.arrowHeadStyle = "full";
  editorState.arrowTailStyle = "none";
  editorState.arrowHead = true;
  editorState.arrowTail = false;
  editorState.arrowNoGo = "none";
  editorState.arrowBold = false;
}

function normalizedOpenArrowHeadSize(size) {
  return size === "large" ? "large" : "small";
}

function isOpenArrowType(type) {
  return type === "hollow" || type === "open";
}

function isEquilibriumArrowType(type) {
  return type === "equilibrium" || type === "unequal-equilibrium";
}

function normalizeArrowEndpointOptions(editorState) {
  if (arrowTypeSupportsHeadSize(editorState.arrowType)) {
    return true;
  }
  if (editorState.arrowType === "hollow" || editorState.arrowType === "open") {
    editorState.arrowHeadSize = "large";
  }
  if (editorState.arrowHeadStyle === "left" || editorState.arrowHeadStyle === "right") {
    editorState.arrowHeadStyle = "full";
  }
  if (editorState.arrowTailStyle === "left" || editorState.arrowTailStyle === "right") {
    editorState.arrowTailStyle = "full";
  }
  editorState.arrowHead = editorState.arrowHeadStyle !== "none";
  editorState.arrowTail = editorState.arrowTailStyle !== "none";
  editorState.arrowNoGo = "none";
  return true;
}

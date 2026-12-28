import { withOfficeWrite } from "./office_write_queue.js";
import {
  CHEMSEMA_COMPRESSED_EXTENSION,
  CHEMSEMA_COMPRESSED_MIME,
  CHEMSEMA_TEXT_EXTENSION,
  CHEMSEMA_TEXT_MIME,
  CHEMDRAW_CDX_MIME,
  MDL_MOL_MIME,
  MDL_SDF_MIME,
  baseNameWithoutDocumentExtension,
  chemsemaOpenAcceptTypes,
  compressChemSemaText,
  decompressChemSemaText,
  documentTitleForFileName,
  downloadBinaryFile,
  downloadBlobFile,
  downloadTextFile,
  looksLikeCompressedChemSemaFile,
  looksLikeCdxFile,
  looksLikeCdxmlFile,
  looksLikeSdfFile,
  openChemSemaViewportSession,
  saveFormatFromFileName,
} from "./file_io.js";
import {
  pdfPreviewBase64FromSvg,
  pdfPreviewBase64FromSvgPages,
  svgPageSizePt,
} from "./export_preview.js";
import {
  pageTextAnnotations,
  pageTrimMarkSegments,
} from "./document_page_decorations.js";
import {
  canonicalChemSemaDocumentForSave,
  inflateChemSemaDocument,
} from "./engine_bridge.js";

export function createDocumentFlow(options) {
  function traceEvent(event, detail = null) {
    void options.traceEvent?.(event, detail);
  }

  async function waitForRuntimeReady() {
    await options.waitForRuntimeReady?.();
  }

  async function loadDocument(path) {
    const response = await fetch(path, { cache: "no-store" });
    if (!response.ok) {
      throw new Error(`Failed to load ${path}: ${response.status}`);
    }
    const compressed = path.toLowerCase().endsWith(CHEMSEMA_COMPRESSED_EXTENSION);
    const text = compressed
      ? await decompressChemSemaText(await response.blob())
      : await response.text();
    return inflateChemSemaDocument(JSON.parse(text));
  }

  function validateChemSemaJsonDocument(documentData) {
    if (!documentData || typeof documentData !== "object") {
      throw new Error("JSON root must be an object.");
    }
    if (!documentData.document || typeof documentData.document !== "object") {
      throw new Error("Missing document section.");
    }
    const hasLegacyScene = Array.isArray(documentData.objects);
    const hasNormalizedScene = documentData.format?.version === "0.2"
      && Array.isArray(documentData.entities?.scene)
      && Array.isArray(documentData.hierarchy?.roots);
    if (!hasLegacyScene && !hasNormalizedScene) {
      throw new Error("Missing CCJS scene entities and hierarchy.");
    }
    if (!documentData.resources || typeof documentData.resources !== "object") {
      throw new Error("Missing resources section.");
    }
  }

  async function createLoadedEditorEngine(label, load, detail = null) {
    traceEvent("documentFlow.createLoadedEngine.begin", { label, detail });
    const engine = options.engineHost.createEngineSession();
    try {
      await engine.ready?.();
      traceEvent("documentFlow.createLoadedEngine.ready", { label });
      await load(engine);
      traceEvent("documentFlow.createLoadedEngine.loaded", { label });
      return engine;
    } catch (error) {
      traceEvent("documentFlow.createLoadedEngine.error", { label, error });
      await engine.free?.();
      throw error;
    }
  }

  async function replaceEditorDocumentEngine(engine, fileName, filePath, titleFallback) {
    traceEvent("documentFlow.replaceEngine.begin", { fileName, filePath, titleFallback });
    const previousEngine = options.state.editorEngine;
    options.state.ccjzViewportSession = null;
    options.state.currentPath = null;
    options.state.currentFileName = fileName;
    options.state.currentFilePath = filePath;
    options.state.editorEngine = engine;
    options.resetCommandEngineRevision?.();
    options.state.lastEditFocusPoint = null;
    options.clearZoomHandoffs();
    try {
      await options.syncEngineToolState();
      await options.syncDocumentFromEngine();
      options.renderSecondaryToolbar?.();
      options.state.runtimeViewBox = null;
      options.viewerTitle.textContent = options.state.currentDocument?.document?.title || fileName || titleFallback;
      updateDocumentMeta();
      const fittedCenter = options.fitView();
      options.renderDocument();
      const savedMagnification = Number(
        options.state.currentDocument?.document?.layout?.magnificationPercent,
      );
      if (Number.isFinite(savedMagnification) && savedMagnification > 0) {
        // Fit All queues scrolling for the next frame. Reuse its world center
        // instead of reading the scroll position left by the previous view.
        options.setZoomPercent?.(savedMagnification, { exact: true, centerWorld: fittedCenter });
      }
      options.markCurrentDocumentSaved?.();
      traceEvent("documentFlow.replaceEngine.rendered", {
        title: options.viewerTitle.textContent,
        hasPreviousEngine: !!previousEngine,
      });
    } finally {
      traceEvent("documentFlow.replaceEngine.freePrevious.begin", { hasPreviousEngine: !!previousEngine });
      await previousEngine?.free?.();
      traceEvent("documentFlow.replaceEngine.freePrevious.done", { hasPreviousEngine: !!previousEngine });
    }
  }

  async function loadJsonDocumentIntoEditor(documentData, fileName = null, filePath = null, { restoreRecovery = true } = {}) {
    await waitForRuntimeReady();
    validateChemSemaJsonDocument(documentData);
    await options.finishActiveTextEditor(false);
    const json = JSON.stringify(documentData);
    await loadWithRecovery("json", next => next.loadDocumentJson(json), { jsonLength: json.length },
      fileName, filePath, "Untitled", restoreRecovery, documentData);
  }

  // Imported drawings also receive journal patches. Match them against the
  // freshly loaded engine snapshot before replacing the active document.
  async function loadWithRecovery(format, load, detail, fileName, filePath, title,
    restoreRecovery = true, documentData = null) {
    let recovery;
    const engine = await createLoadedEditorEngine(
      format,
      async (nextEngine) => {
        await load(nextEngine);
        if (!restoreRecovery || !options.recoverDocument) return;
        if (!documentData && !fileName && !filePath) return;
        const base = documentData ?? JSON.parse(await nextEngine.documentJson());
        recovery = await options.recoverDocument(base, fileName, filePath, nextEngine);
        if (recovery?.recovered) {
          validateChemSemaJsonDocument(recovery.document);
          await nextEngine.loadDocumentJson(JSON.stringify(recovery.document));
        }
      },
      { ...detail, fileName, filePath },
    );
    await replaceEditorDocumentEngine(engine, fileName, filePath, title);
    if (recovery?.recovered) {
      options.markCurrentDocumentRecovered?.(recovery);
    }
  }

  async function currentDocumentJsonForSave() {
    if (options.state.editorEngine?.documentJson) {
      const json = await options.state.editorEngine.documentJson();
      if (json && String(json).trim()) {
        return `${String(json).trimEnd()}\n`;
      }
    }
    if (!options.state.currentDocument) {
      throw new Error("No document to save.");
    }
    return `${JSON.stringify(
      canonicalChemSemaDocumentForSave(options.state.currentDocument),
      null,
      2,
    )}\n`;
  }

  async function prepareCurrentDocumentForOutput() {
    await options.finishActiveTextEditor(true);
    const session = options.state.ccjzViewportSession;
    const engine = options.state.editorEngine;
    if (session && engine?.hydrateDocumentJson && engine?.documentJson) {
      session.mergeEditedDocument(JSON.parse(await engine.documentJson()));
      const complete = await session.materialize();
      await engine.hydrateDocumentJson(JSON.stringify(complete));
      await options.syncDocumentFromEngine?.();
    }
    await options.documentLayoutHost?.storeMagnificationPercent?.(
      options.getZoomPercent?.(),
    );
  }

  function cdxmlFileNameForSave() {
    const baseName = options.state.currentFileName || documentTitleForFileName(options.state.currentDocument);
    return `${baseNameWithoutDocumentExtension(baseName)}.cdxml`;
  }

  function svgFileNameForSave() {
    const baseName = options.state.currentFileName || documentTitleForFileName(options.state.currentDocument);
    return `${baseNameWithoutDocumentExtension(baseName)}.svg`;
  }

  function pdfFileNameForSave() {
    const baseName = options.state.currentFileName || documentTitleForFileName(options.state.currentDocument);
    return `${baseNameWithoutDocumentExtension(baseName)}.pdf`;
  }

  function emfFileNameForSave() {
    const baseName = options.state.currentFileName || documentTitleForFileName(options.state.currentDocument);
    return `${baseNameWithoutDocumentExtension(baseName)}.emf`;
  }

  function saveAsBaseName() {
    const baseName = options.state.currentFileName || documentTitleForFileName(options.state.currentDocument);
    return baseNameWithoutDocumentExtension(baseName) || "chemsema-document";
  }

  function preferredSaveFormat() {
    const format = saveFormatFromFileName(options.state.currentFileName || options.state.currentFilePath || "");
    return format || "ccjz";
  }

  function extensionForSaveFormat(format) {
    switch (format) {
      case "ccjs": return CHEMSEMA_TEXT_EXTENSION;
      case "cdxml": return ".cdxml";
      case "cdx": return ".cdx";
      case "mol": return ".mol";
      case "sdf": return ".sdf";
      case "svg": return ".svg";
      default: return CHEMSEMA_COMPRESSED_EXTENSION;
    }
  }

  function suggestedSaveAsName() {
    const format = preferredSaveFormat();
    return `${saveAsBaseName()}${extensionForSaveFormat(format)}`;
  }

  function currentHasCleanCompleteDocumentSave() {
    const sourceName = options.state.currentFileName || options.state.currentFilePath || "";
    if (!sourceName) {
      return false;
    }
    const format = saveFormatFromFileName(sourceName);
    return ["ccjz", "ccjs", "cdxml", "cdx"].includes(format) && !options.currentDocumentIsDirty?.();
  }

  function lossyExportWarningMessage(format) {
    if (format === "mol") {
      return "MOL saves a single molecular structure. Data fields, annotations and page layout will be omitted. Use SDF for multiple records or ChemSema for the complete drawing.";
    }
    if (format === "sdf") {
      return "SDF is a molecular structure exchange format. Exporting to SDF will save molecule structures and mappable data fields only; text, arrows, shapes, orbitals, colors, line widths, fonts, page layout, and other drawing styles will not be written. To preserve the full editable document appearance, save as ChemSema, CDXML, or CDX.";
    }
    if (format === "svg" || format === "emf") {
      return `${format.toUpperCase()} is a presentation/export format. It does not preserve the full editable ChemSema document. To preserve editable molecules, objects, and styling, save as ChemSema, CDXML, or CDX.`;
    }
    return "";
  }

  function isExportOnly(format) {
    return ["mol", "sdf", "svg", "emf"].includes(format);
  }

  async function confirmHiddenContentForChemDraw(save) {
    // A hydrated document or a just-finished edit can be newer than the viewer snapshot.
    const engine = options.state.editorEngine;
    const json = await engine?.documentJson?.();
    if (!save.valid()) return false;
    const document = json ? JSON.parse(json) : options.state.currentDocument;
    const scene = document?.entities?.scene ?? document?.objects ?? [];
    const hidden = objects => objects.some(object =>
      object.visible === false || (Array.isArray(object.children) && hidden(object.children))
    );
    if (!hidden(scene)) return true;
    return window.confirm(
      "This drawing contains hidden objects. ChemDraw may show them when the file opens. " +
      "Remove sensitive content before sharing. Save a ChemSema copy to preserve visibility. Continue saving?"
    );
  }

  async function confirmLossyExportIfNeeded(format) {
    if (!isExportOnly(format) || currentHasCleanCompleteDocumentSave()) {
      return true;
    }
    const message = lossyExportWarningMessage(format);
    if (!message) {
      return true;
    }
    return window.confirm(message);
  }

  async function savePayloadForFormat(format) {
    if (format === "svg") {
      return {
        content: await currentDocumentSvgForSave(),
        mimeType: "image/svg+xml",
      };
    }
    if (format === "cdxml") {
      return {
        content: await currentDocumentCdxmlForSave(),
        mimeType: "chemical/x-cdxml",
      };
    }
    if (format === "cdx") {
      return {
        content: await currentDocumentCdxForSave(),
        mimeType: CHEMDRAW_CDX_MIME,
      };
    }
    if (format === "mol") {
      return { content: await currentDocumentMolForSave(), mimeType: MDL_MOL_MIME };
    }
    if (format === "sdf") {
      return {
        content: await currentDocumentSdfForSave(),
        mimeType: MDL_SDF_MIME,
      };
    }
    const json = await currentDocumentJsonForSave();
    if (format === "ccjs") {
      return {
        content: json,
        mimeType: CHEMSEMA_TEXT_MIME,
      };
    }
    return {
      content: await compressChemSemaText(json),
      mimeType: CHEMSEMA_COMPRESSED_MIME,
    };
  }

  // A picker, compression or a slow write can outlive the tab or revision.
  // Never clear a newer edit or its recovery journal on an older write.
  const saving = new Set();
  function guardedSave(action) {
    return async () => {
      const engine = options.state.editorEngine;
      const tab = options.activeDocumentTab?.();
      const owner = tab || engine;
      if (saving.has(owner)) {
        options.notifySave?.("A save is already in progress.");
        return false;
      }
      const current = () => engine === options.state.editorEngine && tab === options.activeDocumentTab?.();
      let revision;
      let originalKey;
      const save = {
        async prepare(format) {
          if (!current()) return false;
          await prepareCurrentDocumentForOutput();
          if (!current()) return false;
          revision = engine?.revision?.();
          originalKey = options.currentRecoveryDocumentKey?.();
          if (format === "cdx" || format === "cdxml") {
            return await confirmHiddenContentForChemDraw(save) && save.valid();
          }
          return true;
        },
        async checkpoint() {
          // Save As can change the recovery key. Retire the old edits only
          // after a complete write of this revision, never after an export.
          const keys = new Set([options.currentRecoveryDocumentKey?.()]);
          if (originalKey) keys.add(originalKey);
          await Promise.all([...keys].map(key => options.compactRecoveryJournal?.(key)));
        },
        valid() {
          if (current() && revision === engine?.revision?.() && !options.activeTextEditorIsDirty?.()) return true;
          options.notifySave?.("The document changed during saving. Check the original tab and save again.");
          return false;
        },
      };
      saving.add(owner);
      try {
        return await action(save);
      } finally {
        saving.delete(owner);
      }
    };
  }

  async function saveCurrentDocument(save) {
    if (options.desktopFileHost?.available && options.state.currentFilePath) {
      return saveCurrentDocumentToDesktopPath(save, options.state.currentFilePath);
    }
    return saveCurrentDocumentAs(save);
  }

  async function saveCurrentDocumentNative(save) {
    if (options.desktopFileHost?.available) {
      return saveCurrentDocumentAs(save);
    }
    const suggestedName = `${saveAsBaseName()}${CHEMSEMA_COMPRESSED_EXTENSION}`;
    if (window.showSaveFilePicker) {
      const handle = await window.showSaveFilePicker({
        suggestedName,
        types: [{
          description: "ChemSema CCJZ",
          accept: { [CHEMSEMA_COMPRESSED_MIME]: [CHEMSEMA_COMPRESSED_EXTENSION] },
        }],
      });
      if (!await save.prepare()) return false;
      const payload = await savePayloadForFormat("ccjz");
      if (!save.valid()) return false;
      const writable = await handle.createWritable();
      await writable.write(payload.content);
      await writable.close();
      if (!save.valid()) return false;
      options.state.currentFileName = handle.name || suggestedName;
      options.viewerTitle.textContent = options.state.currentDocument?.document?.title || options.state.currentFileName || "Untitled";
      options.markCurrentDocumentSaved?.();
      await save.checkpoint();
      return true;
    }
    if (!await save.prepare()) return false;
    const payload = await savePayloadForFormat("ccjz");
    if (!save.valid()) return false;
    downloadBinaryFile(payload.content, suggestedName, payload.mimeType);
    return true;
  }

  async function currentDocumentCdxmlForSave() {
    if (!options.state.editorEngine) {
      throw new Error("CDXML export is unavailable.");
    }
    return options.state.editorEngine.documentCdxml();
  }

  async function currentDocumentCdxForSave() {
    if (!options.state.editorEngine?.documentCdx) {
      throw new Error("CDX export is unavailable.");
    }
    return options.state.editorEngine.documentCdx();
  }

  async function currentDocumentMolForSave() {
    if (!options.state.editorEngine?.documentMol) {
      throw new Error("MOL export is unavailable.");
    }
    return options.state.editorEngine.documentMol();
  }

  async function currentDocumentSdfForSave() {
    if (!options.state.editorEngine?.documentSdf) {
      throw new Error("SDF export is unavailable.");
    }
    return options.state.editorEngine.documentSdf();
  }

  async function currentDocumentSvgForSave() {
    if (!options.state.editorEngine?.documentSvg) {
      throw new Error("SVG export is unavailable.");
    }
    return options.state.editorEngine.documentSvg();
  }

  async function currentOleEditPayloadForSave() {
    const chemsemaDocumentJson = await currentDocumentJsonForSave();
    let cdxml = null;
    try {
      cdxml = await currentDocumentCdxmlForSave();
    } catch (error) {
      console.warn("Failed to build OLE edit CDXML payload", error);
    }
    return {
      chemsemaFragmentJson: null,
      chemsemaDocumentJson,
      renderListJson: options.state.editorEngine?.renderListJson?.() || null,
      cdxml,
      svg: null,
      text: cdxml,
    };
  }

  async function saveCurrentDocumentCdxml(save) {
    const suggestedName = cdxmlFileNameForSave();
    if (options.desktopFileHost?.available) {
      const path = await options.desktopFileHost.chooseSavePath(suggestedName);
      if (!path) {
        return false;
      }
      return saveCurrentDocumentToDesktopPath(save, path, "cdxml");
    }
    if (window.showSaveFilePicker) {
      const handle = await window.showSaveFilePicker({
        suggestedName,
        types: [{ description: "ChemDraw CDXML", accept: { "chemical/x-cdxml": [".cdxml"], "text/xml": [".cdxml"] } }],
      });
      if (!await save.prepare("cdxml")) return false;
      const cdxml = await currentDocumentCdxmlForSave();
      if (!save.valid()) return false;
      const writable = await handle.createWritable();
      await writable.write(cdxml);
      await writable.close();
      if (!save.valid()) return false;
      options.state.currentFileName = handle.name || suggestedName;
      options.viewerTitle.textContent = options.state.currentDocument?.document?.title || options.state.currentFileName || "Untitled";
      return true;
    }
    if (!await save.prepare("cdxml")) return false;
    const cdxml = await currentDocumentCdxmlForSave();
    if (!save.valid()) return false;
    downloadTextFile(cdxml, suggestedName, "chemical/x-cdxml");
    return true;
  }

  async function saveCurrentDocumentSvg(save) {
    if (!await confirmLossyExportIfNeeded("svg")) {
      return false;
    }
    const suggestedName = svgFileNameForSave();
    if (options.desktopFileHost?.available) {
      const path = await options.desktopFileHost.chooseSavePath(suggestedName);
      if (!path) {
        return false;
      }
      return saveCurrentDocumentToDesktopPath(save, path, "svg");
    }
    if (window.showSaveFilePicker) {
      const handle = await window.showSaveFilePicker({
        suggestedName,
        types: [{ description: "Scalable Vector Graphics", accept: { "image/svg+xml": [".svg"] } }],
      });
      if (!await save.prepare()) return false;
      const svg = await currentDocumentSvgForSave();
      if (!save.valid()) return false;
      const writable = await handle.createWritable();
      await writable.write(svg);
      await writable.close();
      if (!save.valid()) return false;
      return true;
    }
    if (!await save.prepare()) return false;
    const svg = await currentDocumentSvgForSave();
    if (!save.valid()) return false;
    downloadTextFile(svg, suggestedName, "image/svg+xml");
    return true;
  }

  async function currentDocumentPrintContent() {
    await prepareCurrentDocumentForOutput();
    const svg = await currentDocumentSvgForSave();
    const documentData = options.state.currentDocument;
    const layout = documentData?.document?.layout;
    const resolved = options.documentLayoutHost?.resolveLayout?.();
    return {
      svg,
      pages: layout?.paper && resolved
        ? pagedSvgDocuments(svg, documentData, layout, resolved)
        : null,
    };
  }

  async function currentDocumentPrintPages() {
    const { svg, pages } = await currentDocumentPrintContent();
    if (pages) return pages;
    const { pageWidthPt: widthPt, pageHeightPt: heightPt } = svgPageSizePt(svg);
    return [{ svg, widthPt, heightPt }];
  }

  async function currentDocumentPdfPreviewBase64ForSave() {
    const { svg, pages } = await currentDocumentPrintContent();
    return pages ? pdfPreviewBase64FromSvgPages(pages) : pdfPreviewBase64FromSvg(svg);
  }

  async function saveCurrentDocumentPdf() {
    const suggestedName = pdfFileNameForSave();
    if (options.desktopFileHost?.available) {
      const path = await (
        options.desktopFileHost.chooseExportSavePath?.(suggestedName, "pdf")
        || options.desktopFileHost.chooseSavePath(suggestedName)
      );
      if (!path) {
        return false;
      }
      if (!path.toLowerCase().endsWith(".pdf")) {
        throw new Error("Choose a filename ending in .pdf.");
      }
      const pdfBase64 = await currentDocumentPdfPreviewBase64ForSave();
      await options.desktopFileHost.writeBase64(path, pdfBase64);
      return true;
    }
    const pdfBase64 = await currentDocumentPdfPreviewBase64ForSave();
    downloadBlobFile(
      new Blob([base64ToUint8(pdfBase64)], { type: "application/pdf" }),
      suggestedName,
    );
    return true;
  }

  async function saveCurrentDocumentEmf() {
    if (!options.desktopFileHost?.available || !options.desktopFileHost.exportEmf) {
      throw new Error("EMF export is available only in the Windows desktop app.");
    }
    if (!await confirmLossyExportIfNeeded("emf")) {
      return false;
    }
    await options.finishActiveTextEditor(true);
    if (!options.state.editorEngine?.renderListJson) {
      throw new Error("EMF export is unavailable.");
    }
    const suggestedName = emfFileNameForSave();
    const path = await (
      options.desktopFileHost.chooseExportSavePath?.(suggestedName, "emf")
      || options.desktopFileHost.chooseSavePath(suggestedName)
    );
    if (!path) {
      return false;
    }
    await options.desktopFileHost.exportEmf(path, await currentOleEditPayloadForSave());
    return true;
  }

  async function saveCurrentDocumentForClose(save) {
    if (isExportOnly(preferredSaveFormat())) {
      return saveCurrentDocumentAs(save, saveAsBaseName() + CHEMSEMA_COMPRESSED_EXTENSION);
    }
    return saveCurrentDocument(save);
  }

  async function saveCurrentDocumentAs(save, suggestedName = suggestedSaveAsName()) {
    if (options.desktopFileHost?.available) {
      const path = await options.desktopFileHost.chooseSavePath(suggestedName);
      if (!path) {
        return false;
      }
      return saveCurrentDocumentToDesktopPath(save, path);
    }
    if (window.showSaveFilePicker) {
      const handle = await window.showSaveFilePicker({
        suggestedName,
        types: [
          {
            description: "ChemSema CCJZ",
            accept: { [CHEMSEMA_COMPRESSED_MIME]: [CHEMSEMA_COMPRESSED_EXTENSION] },
          },
          {
            description: "ChemSema CCJS",
            accept: { [CHEMSEMA_TEXT_MIME]: [CHEMSEMA_TEXT_EXTENSION] },
          },
          { description: "ChemDraw CDXML", accept: { "chemical/x-cdxml": [".cdxml"], "text/xml": [".cdxml"] } },
          { description: "ChemDraw CDX", accept: { [CHEMDRAW_CDX_MIME]: [".cdx"], "application/x-cdx": [".cdx"] } },
          { description: "MDL Molfile", accept: { [MDL_MOL_MIME]: [".mol"] } },
          { description: "MDL SDfile", accept: { [MDL_SDF_MIME]: [".sdf", ".sd"], "chemical/x-mdl-sdfile": [".sdf", ".sd"] } },
          { description: "Scalable Vector Graphics", accept: { "image/svg+xml": [".svg"] } },
        ],
      });
      const format = saveFormatFromFileName(handle.name, { rejectUnknownExtension: true });
      if (!await confirmLossyExportIfNeeded(format)) {
        return false;
      }
      if (!await save.prepare(format)) return false;
      const { content } = await savePayloadForFormat(format);
      if (!save.valid()) return false;
      const writable = await handle.createWritable();
      await writable.write(content);
      await writable.close();
      if (!save.valid()) return false;
      if (!isExportOnly(format)) {
        options.state.currentFileName = handle.name || options.state.currentFileName;
        options.viewerTitle.textContent = options.state.currentDocument?.document?.title || options.state.currentFileName || "Untitled";
        options.markCurrentDocumentSaved?.();
        await save.checkpoint();
      }
      return true;
    }
    return saveCurrentDocumentNative(save);
  }

  function desktopFormatForPath(path, declaredFormat = null) {
    return declaredFormat || saveFormatFromFileName(path);
  }

  function isOleEditPath(path) {
    const fileName = fileNameFromPath(path).toLowerCase();
    return fileName.startsWith("chemsema-ole-edit-") && fileName.endsWith(".ccjs");
  }

  async function desktopContentForFormat(format) {
    if (format === "svg") {
      return currentDocumentSvgForSave();
    }
    if (format === "cdxml") {
      return currentDocumentCdxmlForSave();
    }
    if (format === "cdx") {
      return currentDocumentCdxmlForSave();
    }
    if (format === "mol") return currentDocumentMolForSave();
    if (format === "sdf") {
      return currentDocumentSdfForSave();
    }
    return currentDocumentJsonForSave();
  }

  async function saveCurrentDocumentToDesktopPath(save, path, forcedFormat = null) {
    const format = desktopFormatForPath(path, forcedFormat);
    if (!await confirmLossyExportIfNeeded(format)) {
      return false;
    }
    if (!await save.prepare(format)) return false;
    let saved;
    if (isOleEditPath(path) && options.desktopFileHost.writeOleEditPayload) {
      const payload = await currentOleEditPayloadForSave();
      if (!save.valid()) return false;
      saved = await withOfficeWrite(options.activeDocumentTab?.(), () => {
        if (!save.valid()) return null;
        return options.desktopFileHost.writeOleEditPayload(path, payload);
      });
      if (!saved) return false;
      if (!save.valid()) return false;
      options.markCurrentDocumentOfficeSynced?.();
    } else {
      const content = await desktopContentForFormat(format);
      if (!save.valid()) return false;
      saved = isOleEditPath(path) && options.desktopFileHost.writeTransientPath
        ? await options.desktopFileHost.writeTransientPath(path, content)
        : await options.desktopFileHost.writePath(path, content, format);
      if (!save.valid()) return false;
    }
    if (!isExportOnly(format)) {
      options.state.currentFilePath = saved.path || path;
      options.state.currentFileName = saved.fileName || fileNameFromPath(path);
      options.viewerTitle.textContent = options.state.currentDocument?.document?.title || options.state.currentFileName || "Untitled";
      updateDocumentMeta();
      options.markCurrentDocumentSaved?.();
      await save.checkpoint();
    } else {
      options.refreshCommandAvailability?.();
    }
    return true;
  }

  async function openDocumentFile(file) {
    if (!file) {
      return;
    }
    if (looksLikeCdxFile(file)) {
      await loadCdxDocumentIntoEditor(new Uint8Array(await file.arrayBuffer()), file.name || null, null);
      return;
    }
    if (looksLikeCompressedChemSemaFile(file)) {
      if (file instanceof Blob) {
        const header = new Uint8Array(await file.slice(0, 2).arrayBuffer());
        if (!(header[0] === 0x1f && header[1] === 0x8b)) {
          const session = await openChemSemaViewportSession(file);
          const visible = options.visibleWorldRect?.();
          const initialBounds = Array.isArray(visible)
            ? visible
            : visible && [visible.minX, visible.minY, visible.maxX, visible.maxY].every(Number.isFinite)
              ? [visible.minX, visible.minY, visible.maxX, visible.maxY]
              : session.documentBounds;
          const initial = await session.loadRegion(initialBounds);
          await loadJsonDocumentIntoEditor(initial.document, file.name || null, null);
          options.state.ccjzViewportSession = session;
          return;
        }
      }
      const text = await decompressChemSemaText(file);
      await loadJsonDocumentIntoEditor(JSON.parse(text), file.name || null, null);
      return;
    }
    const text = await file.text();
    if (looksLikeSdfFile(file, text)) {
      await loadSdfDocumentIntoEditor(text, file.name || null, null);
      return;
    }
    await openDocumentText(text, file.name || null, null, looksLikeCdxmlFile(file, text) ? "cdxml" : saveFormatFromFileName(file.name));
  }

  async function hydrateVisibleCcjzRegion(bounds) {
    const session = options.state.ccjzViewportSession;
    const engine = options.state.editorEngine;
    if (!session || !engine?.hydrateDocumentJson || !engine?.documentJson) return false;
    const current = JSON.parse(await engine.documentJson());
    session.mergeEditedDocument(current);
    const loaded = await session.loadRegion(bounds);
    if (!loaded.newlyLoadedChunks) return false;
    await engine.hydrateDocumentJson(JSON.stringify(loaded.document));
    await options.syncDocumentFromEngine?.();
    options.renderDocument?.();
    return true;
  }

  async function openDocumentText(text, fileName = null, filePath = null, format = null) {
    const resolvedFormat = format || saveFormatFromFileName(fileName);
    if (resolvedFormat === "cdxml" || looksLikeCdxmlFile({ name: fileName || "" }, text)) {
      await loadCdxmlDocumentIntoEditor(text, fileName, filePath);
      return;
    }
    if (resolvedFormat === "mol" || resolvedFormat === "sdf" || looksLikeSdfFile({ name: fileName || "" }, text)) {
      await loadSdfDocumentIntoEditor(text, fileName, filePath);
      return;
    }
    await loadJsonDocumentIntoEditor(JSON.parse(text), fileName, filePath);
  }

  async function loadCdxDocumentIntoEditor(cdx, fileName = null, filePath = null) {
    await waitForRuntimeReady();
    await options.finishActiveTextEditor(false);
    await loadWithRecovery("cdx", next => next.loadDocumentCdx(cdx),
      { byteLength: cdx?.byteLength ?? cdx?.length ?? null }, fileName, filePath, "Imported CDX");
  }

  async function loadSdfDocumentIntoEditor(sdf, fileName = null, filePath = null) {
    if (typeof sdf !== "string") {
      throw new Error("SDF document text is unavailable.");
    }
    await waitForRuntimeReady();
    await options.finishActiveTextEditor(false);
    await loadWithRecovery("sdf", next => next.loadDocumentSdf(sdf),
      { textLength: sdf.length }, fileName, filePath, "Imported SDF");
  }

  async function openDocumentPath(path) {
    if (!options.desktopFileHost?.available || !path) {
      return;
    }
    if (/\.journal$/i.test(path)) {
      const text = await options.desktopFileHost.readRecoveryJournal(path.slice(0, -".journal".length));
      if (!text) throw new Error("The recovery file could not be read.");
      return options.openRecoveryFile(text);
    }
    const opened = await options.desktopFileHost.readPath(path);
    if (opened.format === "cdxml" || opened.format === "cdx") {
      await loadCdxmlDocumentIntoEditor(opened.text, opened.fileName || fileNameFromPath(path), opened.path || path);
      return;
    }
    if (opened.format === "mol" || opened.format === "sdf") {
      await loadSdfDocumentIntoEditor(opened.text, opened.fileName || fileNameFromPath(path), opened.path || path);
      return;
    }
    await loadJsonDocumentIntoEditor(JSON.parse(opened.text), opened.fileName || fileNameFromPath(path), opened.path || path);
  }

  async function loadCdxmlDocumentIntoEditor(cdxml, fileName = null, filePath = null) {
    if (typeof cdxml !== "string") {
      throw new Error("CDXML document text is unavailable.");
    }
    await waitForRuntimeReady();
    await options.finishActiveTextEditor(false);
    await loadWithRecovery("cdxml", next => next.loadDocumentCdxml(cdxml),
      { textLength: cdxml.length }, fileName, filePath, "Imported CDXML");
  }

  function isAbortError(error) {
    return error?.name === "AbortError";
  }

  async function chooseAndOpenDocument() {
    if (options.desktopFileHost?.available) {
      const path = await options.desktopFileHost.chooseOpenPath();
      if (path) {
        await openDocumentPath(path);
      }
      return;
    }
    if (window.showOpenFilePicker) {
      const [handle] = await window.showOpenFilePicker({
        multiple: false,
        types: chemsemaOpenAcceptTypes(),
        excludeAcceptAllOption: false,
      });
      if (!handle) {
        return;
      }
      await openDocumentFile(await handle.getFile());
      return;
    }
    options.openFileInput.click();
  }

  function fileNameFromPath(path) {
    return String(path || "").split(/[\\/]/).filter(Boolean).pop() || "Untitled";
  }

  function currentDocumentMetaPayload() {
    if (!options.state.currentDocument) {
      return null;
    }
    return {
      sample: options.state.currentPath || options.state.currentFileName || "blank",
      page: options.state.currentDocument.document.page,
      meta: options.state.currentDocument.document.meta,
      display: options.state.displayMetrics,
    };
  }

  function updateDocumentMeta() {
    const payload = currentDocumentMetaPayload();
    if (!options.docMeta || !payload) {
      return;
    }
    options.docMeta.textContent = JSON.stringify(payload, null, 2);
  }

  async function loadAndRender() {
    await options.finishActiveTextEditor(false);
    options.clearZoomHandoffs();
    options.viewerTitle.textContent = "Loading...";
    try {
      if (options.state.currentPath) {
        options.state.currentFileName = null;
        options.state.currentFilePath = null;
        const documentData = await loadDocument(options.state.currentPath);
        options.state.currentDocument = documentData;
        options.state.runtimeViewBox = options.pageViewBox(documentData.document.page);
        await options.syncCoreRenderListFromCurrentDocument();
      } else {
        options.state.coreRenderList = null;
        if (!options.state.editorEngine) {
          await options.resetEditorEngine();
        } else {
          await options.state.editorEngine.clearInteraction();
          await options.syncEngineToolState();
          options.syncDocumentFromEngine();
        }
      }
      options.renderSecondaryToolbar?.();
      const documentData = options.state.currentDocument;
      options.state.currentDocument = documentData;
      options.viewerTitle.textContent = documentData.document.title || options.state.currentPath;
      updateDocumentMeta();
      options.renderDocument();
      options.fitView();
      options.markCurrentDocumentSaved?.();
    } catch (error) {
      options.viewerTitle.textContent = "Load failed";
      options.viewerStats.textContent = "";
      options.docMeta.textContent = String(error);
      options.viewerSvg.innerHTML = "";
    }
  }

  return {
    chooseAndOpenDocument,
    isAbortError,
    loadAndRender,
    loadCdxDocumentIntoEditor,
    loadSdfDocumentIntoEditor,
    loadJsonDocumentIntoEditor,
    openDocumentText,
    openDocumentFile,
    hydrateVisibleCcjzRegion,
    openDocumentPath,
    saveCurrentDocument: guardedSave(saveCurrentDocument),
    saveCurrentDocumentForClose: guardedSave(saveCurrentDocumentForClose),
    saveCurrentDocumentAs: guardedSave(saveCurrentDocumentAs),
    saveCurrentDocumentCdxml: guardedSave(saveCurrentDocumentCdxml),
    saveCurrentDocumentEmf,
    saveCurrentDocumentPdf,
    currentDocumentPrintPages,
    saveCurrentDocumentSvg: guardedSave(saveCurrentDocumentSvg),
    updateDocumentMeta,
  };
}

function pagedSvgDocuments(sourceSvg, documentData, layout, resolved) {
  const parsed = new DOMParser().parseFromString(sourceSvg, "image/svg+xml");
  const sourceRoot = parsed.documentElement;
  const sourceBody = sourceRoot.innerHTML;
  const paperWidth = Number(layout.paper.width);
  const paperHeight = Number(layout.paper.height);
  const overlap = layout.drawingSpace === "poster" ? Number(layout.pageOverlap || 0) : 0;
  const stepX = paperWidth - overlap;
  const stepY = paperHeight - overlap;
  const pages = [];
  let pageNumber = 1;
  for (let row = 0; row < resolved.heightPages; row += 1) {
    for (let column = 0; column < resolved.widthPages; column += 1) {
      const x = resolved.origin[0] + column * stepX;
      const y = resolved.origin[1] + row * stepY;
      const headerFooter = pageHeaderFooterSvg(documentData, layout, {
        x,
        y,
        width: paperWidth,
        height: paperHeight,
        pageNumber,
      });
      const marks = layout.printTrimMarks
        ? pageTrimMarksSvg(x, y, paperWidth, paperHeight)
        : "";
      pages.push({
        widthPt: paperWidth,
        heightPt: paperHeight,
        svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${formatSvgNumber(paperWidth * 96 / 72)}" height="${formatSvgNumber(paperHeight * 96 / 72)}" viewBox="${formatSvgNumber(x)} ${formatSvgNumber(y)} ${formatSvgNumber(paperWidth)} ${formatSvgNumber(paperHeight)}"><rect x="${formatSvgNumber(x)}" y="${formatSvgNumber(y)}" width="${formatSvgNumber(paperWidth)}" height="${formatSvgNumber(paperHeight)}" fill="#ffffff"/>${sourceBody}${headerFooter}${marks}</svg>`,
      });
      pageNumber += 1;
    }
  }
  return pages;
}

function pageHeaderFooterSvg(documentData, layout, page) {
  return pageTextAnnotations(documentData, layout, page)
    .map((annotation) => (
      `<text x="${formatSvgNumber(annotation.x)}" y="${formatSvgNumber(annotation.y)}" ` +
      `text-anchor="${annotation.anchor}" font-family="Arial, sans-serif" font-size="9" ` +
      `fill="#333333" data-page-annotation="${annotation.role}" ` +
      `data-page-number="${annotation.pageNumber}">${escapeXml(annotation.text)}</text>`
    ))
    .join("");
}

function pageTrimMarksSvg(x, y, width, height) {
  return pageTrimMarkSegments(x, y, width, height)
    .map(([x1, y1, x2, y2]) => (
      `<line x1="${formatSvgNumber(x1)}" y1="${formatSvgNumber(y1)}" ` +
      `x2="${formatSvgNumber(x2)}" y2="${formatSvgNumber(y2)}" ` +
      `stroke="#333333" stroke-width="0.55" data-page-trim-mark="true"/>`
    ))
    .join("");
}

function formatSvgNumber(value) {
  return Number(value).toFixed(4).replace(/\.?0+$/, "");
}

function escapeXml(value) {
  return String(value).replace(/[&<>"']/g, (character) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&apos;",
  })[character]);
}

function base64ToUint8(value) {
  const binary = atob(value);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}

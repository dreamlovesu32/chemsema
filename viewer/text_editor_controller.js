import { TextDraftHistory } from "./engine/chemsema_engine.js";
import { readTextClipboard, writeTextClipboard } from "./text_editor_clipboard.js";
import { fillTextEditorContent as renderTextEditorContent } from "./text_editor_render.js";

export function createTextEditorController(deps) {
  function renderEditorContent(root, layout, selectionOffsets = null) {
    renderTextEditorContent(root, layout, selectionOffsets, {
      defaultLineHeight: deps.defaultLineHeight,
      scriptScale: deps.scriptScale,
      scriptShiftEm: deps.scriptShiftEm,
    });
  }

  function getEditor() {
    return deps.getActiveEditor();
  }

  function setEditor(editor) {
    deps.setActiveEditor(editor);
    return editor;
  }

  function currentEditorSelectionOffsets() {
    const editor = getEditor();
    if (!editor) {
      return null;
    }
    return editor.selection
      ? deps.normalizeSelection(editor.plainText, editor.selection)
      : null;
  }

  function setActiveEditorSelection(selectionOffsets, syncDom = true) {
    const editor = getEditor();
    if (!editor) {
      return null;
    }
    const normalized = deps.normalizeSelection(editor.plainText, selectionOffsets);
    editor.selection = normalized;
    if (syncDom) {
      deps.updateCustomEditorChrome();
    }
    return normalized;
  }

  function focusActiveTextEditor() {
    getEditor()?.input?.focus?.();
  }

  function setPendingEditorStyle(style, caretOffset) {
    const editor = getEditor();
    if (!editor) {
      return;
    }
    editor.pendingStyle = { ...style };
    editor.pendingStyleCaretOffset = caretOffset;
    editor.preferredCaretX = null;
    editor.root.dataset.defaultChemical = style.script === "chemical" ? "true" : "false";
    deps.applyEditorRootFontFamily(editor.root, style.fontFamily);
    editor.root.dataset.baseFontSize = String(Number(style.fontSize || deps.editorState.textFontSize));
    editor.root.style.color = style.fill || editor.root.style.color;
  }

  function styleAtEditorOffset(offset) {
    const editor = getEditor();
    if (!editor?.root) {
      return null;
    }
    return deps.styleAtOffset(
      offset,
      editor.sourceRuns || [],
      deps.editorRootBaseStyle(editor.root),
      deps.cssColorToHex,
    );
  }

  function currentInsertionStyle(selectionOffsets) {
    const editor = getEditor();
    const offset = selectionOffsets?.start || 0;
    if (editor?.pendingStyle && editor.pendingStyleCaretOffset === offset) {
      return { ...editor.pendingStyle };
    }
    return styleAtEditorOffset(offset);
  }

  function syncPendingEditorStyleWithSelection() {
    const editor = getEditor();
    if (!editor) {
      return;
    }
    const selectionOffsets = currentEditorSelectionOffsets();
    if (!selectionOffsets || !selectionOffsets.collapsed || selectionOffsets.start !== editor.pendingStyleCaretOffset) {
      editor.pendingStyle = null;
      editor.pendingStyleCaretOffset = null;
    }
  }

  function renderActiveTextEditorFromModel(selectionOffsets = null) {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    const requestedSelection = selectionOffsets || editor.selection || {
      anchor: deps.textLength(editor.plainText),
      focus: deps.textLength(editor.plainText),
    };
    editor.isNormalizingChemical = true;
    const nextLayout = deps.previewTextEditLayoutFromKernel({
      target: editor.session?.target,
      sourceRuns: editor.sourceRuns,
      text: editor.plainText,
      fontFamily: deps.editorRootFontFamily(editor.root),
      fontSize: Number(editor.root.dataset.baseFontSize || deps.editorState.textFontSize),
      fill: deps.cssColorToHex(editor.root.style.color || deps.editorState.textColor),
      align: editor.root.style.textAlign || deps.editorState.textAlign,
      lineHeight: Number(editor.root.dataset.baseLineHeight || deps.defaultTextEditorLineHeight(deps.editorState.textFontSize)),
      box: editor.session?.box ?? editor.session?.boxValue,
      anchorOffset: editor.session?.anchorOffset,
      preserveLines: editor.session?.preserveLines,
      defaultChemical: editor.root.dataset.defaultChemical === "true",
    }, requestedSelection);
    editor.sourceRuns = nextLayout?.sourceRuns || editor.sourceRuns;
    editor.plainText = nextLayout?.text ?? deps.runsPlainText(editor.sourceRuns);
    editor.layout = nextLayout;
    editor.layoutCache = nextLayout;
    const nextSelection = nextLayout?.selection || deps.normalizeSelection(editor.plainText, requestedSelection);
    renderEditorContent(editor.display || editor.root, nextLayout || {
      text: editor.plainText,
      lines: [],
      width: 8,
      height: Number(editor.root.dataset.baseLineHeight || deps.defaultTextEditorLineHeight(deps.editorState.textFontSize)),
      selection: nextSelection,
    }, nextSelection);
    setActiveEditorSelection(nextSelection, false);
    editor.isNormalizingChemical = false;
    deps.syncTextEditorSize();
  }

  function captureDraft(editor) {
    return {
      sourceRuns: editor.sourceRuns,
      selection: currentEditorSelectionOffsets(),
      hasUserEdited: editor.hasUserEdited,
      pendingStyle: editor.pendingStyle,
      pendingStyleCaretOffset: editor.pendingStyleCaretOffset,
      fontFamily: deps.editorRootFontFamily(editor.root),
      fontSize: editor.root.dataset.baseFontSize,
      chemical: editor.root.dataset.defaultChemical,
      color: editor.root.style.color,
    };
  }

  function restoreDraft(editor, snapshot) {
    const { fontFamily, fontSize, chemical, color, ...state } = snapshot;
    Object.assign(editor, state);
    editor.plainText = deps.runsPlainText(editor.sourceRuns);
    editor.preferredCaretX = null;
    deps.applyEditorRootFontFamily(editor.root, fontFamily);
    editor.root.dataset.baseFontSize = fontSize;
    editor.root.dataset.defaultChemical = chemical;
    editor.root.style.color = color;
    renderActiveTextEditorFromModel(editor.selection);
    syncFormatButtons();
  }

  function recordDraft(editor, before) {
    if (!before) return;
    if (JSON.stringify(before.sourceRuns) !== JSON.stringify(editor.sourceRuns)) {
      editor.draftHistory.record(JSON.stringify(before), JSON.stringify(captureDraft(editor)));
      deps.refreshTextHistoryButtons();
    }
  }

  function navigateDraft(editor, redo) {
    if (editor.composition?.active) return;
    const snapshot = redo ? editor.draftHistory.redo() : editor.draftHistory.undo();
    if (snapshot) restoreDraft(editor, JSON.parse(snapshot));
    deps.refreshTextHistoryButtons();
  }

  function replaceEditorSelectionWithRuns(insertedRuns, selectionOffsets = currentEditorSelectionOffsets(), options = {}) {
    const editor = getEditor();
    if (!editor?.root || !selectionOffsets) {
      return;
    }
    const previous = editor.composition?.active ? null : captureDraft(editor);
    const baseStyle = deps.editorRootBaseStyle(editor.root);
    const runs = deps.normalizeRuns(editor.sourceRuns || [], baseStyle);
    const { before, after } = deps.splitRunsForSelection(runs, selectionOffsets.start, selectionOffsets.end);
    const nextRuns = deps.normalizeRuns([...before, ...insertedRuns, ...after], baseStyle);
    const insertedLength = deps.textLength(deps.runsPlainText(insertedRuns));
    editor.sourceRuns = nextRuns;
    editor.plainText = deps.runsPlainText(nextRuns);
    editor.hasUserEdited = true;
    const caret = selectionOffsets.start + insertedLength;
    const nextSelection = options.keepInsertedSelected
      ? { anchor: selectionOffsets.start, focus: caret }
      : { anchor: caret, focus: caret };
    renderActiveTextEditorFromModel(nextSelection);
    if (insertedRuns.length && options.updatePendingStyle !== false && !options.keepInsertedSelected) {
      setPendingEditorStyle(insertedRuns[insertedRuns.length - 1], caret);
    }
    recordDraft(editor, previous);
  }

  function replaceEditorSelectionWithText(text, style = null, selectionOffsets = currentEditorSelectionOffsets(), options = {}) {
    if (!selectionOffsets || text == null) {
      return;
    }
    const insertionStyle = style || currentInsertionStyle(selectionOffsets);
    replaceEditorSelectionWithRuns([{
      ...insertionStyle,
      text,
    }], selectionOffsets, options);
  }

  function applyCompositionText(text, selectionOffsets = currentEditorSelectionOffsets()) {
    const editor = getEditor();
    if (!editor?.root || !selectionOffsets) {
      return;
    }
    const composition = editor.composition || {};
    const targetSelection = composition.selection || selectionOffsets;
    const style = composition.style || currentInsertionStyle(selectionOffsets);
    replaceEditorSelectionWithText(text, style, targetSelection, {
      keepInsertedSelected: true,
      updatePendingStyle: false,
    });
    editor.composition = {
      ...composition,
      active: true,
      style,
      selection: deps.normalizeSelection(editor.plainText, {
        anchor: targetSelection.start,
        focus: targetSelection.start + deps.textLength(text),
      }),
    };
  }

  function deleteEditorRange(selectionOffsets, direction = "backward") {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    let target = selectionOffsets;
    if (!target) {
      return;
    }
    if (target.collapsed) {
      const plainText = editor.plainText || deps.runsPlainText(editor.sourceRuns || []);
      if (direction === "backward") {
        if (target.start <= 0) {
          return;
        }
        target = {
          anchor: target.start - 1,
          focus: target.start,
          start: target.start - 1,
          end: target.start,
          collapsed: false,
        };
      } else {
        if (target.start >= deps.textLength(plainText)) {
          return;
        }
        target = {
          anchor: target.start,
          focus: target.start + 1,
          start: target.start,
          end: target.start + 1,
          collapsed: false,
        };
      }
    }
    replaceEditorSelectionWithRuns([], target);
  }

  function mutateEditorSelectionRuns(mutateRun, mutateCollapsedStyle = null) {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    const selectionOffsets = currentEditorSelectionOffsets();
    if (!selectionOffsets) {
      return;
    }
    if (selectionOffsets.collapsed) {
      const currentStyle = currentInsertionStyle(selectionOffsets);
      const nextStyle = mutateCollapsedStyle
        ? mutateCollapsedStyle({ ...currentStyle })
        : mutateRun({ ...currentStyle });
      setPendingEditorStyle(nextStyle, selectionOffsets.start);
      return;
    }
    const previous = editor.composition?.active ? null : captureDraft(editor);
    const baseStyle = deps.editorRootBaseStyle(editor.root);
    const runs = deps.normalizeRuns(editor.sourceRuns || [], baseStyle);
    const { before, selected, after } = deps.splitRunsForSelection(runs, selectionOffsets.start, selectionOffsets.end);
    const nextSelected = selected.map((run) => mutateRun({ ...run }));
    editor.sourceRuns = deps.normalizeRuns([...before, ...nextSelected, ...after], baseStyle);
    editor.hasUserEdited = true;
    renderActiveTextEditorFromModel(selectionOffsets);
    recordDraft(editor, previous);
  }

  function handleTextEditorBeforeInput(event, root) {
    const editor = getEditor();
    if (!editor || editor.root !== root) {
      return;
    }
    const selectionOffsets = currentEditorSelectionOffsets();
    if (!selectionOffsets) {
      return;
    }
    const inputType = event.inputType || "";
    if (inputType === "historyUndo" || inputType === "historyRedo") {
      event.preventDefault();
      navigateDraft(editor, inputType === "historyRedo");
      return;
    }
    if (inputType === "insertCompositionText") {
      event.preventDefault();
      applyCompositionText(event.data || "", selectionOffsets);
      return;
    }
    if (event.isComposing) {
      return;
    }
    if (inputType === "insertText") {
      event.preventDefault();
      replaceEditorSelectionWithText(event.data || "", currentInsertionStyle(selectionOffsets), selectionOffsets);
      return;
    }
    if (inputType === "insertParagraph" || inputType === "insertLineBreak") {
      event.preventDefault();
      replaceEditorSelectionWithText("\n", currentInsertionStyle(selectionOffsets), selectionOffsets);
      return;
    }
    if (inputType === "deleteContentBackward") {
      event.preventDefault();
      deleteEditorRange(selectionOffsets, "backward");
      return;
    }
    if (inputType === "deleteContentForward") {
      event.preventDefault();
      deleteEditorRange(selectionOffsets, "forward");
    }
  }

  function selectedTextStyles() {
    const editor = getEditor();
    const offsets = currentEditorSelectionOffsets();
    if (!editor?.root || !offsets) return [];
    if (offsets.collapsed) return [currentInsertionStyle(offsets)].filter(Boolean);
    const runs = deps.normalizeRuns(editor.sourceRuns || [], deps.editorRootBaseStyle(editor.root));
    return deps.splitRunsForSelection(runs, offsets.start, offsets.end).selected;
  }

  function selectedFormatState(styles) {
    const script = styles[0].script || "normal";
    return {
      textBold: styles.every((run) => Number(run.fontWeight) >= 600),
      textItalic: styles.every((run) => run.fontStyle === "italic"),
      textUnderline: styles.every((run) => run.underline),
      textScript: styles.every((run) => (run.script || "normal") === script) ? script : "normal",
    };
  }

  function syncFormatButtons() {
    const styles = selectedTextStyles();
    if (!styles.length) return;
    const values = selectedFormatState(styles);
    if (Object.keys(values).some((k) => deps.editorState[k] !== values[k])) {
      Object.assign(deps.editorState, values);
      deps.renderSecondaryToolbar?.();
    }
  }

  function handleFormatShortcut(event, key, editor) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || editor.composition?.active) return false;
    const equal = key === "=" || (key === "+" && event.code === "Equal");
    const command = equal ? (event.shiftKey ? "superscript" : "subscript")
      : !event.shiftKey && ({ b: "bold", i: "italic", u: "underline" })[key];
    if (!command) return false;
    const styles = selectedTextStyles();
    if (!styles.length) return false;
    event.preventDefault();
    event.stopPropagation();
    if (equal) {
      applyTextScript(command, styles);
    } else {
      const selected = selectedFormatState(styles);
      const field = { bold: "textBold", italic: "textItalic", underline: "textUnderline" }[command];
      applyTextFormatCommand(command, { ...selected, [field]: !selected[field] });
    }
    syncFormatButtons();
    return true;
  }

  function applyTextFormatCommand(command, state = deps.editorState) {
    const desiredWeight = state.textBold ? 700 : 400;
    const desiredStyle = state.textItalic ? "italic" : "normal";
    const desiredUnderline = Boolean(state.textUnderline);
    const desiredOutline = Boolean(state.textOutline);
    const desiredShadow = Boolean(state.textShadow);
    if (command === "bold") {
      mutateEditorSelectionRuns((run) => ({ ...run, fontWeight: desiredWeight }), (style) => ({ ...style, fontWeight: desiredWeight }));
    } else if (command === "italic") {
      mutateEditorSelectionRuns((run) => ({ ...run, fontStyle: desiredStyle }), (style) => ({ ...style, fontStyle: desiredStyle }));
    } else if (command === "underline") {
      mutateEditorSelectionRuns((run) => ({ ...run, underline: desiredUnderline }), (style) => ({ ...style, underline: desiredUnderline }));
    } else if (command === "outline") {
      mutateEditorSelectionRuns((run) => ({ ...run, outline: desiredOutline }), (style) => ({ ...style, outline: desiredOutline }));
    } else if (command === "shadow") {
      mutateEditorSelectionRuns((run) => ({ ...run, shadow: desiredShadow }), (style) => ({ ...style, shadow: desiredShadow }));
    }
  }

  function applyTextScript(script, styles = selectedTextStyles()) {
    if (getEditor()?.composition?.active) return;
    const current = styles.length ? selectedFormatState(styles).textScript : deps.editorState.textScript;
    const requested = script === "subscript" || script === "superscript" ? script : "normal";
    const nextScript = current === requested ? "normal" : requested;
    deps.editorState.textScript = nextScript;
    if (styles.length) {
      mutateEditorSelectionRuns((run) => ({ ...run, script: nextScript }));
    }
    deps.renderSecondaryToolbar?.();
  }

  function applyTextInlineStyle(styles) {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    mutateEditorSelectionRuns((run) => ({
      ...run,
      fontFamily: styles.fontFamily || run.fontFamily,
      fontSize: styles.fontSize ? Number.parseFloat(styles.fontSize) : run.fontSize,
      fill: styles.color ? deps.cssColorToHex(styles.color) : run.fill,
    }), (style) => ({
      ...style,
      fontFamily: styles.fontFamily || style.fontFamily,
      fontSize: styles.fontSize ? Number.parseFloat(styles.fontSize) : style.fontSize,
      fill: styles.color ? deps.cssColorToHex(styles.color) : style.fill,
    }));
  }

  function applyChemicalFormat() {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    mutateEditorSelectionRuns((run) => ({ ...run, script: "chemical" }), (style) => ({ ...style, script: "chemical" }));
  }

  function insertTextAtSelection(text) {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    const selectionOffsets = currentEditorSelectionOffsets();
    if (!selectionOffsets) {
      return;
    }
    replaceEditorSelectionWithText(text, currentInsertionStyle(selectionOffsets), selectionOffsets);
  }

  function moveEditorSelectionHorizontally(direction, extend) {
    const editor = getEditor();
    const selection = currentEditorSelectionOffsets();
    if (!selection || !editor) {
      return;
    }
    if (!extend && !selection.collapsed) {
      const collapseTo = direction < 0 ? selection.start : selection.end;
      editor.preferredCaretX = null;
      setActiveEditorSelection({ anchor: collapseTo, focus: collapseTo }, false);
      renderActiveTextEditorFromModel();
      return;
    }
    const delta = direction < 0 ? -1 : 1;
    const targetFocus = Math.max(0, Math.min(deps.textLength(editor.plainText), selection.focus + delta));
    const next = extend
      ? { anchor: selection.anchor, focus: targetFocus }
      : { anchor: targetFocus, focus: targetFocus };
    editor.preferredCaretX = null;
    setActiveEditorSelection(next, false);
    renderActiveTextEditorFromModel();
  }

  function moveEditorSelectionToBoundary(boundary, extend) {
    const editor = getEditor();
    const selection = currentEditorSelectionOffsets();
    if (!selection || !editor) {
      return;
    }
    const lineIndex = deps.editorLineIndexForOffset(selection.focus);
    const layout = deps.buildEditorCaretLayout();
    const line = layout?.lines?.[Math.max(0, lineIndex)];
    const target = boundary === "start"
      ? (line?.caretOffsets?.[0]?.offset ?? 0)
      : (line?.caretOffsets?.[line.caretOffsets.length - 1]?.offset ?? deps.textLength(editor.plainText));
    const next = extend
      ? { anchor: selection.anchor, focus: target }
      : { anchor: target, focus: target };
    editor.preferredCaretX = null;
    setActiveEditorSelection(next, false);
    renderActiveTextEditorFromModel();
  }

  function moveEditorSelectionVertically(direction, extend) {
    const editor = getEditor();
    const selection = currentEditorSelectionOffsets();
    const layout = deps.buildEditorCaretLayout();
    if (!selection || !layout || !editor) {
      return;
    }
    const currentLineIndex = deps.editorLineIndexForOffset(selection.focus);
    const nextLineIndex = Math.max(0, Math.min(layout.lines.length - 1, currentLineIndex + direction));
    if (nextLineIndex === currentLineIndex) {
      return;
    }
    const currentRect = deps.measureEditorCaretRect(selection.focus);
    const preferredX = editor.preferredCaretX ?? currentRect?.x ?? 0;
    editor.preferredCaretX = preferredX;
    const nextFocus = deps.nearestOffsetOnLine(layout.lines[nextLineIndex], preferredX);
    const next = extend
      ? { anchor: selection.anchor, focus: nextFocus }
      : { anchor: nextFocus, focus: nextFocus };
    setActiveEditorSelection(next, false);
    renderActiveTextEditorFromModel();
  }

  function handleTextEditorKeyDown(event) {
    const editor = getEditor();
    if (!editor?.root) {
      return;
    }
    if (event.isComposing) {
      return;
    }
    const key = event.key.toLowerCase();
    if (handleFormatShortcut(event, key, editor)) return;
    if ((event.metaKey || event.ctrlKey) && !event.altKey && (key === "z" || key === "y")) {
      event.preventDefault();
      navigateDraft(editor, key === "y" || event.shiftKey);
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "a") {
      event.preventDefault();
      setActiveEditorSelection({ anchor: 0, focus: deps.textLength(editor.plainText) }, false);
      renderActiveTextEditorFromModel();
      return;
    }
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      moveEditorSelectionHorizontally(-1, event.shiftKey);
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      moveEditorSelectionHorizontally(1, event.shiftKey);
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      moveEditorSelectionVertically(-1, event.shiftKey);
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveEditorSelectionVertically(1, event.shiftKey);
      return;
    }
    if (event.key === "Home") {
      event.preventDefault();
      moveEditorSelectionToBoundary("start", event.shiftKey);
      return;
    }
    if (event.key === "End") {
      event.preventDefault();
      moveEditorSelectionToBoundary("end", event.shiftKey);
      return;
    }
    if (event.key === "Backspace") {
      event.preventDefault();
      deleteEditorRange(currentEditorSelectionOffsets(), "backward");
      return;
    }
    if (event.key === "Delete") {
      event.preventDefault();
      deleteEditorRange(currentEditorSelectionOffsets(), "forward");
    }
  }

  async function handleTextEditorPointerDown(event) {
    const editor = getEditor();
    if (!editor?.root || event.button !== 0 || event.currentTarget !== editor.root) {
      return;
    }
    if (await deps.openHoveredTextEditTargetFromPointerEvent?.(event)) {
      return;
    }
    event.preventDefault();
    const offset = deps.editorOffsetFromPointerEvent(event);
    const anchor = event.shiftKey && editor.selection ? editor.selection.anchor : offset;
    editor.dragSelecting = true;
    editor.preferredCaretX = null;
    editor.root.setPointerCapture?.(event.pointerId);
    setActiveEditorSelection({ anchor, focus: offset }, false);
    renderActiveTextEditorFromModel();
    focusActiveTextEditor();
  }

  function handleTextEditorPointerMove(event) {
    const editor = getEditor();
    if (!editor?.dragSelecting) {
      deps.updateTextToolHoverFromPointerEvent?.(event);
      return;
    }
    event.preventDefault();
    const offset = deps.editorOffsetFromPointerEvent(event);
    const anchor = editor.selection?.anchor ?? offset;
    setActiveEditorSelection({ anchor, focus: offset }, false);
    renderActiveTextEditorFromModel();
  }

  function handleTextEditorPointerUp(event) {
    const editor = getEditor();
    if (!editor?.dragSelecting) {
      return;
    }
    event.preventDefault();
    editor.dragSelecting = false;
    editor.root.releasePointerCapture?.(event.pointerId);
    syncPendingEditorStyleWithSelection();
  }

  function openTextEditorSession(session) {
    if (!deps.textEditorLayer) {
      return;
    }
    const shouldSelectAll = Boolean(
      deps.textLength(session.text || "")
        || (Array.isArray(session.sourceRuns) && session.sourceRuns.some((run) => deps.textLength(run?.text || ""))),
    );
    const root = document.createElement("div");
    root.className = "text-editor";
    root.dataset.defaultChemical = session.defaultChemical ? "true" : "false";
    root.dataset.baseFontSize = String(Number(session.fontSize || deps.editorState.textFontSize));
    root.dataset.baseLineHeight = String(Number(session.lineHeight || deps.defaultTextEditorLineHeight(session.fontSize || deps.editorState.textFontSize)));
    deps.applyEditorRootFontFamily(root, session.fontFamily || deps.editorState.textFontFamily);
    const fontSize = Number(session.fontSize || deps.editorState.textFontSize);
    const lineHeight = Number(session.lineHeight || deps.defaultTextEditorLineHeight(fontSize));
    root.style.color = session.fill || deps.editorState.textColor;
    root.style.textAlign = session.align || "left";
    root.style.minWidth = "8px";
    root.style.minHeight = `${lineHeight}px`;
    const display = document.createElement("div");
    display.className = "text-editor-display";
    const selectionLayer = document.createElement("div");
    selectionLayer.className = "text-editor-selection-layer";
    const caret = document.createElement("div");
    caret.className = "text-editor-caret";
    const input = document.createElement("textarea");
    input.className = "text-editor-input";
    input.spellcheck = false;
    input.setAttribute("aria-label", "text editor input");
    root.appendChild(display);
    root.appendChild(selectionLayer);
    root.appendChild(caret);
    root.appendChild(input);
    renderEditorContent(display, session);
    deps.textEditorLayer.replaceChildren(root);
    const sourceRuns = deps.editorSourceRunsFromSession(session, root);
    const editor = setEditor({
      root,
      display,
      selectionLayer,
      caret,
      input,
      session,
      sourceRuns,
      plainText: deps.runsPlainText(sourceRuns),
      selection: null,
      pendingStyle: null,
      pendingStyleCaretOffset: null,
      hasUserEdited: false,
      isNormalizingChemical: false,
      dragSelecting: false,
      preferredCaretX: null,
      renderOffset: { x: 0, y: 0 },
      layout: null,
      layoutCache: null,
      composition: null,
      draftHistory: new TextDraftHistory(),
    });
    deps.syncTextToolbarStateFromSession(session);
    if (shouldSelectAll) {
      setActiveEditorSelection({ anchor: 0, focus: deps.textLength(editor.plainText) }, false);
    } else {
      const offset = deps.textLength(editor.plainText);
      setActiveEditorSelection({ anchor: offset, focus: offset }, false);
    }
    renderActiveTextEditorFromModel();
    input.focus();
    input.addEventListener("beforeinput", (event) => {
      handleTextEditorBeforeInput(event, root);
    });
    input.addEventListener("input", () => {
      const current = getEditor();
      if (current?.root === root) {
        current.hasUserEdited = true;
      }
      if (!getEditor()?.composition?.active) {
        input.value = "";
      }
    });
    input.addEventListener("compositionstart", () => {
      const current = getEditor();
      if (current?.root !== root) {
        return;
      }
      const selectionOffsets = currentEditorSelectionOffsets();
      current.composition = {
        // Replacing the selection during preedit is provisional. Cancelling
        // restores the complete styled range, including selection direction.
        original: captureDraft(current),
        active: true,
        style: selectionOffsets ? currentInsertionStyle(selectionOffsets) : deps.editorRootBaseStyle(root),
        selection: selectionOffsets,
      };
    });
    input.addEventListener("compositionend", (event) => {
      const current = getEditor();
      if (current?.root !== root) {
        return;
      }
      const composition = current.composition;
      current.composition = null;
      input.value = "";
      if (event.data === "" && composition?.original) {
        restoreDraft(current, composition.original);
        return;
      }
      const focus = composition?.selection?.end ?? currentEditorSelectionOffsets()?.end;
      if (Number.isFinite(focus)) {
        setActiveEditorSelection({ anchor: focus, focus }, false);
        renderActiveTextEditorFromModel();
        if (composition?.style) {
          setPendingEditorStyle(composition.style, focus);
        }
      }
      recordDraft(current, composition?.original);
    });
    input.addEventListener("keydown", (event) => {
      handleTextEditorKeyDown(event);
    });
    root.addEventListener("pointerdown", deps.uiActions.listener("text-editor.pointer-down", async (event) => {
      await handleTextEditorPointerDown(event);
    }));
    root.addEventListener("pointermove", (event) => {
      handleTextEditorPointerMove(event);
    });
    root.addEventListener("pointerup", (event) => {
      handleTextEditorPointerUp(event);
    });
    root.addEventListener("keyup", () => {
      syncPendingEditorStyleWithSelection();
      if (!getEditor()?.composition?.active) syncFormatButtons();
      deps.syncTextEditorSize();
    });
    root.addEventListener("mouseup", () => {
      syncPendingEditorStyleWithSelection();
      if (!getEditor()?.composition?.active) syncFormatButtons();
    });
    for (const type of ["copy", "cut"]) {
      root.addEventListener(type, (event) => {
        const editor = getEditor();
        if (editor?.root !== root || editor.composition?.active) return;
        const selection = currentEditorSelectionOffsets();
        if (!selection || selection.collapsed) return;
        event.preventDefault();
        const { selected } = deps.splitRunsForSelection(editor.sourceRuns, selection.start, selection.end);
        if (writeTextClipboard(event.clipboardData, selected, root.ownerDocument) && type === "cut") {
          replaceEditorSelectionWithRuns([], selection);
        }
      });
    }
    root.addEventListener("paste", (event) => {
      event.preventDefault();
      const editor = getEditor();
      if (editor?.root !== root || editor.composition?.active) return;
      const selection = currentEditorSelectionOffsets();
      if (!selection) return;
      const runs = readTextClipboard(event.clipboardData, currentInsertionStyle(selection), root.ownerDocument);
      if (runs.length) replaceEditorSelectionWithRuns(runs, selection);
    });
  }

  async function runTextCommand(command) {
    const editor = getEditor();
    if (!editor || editor.composition?.active) return true;
    const doc = editor.root.ownerDocument;
    const target = doc.activeElement;
    if (!editor.root.contains(target) && (target?.isContentEditable || target?.matches("input,textarea,select"))) {
      return true;
    }
    const selection = currentEditorSelectionOffsets();
    if (!selection) return true;
    focusActiveTextEditor();
    if (command === "undo" || command === "redo") {
      navigateDraft(editor, command === "redo");
      return true;
    }
    if (command === "delete") {
      deleteEditorRange(selection, "forward");
      return true;
    }
    // Clipboard permission prompts can outlive a selection or even the document.
    const original = JSON.stringify(captureDraft(editor));
    const unchanged = () => getEditor() === editor && !editor.composition?.active &&
      JSON.stringify(captureDraft(editor)) === original;
    const clipboard = doc.defaultView.navigator.clipboard;
    const data = new DataTransfer();
    try {
      if (command === "paste") {
        if (clipboard?.read) {
          const item = (await clipboard.read()).find(entry =>
            entry.types.some(type => type === "text/plain" || type === "text/html"));
          if (!item) return true;
          for (const type of ["text/plain", "text/html"]) {
            if (item.types.includes(type)) data.setData(type, await (await item.getType(type)).text());
          }
        } else {
          data.setData("text/plain", await clipboard.readText());
        }
        if (!unchanged()) return true;
        const runs = readTextClipboard(data, currentInsertionStyle(selection), doc);
        if (runs.length) replaceEditorSelectionWithRuns(runs, selection);
      } else if (!selection.collapsed) {
        const { selected } = deps.splitRunsForSelection(editor.sourceRuns, selection.start, selection.end);
        if (!writeTextClipboard(data, selected, doc)) return true;
        if (clipboard?.write && typeof ClipboardItem !== "undefined") {
          const item = new ClipboardItem(Object.fromEntries(data.types.map(type =>
            [type, new Blob([data.getData(type)], { type })])));
          await clipboard.write([item]);
        } else {
          await clipboard.writeText(data.getData("text/plain"));
        }
        if (command === "cut" && unchanged()) replaceEditorSelectionWithRuns([], selection);
      }
    } catch {
      deps.notifyClipboardError();
    }
    return true;
  }

  return {
    runTextCommand,
    focusActiveTextEditor,
    openTextEditorSession,
    currentEditorSelectionOffsets,
    setActiveEditorSelection,
    renderActiveTextEditorFromModel,
    syncPendingEditorStyleWithSelection,
    handleTextEditorBeforeInput,
    handleTextEditorKeyDown,
    handleTextEditorPointerDown,
    handleTextEditorPointerMove,
    handleTextEditorPointerUp,
    applyTextFormatCommand,
    applyTextScript,
    applyTextInlineStyle,
    applyChemicalFormat,
    insertTextAtSelection,
    setPendingEditorStyle,
    currentInsertionStyle,
  };
}

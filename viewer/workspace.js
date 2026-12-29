import { bindLanguage, translate } from "./interface_language.js";
import { icon, menuIcon } from "./interface_icons.js";

const qs = selector => document.querySelector(selector);
const menus = ["File", "Edit", "View", "Insert", "Object", "Structure", "Text", "Analysis", "Window", "Help"];
const art = { new: "new", open: "open", save: "save", "save-as": "saveas", "insert-image": "image",
  undo: "undo", redo: "redo", cut: "cut", copy: "copy", paste: "paste", "zoom-in": "add", "zoom-out": "minus", fit: "fit" };
const names = { bond: "Bonds", templates: "Rings", select: "Selection", arrow: "Arrows", text: "Text", bracket: "Brackets",
  symbol: "Symbols", shape: "Shapes", table: "Table", "tlc-plate": "Chromatography", orbital: "Orbitals", chain: "Chain",
  biodraw: "Bio drawing", delete: "Eraser", element: "Elements" };
const setText = (node, text) => {
  if (node && node.textContent !== text) node.textContent = text;
};

export function currentStyle(state) {
  return state.editorEngine?.documentStylePreset?.() || state.currentDocument?.style?.preset || "default";
}

export function updateWorkspace(state, editor, count) {
  const preset = currentStyle(state);
  setText(qs("#style-name"), preset === "acs-document-1996" ? "ACS 1996" : translate(preset === "custom" ? "Custom" : "Default"));
  for (const item of document.querySelectorAll("[data-document-style-preset]")) {
    item.classList.toggle("chosen", item.dataset.documentStylePreset === preset);
  }
  qs("[data-reapply-style]").disabled = preset === "custom";
  qs("#secondary-toolbar").classList.toggle("empty-selection", !count);
  const active = qs(".tool-rail .tool-button.is-active:not([hidden])");
  const group = translate(names[editor.activeTool] || "");
  setText(qs("[data-tool-rail-toggle] span"), translate(editor.toolRailMode === "main" ? "Biology" : "Drawing"));
  const variant = active?.getAttribute("aria-label");
  const label = editor.elementPlacementActive ? translate("Elements")
    : editor.toolRailMode === "templates" ? translate("Template library")
      : variant && translate(variant) !== group ? group + "  ·  " + translate(variant) : group;
  setText(qs("#active-tool-name"), label);
  setText(qs("#workspace-zoom"), qs("#zoom-input").selectedOptions[0]?.textContent || "");
  const paper = qs("#paper-layout-mode-button").getAttribute("aria-pressed") === "true";
  setText(qs("#workspace-mode"), translate(paper ? "Paper layout" : "Infinite canvas"));
  qs("#workspace-mode-icon")?.classList.toggle("paper-mode", paper);
}

function installIcons() {
  for (const b of document.querySelectorAll(".toolbar-row-primary [data-command]")) {
    if (art[b.dataset.command]) b.innerHTML = icon(art[b.dataset.command]);
  }
  qs("#workspace-print").innerHTML = icon("print");
  qs("#recent-files-button").insertAdjacentHTML("afterbegin", icon("clock"));
  qs(".titlebar-brand img").outerHTML = icon("logo");
  qs('[data-tool="delete"]').innerHTML = icon("eraser");
  qs('[data-tool="table"]').innerHTML = icon("grid");
  qs('[data-tool="bracket"]').innerHTML = icon("bracket");
  qs("[data-tool-rail-toggle]").innerHTML = icon("dna") + "<span></span>";
  qs("#workspace-mode").insertAdjacentHTML("beforebegin", icon("infinite"));
  qs("#workspace-mode").previousElementSibling.id = "workspace-mode-icon";
  qs("#export-menu-button").innerHTML = icon("export") + "<span>Export</span>" + icon("down");
}

function showGuide() {
  const dialog = document.createElement("dialog");
  dialog.className = "workspace-help";
  dialog.innerHTML = `<h2>Keyboard shortcuts</h2>
    <dl>${[["Selection", "Space"], ["Single bond", "1"], ["Double bond", "2"], ["Triple bond", "3"],
      ["Dashed bond", "D"], ["Bold bond", "B"], ["Solid wedge", "Y"], ["Hash wedge", "H"],
      ["Text", "T"], ["Arrows", "E"], ["Undo", "Ctrl+Z"], ["Redo", "Ctrl+Y"],
      ["Paste SMILES", "Ctrl+Alt+P"], ["Print preview", "Ctrl+P"]].map(([label, key]) =>
        `<dt>${label}</dt><dd><kbd>${key}</kbd></dd>`).join("")}</dl>
    <form method="dialog"><button>Close</button></form>`;
  document.body.appendChild(dialog);
  dialog.addEventListener("close", () => dialog.remove(), { once: true });
  dialog.showModal();
}

function bindOptionsScroll() {
  const row = qs("#secondary-toolbar");
  const [back, next] = document.querySelectorAll(".options-scroll");
  const sync = () => {
    const limit = row.scrollWidth - row.clientWidth;
    const overflow = limit > (back.hidden ? 1 : back.offsetWidth * 2 + 1);
    back.hidden = next.hidden = !overflow;
    back.disabled = row.scrollLeft < 1;
    next.disabled = row.scrollLeft >= limit - 1;
  };
  new ResizeObserver(sync).observe(row.parentElement);
  new MutationObserver(sync).observe(row, { childList: true, attributeFilter: ["class", "data-context-tool"] });
  row.addEventListener("scroll", sync);
  for (const button of [back, next]) {
    button.addEventListener("mousedown", event => event.preventDefault());
    button.addEventListener("click", () => row.scrollBy({ left: Math.max(100, row.clientWidth - 45) * (button === next ? 1 : -1) }));
  }
}

export function bindWorkspace(options, run, secondary) {
  const { state, editorState, contextMenuHost } = options;
  const refresh = () => updateWorkspace(state, editorState, options.currentSelectionItemCount());
  installIcons();
  qs("#workspace-print").addEventListener("click", () =>
    options.uiActions.start("menu.print-preview", () => options.openDocumentPrintPreview()));
  bindOptionsScroll();
  const bar = qs("#workspace-menu");
  const exportButton = qs("#export-menu-button");
  const roots = menus.map(name => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = name;
    b.setAttribute("aria-haspopup", "menu");
    b.setAttribute("aria-expanded", "false");
    bar.appendChild(b);
    return b;
  });
  const pick = (label, action, shortcut = "", disabled = false, glyph = "") => ({ label, action, shortcut, disabled, glyph });
  const branch = (label, submenu) => ({ label, submenu });
  const trigger = selector => () => qs(selector)?.click();
  const command = (label, id, shortcut, disabled = false) =>
    pick(label, () => run(id), shortcut, disabled || qs(`.toolbar-row-primary [data-command="${id}"]`)?.disabled, art[id]);
  const palette = mode => () => document.dispatchEvent(new CustomEvent("chemsema:quick-palette-open-mode", { detail: { mode } }));
  const tool = (label, id, key) => pick(label, async () => {
    if (editorState.toolRailMode !== "main") await options.switchToolRailMode();
    qs(`button[data-tool="${id}"]`)?.click();
  }, key);
  const exports = () => [command("CDXML…", "save-cdxml"), command("SVG…", "save-svg"),
    command("PDF…", "save-pdf"), command("EMF…", "save-emf")];
  const engineItems = kind => contextMenuHost.buildCanvasContextMenuItems({ kind }, { includeClipboard: false });
  const fromEngine = item => {
    if (item.type === "separator") return null;
    if (item.submenu?.length) return { ...item, submenu: item.submenu.map(fromEngine) };
    if (!item.command || item.command === "noop") return null;
    return { ...item, action: () => contextMenuHost.runCanvasContextMenuCommand(item.command, item.value || "") };
  };
  const structure = /^(atom-|bond-|implicit-|ring-fill|molecular-highlight|chemical-interpret|expand-|toggle-|set-atom|set-bond|external-)/;
  const analysis = /^(nmr-|chemical-|analyze-|stoichiometry-)/;
  const text = /^(text-|font-|edit-text)/;
  const edit = /^(cut|copy|duplicate-selection|paste|paste-smiles|delete|invert-selection|select-all|select-by-type)$/;
  async function contents(name) {
    const count = options.currentSelectionItemCount();
    const typing = !!options.getActiveTextEditor();
    const noSelection = !count && !typing;
    const checkMenu = ["Object", "Structure", "Text", "Analysis"].includes(name);
    const eligible = checkMenu || name === "Edit" ? await engineItems(name === "Edit" || !count ? "canvas" : "selection") : [];
    const matches = (item, rule) => rule.test(item.command || "") || item.submenu?.some(child => matches(child, rule));
    const filtered = rule => eligible.filter(item => matches(item, rule)).map(fromEngine);
    const activeTab = qs(".document-tab.is-active");
    switch (name) {
      case "Export": return exports();
      case "File": return [
        command("New", "new", "Ctrl+N"), command("Open…", "open", "Ctrl+O"),
        !qs("#recent-files-button").hidden && pick("Recent files", trigger("#recent-files-button")),
        qs(".recover-drafts")?.offsetWidth && pick("Recover drafts", trigger(".recover-drafts")), null,
        command("Save", "save", "Ctrl+S"), command("Save as…", "save-as", "Ctrl+Shift+S"), branch("Export", exports()), null,
        pick("Document style", trigger("#document-style-button")), pick("Document layout…", options.openLayout),
        pick("Print preview", options.openDocumentPrintPreview, "Ctrl+P", false, "print"), null,
        pick("Close tab", () => activeTab?.querySelector(".document-tab-close")?.click(), "", !activeTab),
      ];
      case "Edit": return [
        command("Undo", "undo", "Ctrl+Z"), command("Redo", "redo", "Ctrl+Y"), null,
        command("Cut", "cut", "Ctrl+X", noSelection), command("Copy", "copy", "Ctrl+C", noSelection),
        command("Paste", "paste", "Ctrl+V"), branch("Paste special", [
          pick("SMILES", () => options.pasteSpecial("paste-smiles"), "Ctrl+Alt+P"),
          pick("MOL / SDF / CDXML", () => options.pasteSpecial("paste-structure-text"), "Ctrl+Alt+Shift+P"),
        ]), command("Duplicate", "duplicate-selection", "Ctrl+D", !count), command("Delete", "delete", "Del", noSelection), null,
        ...filtered(/^(select-by-type|select-all|invert-selection)$/),
        tool("Eraser", "delete"),
      ];
      case "View": return [
        command("Zoom in", "zoom-in"), command("Zoom out", "zoom-out"), command("Fit to view", "fit"),
        branch("Zoom", [50, 75, 100, 125, 150, 200, 400].map(n => pick(n + "%", () => options.setZoomPercent(n)))), null,
        pick(qs("#paper-layout-mode-button").getAttribute("aria-pressed") === "true" ? "Infinite canvas" : "Paper layout", trigger("#paper-layout-mode-button")),
        pick("Document layout…", options.openLayout), pick("Print preview", options.openDocumentPrintPreview, "Ctrl+P"),
      ];
      case "Insert": return [
        command("Insert image…", "insert-image"), pick("From SMILES…", options.openSmiles),
        pick("Periodic table", palette("element")), pick("Special characters", palette("symbol")), null,
        ...["text", "arrow", "symbol", "bracket", "shape", "table", "tlc-plate", "orbital"].map(id => tool(names[id], id)),
        branch("Bio drawing", [...document.querySelectorAll("[data-bio-family]")].map(b => pick(b.title.split(/:| · /)[0], async () => {
          if (editorState.toolRailMode === "templates") await options.switchToolRailMode();
          if (editorState.toolRailMode !== "biology") await options.switchToolRailMode();
          b.click();
        }))),
        !qs("[data-template-rail-toggle]").hidden && pick("Template library", trigger("[data-template-rail-toggle]")),
      ];
      case "Object": {
        const objects = eligible.filter(i => i.label && ![structure, analysis, text, edit].some(rule => matches(i, rule))
          && !["insert-image", "smiles-dialog"].includes(i.command));
        return [branch("Align and distribute", ["align-left", "align-right", "align-top", "align-bottom", "align-h-center", "align-v-center", "distribute-h", "distribute-v"].map((id, i) =>
          pick(["Align left", "Align right", "Align top", "Align bottom", "Horizontal center", "Vertical center", "Horizontal distribute", "Vertical distribute"][i],
            () => options.applySelectionArrangeCommand(id), "", count < (i >= 6 ? 3 : 2)))), null, ...objects.map(fromEngine)];
      }
      case "Structure": return [branch("Bonds", [...document.querySelectorAll("#bond-tools button")].map(b => ({
        ...pick(b.title, async () => {
          if (editorState.toolRailMode !== "main") await options.switchToolRailMode();
          b.click();
        }),
        artwork: b.querySelector("svg"),
        checked: b.getAttribute("aria-pressed") === "true",
      }))), tool("Rings", "templates"), tool("Chain", "chain"), pick("From SMILES…", options.openSmiles), null, ...filtered(structure)];
      case "Text": return [tool("Text", "text", "T"), pick("Special characters", palette("symbol")), null,
        ...["bold", "italic", "underline", "subscript", "superscript", "chemical"].map(id =>
          pick(id[0].toUpperCase() + id.slice(1), () => secondary("text-" + id), "", !typing && editorState.activeTool !== "text")),
        ...filtered(text)];
      case "Analysis": {
        const commands = filtered(analysis);
        return commands.length ? commands : [pick("Select a molecule or reaction", null, "", true), tool("Selection", "select", "Space")];
      }
      case "Window": return [...document.querySelectorAll(".document-tab")].map(tab => ({
        ...pick(tab.querySelector(".document-tab-title").textContent, () => options.activateTab(tab.dataset.documentTabId)),
        checked: tab === activeTab, literal: true,
      }));
      case "Help": return [pick("Keyboard shortcuts", showGuide), pick("中文 / English", trigger("#interface-language"))];
      default: return [];
    }
  }

  let owner;
  const stack = [];
  let sequence = 0;
  let delay;
  function prune(depth) {
    clearTimeout(delay);
    for (const { panel, anchor } of stack.splice(depth)) {
      panel.remove();
      anchor.setAttribute("aria-expanded", "false");
    }
  }
  function close(restore = false) {
    sequence++;
    prune(0);
    if (restore) owner?.focus({ preventScroll: true });
    owner = null;
  }
  function show(anchor, items, depth, focus) {
    prune(depth);
    const panel = document.createElement("div");
    panel.setAttribute("role", "menu");
    panel.className = "workspace-popup";
    panel.setAttribute("aria-label", anchor.textContent.trim());
    anchor.setAttribute("aria-expanded", "true");
    stack.push({ panel, anchor });
    for (const entry of items) {
      if (!entry) {
        if (entry === null && panel.lastChild?.tagName === "BUTTON") panel.append(document.createElement("hr"));
        continue;
      }
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("role", "menuitem");
      button.disabled = Boolean(entry.disabled);
      const art = entry.glyph ? icon(entry.glyph) : entry.literal ? "" : menuIcon(entry.label);
      button.innerHTML = `<span>${entry.checked ? "✓" : art}</span><span></span><kbd></kbd>`;
      if (entry.artwork && !entry.checked) button.firstChild.append(entry.artwork.cloneNode(true));
      button.children[1].textContent = entry.literal ? entry.label : translate(entry.label.replace(/\.\.\.$/, "…"));
      button.lastChild.textContent = entry.submenu ? "›" : entry.shortcut || "";
      if (entry.submenu) button.setAttribute("aria-haspopup", "menu");
      const open = keyboard => show(button, entry.submenu, depth + 1, keyboard);
      button.addEventListener("pointerenter", () => {
        clearTimeout(delay);
        if (stack[depth + 1]?.anchor === button) return;
        delay = setTimeout(() => entry.submenu && !button.disabled ? open(false) : prune(depth + 1), 160);
      });
      button.addEventListener("click", () => {
        if (entry.submenu) return open(true);
        close();
        if (!options.getActiveTextEditor()) options.viewerContainer.focus({ preventScroll: true });
        options.uiActions.start("menu.command", () => entry.action());
      });
      panel.append(button);
    }
    if (panel.lastChild?.tagName === "HR") panel.lastChild.remove();
    document.body.append(panel);
    const r = anchor.getBoundingClientRect();
    const left = depth ? (r.right + panel.offsetWidth < innerWidth - 4 ? r.right : r.left - panel.offsetWidth) : r.left;
    panel.style.left = Math.max(4, Math.min(left, innerWidth - panel.offsetWidth - 4)) + "px";
    panel.style.top = Math.max(4, Math.min(depth ? r.top - 4 : r.bottom, innerHeight - panel.offsetHeight - 4)) + "px";
    panel.addEventListener("scroll", () => prune(depth + 1));
    if (focus) panel.querySelector("button:enabled")?.focus();
  }
  async function openRoot(button, name, focus) {
    close();
    owner = button;
    const ticket = sequence;
    const entries = await contents(name);
    if (ticket === sequence) show(button, entries, 0, focus);
  }
  for (const [index, b] of [...roots, exportButton].entries()) {
    const name = menus[index] || "Export";
    b.addEventListener("click", event => owner === b ? close() : openRoot(b, name, event.detail === 0));
    b.addEventListener("pointerenter", () => {
      if (owner && owner !== b && roots.includes(owner) && roots.includes(b)) void openRoot(b, name, false);
    });
  }
  const inside = target => target.closest?.("#workspace-menu,#export-menu-button,.workspace-popup");
  document.addEventListener("pointerdown", event => {
    if (owner && !inside(event.target)) close();
  }, true);
  document.addEventListener("mousedown", event => {
    if (inside(event.target) && options.getActiveTextEditor()) event.preventDefault();
  });
  document.addEventListener("keydown", event => {
    if (event.isComposing || event.target.closest?.("dialog, [role=dialog], [class$=\"-dialog\"]")) return;
    if (event.key === "F10" && !event.shiftKey) {
      event.preventDefault();
      roots[0].focus();
      return;
    }
    if (!owner && !inside(event.target)) return;
    if (event.key === " " || event.key === "Enter") {
      event.stopPropagation();
      return;
    }
    if (event.key === "Tab") { close(); return; }
    if (owner && (event.ctrlKey || event.metaKey || event.altKey)) { close(); return; }
    if (!["ArrowRight", "ArrowLeft", "ArrowUp", "ArrowDown", "Home", "End", "Escape"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    const depth = stack.length - 1;
    const current = stack[depth];
    const direction = ["ArrowLeft", "ArrowUp"].includes(event.key) ? -1 : 1;
    if (event.key === "Escape" || (event.key === "ArrowLeft" && depth > 0)) {
      if (depth > 0) { prune(depth); current.anchor.focus(); }
      else if (owner) close(true);
      else options.viewerContainer.focus();
    } else if (event.key === "ArrowRight" && event.target.closest(".workspace-popup [aria-haspopup]")) {
      event.target.click();
    } else if (["ArrowRight", "ArrowLeft"].includes(event.key)) {
      const next = (roots.indexOf(owner || event.target) + direction + roots.length) % roots.length;
      if (owner) void openRoot(roots[next], menus[next], true);
      else roots[next].focus();
    } else if (!current) {
      event.target.click();
    } else {
      const list = [...current.panel.querySelectorAll("button:enabled")];
      const i = list.indexOf(document.activeElement);
      const next = event.key === "Home" ? 0 : event.key === "End" ? list.length - 1
        : i < 0 && direction < 0 ? list.length - 1 : (i + direction + list.length) % list.length;
      list[next]?.focus();
    }
  }, true);
  window.addEventListener("blur", () => close());
  window.addEventListener("resize", () => close());
  bindLanguage(() => {
    close();
    refresh();
  });
  const mode = qs("#paper-layout-mode-button");
  new MutationObserver(refresh).observe(mode, { attributes: true, attributeFilter: ["aria-pressed"] });
  options.zoomInput.addEventListener("change", refresh);
}

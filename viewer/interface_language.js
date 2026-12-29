import { chinese } from "./interface_strings.js";

const key = "chemsema.interface.language";
function preferredLanguage() {
  try {
    const saved = localStorage.getItem(key);
    if (["zh-CN", "en"].includes(saved)) return saved;
  } catch { /* Storage is optional in embedded windows. */ }
  return navigator.language?.startsWith("zh") ? "zh-CN" : "en";
}

export function translate(text) {
  if (globalThis.document?.documentElement?.lang !== "zh-CN" || !text) return text;
  const label = text.replace(/\.\.\./g, "…").trim();
  const lookup = value => {
    const key = value.replace(/[.…]$/, "").toLowerCase();
    return Object.hasOwn(chinese, key) ? chinese[key] : undefined;
  };
  const direct = lookup(label);
  if (direct) return direct.replace(/…$/, "") + (label.endsWith("…") ? "…" : "");
  const match = label.match(/^(.+?)( \([^)]+\))$/);
  if (match && lookup(match[1])) return lookup(match[1]) + match[2];
  const imageSize = label.match(/^Source: (\d+ × \d+ px)$/);
  if (imageSize) return "原图尺寸 " + imageSize[1];
  if (label.includes(": ")) {
    const parts = label.split(": ").map(translate);
    return parts.join(": ") === label ? text : parts.join(" · ");
  }
  const variant = label.match(/^(Circle|Rectangle|Rounded rectangle|Oval|Ellipse|Small|Medium|Large) (.+)$/i);
  if (variant && lookup(variant[1]) && lookup(variant[2])) {
    return lookup(variant[1]) + " · " + lookup(variant[2]);
  }
  const numbered = label.match(/^(Lane|Band|Spot) (\d+)$/);
  if (numbered) return lookup(numbered[1]) + " " + numbered[2];
  const gridCapacity = label.match(/^The grid needs at least (\d+) cells\.$/);
  if (gridCapacity) return `网格至少需要 ${gridCapacity[1]} 个单元格。`;
  const interval = label.match(/^(Region|Marker) (.+) must stay within 1–(\d+)\.$/);
  if (interval) return `${interval[1] === "Region" ? "区域" : "标记"} ${interval[2]} 的位置必须在 1–${interval[3]} 范围内。`;
  const region = label.match(/^Region (.+) has invalid geometry or opacity\.$/);
  if (region) return `区域 ${region[1]} 的尺寸、偏移或不透明度无效。`;
  const marker = label.match(/^Marker (.+) has invalid label geometry\.$/);
  if (marker) return `标记 ${marker[1]} 的标签偏移或角度无效。`;
  const pages = label.match(/^(\d+) pages?$/);
  if (pages) return pages[1] + " 页";
  const resolved = label.match(/^Resolved: (.+) pages, (.+)$/);
  if (resolved) return `页面布局为 ${resolved[1]} 页，尺寸 ${resolved[2]}`;
  const ring = label.match(/^(\d+)-membered ring$/i);
  return ring ? ring[1] + " 元环" : text;
}

// Only translate interface labels. Never inspect a drawing, user text, paths or tab names.
const controls = ".editor-topbar, .tool-rail, .window-controls, .selection-status-bar, .quick-palette-controls, .quick-palette-header, .template-palette, .canvas-context-menu, .document-layout-quick-menu, .workspace-help, dialog, [class$='-dialog'], .runtime-gate";
const excluded = "#active-tool-name, #style-name, #workspace-mode, option:not([value]), svg, textarea, [contenteditable], .document-tabs, #recent-files-list, .selection-chemistry-summary-formula, .selection-chemistry-summary-value, .active-element, [data-logical-item], .template-library-button, .template-palette-header strong, [data-template-id], [data-file-name]";
const originals = new WeakMap();

function localize(node, attr, value) {
  if (!value?.trim()) return;
  let record = originals.get(node);
  const previous = record?.[attr];
  const english = previous?.output === value ? previous.source : value;
  const output = english.replace(english.trim(), translate(english.trim()));
  if (output === value) return;
  if (!record) originals.set(node, record = {});
  record[attr] = { source: english, output };
  if (attr === "text") node.nodeValue = output;
  else node.setAttribute(attr, output);
}

export function localizeControls(root) {
  if (root.nodeType === Node.TEXT_NODE) {
    if (root.parentElement && !root.parentElement.closest(excluded)) localize(root, "text", root.nodeValue);
    return;
  }
  if (!(root instanceof HTMLElement) || root.closest(excluded)) return;
  for (const attr of ["title", "aria-label", "placeholder"]) localize(root, attr, root.getAttribute(attr));
  for (const child of root.childNodes) localizeControls(child);
}

export function bindLanguage(refresh) {
  const button = document.getElementById("interface-language");
  function apply(language) {
    document.documentElement.lang = language;
    button.textContent = language === "zh-CN" ? "中文　/　EN" : "EN　/　中文";
    button.setAttribute("aria-label", language === "zh-CN" ? "Switch to English" : "切换为中文");
    document.querySelectorAll(controls).forEach(localizeControls);
    refresh();
  }
  button.addEventListener("click", () => {
    const next = document.documentElement.lang === "en" ? "zh-CN" : "en";
    try { localStorage.setItem(key, next); } catch { /* Session only */ }
    apply(next);
  });
  window.addEventListener("storage", event => {
    if (event.key === key && ["zh-CN", "en"].includes(event.newValue)) apply(event.newValue);
  });

  // Limit mutation handling to chrome. No per-frame observer on the SVG canvas.
  const chrome = new MutationObserver(records => {
    if (document.documentElement.lang !== "zh-CN") return;
    for (const record of records) {
      if (record.type === "childList") record.addedNodes.forEach(localizeControls);
      else if (record.type === "characterData") localizeControls(record.target);
      else if (!record.target.closest(excluded)) localize(record.target, record.attributeName, record.target.getAttribute(record.attributeName));
    }
  });
  const watch = root => {
    chrome.observe(root, { subtree: true, childList: true, characterData: true, attributeFilter: ["title", "aria-label", "placeholder"] });
    localizeControls(root);
  };
  document.querySelectorAll(controls).forEach(watch);
  new MutationObserver(records => {
    for (const record of records) for (const node of record.addedNodes) {
      if (node.matches?.(controls)) watch(node);
    }
  }).observe(document.body, { childList: true });
  apply(preferredLanguage());
}

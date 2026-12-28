const normalizeLines = (text) => text.replace(/\r\n?/g, "\n");
const scripts = new Set(["normal", "superscript", "subscript", "chemical"]);

function inlineStyle(element, inherited) {
  const style = { ...inherited };
  const css = element.style;
  const tag = element.localName;
  if (tag === "b" || tag === "strong") style.fontWeight = 700;
  if (tag === "i" || tag === "em") style.fontStyle = "italic";
  if (tag === "u") style.underline = true;
  if (tag === "sup" || css.verticalAlign === "super") style.script = "superscript";
  if (tag === "sub" || css.verticalAlign === "sub") style.script = "subscript";
  if (css.fontWeight === "bold" || Number(css.fontWeight) >= 600) style.fontWeight = 700;
  if (css.fontWeight === "normal" || css.fontWeight === "400") style.fontWeight = 400;
  if (["normal", "italic"].includes(css.fontStyle)) style.fontStyle = css.fontStyle;
  if (css.textDecorationLine) style.underline = css.textDecorationLine.includes("underline");
  const size = css.fontSize.match(/^([\d.]+)(px|pt)$/);
  if (size) {
    const px = Number(size[1]) * (size[2] === "pt" ? 96 / 72 : 1);
    if (px >= 1 && px <= 2048) style.fontSize = px;
  }
  // CSS serialization rounds fractional pixels (10 pt -> 13.3333 px).
  const exactSize = Number(element.dataset.chemsemaSize);
  if (size && exactSize >= 1 && exactSize <= 2048 && Math.abs(exactSize - style.fontSize) < 0.01) {
    style.fontSize = exactSize;
  }
  const family = css.fontFamily.split(",")[0].trim().replace(/^["']|["']$/g, "");
  if (/^[\p{L}\p{N} ._-]{1,128}$/u.test(family)) style.fontFamily = family;
  if (/^rgb\(\d+, \d+, \d+\)$/.test(css.color)) style.fill = css.color;
  if (scripts.has(element.dataset.chemsemaScript)) style.script = element.dataset.chemsemaScript;
  for (const key of ["outline", "shadow"]) {
    const flag = element.getAttribute("data-chemsema-" + key);
    if (flag === "0" || flag === "1") style[key] = flag === "1";
  }
  return style;
}

// Never attach clipboard DOM to the page. Only text and supported run properties
// cross into the editor. The plain representation wins on any disagreement.
export function readTextClipboard(data, style, doc) {
  const plain = normalizeLines(data?.getData("text/plain") || "");
  const fallback = plain ? [{ ...style, text: plain }] : [];
  const html = data?.getData("text/html");
  if (!html || html.length > 2_000_000) return fallback;
  const template = doc.createElement("template");
  template.innerHTML = html;
  const runs = [];
  let boundary = false;
  function append(text, current) {
    if (!text) return;
    if (boundary && !text.startsWith("\n")) runs.push({ ...current, text: "\n" });
    boundary = false;
    runs.push({ ...current, text });
  }
  function walk(parent, current) {
    for (const node of parent.childNodes) {
      if (node.nodeType === 3) {
        append(normalizeLines(node.data), current);
        continue;
      }
      if (node.nodeType !== 1 || node.namespaceURI !== "http://www.w3.org/1999/xhtml"
        || node.hidden || node.style.display === "none" || node.style.visibility === "hidden"
        || ["script", "style", "template", "iframe", "object", "noscript", "title"].includes(node.localName)) continue;
      if (node.localName === "br") {
        append("\n", current);
        continue;
      }
      const block = ["p", "div", "li", "tr"].includes(node.localName);
      if (block && runs.length) boundary = true;
      walk(node, inlineStyle(node, current));
      if (block && runs.length) boundary = true;
    }
  }
  walk(template.content, style);
  const text = runs.map(run => run.text).join("");
  if (plain && text !== plain) return fallback;
  return text ? runs : [];
}

export function writeTextClipboard(data, selected, doc) {
  const plain = selected.map(run => run.text).join("");
  if (!data || !plain) return false;
  const container = doc.createElement("div");
  for (const run of selected) {
    const span = doc.createElement("span");
    span.textContent = run.text;
    span.style.whiteSpace = "pre-wrap";
    span.style.fontFamily = run.fontFamily;
    span.style.fontSize = run.fontSize + "px";
    span.dataset.chemsemaSize = String(run.fontSize);
    span.style.color = run.fill;
    span.style.fontWeight = String(run.fontWeight || 400);
    span.style.fontStyle = run.fontStyle || "normal";
    span.style.textDecoration = run.underline ? "underline" : "none";
    span.style.verticalAlign = run.script === "superscript" ? "super" : run.script === "subscript" ? "sub" : "baseline";
    span.dataset.chemsemaScript = run.script || "normal";
    span.dataset.chemsemaOutline = run.outline ? "1" : "0";
    span.dataset.chemsemaShadow = run.shadow ? "1" : "0";
    container.append(span);
  }
  data.setData("text/plain", plain);
  data.setData("text/html", container.innerHTML);
  return normalizeLines(data.getData("text/plain")) === plain;
}

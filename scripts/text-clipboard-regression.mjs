import assert from "node:assert/strict";
import { launchBrowser } from "./playwright-browser.mjs";

// Use an isolated DataTransfer so the test never touches the user's clipboard.
const browser = await launchBrowser({ headless: true });
try {
  const page = await browser.newPage({ viewport: { width: 1300, height: 920 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  await page.addInitScript(() => {
    const memory = { items: [], writes: 0 };
    window.testClipboard = memory;
    Object.defineProperty(navigator, "clipboard", { value: {
      async write(items) {
        memory.writes++;
        if (memory.deny) throw new DOMException("Denied", "NotAllowedError");
        memory.items = items;
      },
      async read() {
        if (memory.delay) await new Promise(resolve => { memory.release = resolve; });
        return memory.items;
      },
    } });
  });
  await page.goto(process.argv[2] || "http://127.0.0.1:8765/viewer/");
  await page.waitForSelector('body[data-runtime-state="ready"]');
  await page.locator('.tool-button[data-tool="text"]:visible').first().click();
  const canvas = await page.locator("#viewer-container").boundingBox();
  await page.mouse.click(canvas.x + canvas.width * 0.31, canvas.y + canvas.height * 0.35);
  const input = page.locator("textarea.text-editor-input");
  const read = () => page.evaluate(() => {
    const { plainText, selection, sourceRuns } = window.__chemsemaDebug.activeTextEditor;
    return { plainText, selection, sourceRuns };
  });
  const send = (type, entries = {}) => input.evaluate((target, { type, entries }) => {
    const clipboardData = new DataTransfer();
    for (const [mime, value] of Object.entries(entries)) clipboardData.setData(mime, value);
    target.dispatchEvent(new ClipboardEvent(type, { clipboardData, bubbles: true, cancelable: true }));
    return Object.fromEntries(clipboardData.types.map(mime => [mime, clipboardData.getData(mime)]));
  }, { type, entries });

  await page.keyboard.insertText("甲α😀乙");
  await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("Shift+ArrowLeft");
  const before = await read();
  await send("paste", { "application/octet-stream": "unsupported" });
  assert.deepEqual(await read(), before);
  await input.evaluate(target => target.dispatchEvent(new ClipboardEvent("cut", { bubbles: true, cancelable: true })));
  assert.deepEqual(await read(), before);
  const copied = await send("copy");
  assert.equal(copied["text/plain"], "😀乙");
  assert.equal((await send("cut"))["text/plain"], "😀乙");
  assert.equal((await read()).plainText, "甲α");
  await send("paste", copied);
  assert.deepEqual((await read()).sourceRuns, before.sourceRuns);

  await page.keyboard.press("Control+a");
  await send("paste", {
    "text/plain": "中文 H2O\r\nαβ+",
    "text/html": "<b>中文</b> H<sub>2</sub>O<br><i>αβ</i><sup>+</sup>",
  });
  const rich = await read();
  assert.equal(rich.plainText, "中文 H2O\nαβ+");
  assert.deepEqual(rich.sourceRuns.map(run => run.text), ["中文", " H", "2", "O\n", "αβ", "+"]);
  assert.equal(rich.sourceRuns[0].fontWeight, 700);
  assert.equal(rich.sourceRuns[2].script, "subscript");
  assert.equal(rich.sourceRuns[4].fontStyle, "italic");
  assert.equal(rich.sourceRuns[5].script, "superscript");
  await page.keyboard.press("Control+a");
  const saved = await send("copy");
  await send("paste", { "text/plain": "α", "text/html": "<b>β</b>" });
  assert.equal((await read()).plainText, "α");
  await page.keyboard.press("Control+a");
  await send("paste", saved);
  assert.deepEqual((await read()).sourceRuns, rich.sourceRuns);
  const toolbar = (name) => page.locator('button[data-command="' + name + '"]').click();
  await page.keyboard.press("Control+a");
  const allRich = await read();
  await toolbar("copy");
  await page.waitForFunction(() => window.testClipboard.items.length === 1);
  assert.equal(await page.evaluate(async () =>
    (await window.testClipboard.items[0].getType("text/plain")).text()), rich.plainText);
  await page.evaluate(() => { window.testClipboard.deny = true; });
  await toolbar("cut");
  await page.waitForFunction(() => window.testClipboard.writes === 2);
  assert.deepEqual(await read(), allRich);
  await page.evaluate(() => { window.testClipboard.deny = false; });
  await toolbar("cut");
  await page.waitForFunction(() => window.__chemsemaDebug.activeTextEditor.plainText === "");
  await toolbar("paste");
  await page.waitForFunction(() => window.__chemsemaDebug.activeTextEditor.plainText.length > 0);
  assert.deepEqual((await read()).sourceRuns, rich.sourceRuns);
  await page.evaluate(() => { window.testClipboard.delay = true; });
  await toolbar("paste");
  await page.waitForFunction(() => window.testClipboard.release);
  await page.keyboard.press("ArrowLeft");
  const moved = await read();
  await page.evaluate(() => window.testClipboard.release());
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  assert.deepEqual(await read(), moved);

  const cdp = await page.context().newCDPSession(page);
  const compose = (text) => cdp.send("Input.imeSetComposition", {
    text, selectionStart: text.length, selectionEnd: text.length,
  });
  await page.keyboard.press("Control+a");
  const selected = await read();
  await compose("ni");
  await compose("nihao");
  assert.equal((await read()).plainText, "nihao");
  await compose("");
  assert.deepEqual(await read(), selected);

  // Select from right to left across a newline, a subscript and Greek letters.
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowLeft");
  for (let i = 0; i < 5; i++) await page.keyboard.press("Shift+ArrowLeft");
  const partial = await read();
  assert.equal(partial.selection.anchor, 9);
  assert.equal(partial.selection.focus, 4);
  await compose("shi");
  await compose("");
  assert.deepEqual(await read(), partial);
  await compose("ni");
  await cdp.send("Input.insertText", { text: "你好" });
  const committed = await read();
  assert.equal(committed.plainText, "中文 H你好+");
  assert.equal(committed.sourceRuns.at(-1).script, "superscript");
  assert.equal(committed.selection.focus, 6);
  await compose("x");
  await compose("");
  assert.deepEqual(await read(), committed);
  const undoButton = page.locator('button[data-command="undo"]');
  const redoButton = page.locator('button[data-command="redo"]');
  assert.equal(await undoButton.isEnabled(), true, "Undo must target active text");
  await undoButton.click();
  assert.deepEqual(await read(), partial);
  await redoButton.click();
  assert.deepEqual(await read(), committed);
  await page.keyboard.press("Control+z");
  assert.deepEqual(await read(), partial);
  await page.keyboard.press("Control+y");
  assert.deepEqual(await read(), committed);
  await page.keyboard.press("Control+a");
  await send("paste", saved);
  const replacement = await read();
  await page.keyboard.press("Control+z");
  assert.equal((await read()).plainText, committed.plainText);
  await page.keyboard.press("Control+Shift+z");
  assert.deepEqual(await read(), replacement);
  await page.keyboard.press("Control+z");
  await page.keyboard.insertText("新");
  await page.keyboard.press("Control+y");
  assert.equal((await read()).plainText, "新");
  await page.locator('.tool-button[data-tool="select"]:visible').first().click();
  await input.waitFor({ state: "detached" });
  const textNodes = page.locator('[data-layer="document-content"] text');
  await page.waitForFunction(() => document.querySelector('[data-layer="document-content"]')?.textContent.includes("新"));
  await page.locator('button[data-command="undo"]').click();
  await page.waitForFunction(() => !document.querySelector('[data-layer="document-content"] text') &&
    document.querySelector('button[data-command="undo"]').disabled);
  assert.equal(await textNodes.count(), 0);
  assert.equal(await page.locator('button[data-command="undo"]').isDisabled(), true);
  await page.locator('button[data-command="redo"]').click();
  await textNodes.first().waitFor({ state: "attached" });
  assert.equal(await textNodes.first().textContent(), "新");
  // File shortcuts must work without first switching tools. Cancellation
  // leaves the pending draft and its selection intact.
  await page.reload();
  await page.waitForSelector('body[data-runtime-state="ready"]');
  await page.evaluate(() => {
    window.saves = [];
    window.showSaveFilePicker = async () => {
      window.saves.push(null);
      if (window.saves.length === 1) throw new DOMException("Cancelled", "AbortError");
      return { name: "text.ccjs", createWritable: async () => ({
        write: async content => { window.saves[1] = typeof content === "string" ? content : await content.text(); },
        close: async () => {},
      }) };
    };
  });
  await page.locator('.tool-button[data-tool="text"]:visible').first().click();
  await page.mouse.click(canvas.x + canvas.width * 0.31, canvas.y + canvas.height * 0.35);
  const save = page.locator('button[data-command="save"]');
  assert.equal(await save.isDisabled(), true);
  await send("paste", saved);
  assert.equal(await save.isEnabled(), true);
  await page.keyboard.press("Control+z");
  assert.equal(await save.isDisabled(), true);
  await page.keyboard.press("Control+y");
  const unsaved = await read();
  await page.keyboard.press("Control+Shift+s");
  await page.waitForFunction(() => window.saves.length === 1);
  assert.deepEqual(await read(), unsaved);
  assert.equal(await save.isEnabled(), true);
  await page.keyboard.press("Control+s");
  await page.waitForFunction(() => Boolean(window.saves[1]));
  await input.waitFor({ state: "detached" });
  const outputs = await page.evaluate(() => window.saves);
  assert.equal(outputs.length, 2);
  const objects = JSON.parse(outputs[1]).entities.scene.filter(obj => obj.type === "text");
  assert.equal(objects.length, 1);
  assert.equal(objects[0].payload.text, rich.plainText);
  assert.equal(objects[0].payload.sourceRuns[2].script, "subscript");
  assert.equal(objects[0].payload.sourceRuns[5].script, "superscript");
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}

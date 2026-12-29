import assert from "node:assert/strict";
import { join } from "node:path";
import { mkdirSync } from "node:fs";

// Run in a fresh browser context. Language is intentionally shared across tabs.
export async function verifyWorkspace(page) {
  const q = selector => page.locator(selector);
  const click = selector => q(selector).click();
  const key = value => page.keyboard.press(value);
  const documentJson = () => page.evaluate(() => window.__chemsemaDebug.state.editorEngine.documentJson());
  const fields = () => page.evaluate(() => {
    const settings = JSON.parse(window.__chemsemaDebug.state.editorEngine.objectSettingsDialogJson());
    return Object.fromEntries(settings.fields.map(field => [field.key, field.values.pt]));
  });
  const shot = async name => {
    const dir = process.env.CHEMSEMA_UI_EVIDENCE;
    if (!dir) return;
    mkdirSync(dir, { recursive: true });
    await page.screenshot({ path: join(dir, name + ".png") });
  };
  const menu = name => q("#workspace-menu").getByRole("button", { name, exact: true }).click();
  const item = name => q(".workspace-popup").getByText(name, { exact: true }).click();
  const style = async (preset, accept) => {
    await click("#document-style-button");
    let message;
    page.once("dialog", async dialog => {
      message = dialog.message();
      if (accept) await dialog.accept();
      else await dialog.dismiss();
    });
    await click('[data-document-style-preset="' + preset + '"]');
    assert.match(message, /整篇文档/);
  };
  const checkStyle = name => page.waitForFunction(expected =>
    document.getElementById("style-name").textContent === expected, name);
  await page.setViewportSize({ width: 1440, height: 900 });
  const original = await documentJson();
  const canvas = await q("#viewer-container").boundingBox();
  const bonds = q("#bond-tools button");
  assert.equal(await bonds.count(), 12);
  assert.equal(new Set(await bonds.evaluateAll(buttons => buttons.map(b => b.title))).size, 12);
  for (const button of await bonds.all()) {
    await button.click();
    assert.equal(await button.getAttribute("aria-pressed"), "true");
    assert.equal(await q("#bond-tools .is-active").count(), 1);
    assert.equal(await q("#secondary-toolbar button").count(), 0);
  }
  for (const tool of ["text", "arrow", "templates", "bracket", "shape", "symbol", "orbital", "table", "tlc-plate", "chain"]) {
    await click('button[data-tool="' + tool + '"]');
    assert.deepEqual(await q("#viewer-container").boundingBox(), canvas, tool + " moved the canvas");
    assert(await page.evaluate(() => {
      const r = document.getElementById("viewer-container").getBoundingClientRect();
      return document.elementFromPoint(r.x + 12, r.y + 12).closest("#viewer-container") !== null;
    }), tool + " covered the upper left corner");
  }
  await click("[data-tool-rail-toggle]");
  await q('.tool-rail[data-tool-rail-mode="biology"]').waitFor();
  await page.mouse.move(250, 75);
  await key("2");
  await q('.tool-rail[data-tool-rail-mode="main"] [data-bond-type="double"].is-active').waitFor();
  for (const mode of ["free", "box"]) {
    const selector = '[data-select-mode="' + mode + '"]';
    await click(selector);
    assert.equal(await q(selector).getAttribute("aria-pressed"), "true");
  }
  assert.equal(await documentJson(), original);
  await click("#interface-language");
  assert.equal(await q("html").getAttribute("lang"), "zh-CN");
  for (const root of ["文件", "编辑", "视图", "插入", "对象", "结构", "文本", "分析", "窗口", "帮助"]) {
    await menu(root);
    await q(".workspace-popup button").first().waitFor();
    await key("Escape");
  }
  await key("F10");
  await key("ArrowDown");
  assert.equal(await q(".workspace-popup :focus").innerText(), "新建\nCtrl+N");
  await key("Escape");
  await menu("结构");
  await item("化学键");
  await item("双键");
  await q('[data-bond-type="double"].is-active').waitFor();
  assert.equal(await documentJson(), original);
  await click('[data-command="zoom-in"]');
  await page.waitForFunction(() => document.querySelector("#workspace-zoom").textContent === "150%");
  await click('[data-command="zoom-out"]');
  await page.waitForFunction(() => document.querySelector("#workspace-zoom").textContent === "100%");
  for (const [i, type] of ["double", "bold", "hashed-wedge"].entries()) {
    await click('[data-bond-type="' + type + '"]');
    await q('[data-bond-type="' + type + '"].is-active').waitFor();
    await page.mouse.click(350 + 140 * i, 382);
    await page.waitForFunction(count => {
      const nodes = document.querySelectorAll('[data-layer="document-content"] [data-bond-id]');
      return new Set([...nodes].map(node => node.dataset.bondId)).size === count;
    }, i + 1);
  }
  await page.mouse.move(78, 80);
  await key("Control+a");
  await q('[data-role="selection-bond"]').first().waitFor();
  const drawn = await documentJson();
  const before = await fields();
  assert.deepEqual(Object.keys(before).sort(), ["boldWidth", "bondLength", "bondSpacing", "hashSpacing", "lineWidth", "marginWidth"]);
  await click("#interface-language");
  assert.equal(await documentJson(), drawn, "Language switch mutated the drawing");
  await menu("Object");
  await item("Object Settings…");
  await q(".object-settings-panel").waitFor();
  await q('.object-settings-panel select').selectOption("pt");
  await click('.object-settings-panel [type="submit"]');
  assert.equal(await documentJson(), drawn, "Unit change rewrote rounded display values");
  await click("#interface-language");
  await page.setViewportSize({ width: 820, height: 576 });
  const rect = await q('[data-role="document-bond"]').first().boundingBox();
  await page.mouse.click(rect.x + rect.width / 2, rect.y + rect.height / 2, { button: "right" });
  const context = q(".canvas-context-menu");
  await context.waitFor();
  const box = await context.boundingBox();
  assert(box.y >= 0 && box.y + box.height <= 576);
  await key("End");
  assert.equal(await q(".canvas-context-menu :focus").getAttribute("data-canvas-context-command"), "object-settings");
  await shot("compact-context-zh");
  await key("Enter");
  const form = q(".object-settings-panel");
  await form.waitFor();
  const unit = form.locator("select");
  const width = form.locator('[name="lineWidth"]');
  await unit.selectOption("pt");
  await width.fill("-1");
  await form.locator('[type="submit"]').click();
  assert.equal(await width.getAttribute("aria-invalid"), "true");
  assert.equal(await documentJson(), drawn);
  await width.fill("1.625");
  await form.locator('[name="bondSpacing"]').fill("15");
  await unit.selectOption("cm");
  assert.equal(await form.locator('[name="bondSpacing"]').inputValue(), "15");
  await unit.selectOption("pt");
  assert.equal(await width.inputValue(), "1.625");
  await shot("settings-zh");
  await form.locator('[type="submit"]').click();
  await form.waitFor({ state: "detached" });
  assert.deepEqual(await fields(), { ...before, lineWidth: 1.625, bondSpacing: 15 });
  await key("Control+z");
  await page.waitForFunction(json => window.__chemsemaDebug.state.editorEngine.documentJson() === json, drawn);
  await style("acs-document-1996", false);
  assert.equal(await documentJson(), drawn);
  await style("acs-document-1996", true);
  await checkStyle("ACS 1996");
  await key("Control+z");
  await checkStyle("默认");
  await key("Control+y");
  await checkStyle("ACS 1996");
  await menu("插入");
  await item("元素周期表");
  await q('.quick-palette.is-open[data-mode="element"]').waitFor();
  await menu("插入");
  await item("由 SMILES 创建…");
  await q(".smiles-dialog").waitFor();
  assert.match(await q(".smiles-dialog").innerText(), /从 SMILES 生成结构/);
  await key("Escape");
  await q(".smiles-dialog").waitFor({ state: "detached" });
  await click("#interface-language");
  await click('[data-tool="text"]');
  const options = q("#secondary-toolbar");
  await click(".options-scroll:last-child");
  assert(await options.evaluate(el => el.scrollLeft > 0), "Tool options must be reachable at small sizes");
  await shot("text-en");
  await page.setViewportSize({ width: 1366, height: 768 });
  await menu("View");
  await item("Document layout…");
  await q(".document-layout-dialog").waitFor();
  await key("Escape");
  await menu("Help");
  await item("Keyboard shortcuts");
  await q(".workspace-help").waitFor();
  await key("Escape");
  console.log("[workspace] bilingual menus, shortcuts, tool rail, canvas, selection settings, history and compact layout passed");
}

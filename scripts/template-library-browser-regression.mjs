import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { launchBrowser } from "./playwright-browser.mjs";

const rootDir = dirname(dirname(fileURLToPath(import.meta.url)));
const host = "127.0.0.1";
const port = Number(process.env.CHEMSEMA_TEMPLATE_LIBRARY_PORT || 8772);
const baseUrl = `http://${host}:${port}/viewer/`;
const synthetic = process.argv.includes("--synthetic");
const libraryId = synthetic ? "qa-synthetic" : "advanced-biodraw";
const libraryName = synthetic ? "QA Synthetic" : "Advanced BioDraw";

async function serveSyntheticLibrary(context) {
  const pages = Array.from({ length: 44 }, (_, index) => {
    const id = 100 + index * 10;
    return `<page id="${id}"><annotation Keyword="Name" Content="QA pair ${index + 1}"/>
      <fragment id="${id + 1}"><n id="${id + 2}" p="12 12"/><n id="${id + 3}" p="26.4 12"/>
        <b id="${id + 4}" B="${id + 2}" E="${id + 3}"/></fragment></page>`;
  });
  const library = `<CDXML BondLength="14.4">${pages.join("")}
    <templategrid NumRows="8" NumColumns="6" PaneHeight="25.25" extent="2.75 2.75"/></CDXML>`;
  await context.route("**/template-libraries/catalog.json", route => route.fulfill({
    json: {
      schema: "chemsema.template-library-catalog.v2",
      libraries: [{ id: libraryId, name: libraryName, path: "./template-libraries/qa-synthetic.cdxml",
        iconCdxml: pages[0], templateCount: pages.length },
        { id: "qa-second", name: "Rows", path: "./template-libraries/qa-second.cdxml",
          iconCdxml: pages[1], templateCount: pages.length }],
    },
  }));
  await context.route("**/template-libraries/qa-synthetic.cdxml", route => route.fulfill({
    contentType: "application/xml",
    body: library,
  }));
  await context.route("**/template-libraries/qa-second.cdxml", route => route.fulfill({
    contentType: "application/xml",
    body: library.replaceAll("QA pair", "Other pair"),
  }));
}

async function waitForServer(timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if ((await fetch(baseUrl)).ok) return;
    } catch {
      // The deadline below owns the unavailable-server failure.
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`template-library server did not start at ${baseUrl}`);
}

const server = spawn(process.execPath, ["scripts/desktop-dev-server.mjs"], {
  cwd: rootDir,
  env: {
    ...process.env,
    CHEMSEMA_DESKTOP_DEV_HOST: host,
    CHEMSEMA_DESKTOP_DEV_PORT: String(port),
  },
  stdio: "ignore",
  windowsHide: true,
});

let browser;
try {
  await waitForServer();
  browser = await launchBrowser({ headless: true });
  const context = await browser.newContext({
    acceptDownloads: true,
    locale: synthetic ? "zh-CN" : "en-US",
    viewport: { width: 1440, height: 1000 },
  });
  if (synthetic) await serveSyntheticLibrary(context);
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${baseUrl}?local-template-libraries=1`, { waitUntil: "domcontentloaded" });
  await page.locator('body[data-runtime-state="ready"]').waitFor();
  await page.evaluate(() => localStorage.removeItem("chemsema.template-library-state.v2"));
  await page.locator("[data-template-rail-toggle]").click();
  const libraryButton = page.locator(`[data-template-library-id="${libraryId}"]`);
  await libraryButton.waitFor();
  if (synthetic) {
    const path = "**/template-libraries/qa-synthetic.cdxml";
    let resume;
    const gate = new Promise((resolve) => { resume = resolve; });
    await context.route(path, async (route) => {
      await gate;
      await route.fallback();
    }, { times: 1 });
    const requested = page.waitForRequest(path);
    await libraryButton.click({ button: "right" });
    await requested;
    await page.keyboard.press("Escape");
    const response = page.waitForResponse(path);
    resume();
    await (await response).finished();
    await page.waitForFunction(() => !document.querySelector(".template-palette-grid"));
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
    const layout = page.locator(".template-grid-dialog");
    assert.equal(await layout.count(), 0, "cancelled load reopened the layout dialog");
    await libraryButton.click({ button: "right" });
    await layout.waitFor();
    await page.keyboard.press("Escape");
    await layout.waitFor({ state: "detached" });
  }
  await libraryButton.click();

  const grid = page.locator(".template-palette-grid");
  await grid.waitFor();
  assert.equal(await grid.evaluate((node) => node.style.getPropertyValue("--template-columns")), "6");
  assert.equal(await grid.locator("[data-template-cell]").count(), 48);
  assert.equal(await grid.locator(".template-palette-empty-cell").count(), 4);
  assert.ok(
    Number.parseFloat(await grid.evaluate((node) =>
      node.style.getPropertyValue("--template-pane-height"))) > 700,
    "PaneHeight should expose all eight Advanced BioDraw rows at the shared cell scale",
  );

  await libraryButton.click({ button: "right" });
  const dialog = page.locator(".template-grid-dialog");
  await dialog.waitFor();
  assert.equal(await grid.isVisible(), false, "the floating palette must not cover the layout dialog");
  assert.equal(await dialog.locator('[name="rows"]').inputValue(), "8");
  assert.equal(await dialog.locator('[name="columns"]').inputValue(), "6");
  assert.equal(await dialog.locator('[name="paneHeight"]').inputValue(), "25.25");
  if (synthetic) {
    assert.equal(await dialog.locator(".numeric-dialog-title").textContent(), "模板库布局");
    await dialog.locator('[name="rows"]').fill("6");
    await dialog.locator('button[type="submit"]').click();
    assert.match(await dialog.locator("[data-template-grid-error]").textContent(), /先调整模板位置/);
    assert.equal(await page.evaluate(() => localStorage.getItem("chemsema.template-library-state.v2")), null);
  }
  await dialog.locator('[name="rows"]').fill("7");
  await dialog.locator('[name="columns"]').fill("7");
  await dialog.locator('button[type="submit"]').click();
  await page.locator(".template-grid-dialog").waitFor({ state: "detached" });
  assert.equal(await grid.evaluate((node) => node.style.getPropertyValue("--template-columns")), "7");
  assert.equal(await grid.locator("[data-template-cell]").count(), 49);
  assert.equal(await grid.locator(".template-palette-empty-cell").count(), 5);

  const first = grid.locator("[data-template-cell]").first();
  const last = grid.locator("[data-template-cell]").last();
  assert.equal(await first.locator("[data-template-id]").count(), 1);
  assert.equal(await last.locator("[data-template-id]").count(), 0);
  await grid.evaluate((node) => {
    const cells = node.querySelectorAll("[data-template-cell]");
    const transfer = new DataTransfer();
    cells[0].dispatchEvent(new DragEvent("dragstart", {
      bubbles: true,
      cancelable: true,
      dataTransfer: transfer,
    }));
    cells[48].dispatchEvent(new DragEvent("dragover", {
      bubbles: true,
      cancelable: true,
      dataTransfer: transfer,
    }));
    cells[48].dispatchEvent(new DragEvent("drop", {
      bubbles: true,
      cancelable: true,
      dataTransfer: transfer,
    }));
  });
  await page.waitForFunction(() => {
    const cells = document.querySelectorAll(".template-palette-grid [data-template-cell]");
    return cells.length === 49 && !cells[0].querySelector("[data-template-id]")
      && cells[48].querySelector("[data-template-id]");
  });

  const saved = await page.evaluate(() =>
    JSON.parse(localStorage.getItem("chemsema.template-library-state.v2") || "{}"));
  assert.equal(saved.layouts[libraryId].rows, 7);
  assert.equal(saved.layouts[libraryId].columns, 7);
  assert.equal(saved.layouts[libraryId].cells[0], null);
  assert.equal(saved.layouts[libraryId].cells[48], 0);
  const downloadPromise = page.waitForEvent("download");
  await page.locator("[data-template-export]").click();
  const download = await downloadPromise;
  assert.equal(download.suggestedFilename(), `${libraryName}.cdxml`);
  await page.locator("[data-template-reset]").click();
  assert.equal(await grid.evaluate((node) => node.style.getPropertyValue("--template-columns")), "6");
  assert.equal(await grid.locator(".template-palette-empty-cell").count(), 4);
  const reset = await page.evaluate(() =>
    JSON.parse(localStorage.getItem("chemsema.template-library-state.v2") || "{}"));
  assert.equal(reset.layouts[libraryId], undefined);
  if (synthetic) {
    // The cached library opened with the right button must own the palette
    // after applying its layout, even if another library was active.
    await page.locator('[data-template-library-id="qa-second"]').click();
    await page.locator('[data-template-id^="qa-second:"]').first().waitFor();
    assert.equal(await page.locator(".template-palette-header strong").textContent(), "Rows");
    await libraryButton.click({ button: "right" });
    await dialog.waitFor();
    await dialog.locator('button[type="submit"]').click();
    await grid.waitFor();
    const exported = page.waitForEvent("download");
    await page.locator("[data-template-export]").click();
    const selectedDownload = await exported;
    assert.equal(selectedDownload.suggestedFilename(), `${libraryName}.cdxml`);
    const cdxml = await (await selectedDownload.createReadStream()).toArray();
    assert.match(Buffer.concat(cdxml).toString(), /QA pair 1"/);
    const search = page.locator(".template-palette-search input");
    const filter = page.locator("[data-template-filter]");
    const visible = grid.locator("[data-template-cell]:visible");
    const cards = grid.locator("[data-template-id]");
    const firstLabel = await cards.first().getAttribute("data-template-label");
    const lastLabel = await cards.last().getAttribute("data-template-label");
    const original = await cards.evaluateAll(nodes => nodes.map(node => node.dataset.templateId));
    await grid.locator("[data-template-favorite]").first().click();
    await search.fill(lastLabel);
    assert.equal(await visible.count(), 1, "search must remove unrelated cells and stars");
    assert.equal(await visible.locator("[data-template-id]").getAttribute("data-template-label"), lastLabel);
    assert.equal(await visible.getAttribute("draggable"), "false");
    await filter.selectOption("favorites");
    assert.equal(await visible.count(), 0);
    assert.ok(await page.locator("[data-template-empty]").isVisible());
    await search.fill("");
    assert.equal(await visible.count(), 1);
    assert.equal(await visible.locator("[data-template-id]").getAttribute("data-template-label"), firstLabel);
    await visible.locator("[data-template-favorite]").click();
    assert.equal(await visible.count(), 0);
    await filter.selectOption("all");
    assert.equal(await visible.count(), 48);
    assert.deepEqual(await cards.evaluateAll(nodes => nodes.map(node => node.dataset.templateId)), original);
    await cards.first().click();
    await libraryButton.click();
    await grid.waitFor();
    await cards.last().click();
    await libraryButton.click();
    await grid.waitFor();
    await filter.selectOption("recent");
    assert.equal(await visible.count(), 2);
    assert.deepEqual(await visible.evaluateAll(nodes => nodes.map(node => node.style.order)), ["1", "0"]);
    assert.ok(await visible.evaluateAll(nodes => nodes[1].getBoundingClientRect().left < nodes[0].getBoundingClientRect().left));
    await filter.selectOption("all");
    const clipped = await grid.evaluate(node => {
      node.scrollTop = node.scrollHeight;
      return node.lastElementChild.getBoundingClientRect().bottom
        - node.closest(".template-palette").getBoundingClientRect().bottom;
    });
    assert.ok(clipped <= 0, `last template row clipped by ${clipped}px`);
    assert.ok(await visible.first().evaluate(cell => cell.draggable));
    await grid.locator("[data-template-favorite]").last().click();
    await page.reload({ waitUntil: "domcontentloaded" });
    await page.locator('body[data-runtime-state="ready"]').waitFor();
    await page.locator("#interface-language").click();
    assert.equal(await page.locator("html").getAttribute("lang"), "en");
    await page.locator("[data-template-rail-toggle]").click();
    await libraryButton.click({ button: "right" });
    await dialog.waitFor();
    assert.equal(await dialog.locator(".numeric-dialog-title").textContent(), "Template Library Layout");
    await dialog.locator("button[data-template-grid-close]").click();
    await libraryButton.click();
    await grid.waitFor();
    await filter.selectOption("favorites");
    assert.equal(await visible.count(), 1);
    assert.equal(await visible.locator("[data-template-id]").getAttribute("data-template-label"), lastLabel);
    await filter.selectOption("recent");
    assert.equal(await visible.count(), 2);
    await search.fill(lastLabel);
    assert.equal(await visible.count(), 1);
    await visible.locator("[data-template-id]").click();
    await libraryButton.click();
    await grid.waitFor();
    await filter.selectOption("recent");
    assert.equal(await visible.count(), 2, "reselecting a template must not duplicate it");
    await filter.selectOption("all");
    await grid.locator("[data-template-id]").first().click();
    const canvas = page.locator("#viewer-container");
    const bounds = await canvas.boundingBox();
    assert.ok(bounds, "The drawing area must be visible before template placement");
    await page.mouse.click(bounds.x + bounds.width * 0.35, bounds.y + bounds.height * 0.35);
    await page.mouse.click(bounds.x + bounds.width * 0.55, bounds.y + bounds.height * 0.52);
    await page.waitForFunction(() => {
      const document = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
      const groups = document.entities.scene.filter(object => object.type === "molecule"
        && document.resources[object.payload.resourceRef].data.bonds.length > 0);
      const fragments = groups.map(object => document.resources[object.payload.resourceRef].data);
      return fragments.length === 2 && fragments.every(fragment => fragment.bonds.length === 1)
        && new Set(groups.map(object => object.id)).size === 2
        && new Set(fragments.flatMap(fragment => fragment.nodes.map(node => node.id))).size === 4;
    });
    const snapshot = () => page.evaluate(() => window.__chemsemaDebug.state.editorEngine.documentJson());
    const beforeCancel = await snapshot();
    const x = bounds.x + bounds.width * 0.7;
    const y = bounds.y + bounds.height * 0.6;
    for (const cancel of ["outside", "blur", "lost-capture", "escape"]) {
      await page.mouse.move(x, y);
      await page.evaluate(() => {
        window.addEventListener("pointerdown", (event) => {
          window.templateTestPointer = event.pointerId;
        }, { capture: true, once: true });
      });
      await page.mouse.down();
      assert.ok(await canvas.evaluate((host) => host.hasPointerCapture(window.templateTestPointer)));
      if (cancel === "outside") {
        await page.mouse.move(x, bounds.y - 12, { steps: 4 });
      } else if (cancel === "blur") {
        await page.evaluate(() => window.dispatchEvent(new Event("blur")));
      } else if (cancel === "lost-capture") {
        await canvas.evaluate((host) => host.releasePointerCapture(window.templateTestPointer));
        await page.mouse.move(x + 3, y);
      } else {
        await page.keyboard.press("Escape");
      }
      await page.mouse.up();
      await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
      assert.equal(await snapshot(), beforeCancel, cancel + " must not place a template");
    }
    await page.keyboard.press("Control+z");
    await page.waitForFunction(() => {
      const doc = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
      return doc.entities.scene.filter((item) => item.type === "molecule"
        && doc.resources[item.payload.resourceRef].data.bonds.length > 0).length === 1;
    });
  }
  assert.deepEqual(errors, [], `browser errors: ${errors.join("\n")}`);
  console.log("[template-library-browser-regression] ok");
} finally {
  await browser?.close();
  server.kill();
}

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import net from "node:net";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { verifyWorkspace } from "./workspace-regression.mjs";

const rootDir = dirname(dirname(fileURLToPath(import.meta.url)));
const host = "127.0.0.1";
const port = Number(process.env.CHEMSEMA_DESKTOP_DEV_PORT || 8767);
const baseUrl = `http://${host}:${port}/viewer/`;
const edgePath = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const tmpDir = join(rootDir, "tmp", "gui-regression");
const guiCase = process.env.CHEMSEMA_GUI_CASE || "";
const exactTieOnly = guiCase === "exact-tie-double";
const filledCurveOnly = guiCase === "filled-curve";
const selectionSummaryOnly = guiCase === "selection-summary";
const chemicalPropertyOnly = guiCase === "chemical-property";
const annotationOnly = guiCase === "annotation";
const documentLayoutOnly = guiCase === "document-layout";
const logicalObjectsOnly = guiCase === "logical-objects";

function waitForPort(timeoutMs = 5000) {
  const deadline = Date.now() + timeoutMs;
  return new Promise((resolve, reject) => {
    const attempt = () => {
      const socket = net.connect({ host, port }, () => {
        socket.end();
        resolve(true);
      });
      socket.on("error", () => {
        socket.destroy();
        if (Date.now() >= deadline) {
          reject(new Error(`Timed out waiting for ${host}:${port}`));
        } else {
          setTimeout(attempt, 100);
        }
      });
    };
    attempt();
  });
}

function portIsOpen() {
  return new Promise((resolve) => {
    const socket = net.connect({ host, port }, () => {
      socket.end();
      resolve(true);
    });
    socket.on("error", () => {
      socket.destroy();
      resolve(false);
    });
  });
}

async function ensureServer() {
  if (await portIsOpen()) {
    return null;
  }
  const child = spawn(process.execPath, ["scripts/desktop-dev-server.mjs"], {
    cwd: rootDir,
    stdio: "ignore",
    windowsHide: true,
  });
  await waitForPort();
  return child;
}

function capturePageErrors(page, errors) {
  page.on("console", (message) => {
    if (message.type() === "error") {
      errors.push(message.text());
    }
  });
  page.on("pageerror", (error) => errors.push(error.message));
}

async function installBrowserMocks(context) {
  await context.addInitScript(() => {
    const encoder = new TextEncoder();
    window.__chemsemaSavePickerWrites = [];
    window.__chemsemaSavePickerQueue = [];
    window.__chemsemaSetSavePickerQueue = (names) => {
      window.__chemsemaSavePickerQueue = Array.from(names || []);
    };
    window.confirm = () => true;

    try {
      Object.defineProperty(window, "showOpenFilePicker", {
        value: undefined,
        configurable: true,
      });
    } catch {
      window.showOpenFilePicker = undefined;
    }

    Object.defineProperty(window, "showSaveFilePicker", {
      configurable: true,
      value: async (options = {}) => {
        const name = window.__chemsemaSavePickerQueue.shift()
          || options.suggestedName
          || "chemsema-document.ccjz";
        const record = {
          name,
          suggestedName: options.suggestedName || null,
          byteLength: 0,
          text: "",
          chunkTypes: [],
          closed: false,
        };
        window.__chemsemaSavePickerWrites.push(record);
        return {
          name,
          async createWritable() {
            return {
              async write(chunk) {
                record.chunkTypes.push(chunk?.constructor?.name || typeof chunk);
                if (typeof chunk === "string") {
                  record.text += chunk;
                  record.byteLength += encoder.encode(chunk).byteLength;
                  return;
                }
                if (chunk instanceof Blob) {
                  record.byteLength += chunk.size;
                  try {
                    record.text += await chunk.text();
                  } catch {
                    // Binary blobs are still covered by byteLength.
                  }
                  return;
                }
                if (chunk instanceof ArrayBuffer) {
                  record.byteLength += chunk.byteLength;
                  return;
                }
                if (ArrayBuffer.isView(chunk)) {
                  record.byteLength += chunk.byteLength;
                  return;
                }
                if (chunk != null) {
                  const text = String(chunk);
                  record.text += text;
                  record.byteLength += encoder.encode(text).byteLength;
                }
              },
              async close() {
                record.closed = true;
              },
            };
          },
        };
      },
    });
  });
}

async function openViewer(context, errors, viewport = { width: 1400, height: 1000 }) {
  const page = await context.newPage({ viewport });
  page.setDefaultTimeout(12000);
  capturePageErrors(page, errors);
  await page.goto(`${baseUrl}?v=${Date.now()}`, { waitUntil: "domcontentloaded" });
  await waitForReady(page);
  return page;
}

async function waitForReady(page) {
  await page.waitForFunction(
    () => !!window.__chemsemaDebug?.state?.editorEngine && !!window.__chemsemaDebug?.document,
    null,
    { timeout: 30000 },
  );
}

async function drawBondWithMouse(page) {
  await page.locator('button[data-tool="bond"]').click();
  const box = await page.locator("#viewer-container").boundingBox();
  assert(box, "Viewer container is not visible.");
  const start = { x: box.x + box.width / 2 - 90, y: box.y + box.height / 2 };
  const end = { x: start.x + 130, y: start.y };
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(end.x, end.y, { steps: 8 });
  await page.mouse.up();
  await page.waitForFunction(() => document.querySelectorAll("[data-bond-id]").length > 0);
}

async function documentSummary(page) {
  return page.evaluate(() => {
    const doc = window.__chemsemaDebug?.document || null;
    const resources = Object.values(doc?.resources || {});
    const resourceBonds = resources.reduce((sum, resource) => sum + (resource?.data?.bonds?.length || 0), 0);
    const resourceNodes = resources.reduce((sum, resource) => sum + (resource?.data?.nodes?.length || 0), 0);
    const selectionBounds = JSON.parse(window.__chemsemaDebug?.state?.editorEngine?.selectionBoundsJson?.() || "null");
    return {
      title: doc?.document?.title || null,
      currentFileName: window.__chemsemaDebug?.state?.currentFileName || null,
      objects: doc?.objects?.length || 0,
      resourceBonds,
      resourceNodes,
      renderedBonds: document.querySelectorAll("[data-bond-id]").length,
      renderedNodes: document.querySelectorAll("[data-node-id]").length,
      selectionBounds,
      activeTool: window.__chemsemaDebug?.editorState?.activeTool || null,
      bondToolbarButtons: document.querySelectorAll('#bond-tools [data-bond-type]').length,
      blankToolbarIcons: [...document.querySelectorAll("#secondary-toolbar button")]
        .filter((button) => !button.querySelector("svg")).length,
    };
  });
}

async function setSaveQueue(page, names) {
  await page.evaluate((nextNames) => {
    window.__chemsemaSetSavePickerQueue(nextNames);
  }, names);
}

async function saveWrites(page) {
  return page.evaluate(() => window.__chemsemaSavePickerWrites);
}

async function waitForSaveWrite(page, index) {
  await page.waitForFunction(
    (targetIndex) => window.__chemsemaSavePickerWrites?.[targetIndex]?.closed === true,
    index,
  );
  return (await saveWrites(page))[index];
}

async function verifyCompactDesktopDrawingRail(browser, errors) {
  const context = await browser.newContext({ locale: "en-US" });
  try {
    await context.addInitScript(() => {
      window.__TAURI__ = {
        core: {
          invoke: async (command) =>
            command.includes("recent") || command === "desktop_take_startup_open_paths" ? [] : null,
        },
        event: { listen: async () => () => {} },
      };
    });
    for (const viewport of [{ width: 1024, height: 720 }, { width: 820, height: 576 }]) {
      const page = await openViewer(context, errors);
      await page.setViewportSize(viewport);
      const rail = page.locator(".tool-rail");
      const railBox = await rail.boundingBox();
      assert(railBox, "The desktop drawing rail must be visible.");
      assert(await page.locator("body.desktop-shell").count(), "The desktop title bar must take up its normal space.");
      await page.mouse.move(railBox.x + railBox.width / 2, railBox.y + railBox.height / 2);
      await page.mouse.wheel(0, 520);
      await page.waitForFunction(() => document.querySelector(".tool-rail").scrollTop > 0 || document.querySelector(".tool-rail").scrollHeight <= document.querySelector(".tool-rail").clientHeight, null, { timeout: 3000 });

      const switchButton = page.locator("[data-tool-rail-toggle]");
      const switchBox = await switchButton.boundingBox();
      assert(switchBox, "Scrolling must reach the biology rail switch.");
      const x = switchBox.x + switchBox.width / 2;
      const y = switchBox.y + switchBox.height / 2;
      assert(y >= railBox.y && y <= railBox.y + railBox.height, "The switch must be inside the visible drawing rail.");
      await page.mouse.click(x, y);
      await page.waitForFunction(() => document.querySelector(".tool-rail").dataset.toolRailMode === "biology");
      assert.equal(await rail.locator('button[data-bio-family]:not([hidden])').count(), 10);
      await page.close();
    }
  } finally {
    await context.close();
  }
}

async function verifyToolbarAndCursor(page) {
  const tools = [
    { tool: "bond", minSecondary: 0 },
    { tool: "arrow", minSecondary: 6 },
    { tool: "shape", minSecondary: 5 },
    { tool: "templates", minSecondary: 5 },
  ];
  for (const item of tools) {
    await page.locator(`button[data-tool="${item.tool}"]`).click();
    await page.waitForFunction((tool) => {
      return document.querySelector(`button[data-tool="${tool}"]`)?.classList.contains("is-active");
    }, item.tool);
    const state = await page.evaluate((tool) => {
      const container = document.querySelector("#viewer-container");
      const svg = document.querySelector("#viewer-svg");
      const active = document.querySelector(`button[data-tool="${tool}"]`);
      return {
        tool,
        active: active?.classList.contains("is-active") || false,
        activeHasSvg: !!active?.querySelector("svg"),
        secondaryButtons: document.querySelectorAll("#secondary-toolbar button").length,
        secondarySvgs: document.querySelectorAll("#secondary-toolbar button svg").length,
        containerCursor: getComputedStyle(container).cursor,
        svgCursor: getComputedStyle(svg).cursor,
      };
    }, item.tool);
    if (item.tool === "bond") {
      assert.equal(await page.locator("#bond-tools button:visible svg").count(), 12);
      assert.equal(state.secondaryButtons, 0, "Bond variants belong only in the drawing rail.");
    }
    assert.equal(state.active, true, `${item.tool} did not become active: ${JSON.stringify(state)}`);
    assert.equal(state.activeHasSvg, true, `${item.tool} tool button lost its icon: ${JSON.stringify(state)}`);
    assert(
      state.secondaryButtons >= item.minSecondary && state.secondarySvgs >= item.minSecondary,
      `${item.tool} secondary toolbar has blank/missing icons: ${JSON.stringify(state)}`,
    );
    assert(
      state.containerCursor !== "" && state.svgCursor !== "",
      `${item.tool} cursor styles were not applied: ${JSON.stringify(state)}`,
    );
  }
}

async function verifyDocumentLayoutControls(page) {
  const dimensions = await page.evaluate(() => {
    const footer = document.querySelector(".selection-status-bar")?.getBoundingClientRect();
    const paper = document.querySelector("#paper-layout-mode-button")?.getBoundingClientRect();
    return {
      footerHeight: footer?.height,
      paper: paper && [paper.width, paper.height],
    };
  });
  assert.equal(dimensions.footerHeight, 38, `document footer height drifted: ${JSON.stringify(dimensions)}`);
  assert.deepEqual(dimensions.paper, [32, 32]);

  const paperButton = page.locator("#paper-layout-mode-button");
  await paperButton.click();
  await page.waitForFunction(() => (
    document.querySelector("#paper-layout-mode-button")?.getAttribute("aria-pressed") === "true"
    && document.querySelector('[data-layer="paper-layout"]')
  ));
  const pageState = await page.evaluate(() => ({
    pageCount: document.querySelectorAll('[data-layer="paper-layout"] rect[data-page-number]').length,
    layout: JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson()).document.layout,
  }));
  assert(pageState.pageCount >= 1, `paper view did not draw pages: ${JSON.stringify(pageState)}`);
  assert(Array.isArray(pageState.layout.pageOrigin), `paper view did not establish a page anchor: ${JSON.stringify(pageState.layout)}`);

  await paperButton.click({ button: "right" });
  await page.waitForSelector(".document-layout-quick-menu");
  const quickMenu = (await page.locator(".document-layout-quick-menu").textContent()) || "";
  assert(quickMenu.includes("A4") && quickMenu.includes("Document Layout"), `paper quick menu is incomplete: ${quickMenu}`);
  const paperMenu = page.locator(".document-layout-quick-menu");
  const assertPaperMenuDismissed = async () => {
    assert.equal(await paperMenu.count(), 0, "Escape left the paper menu open");
    assert(await paperButton.evaluate((node) => node === document.activeElement), "Paper button did not regain focus");
  };
  await page.keyboard.press("Escape");
  await assertPaperMenuDismissed();
  await page.keyboard.press("Shift+F10");
  await paperMenu.waitFor();
  await page.keyboard.press("ArrowDown");
  assert(await paperMenu.getByRole("menuitem").nth(1).evaluate((node) => node === document.activeElement));
  await page.keyboard.press("Escape");
  await assertPaperMenuDismissed();
  await paperButton.click({ button: "right" });
  await paperMenu.waitFor();
  await page.keyboard.press("End");
  assert(await paperMenu.getByRole("menuitem").last().evaluate((node) => node === document.activeElement));
  await page.getByRole("menuitem", { name: /Document Layout/ }).click();
  await page.waitForSelector(".document-layout-dialog");
  const checkLayoutSection = async (key) => {
    const current = page.locator('.document-layout-tabs [aria-current="page"]');
    assert.equal(await current.count(), 1);
    assert.equal(await current.getAttribute("data-layout-tab"), key);
    assert.equal(await page.locator(".document-layout-page:visible").getAttribute("data-layout-page"), key);
    const underlined = await page.locator(".document-layout-tabs button").evaluateAll((buttons) =>
      buttons.filter((button) => getComputedStyle(button).textDecorationLine.includes("underline"))
        .map((button) => button.dataset.layoutTab));
    assert.deepEqual(underlined, [key]);
  };
  const originalColors = await page.evaluate(() => matchMedia("(forced-colors: active)").matches);
  await page.emulateMedia({ forcedColors: "active" });
  await checkLayoutSection("layout");
  for (const field of [
    "paperWidth",
    "paperHeight",
    "widthPages",
    "heightPages",
    "pageOriginX",
    "pageOriginY",
    "marginTop",
    "marginRight",
    "marginBottom",
    "marginLeft",
    "pageOverlap",
  ]) {
    assert.equal(await page.locator(`[name="${field}"]`).count(), 1, `layout dialog is missing ${field}`);
  }
  await page.locator('[name="widthPages"]').fill("2");
  await page.locator('[name="printTrimMarks"]').check();
  await page.locator('[data-layout-tab="header-footer"]').click();
  await checkLayoutSection("header-footer");
  assert.equal(await page.locator('[name="header"]').count(), 1);
  assert.equal(await page.locator('[name="footer"]').count(), 1);
  await page.locator('[name="header"]').fill("&lChemSema&cPage &p&r&f");
  await page.locator('[name="headerPosition"]').fill("24");
  await page.locator('[name="footer"]').fill("&cLayout verified");
  await page.locator('[name="footerPosition"]').fill("25");
  await page.locator('[data-layout-tab="view"]').click();
  await checkLayoutSection("view");
  assert.equal(await page.locator('[name="magnificationPercent"]').count(), 1);
  assert.equal(await page.locator('[name="pageDefinition"]').count(), 1);
  assert.equal(await page.locator('[name="splitters"]').count(), 1);
  assert.equal(await page.locator('[name="legacySplitterPositionIds"]').count(), 1);
  await page.locator('[name="pageDefinition"]').selectOption("reaction1");
  await page.locator('[name="legacySplitterPositionIds"]').fill("701 702");
  await page.locator('[name="splitters"]').fill(JSON.stringify([
    { id: "701", position: [100, 220], pageDefinition: "center" },
    { id: "702", position: null, pageDefinition: "user-defined" },
  ]));
  await page.locator('[data-layout-tab="embedding"]').click();
  await checkLayoutSection("embedding");
  await page.emulateMedia({ forcedColors: originalColors ? "active" : "none" });
  assert.equal(await page.locator('[name="fixInPlaceExtentX"]').count(), 1);
  assert.equal(await page.locator('[name="fixInPlaceGapY"]').count(), 1);
  const invalidLayoutFields = await page.evaluate(() => (
    [...document.querySelector(".document-layout-dialog form").elements]
      .filter((element) => typeof element.checkValidity === "function" && !element.checkValidity())
      .map((element) => ({ name: element.name, value: element.value, message: element.validationMessage }))
  ));
  assert.deepEqual(invalidLayoutFields, [], `layout form has invalid fields: ${JSON.stringify(invalidLayoutFields)}`);
  await page.getByRole("button", { name: "OK" }).click();
  await page.waitForFunction(() => (
    !document.querySelector(".document-layout-dialog")
    || document.querySelector("[data-layout-error]")?.textContent?.trim()
  ));
  const layoutError = await page.evaluate(() => (
    document.querySelector("[data-layout-error]")?.textContent || ""
  ));
  assert.equal(layoutError?.trim() || "", "", `layout dialog rejected valid splitter data: ${layoutError}`);
  const savedSplitterLayout = await page.evaluate(() => (
    JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson()).document.layout
  ));
  assert.equal(savedSplitterLayout.pageDefinition, "reaction1");
  assert.deepEqual(savedSplitterLayout.legacySplitterPositionIds, ["701", "702"]);
  assert.deepEqual(savedSplitterLayout.splitters, [
    { id: "701", position: [100, 220], pageDefinition: "center" },
    { id: "702", position: null, pageDefinition: "user-defined" },
  ]);
  assert.equal(savedSplitterLayout.widthPages, 2);
  assert.equal(savedSplitterLayout.printTrimMarks, true);
  assert.equal(savedSplitterLayout.header, "&lChemSema&cPage &p&r&f");
  assert.equal(savedSplitterLayout.footer, "&cLayout verified");
  await page.waitForFunction(() => (
    document.querySelectorAll('[data-layer="paper-layout"] rect[data-page-number]').length === 2
    && document.querySelectorAll('[data-layer="paper-layout"] [data-page-trim-mark]').length === 16
  ));
  const renderedPageDecorations = await page.evaluate(() => ({
    headers: [...document.querySelectorAll(
      '[data-layer="paper-layout"] [data-page-annotation="header"]',
    )].map((node) => ({
      page: node.getAttribute("data-page-number"),
      text: node.textContent,
    })),
    footers: [...document.querySelectorAll(
      '[data-layer="paper-layout"] [data-page-annotation="footer"]',
    )].map((node) => ({
      page: node.getAttribute("data-page-number"),
      text: node.textContent,
    })),
    trimMarks: document.querySelectorAll(
      '[data-layer="paper-layout"] [data-page-trim-mark]',
    ).length,
  }));
  assert.deepEqual(
    renderedPageDecorations.headers.filter((entry) => entry.text.startsWith("Page ")),
    [
      { page: "1", text: "Page 1" },
      { page: "2", text: "Page 2" },
    ],
  );
  assert.deepEqual(
    renderedPageDecorations.footers,
    [
      { page: "1", text: "Layout verified" },
      { page: "2", text: "Layout verified" },
    ],
  );
  assert.equal(renderedPageDecorations.trimMarks, 16);
  await paperButton.focus();
  await page.keyboard.press("Shift+F10");
  const exportPdf = page.getByRole("menuitem", { name: "Export PDF…" });
  await exportPdf.waitFor();
  await page.keyboard.press("Escape");
  assert.equal(await paperButton.evaluate(button => document.activeElement === button), true);
  await page.keyboard.press("Shift+F10");
  await exportPdf.waitFor();
  await page.keyboard.press("End");
  assert.equal(await exportPdf.evaluate(button => document.activeElement === button), true);
  const [pdfDownload] = await Promise.all([
    page.waitForEvent("download"),
    page.keyboard.press("Enter"),
  ]);
  const pdf = readFileSync(await pdfDownload.path()).toString("latin1");
  assert.match(pdf, /^%PDF-/);
  assert.equal((pdf.match(/\/Type\s*\/Page\b/g) || []).length, 2, "paper export should contain two physical pages");
  const preview = page.getByRole("dialog", { name: "Print preview" });
  await paperButton.focus();
  await page.keyboard.press("Shift+F10");
  await page.getByRole("menuitem", { name: "Print preview…" }).waitFor();
  await page.keyboard.press("End");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  await preview.getByRole("img", { name: "Page 2 of 2" }).waitFor();
  await page.waitForSelector('[data-print-command="print"]:enabled');
  const printed = (await page.pdf({ preferCSSPageSize: true })).toString("latin1");
  assert.equal((printed.match(/\/Type\s*\/Page\b/g) || []).length, 2, "printing should contain the two document pages");
  const mediaSizes = (bytes) => [...bytes.matchAll(/\/MediaBox\s*\[\s*0\s+0\s+([\d.]+)\s+([\d.]+)\s*\]/g)]
    .map(([, width, height]) => [Number(width), Number(height)]);
  const printedSizes = mediaSizes(printed);
  const exportedSizes = mediaSizes(pdf);
  assert.equal(printedSizes.length, exportedSizes.length);
  for (const [index, [width, height]] of printedSizes.entries()) {
    assert(Math.abs(exportedSizes[index][0] - width) < 0.75, "printed paper width should match PDF export");
    assert(Math.abs(exportedSizes[index][1] - height) < 0.75, "printed paper height should match PDF export");
  }
  await page.keyboard.press("Escape");
  await preview.waitFor({ state: "hidden" });
  assert.equal(await paperButton.evaluate(button => document.activeElement === button), true);
  assert.equal(await preview.locator("img").count(), 0);
  await page.keyboard.press("Control+p");
  await preview.getByRole("img", { name: "Page 2 of 2" }).waitFor();
  await preview.getByRole("button", { name: "Close" }).click();
  assert.equal(await paperButton.evaluate(button => document.activeElement === button), true);
  await paperButton.click();
  await page.waitForFunction(() => (
    document.querySelector("#paper-layout-mode-button")?.getAttribute("aria-pressed") === "false"
    && !document.querySelector('[data-layer="paper-layout"]')
  ));
}

async function firstBondScreenGeometry(page) {
  return page.evaluate(() => {
    const svg = document.querySelector("#viewer-svg");
    const bond = document.querySelector('[data-role="document-bond"][data-bond-id]');
    if (!svg || !bond) {
      return null;
    }
    const toScreen = (x, y) => {
      const point = svg.createSVGPoint();
      point.x = x;
      point.y = y;
      const transformed = point.matrixTransform(svg.getScreenCTM());
      return { x: transformed.x, y: transformed.y };
    };
    if (bond.tagName.toLowerCase() === "line") {
      const start = toScreen(Number(bond.getAttribute("x1")), Number(bond.getAttribute("y1")));
      const end = toScreen(Number(bond.getAttribute("x2")), Number(bond.getAttribute("y2")));
      return {
        start,
        end,
        center: { x: (start.x + end.x) * 0.5, y: (start.y + end.y) * 0.5 },
      };
    }
    const box = bond.getBBox();
    const start = toScreen(box.x, box.y + box.height * 0.5);
    const end = toScreen(box.x + box.width, box.y + box.height * 0.5);
    return {
      start,
      end,
      center: { x: (start.x + end.x) * 0.5, y: (start.y + end.y) * 0.5 },
    };
  });
}

async function selectionOverlayRoles(page) {
  return page.evaluate(() => [...document.querySelectorAll('#viewer-svg [data-role^="selection-"]')]
    .map((element) => {
      const bounds = element.getBoundingClientRect();
      return {
        role: element.getAttribute("data-role"),
        tag: element.tagName.toLowerCase(),
        fill: element.getAttribute("fill"),
        stroke: element.getAttribute("stroke"),
        strokeWidth: element.getAttribute("stroke-width"),
        screenWidth: bounds.width,
        screenHeight: bounds.height,
      };
    }));
}

function assertBondSelectionDot(roles, label) {
  const dots = roles.filter((entry) => entry.role === "selection-bond-dot");
  assert.equal(dots.length, 1, `${label} should render exactly one selected bond center dot: ${JSON.stringify(roles)}`);
  assert(
    dots.every((dot) => dot.stroke !== "#ffffff" && dot.strokeWidth === "0"),
    `${label} selected bond dot should not paint a white stroke over the bond: ${JSON.stringify(dots)}`,
  );
}

async function verifySelectionOverlayConsistency(page) {
  await drawBondWithMouse(page);
  const geometry = await firstBondScreenGeometry(page);
  assert(geometry, "Could not locate the drawn bond for selection overlay checks.");

  await page.locator('button[data-tool="select"]').click();
  await page.mouse.click(geometry.center.x, geometry.center.y);
  await page.waitForFunction(() => document.querySelector('[data-role="selection-bond-dot"]'));
  const clickRoles = await selectionOverlayRoles(page);
  assert(clickRoles.some((entry) => entry.role === "selection-bond"), `Click-select did not render the bond box: ${JSON.stringify(clickRoles)}`);
  assert(!clickRoles.some((entry) => entry.role === "selection-box"), `Click-select should not render an outer component box: ${JSON.stringify(clickRoles)}`);
  assertBondSelectionDot(clickRoles, "Click-select");

  const margin = 18;
  await page.mouse.move(geometry.start.x - margin, geometry.start.y - margin);
  await page.mouse.down();
  await page.mouse.move(geometry.end.x + margin, geometry.end.y + margin, { steps: 8 });
  await page.mouse.up();
  await page.waitForFunction(() => {
    const { selection } = JSON.parse(window.__chemsemaDebug.state.editorEngine.stateJson());
    return selection.region && selection.nodes.length === 2 && selection.bonds.length === 1
      && document.querySelector('[data-role="selection-bond"]')
      && !document.querySelector('[data-role="selection-bond-dot"]');
  });
  const boxRoles = await selectionOverlayRoles(page);
  const bondBoxes = boxRoles.filter((entry) => entry.role === "selection-bond");
  assert.equal(bondBoxes.length, 1, "A region around one complete bond retains its bond selection box.");
  assert(!boxRoles.some((entry) => entry.role === "selection-box"), "One bond does not add a component selection box.");
  assert(
    bondBoxes[0].screenWidth >= 2.9 && bondBoxes[0].screenHeight >= 2.9,
    "The complete bond's selection box retains the endpoint focus diameter.",
  );
  assert(
    !boxRoles.some((entry) => entry.role === "selection-bond-dot"),
    `Box-selecting a complete molecule should suppress internal bond center dots: ${JSON.stringify(boxRoles)}`,
  );
  const chemistrySummary = (await page.locator("#selection-chemistry-summary").textContent()) || "";
  assert(
    chemistrySummary.includes("C2H6")
      && chemistrySummary.includes("Formula Weight")
      && chemistrySummary.includes("Exact Mass"),
    `Selected molecule did not populate the chemistry summary bar: ${JSON.stringify(chemistrySummary)}`,
  );
}

function makeShortDoubleBondDocument() {
  return {
    format: { name: "chemsema", version: "0.1" },
    document: {
      id: "doc_short_double",
      title: "short double bond",
      page: { width: 220, height: 180, background: "#ffffff" },
    },
    styles: {
      style_molecule_default: {
        kind: "molecule",
        stroke: "#000000",
        strokeWidth: 1,
        fontFamily: "Arial",
        fontSize: 10,
      },
    },
    objects: [{
      id: "obj_molecule_001",
      type: "molecule",
      visible: true,
      zIndex: 10,
      transform: { translate: [0, 0], rotate: 0, scale: [1, 1] },
      styleRef: "style_molecule_default",
      payload: { resourceRef: "mol_001" },
    }],
    resources: {
      mol_001: {
        type: "molecule_fragment2d",
        encoding: "chemsema.molecule.fragment2d",
        data: {
          schema: "chemsema.molecule.fragment2d",
          bbox: [95, 95, 20, 10],
          nodes: [
            { id: "n1", element: "C", atomicNumber: 6, position: [100, 100], charge: 0, numHydrogens: 0 },
            { id: "n2", element: "C", atomicNumber: 6, position: [110, 100], charge: 0, numHydrogens: 0 },
          ],
          bonds: [{ id: "b1", begin: "n1", end: "n2", order: 2 }],
        },
      },
    },
  };
}

function makeExactTieDoubleBondDocument() {
  return {
    format: { name: "chemsema", version: "0.1" },
    document: {
      id: "doc_exact_tie_double",
      title: "exact tie double bond",
      page: { width: 260, height: 220, background: "#ffffff" },
    },
    styles: {
      style_molecule_default: {
        kind: "molecule",
        stroke: "#000000",
        strokeWidth: 1,
        fontFamily: "Arial",
        fontSize: 10,
      },
    },
    objects: [{
      id: "obj_molecule_001",
      type: "molecule",
      visible: true,
      zIndex: 10,
      transform: { translate: [0, 0], rotate: 0, scale: [1, 1] },
      styleRef: "style_molecule_default",
      payload: { resourceRef: "mol_001" },
    }],
    resources: {
      mol_001: {
        type: "molecule_fragment2d",
        encoding: "chemsema.molecule.fragment2d",
        data: {
          schema: "chemsema.molecule.fragment2d",
          bbox: [100, 70, 30, 60],
          nodes: [
            { id: "n1", element: "C", atomicNumber: 6, position: [100, 100], charge: 0, numHydrogens: 0 },
            { id: "n2", element: "C", atomicNumber: 6, position: [130, 100], charge: 0, numHydrogens: 0 },
            { id: "n3", element: "C", atomicNumber: 6, position: [100, 70], charge: 0, numHydrogens: 0 },
            { id: "n4", element: "C", atomicNumber: 6, position: [100, 130], charge: 0, numHydrogens: 0 },
            { id: "n5", element: "C", atomicNumber: 6, position: [130, 70], charge: 0, numHydrogens: 0 },
          ],
          bonds: [
            { id: "b1", begin: "n1", end: "n2", order: 2, double: { placement: "right", frozen: false } },
            { id: "b2", begin: "n1", end: "n3", order: 1 },
            { id: "b3", begin: "n1", end: "n4", order: 1 },
            { id: "b4", begin: "n2", end: "n5", order: 1 },
          ],
        },
      },
    },
  };
}

async function verifyExactTieDoubleBondIncrementalReplacement(page) {
  await page.evaluate((doc) => window.__chemsemaDebug.loadDocumentForTest(doc), makeExactTieDoubleBondDocument());
  await page.waitForFunction(() => document.querySelectorAll('[data-layer="document-content"] [data-bond-id="b1"]').length === 2);
  await page.locator('button[data-bond-type="single"]').click();
  const points = await page.evaluate(() => ({
    start: window.__chemsemaDebug.worldToClient(130, 100),
    end: window.__chemsemaDebug.worldToClient(130, 130),
  }));

  await page.mouse.move(points.start.x, points.start.y);
  await page.mouse.down();
  await page.mouse.move(points.end.x, points.end.y, { steps: 8 });
  await page.mouse.up();
  await page.waitForTimeout(300);

  const result = await page.evaluate(() => {
    const command = JSON.parse(window.__chemsemaDebug.state.editorEngine.lastCommandResultJson?.() || "null");
    const doc = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    const fragment = doc.resources?.mol_001?.data;
    return {
      command,
      bondCount: fragment?.bonds?.length || 0,
      placement: fragment?.bonds?.find((bond) => bond.id === "b1")?.double?.placement || null,
      centralPrimitiveCount: document.querySelectorAll(
        '[data-layer="document-content"] [data-bond-id="b1"]',
      ).length,
    };
  });
  const changedBonds = new Set([
    ...(result.command?.targets?.bonds || []),
    ...(result.command?.updated?.bonds || []),
  ]);
  assert.equal(result.bondCount, 5, `Fourth attachment was not committed: ${JSON.stringify(result)}`);
  assert.equal(result.placement, "left", `Exact tie did not follow the last attachment side: ${JSON.stringify(result)}`);
  assert(changedBonds.has("b1"), `Fourth attachment did not target the center double bond: ${JSON.stringify(result)}`);
  assert.equal(
    result.centralPrimitiveCount,
    2,
    `Incremental render left stale center-double primitives: ${JSON.stringify(result)}`,
  );
}

async function verifyDeleteToolFocusedBondCenter(page) {
  await page.evaluate((doc) => window.__chemsemaDebug.loadDocumentForTest(doc), makeShortDoubleBondDocument());
  await page.waitForFunction(() => document.querySelector('[data-bond-id="b1"]'));
  await page.locator('button[data-tool="delete"]').click();
  const center = await page.evaluate(() => window.__chemsemaDebug.worldToClient(105, 100));

  await page.mouse.move(center.x, center.y);
  await page.mouse.click(center.x, center.y);

  await page.waitForFunction(() => {
    const doc = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return doc.resources?.mol_001?.data?.bonds?.[0]?.order === 1;
  });
  const after = await page.evaluate(() => {
    const doc = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return doc.resources?.mol_001?.data || null;
  });
  assert.equal(after?.nodes?.length, 2, `Delete tool removed the short double bond endpoint: ${JSON.stringify(after)}`);
  assert.equal(after?.bonds?.length, 1, `Delete tool removed the short double bond instead of degrading it: ${JSON.stringify(after)}`);
  assert.equal(after?.bonds?.[0]?.order, 1, `Delete tool did not degrade the focused double bond: ${JSON.stringify(after)}`);
}

async function verifyCopyPasteCut(page) {
  await drawBondWithMouse(page);
  const before = await documentSummary(page);
  await page.keyboard.press("Control+A");
  await page.waitForFunction(() => JSON.parse(window.__chemsemaDebug.state.editorEngine.selectionBoundsJson() || "null"));
  const selected = await documentSummary(page);
  assert(selected.selectionBounds, `Ctrl+A did not create a selection: ${JSON.stringify(selected)}`);

  await page.locator('button[data-command="copy"]').click();
  const copied = await page.evaluate(() => {
    const engine = window.__chemsemaDebug.state.editorEngine;
    return {
      hasClipboard: engine.hasClipboard?.() || false,
      fragmentLength: engine.clipboardSelectionJson?.()?.length || 0,
      documentLength: engine.clipboardDocumentJson?.()?.length || 0,
    };
  });
  assert(copied.hasClipboard && copied.fragmentLength > 20, `Copy did not populate the internal clipboard: ${JSON.stringify(copied)}`);

  await page.locator('button[data-command="paste"]').click();
  await page.waitForFunction((count) => document.querySelectorAll("[data-bond-id]").length > count, before.renderedBonds);
  const pasted = await documentSummary(page);
  assert(pasted.renderedBonds > before.renderedBonds, `Paste did not duplicate the selected structure: ${JSON.stringify({ before, pasted })}`);

  await page.keyboard.press("Control+A");
  try {
    await page.waitForFunction(() => {
      const selection = window.__chemsemaDebug.engineState?.selection || {};
      const selectedCount = (selection.nodes?.length || 0)
        + (selection.bonds?.length || 0)
        + (selection.moleculeObjects?.length || 0)
        + (selection.textObjects?.length || 0)
        + (selection.arrowObjects?.length || 0);
      return selectedCount > 0
        && (document.querySelector('[data-layer="editor-overlay"]')?.childElementCount || 0) > 0;
    });
  } catch (error) {
    const diagnostic = await page.evaluate(() => ({
      activeTool: window.__chemsemaDebug.editorState?.activeTool || null,
      selection: window.__chemsemaDebug.engineState?.selection || null,
      selectionBounds: JSON.parse(window.__chemsemaDebug.state.editorEngine.selectionBoundsJson?.() || "null"),
      overlayChildren: document.querySelector('[data-layer="editor-overlay"]')?.childElementCount || 0,
      lastCommandResult: JSON.parse(window.__chemsemaDebug.state.editorEngine.lastCommandResultJson?.() || "null"),
    }));
    throw new Error(`Ctrl+A after paste did not render the full selection: ${JSON.stringify(diagnostic)}`, { cause: error });
  }
  await page.locator('button[data-command="cut"]').click();
  try {
    await page.waitForFunction(() => document.querySelectorAll("[data-bond-id]").length === 0);
  } catch (error) {
    const diagnostic = await page.evaluate(() => {
      const engine = window.__chemsemaDebug.state.editorEngine;
      return {
        document: JSON.parse(engine.documentJson()),
        selectionBounds: JSON.parse(engine.selectionBoundsJson() || "null"),
        lastCommandResult: JSON.parse(engine.lastCommandResultJson?.() || "null"),
        renderedBonds: document.querySelectorAll("[data-bond-id]").length,
      };
    });
    throw new Error(`Cut did not clear the selected document: ${JSON.stringify(diagnostic)}`, { cause: error });
  }
  const cut = await documentSummary(page);
  assert.equal(cut.renderedBonds, 0, `Cut did not remove selected content: ${JSON.stringify(cut)}`);

  await page.locator('button[data-command="paste"]').click();
  await page.waitForFunction(() => document.querySelectorAll("[data-bond-id]").length > 0);
  const restored = await documentSummary(page);
  assert(restored.renderedBonds > 0, `Paste after cut did not restore content: ${JSON.stringify(restored)}`);
}

async function verifyNestedMixedGroupRendering(page) {
  await drawBondWithMouse(page);
  const viewer = await page.locator("#viewer-container").boundingBox();
  assert(viewer, "Nested group regression could not locate the viewer.");
  const drawArrow = async (from, to, expectedCount) => {
    await page.locator('button[data-tool="arrow"]').click();
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(to.x, to.y, { steps: 8 });
    await page.mouse.up();
    await page.waitForFunction((count) => new Set(
      [...document.querySelectorAll('[data-role="document-graphic"][data-object-id]')]
        .map((element) => element.dataset.objectId)
        .filter(Boolean),
    ).size === count, expectedCount);
  };
  await drawArrow(
    { x: viewer.x + viewer.width * 0.62, y: viewer.y + viewer.height * 0.38 },
    { x: viewer.x + viewer.width * 0.74, y: viewer.y + viewer.height * 0.38 },
    1,
  );
  await page.locator('button[data-tool="select"]').click();
  await page.keyboard.press("Control+A");
  await page.keyboard.press("Control+G");
  await page.waitForFunction(() => document.querySelectorAll('[data-object-type="group"][data-object-id]').length === 1
    && document.querySelectorAll("[data-bond-id]").length === 1);

  await drawArrow(
    { x: viewer.x + viewer.width * 0.62, y: viewer.y + viewer.height * 0.66 },
    { x: viewer.x + viewer.width * 0.74, y: viewer.y + viewer.height * 0.66 },
    2,
  );
  await page.locator('button[data-tool="select"]').click();
  await page.keyboard.press("Control+A");
  await page.keyboard.press("Control+G");
  await page.waitForFunction(() => document.querySelectorAll('[data-object-type="group"][data-object-id]').length === 2
    && document.querySelectorAll('[data-object-type="group"] [data-object-type="group"][data-object-id]').length === 1
    && document.querySelectorAll("[data-bond-id]").length === 1);

  await page.keyboard.press("Control+A");
  await page.keyboard.press("Control+Shift+G");
  await page.waitForFunction(() => document.querySelectorAll('[data-object-type="group"][data-object-id]').length === 1
    && document.querySelectorAll('[data-object-type="group"] [data-object-type="group"][data-object-id]').length === 0
    && document.querySelectorAll("[data-bond-id]").length === 1
    && (document.querySelector('[data-layer="editor-overlay"]')?.childElementCount || 0) > 0);
  await page.keyboard.press("Control+Z");
  await page.waitForFunction(() => document.querySelectorAll('[data-object-type="group"][data-object-id]').length === 2
    && document.querySelectorAll('[data-object-type="group"] [data-object-type="group"][data-object-id]').length === 1
    && document.querySelectorAll("[data-bond-id]").length === 1);
  await page.keyboard.press("Control+Y");
  await page.waitForFunction(() => document.querySelectorAll('[data-object-type="group"][data-object-id]').length === 1
    && document.querySelectorAll('[data-object-type="group"] [data-object-type="group"][data-object-id]').length === 0
    && document.querySelectorAll("[data-bond-id]").length === 1
    && (document.querySelector('[data-layer="editor-overlay"]')?.childElementCount || 0) === 0);
}

async function dispatchImageTransfer(page, eventType, fragment = null) {
  await page.evaluate(async ({ type, fragment }) => {
    const canvas = document.createElement("canvas");
    canvas.width = 2;
    canvas.height = 2;
    const context = canvas.getContext("2d");
    context.fillStyle = "#2574a9";
    context.fillRect(0, 0, 2, 2);
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/png"));
    const file = new File([blob], "regression.png", { type: "image/png" });
    const transfer = new DataTransfer();
    transfer.items.add(file);
    if (fragment) {
      transfer.setData("application/x-chemsema-clipboard+json", JSON.stringify({ chemsemaFragmentJson: fragment }));
    }
    const target = type === "drop" ? document.querySelector("#viewer-container") : document;
    const event = type === "drop"
      ? new DragEvent("drop", {
        bubbles: true,
        cancelable: true,
        dataTransfer: transfer,
        clientX: 500,
        clientY: 400,
      })
      : new ClipboardEvent("paste", {
        bubbles: true,
        cancelable: true,
        clipboardData: transfer,
      });
    target.dispatchEvent(event);
  }, { type: eventType, fragment });
}

async function verifyImageDropAndPaste(page) {
  await dispatchImageTransfer(page, "drop");
  try {
    await page.waitForFunction(() => {
      const engine = window.__chemsemaDebug.state.editorEngine;
      const documentValue = JSON.parse(engine.documentJson());
      return (documentValue.objects || documentValue.entities?.scene || [])
        .some((object) => object.type === "image")
        && window.__chemsemaDebug.editorState?.activeTool === "select"
        && JSON.parse(engine.selectionBoundsJson() || "null");
    });
  } catch (error) {
    const diagnostic = await page.evaluate(() => ({
      drop: window.__chemsemaDebug.lastFileDrop || null,
      activeTool: window.__chemsemaDebug.editorState?.activeTool || null,
      document: JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson()),
      selectionBounds: JSON.parse(
        window.__chemsemaDebug.state.editorEngine.selectionBoundsJson() || "null",
      ),
    }));
    throw new Error(`Dropped image did not become the selected object: ${JSON.stringify(diagnostic)}`, { cause: error });
  }

  const afterDrop = await page.evaluate(() => {
    const documentValue = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return (documentValue.objects || documentValue.entities?.scene || [])
      .filter((object) => object.type === "image").length;
  });
  await dispatchImageTransfer(page, "paste");
  await page.waitForFunction((count) => {
    const documentValue = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return (documentValue.objects || documentValue.entities?.scene || [])
      .filter((object) => object.type === "image").length > count;
  }, afterDrop);

  const afterPaste = await page.evaluate(() => {
    const documentValue = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return (documentValue.objects || documentValue.entities?.scene || [])
      .filter((object) => object.type === "image").length;
  });
  const canvas = await page.locator("#viewer-container").boundingBox();
  assert(canvas, "Viewer container is not visible for context-menu image insertion.");
  await page.mouse.click(canvas.x + canvas.width * 0.72, canvas.y + canvas.height * 0.68, {
    button: "right",
  });
  const insertImage = page.locator(
    '.canvas-context-menu-item[data-canvas-context-command="insert-image"]',
  );
  await insertImage.waitFor();
  const chooserPromise = page.waitForEvent("filechooser");
  await insertImage.click();
  const chooser = await chooserPromise;
  const pngBase64 = await page.evaluate(async () => {
    const imageCanvas = document.createElement("canvas");
    imageCanvas.width = 2;
    imageCanvas.height = 2;
    const context = imageCanvas.getContext("2d");
    context.fillStyle = "#8e44ad";
    context.fillRect(0, 0, 2, 2);
    const blob = await new Promise((resolve) => imageCanvas.toBlob(resolve, "image/png"));
    const bytes = new Uint8Array(await blob.arrayBuffer());
    let binary = "";
    for (const value of bytes) {
      binary += String.fromCharCode(value);
    }
    return btoa(binary);
  });
  await chooser.setFiles({
    name: "context-menu-regression.png",
    mimeType: "image/png",
    buffer: Buffer.from(pngBase64, "base64"),
  });
  await page.waitForFunction((count) => {
    const documentValue = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return (documentValue.objects || documentValue.entities?.scene || [])
      .filter((object) => object.type === "image").length > count;
  }, afterPaste);

  const selectedImage = page.locator(
    '#viewer-container [data-object-id][data-role="document-graphic"]',
  ).last();
  const selectedImageBounds = await selectedImage.boundingBox();
  assert(selectedImageBounds, "Selected image has no rendered bounds for the crop menu.");
  await page.mouse.click(
    selectedImageBounds.x + selectedImageBounds.width * 0.5,
    selectedImageBounds.y + selectedImageBounds.height * 0.5,
    { button: "right" },
  );
  const cropImage = page.locator(
    '.canvas-context-menu-item[data-canvas-context-command="image-crop-dialog"]',
  );
  await cropImage.waitFor();
  await cropImage.click();
  await page.locator(".image-crop-dialog").waitFor();
  await page.locator('.image-crop-dialog input[name="x"]').fill("0");
  await page.locator('.image-crop-dialog input[name="y"]').fill("0");
  await page.locator('.image-crop-dialog input[name="width"]').fill("1");
  await page.locator('.image-crop-dialog input[name="height"]').fill("1");
  await page.locator('.image-crop-dialog button[type="submit"]').click();
  await page.waitForFunction(() => {
    const documentValue = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return (documentValue.objects || documentValue.entities?.scene || []).some(
      (object) => object.type === "image" && object.payload?.imageCrop?.width === 1,
    );
  });
  await page.locator('#viewer-container svg[viewBox="0 0 1 1"] > image').waitFor({ state: "visible" });

  const croppedImageBounds = await page.locator(
    '#viewer-container svg[viewBox="0 0 1 1"][data-object-id]',
  ).boundingBox();
  assert(croppedImageBounds, "Cropped image lost its selectable object identity.");
  await page.mouse.click(
    croppedImageBounds.x + croppedImageBounds.width * 0.5,
    croppedImageBounds.y + croppedImageBounds.height * 0.5,
    { button: "right" },
  );
  const resetCrop = page.locator(
    '.canvas-context-menu-item[data-canvas-context-command="image-crop-reset"]',
  );
  await resetCrop.waitFor();
  assert.equal(await resetCrop.isDisabled(), false, "Reset Image Crop is disabled after cropping.");
  await resetCrop.click();
  await page.waitForFunction(() => {
    const documentValue = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return (documentValue.objects || documentValue.entities?.scene || [])
      .filter((object) => object.type === "image")
      .every((object) => !object.payload?.imageCrop);
  });
}

async function verifyStructuredClipboardAcrossTabs(context, page, errors) {
  await drawBondWithMouse(page);
  await page.keyboard.press("Control+A");
  await page.locator('button[data-command="copy"]').click();
  await page.waitForFunction(async () => (
    (await navigator.clipboard.readText()).includes("<CDXML")
  ));

  const nextPagePromise = context.waitForEvent("page");
  await page.locator('button.icon-button[data-command="new"]').click();
  const nextPage = await nextPagePromise;
  nextPage.setDefaultTimeout(12000);
  capturePageErrors(nextPage, errors);
  await waitForReady(nextPage);
  assert.equal(
    await nextPage.locator("[data-bond-id]").count(),
    0,
    "A new tab unexpectedly inherited the previous tab document.",
  );

  await nextPage.locator('button[data-command="paste"]').click();
  await nextPage.waitForFunction(() => document.querySelectorAll("[data-bond-id]").length > 0);
  await nextPage.close();

  const fragment = await page.evaluate(() => window.__chemsemaDebug.state.editorEngine.clipboardSelectionJson());
  assert.ok(fragment);
  const previewPage = await openViewer(context, errors);
  await dispatchImageTransfer(previewPage, "paste", fragment);
  await previewPage.waitForFunction(() => document.querySelectorAll("[data-bond-id]").length === 1);
  const pasted = await previewPage.evaluate(() => {
    const doc = JSON.parse(window.__chemsemaDebug.state.editorEngine.documentJson());
    return doc.entities.scene.map(object => ({
      type: object.type,
      bonds: doc.resources[object.payload.resourceRef]?.data?.bonds?.length || 0,
    }));
  });
  assert.ok(pasted.every(object => object.type === "molecule"));
  assert.deepEqual(pasted.filter(object => object.bonds > 0), [{ type: "molecule", bonds: 1 }]);
  await previewPage.close();
}

async function verifyDesktopTabDetach(page) {
  const result = await page.evaluate(async () => {
    const [{ createDocumentTabInteractions }, { createUiActionRunner }] = await Promise.all([
      import("./document_tab_interactions.js"),
      import("./ui_action_runner.js"),
    ]);
    const fixture = document.createElement("div");
    fixture.innerHTML = `
      <div data-test-titlebar style="position:fixed;left:0;top:0;width:500px;height:42px"></div>
      <div data-test-tabs>
        <div data-document-tab-id="tab-1" style="width:160px;height:30px">Example</div>
      </div>
    `;
    document.body.appendChild(fixture);
    const root = fixture.querySelector("[data-test-tabs]");
    const titlebar = fixture.querySelector("[data-test-titlebar]");
    const tab = fixture.querySelector("[data-document-tab-id]");
    tab.setPointerCapture = () => {};
    const detached = [];
    const failures = [];
    const interactions = createDocumentTabInteractions({
      root,
      titlebar,
      detachEnabled: () => true,
      uiActions: createUiActionRunner({
        onFailure: (failure) => failures.push(failure.message),
      }),
      closeDocumentTab: async () => {},
      activateDocumentTab: async () => {},
      detachDocumentTab: async (...args) => detached.push(args),
    });
    interactions.bind();
    const dispatch = (type, clientX, clientY) => tab.dispatchEvent(new PointerEvent(type, {
      bubbles: true,
      cancelable: true,
      button: 0,
      pointerId: 7,
      clientX,
      clientY,
      screenX: clientX + 100,
      screenY: clientY + 100,
    }));
    dispatch("pointerdown", 40, 20);
    dispatch("pointermove", 65, 90);
    dispatch("pointerup", 65, 90);
    await new Promise((resolve) => setTimeout(resolve, 0));
    const outcome = {
      detached,
      failures,
      dragging: interactions.isDetaching("tab-1"),
    };
    fixture.remove();
    return outcome;
  });
  assert.deepEqual(result.failures, []);
  assert.equal(result.dragging, false, "Detached-tab drag state was not cleared.");
  assert.equal(result.detached.length, 1, "Desktop tab drag did not request a detached window.");
  assert.equal(result.detached[0][0], "tab-1");
}

async function verifySaveAsFormats(page) {
  await drawBondWithMouse(page);
  await setSaveQueue(page, ["gui-save.ccjs", "gui-export.cdxml", "gui-export.svg", "gui-save-again.ccjz"]);

  await page.locator('button[data-command="save-as"]').click();
  const ccjs = await waitForSaveWrite(page, 0);
  assert.equal(ccjs.name, "gui-save.ccjs");
  const ccjsDocument = JSON.parse(ccjs.text);
  assert.equal(ccjsDocument.format?.version, "0.2", "Save As .ccjs did not write the current ChemSema format.");
  assert(Array.isArray(ccjsDocument.entities?.scene) && ccjsDocument.resources, "Save As .ccjs did not write a ChemSema JSON document.");

  await page.locator('button[data-command="save-as"]').click();
  const cdxml = await waitForSaveWrite(page, 1);
  assert.equal(cdxml.name, "gui-export.cdxml");
  assert(/<CDXML\b/i.test(cdxml.text), "Save As .cdxml did not write CDXML content.");

  await page.locator('button[data-command="save-as"]').click();
  const svg = await waitForSaveWrite(page, 2);
  assert.equal(svg.name, "gui-export.svg");
  assert(/<svg\b/i.test(svg.text), "Save As .svg did not write SVG content.");

  await page.keyboard.press("Control+S");
  const ccjz = await waitForSaveWrite(page, 3);
  assert.equal(ccjz.name, "gui-save-again.ccjz");
  assert(ccjz.byteLength > 100, `Ctrl+S .ccjz save was unexpectedly small: ${JSON.stringify(ccjz)}`);
}

async function createOpenFixture(context, errors) {
  const page = await openViewer(context, errors);
  await drawBondWithMouse(page);
  const documentJson = await page.evaluate(() => window.__chemsemaDebug.state.editorEngine.documentJson());
  await page.close();
  const fixturePath = join(tmpDir, "gui-open-source.ccjs");
  const fixture = JSON.parse(documentJson);
  fixture.document.layout = { ...fixture.document.layout, magnificationPercent: 85 };
  writeFileSync(fixturePath, `${JSON.stringify(fixture, null, 2)}\n`, "utf8");
  return fixturePath;
}

async function verifyOpenButton(context, errors, fixturePath) {
  const page = await openViewer(context, errors);
  const popupPromise = page.waitForEvent("popup", { timeout: 8000 }).catch(() => null);
  const chooserPromise = page.waitForEvent("filechooser");
  await page.locator('button[data-command="open"]').click();
  const chooser = await chooserPromise;
  await chooser.setFiles(fixturePath);
  const popup = await popupPromise;
  const openedPage = popup || page;
  if (popup) {
    capturePageErrors(popup, errors);
    popup.setDefaultTimeout(12000);
  }
  await waitForReady(openedPage);
  await openedPage.waitForFunction(() => document.querySelectorAll("[data-bond-id]").length > 0);
  const opened = await documentSummary(openedPage);
  assert.equal(opened.currentFileName, "gui-open-source.ccjs", `Open did not preserve the file name: ${JSON.stringify(opened)}`);
  assert(opened.renderedBonds > 0 && opened.resourceBonds > 0, `Open did not render the saved document: ${JSON.stringify(opened)}`);
  await openedPage.waitForFunction(() => document.querySelector("#zoom-input")?.value === "85");
  const zoom = openedPage.locator("#zoom-input");
  assert.equal(await zoom.locator("option:checked").textContent(), "85%");
  await openedPage.getByRole("button", { name: "Zoom in", exact: true }).click();
  assert.equal(await zoom.inputValue(), "100");
  assert.equal(await zoom.locator('option[value="85"]').count(), 0);
  await openedPage.close();
  if (popup) {
    await page.close().catch(() => {});
  }
}

async function verifyFilledCurveRendering(page) {
  const svg = await page.evaluate(() => {
    const engine = window.__chemsemaDebug.state.editorEngine;
    engine.loadDocumentCdxml(`<CDXML><colortable><color r="1" g="1" b="1"/>
      <color r="1" g="0.5" b="0"/></colortable><page id="1">
      <curve id="2" CurveType="129" color="3"
        CurvePoints="0 0 10 10 20 10 30 20 40 10 50 0"/>
    </page></CDXML>`);
    return engine.documentSvg();
  });
  assert.match(svg, /<path[^>]+fill="#ff8000"[^>]+stroke="none"/);
}

async function verifyZoomAndStyleMenu(page) {
  await page.locator("#zoom-input").selectOption("150");
  const zoom = await page.locator("#zoom-input").inputValue();
  assert.equal(zoom, "150", "Zoom select did not accept 150%.");

  await page.locator("#document-style-button").click();
  await page.locator('[data-document-style-preset="acs-document-1996"]').click();
  const styleState = await page.evaluate(() => ({
    menuHidden: document.querySelector("#document-style-menu")?.hidden,
    preset: window.__chemsemaDebug?.state?.editorEngine?.documentStylePreset?.() || null,
  }));
  assert.equal(styleState.menuHidden, true, `Style menu did not close after selection: ${JSON.stringify(styleState)}`);
  assert.equal(styleState.preset, "acs-document-1996", `Style preset was not applied: ${JSON.stringify(styleState)}`);
}

async function verifyChemicalPropertyDialog(page) {
  await drawBondWithMouse(page);
  await page.locator('button[data-tool="select"]').click();
  const bond = page.locator("[data-bond-id]").first();
  const box = await bond.boundingBox();
  assert(box, "ChemicalProperty regression could not locate the molecule bond.");
  await page.keyboard.press("Control+A");
  await page.waitForFunction(() => {
    const bounds = window.__chemsemaDebug?.state?.editorEngine?.selectionBoundsJson?.();
    return bounds && JSON.parse(bounds) != null;
  });
  const viewer = await page.locator("#viewer-container").boundingBox();
  assert(viewer, "ChemicalProperty regression could not locate the viewer.");
  await page.mouse.click(viewer.x + 12, viewer.y + 12, { button: "right" });
  const command = page.locator(
    '.canvas-context-menu button[data-canvas-context-command="chemical-property-dialog"]',
  );
  await command.waitFor({ state: "visible" });
  await command.click();

  const dialog = page.locator(".chemical-property-dialog");
  await dialog.waitFor({ state: "visible" });
  await dialog.locator('input[name="value"]').fill("ethane");
  await dialog.locator('input[name="isActive"]').check();
  await dialog.locator('button[type="submit"]').click();
  await page.waitForFunction(() => {
    const properties = window.__chemsemaDebug?.document?.chemicalProperties;
    return Array.isArray(properties)
      && properties.length === 1
      && properties[0]?.propertyType?.code === 1
      && properties[0]?.isActive === true;
  });
  const result = await page.evaluate(() => {
    const documentValue = window.__chemsemaDebug.document;
    const property = documentValue.chemicalProperties[0];
    const display = (documentValue.objects || documentValue.entities?.scene || [])
      .find((object) => object.id === property.displayObjectId);
    return {
      value: display?.payload?.text,
      relation: (documentValue.links || documentValue.relations || []).find(
        (candidate) => candidate.kind === "chemical-property-display",
      ),
    };
  });
  assert.equal(result.value, "ethane");
  assert.equal(result.relation?.endpoints?.length, 2);
}

async function verifyAnnotationDialog(page) {
  const cdxml = `<CDXML BondLength="14.4"><page id="1">
    <fragment id="10"><n id="101" p="80 100"/><n id="102" p="140 100"/><b id="103" B="101" E="102"/></fragment>
    <constraint id="201" ConstraintType="Distance" ConstraintMin="0.5" ConstraintMax="1.5" BasisObjects="101 102">
      <objecttag TagType="Unknown" Name="distance"><t p="110 90"><s>1.0 Å</s></t></objecttag>
    </constraint>
  </page></CDXML>`;
  await page.evaluate(async (source) => {
    const debug = window.__chemsemaDebug;
    await debug.state.editorEngine.loadDocumentCdxml(source);
    await debug.loadDocumentForTest(
      JSON.parse(debug.state.editorEngine.documentJson()),
    );
  }, cdxml);
  await page.locator('button[data-tool="select"]').click();
  const annotationId = await page.evaluate(() => {
    const documentValue = JSON.parse(
      window.__chemsemaDebug.state.editorEngine.documentJson(),
    );
    return (documentValue.objects || documentValue.entities?.scene || [])
      .find((object) => object.type === "constraint")?.id;
  });
  assert(annotationId, "Imported annotation did not create a native constraint object.");
  const annotationPoint = await page.evaluate(
    () => window.__chemsemaDebug.worldToClient(110, 90),
  );
  await page.mouse.click(annotationPoint.x, annotationPoint.y, { button: "right" });
  const propertiesCommand = page.locator(
    '.canvas-context-menu button[data-canvas-context-command="annotation-dialog"]',
  );
  await propertiesCommand.waitFor({ state: "visible" });
  await propertiesCommand.click();

  const dialog = page.locator(".annotation-dialog");
  await dialog.waitFor({ state: "visible" });
  assert.equal(await dialog.locator('select[name="positioningType"]').inputValue(), "auto");
  await dialog.locator('input[name="minimum"]').fill("0.75");
  await dialog.locator('input[name="maximum"]').fill("1.75");
  await dialog.locator('button[type="submit"]').click();
  await page.waitForFunction(() => {
    const documentValue = JSON.parse(
      window.__chemsemaDebug.state.editorEngine.documentJson(),
    );
    return (documentValue.objects || documentValue.entities?.scene || []).some(
      (object) => object.type === "constraint"
        && object.payload?.constraint?.constraintType === "distance"
        && object.payload.constraint.minimum === 0.75
        && object.payload.constraint.maximum === 1.75,
    );
  });
  const result = await page.evaluate(() => {
    const documentValue = JSON.parse(
      window.__chemsemaDebug.state.editorEngine.documentJson(),
    );
    const annotation = (documentValue.objects || documentValue.entities?.scene || []).find(
      (object) => object.type === "constraint",
    );
    return {
      basis: annotation?.payload?.constraint?.basisEntityIds,
      relation: (documentValue.links || documentValue.relations || []).find(
        (candidate) => candidate.kind === "annotation-basis",
      ),
    };
  });
  assert.equal(result.basis?.length, 2);
  assert.equal(result.relation?.endpoints?.length, 3);
}

async function verifyLogicalObjectsDialog(page) {
  await drawBondWithMouse(page);
  await page.locator('button[data-tool="select"]').click();
  await page.keyboard.press("Control+A");
  const viewer = await page.locator("#viewer-container").boundingBox();
  assert(viewer, "Logical object regression could not locate the viewer.");
  await page.mouse.click(viewer.x + 12, viewer.y + 12, { button: "right" });
  const command = page.locator(
    '.canvas-context-menu button[data-canvas-context-command="logical-objects-dialog"]',
  );
  await command.waitFor({ state: "visible" });
  await command.click();

  const dialog = page.locator(".logical-objects-dialog");
  await dialog.waitFor({ state: "visible" });
  await dialog.locator('[data-logical-family="annotation"]').click();
  await dialog.locator("[data-logical-new]").click();
  await dialog.locator('input[name="keyword"]').fill("source");
  await dialog.locator('input[name="content"]').fill("browser regression");
  await dialog.locator('button[type="submit"]').click();
  await page.waitForFunction(() => {
    const documentValue = JSON.parse(
      window.__chemsemaDebug.state.editorEngine.documentJson(),
    );
    return documentValue.logicalObjects?.annotations?.some(
      (annotation) => annotation.keyword === "source"
        && annotation.content === "browser regression"
        && annotation.ownerEntityId,
    );
  });

  await dialog.locator('input[name="content"]').fill("browser regression edited");
  await dialog.locator('button[type="submit"]').click();
  await page.waitForFunction(() => {
    const documentValue = JSON.parse(
      window.__chemsemaDebug.state.editorEngine.documentJson(),
    );
    return documentValue.logicalObjects?.annotations?.length === 1
      && documentValue.logicalObjects.annotations[0].content === "browser regression edited";
  });

  const exported = await page.evaluate(
    () => window.__chemsemaDebug.state.editorEngine.documentCdxml(),
  );
  assert.match(exported, /<annotation\b/);
  assert.match(exported, /Keyword="source"/);
  await dialog.locator("[data-logical-delete]").click();
  await page.waitForFunction(() => {
    const documentValue = JSON.parse(
      window.__chemsemaDebug.state.editorEngine.documentJson(),
    );
    return !documentValue.logicalObjects?.annotations?.length;
  });
  await dialog.locator(".logical-objects-titlebar [data-logical-close]").click();
}

let server = null;
let browser = null;
try {
  mkdirSync(tmpDir, { recursive: true });
  server = await ensureServer();
  browser = await chromium.launch({
    headless: true,
    executablePath: existsSync(edgePath) ? edgePath : undefined,
  });
  const context = await browser.newContext({ acceptDownloads: true, locale: "en-US" });
  await context.grantPermissions(["clipboard-read", "clipboard-write"], {
    origin: new URL(baseUrl).origin,
  });
  await installBrowserMocks(context);
  const errors = [];

  if (!guiCase || guiCase === "workspace") {
    // Keep real modal confirmations and language storage separate from the save picker mocks.
    const workspaceContext = await browser.newContext({ locale: "en-US" });
    try {
      await verifyWorkspace(await openViewer(workspaceContext, errors));
    } finally {
      await workspaceContext.close();
    }
  }
  if (guiCase !== "workspace" && !selectionSummaryOnly && !chemicalPropertyOnly && !annotationOnly && !documentLayoutOnly && !logicalObjectsOnly && !filledCurveOnly) {
    const fixturePath = await createOpenFixture(context, errors);
    await verifyOpenButton(context, errors, fixturePath);

    const exactTiePage = await openViewer(context, errors);
    await verifyExactTieDoubleBondIncrementalReplacement(exactTiePage);
    await exactTiePage.close();
  }

  if (filledCurveOnly) {
    const page = await openViewer(context, errors);
    await verifyFilledCurveRendering(page);
    await page.close();
  } else if (selectionSummaryOnly) {
    const page = await openViewer(context, errors);
    await verifySelectionOverlayConsistency(page);
    await page.close();
  } else if (chemicalPropertyOnly) {
    const page = await openViewer(context, errors);
    await verifyChemicalPropertyDialog(page);
    await page.close();
  } else if (annotationOnly) {
    const page = await openViewer(context, errors);
    await verifyAnnotationDialog(page);
    await page.close();
  } else if (documentLayoutOnly) {
    const fixturePath = await createOpenFixture(context, errors);
    await verifyOpenButton(context, errors, fixturePath);
    const page = await openViewer(context, errors);
    await verifyDocumentLayoutControls(page);
    await page.close();
  } else if (logicalObjectsOnly) {
    const page = await openViewer(context, errors);
    await verifyLogicalObjectsDialog(page);
    await page.close();
  } else if (!exactTieOnly && guiCase !== "workspace") {
    const page = await openViewer(context, errors);
    await verifyCompactDesktopDrawingRail(browser, errors);
    await verifyToolbarAndCursor(page);
    await verifySelectionOverlayConsistency(page);
    await verifyDeleteToolFocusedBondCenter(page);
    await page.close();

    const editPage = await openViewer(context, errors);
    await verifyCopyPasteCut(editPage);
    await editPage.close();

    const groupPage = await openViewer(context, errors);
    await verifyNestedMixedGroupRendering(groupPage);
    await groupPage.close();

    const imagePage = await openViewer(context, errors);
    await verifyImageDropAndPaste(imagePage);
    await imagePage.close();

    const crossTabPage = await openViewer(context, errors);
    await verifyStructuredClipboardAcrossTabs(context, crossTabPage, errors);
    await crossTabPage.close();

    const detachedTabPage = await openViewer(context, errors);
    await verifyDesktopTabDetach(detachedTabPage);
    await detachedTabPage.close();

    const savePage = await openViewer(context, errors);
    await verifySaveAsFormats(savePage);
    await verifyZoomAndStyleMenu(savePage);
    await savePage.close();

    const chemicalPropertyPage = await openViewer(context, errors);
    await verifyChemicalPropertyDialog(chemicalPropertyPage);
    await chemicalPropertyPage.close();

    const annotationPage = await openViewer(context, errors);
    await verifyAnnotationDialog(annotationPage);
    await annotationPage.close();
  }

  assert.equal(errors.length, 0, `GUI regression saw console/page errors:\n${errors.join("\n")}`);
  console.log(guiCase === "workspace" ? "[gui-regression] ok (workspace)" : filledCurveOnly
    ? "[gui-regression] ok (filled CDXML curve)"
    : selectionSummaryOnly
    ? "[gui-regression] ok (selection summary and minimum selection box)"
    : chemicalPropertyOnly
      ? "[gui-regression] ok (ChemicalProperty context menu and kernel dialog)"
      : annotationOnly
        ? "[gui-regression] ok (Geometry/Constraint context menu and kernel dialog)"
      : documentLayoutOnly
        ? "[gui-regression] ok (38 px status bar and document layout controls)"
      : logicalObjectsOnly
        ? "[gui-regression] ok (native logical object manager and CDXML export)"
    : exactTieOnly
      ? "[gui-regression] ok (exact-tie double bond)"
      : "[gui-regression] ok (open, save-as ccjs/cdxml/svg, ctrl+s ccjz, copy/paste/cut, nested mixed grouping, image drop/paste/context-menu, cross-tab structured clipboard, detached desktop tab, toolbar icons, cursors, selection overlay, delete tool, exact-tie double bond, zoom, style, annotation dialog)");
} finally {
  await browser?.close();
  if (server) {
    server.kill();
  }
}

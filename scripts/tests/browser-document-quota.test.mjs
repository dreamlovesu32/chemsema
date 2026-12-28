import assert from "node:assert/strict";
import test from "node:test";
import { createBrowserDocumentTabs } from "../../viewer/browser_document_tabs.js";

test("storage quota fallback keeps unsaved tabs and handles picker and drop", async (t) => {
  const storage = new Map();
  const opened = [];
  const local = [];
  const tabs = [{ id: "original", dirty: true }];
  let active = "original";
  let limit = 150;
  const old = new Map(["window", "localStorage"].map((key) =>
    [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
  t.after(() => {
    for (const [key, descriptor] of old) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor);
      else delete globalThis[key];
    }
  });
  Object.defineProperty(globalThis, "window", { configurable: true, value: {
    location: { href: "http://localhost/viewer/" },
    open(href) {
      const tab = { location: { href }, close() { this.closed = true; } };
      opened.push(tab);
      return tab;
    },
  } });
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
    getItem: (key) => storage.get(key),
    removeItem: (key) => storage.delete(key),
    setItem(key, value) {
      if (value.length > limit) throw new DOMException("quota", "QuotaExceededError");
      storage.set(key, value);
    },
  } });
  const controller = createBrowserDocumentTabs({
    isDesktopShell: () => false,
    appRuntimeReady: async () => {},
    finishActiveTextEditor: async () => {},
    activeDocumentTabIsBlankUntitled: () => false,
    currentDocumentIsDirty: () => true,
    saveActiveDocumentTabState() {},
    documentTabs: tabs,
    getActiveDocumentTabId: () => active,
    setActiveDocumentTabId: (id) => { active = id; },
    activeDocumentTab: () => tabs.find((tab) => tab.id === active),
    createDocumentTab: (id) => ({ id }),
    restoreDocumentTabState: async () => {},
    renderDocumentTabs() {},
    openDocumentFile: async (file) => local.push(file.name),
  });
  const file = (name, size) => ({ name, size, text: async () => {
    assert(size < 10000, "large files should open directly");
    return " ".repeat(size);
  } });
  await controller.openDocumentFileInTab(file("picker.ccjs", 500));
  await controller.openDroppedDocumentFilesInTabs([file("quota.ccjs", 500), file("big.ccjs", 37000000)]);
  assert.equal(opened.length, 1);
  assert.equal(opened[0].closed, true);
  assert.equal(storage.size, 0);
  limit = 0;
  await controller.openDroppedDocumentFilesInTabs([file("full.ccjs", 300)]);
  assert.deepEqual(local, ["picker.ccjs", "quota.ccjs", "big.ccjs", "full.ccjs"]);
  assert.deepEqual(tabs[0], { id: "original", dirty: true });
  assert.deepEqual(tabs.slice(1).map((tab) => tab.id), local);
  limit = 1000;
  await controller.openDocumentFileInTab(file("small.ccjs", 200));
  assert.equal(opened.length, 2);
  assert.equal(storage.size, 1);
  assert.equal(local.length, 4);
});

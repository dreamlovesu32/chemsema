import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { initSync, WasmEngine } from "../../viewer/engine/chemsema_engine.js";
import { TauriEngineSession } from "../../viewer/engine_host.js";

test("chromatography drafts use the local display scale without committing a document", () => {
  initSync({ module: readFileSync(new URL("../../viewer/engine/chemsema_engine_bg.wasm", import.meta.url)) });
  const engine = new WasmEngine();
  try {
    const session = Object.create(TauriEngineSession.prototype);
    session.layoutEngine = engine;
    session.invoke = () => assert.fail("a dialog suggestion must not call the native process");
    const original = engine.documentJson();
    const revision = engine.revision();
    for (const host of [engine, session]) {
      const gel = { unitId: 1, startRange: 100, endRange: 10000, lanes: [{ bands: [] }] };
      const propose = () => host.suggestChromatographyValue("gel", JSON.stringify(gel), 0);
      assert.equal(propose(), 1000);
      gel.lanes[0].bands.push({ value: 1000 });
      const second = propose();
      assert(second > 100 && second < 10000 && second !== 1000);
      gel.startRange = gel.endRange;
      assert.equal(propose(), undefined);
      const tlc = { lanes: [{ spots: [{ rf: 0.5 }, { rf: 0.15 }] }] };
      assert.equal(host.suggestChromatographyValue("tlc", JSON.stringify(tlc), 0), 0.75);
    }
    assert.equal(engine.revision(), revision);
    assert.equal(engine.documentJson(), original);
    assert.equal(engine.canUndo(), false);
  } finally {
    engine.free();
  }
});

import test from "node:test";
import assert from "node:assert/strict";
import { createSmilesDialogHost } from "../../viewer/smiles_dialog_host.js";

function setup() {
  const calls = [], notices = [], applied = [];
  const host = createSmilesDialogHost({
    root: null,
    commandEngine: {
      async executeCommand(command) {
        calls.push(command);
        if (command.smiles === "C1CC") throw new Error("Unclosed ring");
        return { changed: true, revision: 1 };
      },
    },
    onApply: result => applied.push(result),
  });
  const paste = (readText, isCurrent = () => true) =>
    host.paste({ x: 11, y: 22 }, { readText, isCurrent, notify: message => notices.push(message) });
  return { paste, calls, notices, applied };
}

test("paste SMILES preserves direction markers and commits once at the requested point", async () => {
  const { paste, calls, notices, applied } = setup();
  const smiles = "F/C(Cl)=C(I)\\Br";
  assert.equal(await paste(async () => " " + smiles + "\r\n"), true);
  assert.deepEqual(calls, [{ type: "paste-smiles", smiles, x: 11, y: 22, meta: { source: "paste-smiles" } }]);
  assert.deepEqual(applied, [{ changed: true, revision: 1 }]);
  assert.deepEqual(notices, []);
});

test("paste SMILES reports empty, multiline, inaccessible and invalid clipboard text", async () => {
  const { paste, calls, notices, applied } = setup();
  for (const input of [" ", "CC\nCN", "C1CC"]) assert.equal(await paste(() => input), false);
  assert.equal(await paste(() => { throw new Error("Denied"); }), false);
  assert.equal(calls.length, 1);
  assert.equal(notices.length, 4);
  assert.deepEqual(notices.slice(-2), ["Unclosed ring", "Denied"]);
  assert.deepEqual(applied, []);
});

test("a pending clipboard read cannot paste into a different document", async () => {
  const { paste, calls, notices } = setup();
  let current = true;
  const result = paste(async () => "CCC", () => current);
  current = false;
  assert.equal(await result, false);
  assert.deepEqual(calls, []);
  assert.deepEqual(notices, []);
});

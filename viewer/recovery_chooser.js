export function chooseRecoverySession(fileName, sessions, discard = null) {
  const drafts = fileName === null;
  return new Promise(resolve => {
    const dialog = document.createElement("dialog");
    dialog.className = "recovery-chooser";
    dialog.setAttribute("aria-labelledby", "recovery-title");
    const title = document.createElement("h2");
    title.className = "unsaved-changes-title";
    title.id = "recovery-title";
    title.textContent = drafts ? "Recover drafts" : "Restore unsaved edits?";
    const message = document.createElement("p");
    message.className = "unsaved-changes-message";
    message.textContent = drafts ? "Select a draft to open in a new tab. Your current drawing will stay open." : `Unsaved edits match “${fileName}”. The browser cannot verify the folder. Open the original to leave these edits untouched.`;
    const list = document.createElement("div");
    list.className = "recovery-choices";
    const original = document.createElement("button");
    original.type = "button";
    original.textContent = drafts ? "Cancel" : "Open original";
    original.autofocus = true;
    original.addEventListener("click", () => dialog.close());
    list.append(original);
    const rows = new Map();
    sessions.forEach(({ started, detail, count, legacy, sourceName }, index) => {
      const button = document.createElement("button");
      button.type = "button";
      const when = started ? new Date(started).toLocaleString() : legacy ? "Older edits without a file name" : "Earlier session";
      button.textContent = `Restore · ${sourceName ? sourceName + " · " : ""}${when} · ${count} edit${count === 1 ? "" : "s"}${detail ? " · " + detail : ""}`;
      button.addEventListener("click", () => dialog.close(String(index)));
      list.append(button);
      rows.set(index, button);
    });
    dialog.append(title, message, list);
    if (drafts && discard) {
      const manage = document.createElement("label");
      manage.className = "draft-management";
      const toggle = document.createElement("input");
      toggle.type = "checkbox";
      manage.append(toggle, "Show discard buttons");
      dialog.append(manage);
      toggle.addEventListener("change", () => {
        list.querySelectorAll(".discard-draft").forEach(button => button.remove());
        if (!toggle.checked) return;
        for (const [index, row] of rows) {
          const remove = document.createElement("button");
          remove.className = "discard-draft";
          remove.type = "button";
          remove.textContent = "Discard this draft…";
          const label = row.textContent.slice("Restore · ".length);
          remove.setAttribute("aria-label", "Discard " + label);
          remove.addEventListener("click", async () => {
            if (!window.confirm(`Discard this draft permanently? This cannot be undone. Original files will not be changed.\n\n${label}`)) return;
            toggle.disabled = true;
            remove.disabled = true;
            row.disabled = true;
            try {
              await discard(index);
              rows.delete(index);
              row.remove();
              remove.remove();
              if (!rows.size) dialog.close();
              else original.focus();
            } catch (error) {
              window.alert(error.message);
              dialog.close();
            } finally {
              toggle.disabled = false;
            }
          });
          row.after(remove);
        }
      });
    }
    dialog.addEventListener("close", () => {
      dialog.remove();
      resolve(dialog.returnValue === "" ? null : Number(dialog.returnValue));
    }, { once: true });
    document.body.append(dialog);
    dialog.showModal();
  });
}

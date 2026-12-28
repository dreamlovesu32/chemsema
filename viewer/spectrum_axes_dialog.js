const fields = [
  { key: "xType", label: "X axis units", options: "xTypes" },
  { key: "xAxisLabel", label: "X axis label" },
  { key: "xLow", label: "First X value", numeric: true },
  { key: "xSpacing", label: "X interval", numeric: true },
  { key: "yType", label: "Y axis units", options: "yTypes" },
  { key: "yAxisLabel", label: "Y axis label" },
  { key: "yLow", label: "Y offset", numeric: true },
  { key: "yScale", label: "Y scale", numeric: true },
];

export function editSpectrumAxes(spec, apply) {
  const id = "spectrum-axes-properties";
  if (!spec?.axes || document.getElementById(id)) return Promise.resolve(false);

  const dialog = document.createElement("dialog");
  dialog.id = id;
  dialog.className = "spectrum-axes-dialog";
  dialog.setAttribute("aria-labelledby", `${id}-title`);
  dialog.addEventListener("keydown", (event) => event.stopPropagation());

  const form = document.createElement("form");
  const title = document.createElement("h2");
  title.id = `${id}-title`;
  title.className = "numeric-dialog-title";
  title.textContent = "Spectrum Axes";
  form.append(title);
  const controls = document.createElement("fieldset");
  controls.className = "spectrum-axes-fields";
  for (const { key, label, options, numeric } of fields) {
    const row = document.createElement("label");
    const input = options ? document.createElement("select") : document.createElement("input");
    input.name = key;
    if (options) {
      for (const { value, label: caption } of spec[options]) {
        input.add(new Option(caption, value));
      }
    } else if (numeric) {
      input.type = "number";
      input.step = "any";
      input.required = true;
    }
    input.value = spec.axes[key];
    row.append(label, input);
    controls.append(row);
  }
  const error = document.createElement("p");
  error.setAttribute("role", "alert");
  error.hidden = true;
  form.addEventListener("input", () => { error.hidden = true; });
  const actions = document.createElement("div");
  actions.className = "numeric-dialog-actions";
  const cancel = document.createElement("button");
  cancel.type = "button";
  cancel.textContent = "Cancel";
  cancel.addEventListener("click", () => dialog.close());
  const submit = document.createElement("button");
  submit.type = "submit";
  submit.textContent = "Apply";
  actions.append(cancel, submit);
  form.append(controls, error, actions);
  dialog.append(form);

  return new Promise((resolve) => {
    let changed = false;
    let applying = false;
    dialog.addEventListener("cancel", (event) => {
      if (applying) event.preventDefault();
    });
    dialog.addEventListener("close", () => {
      dialog.remove();
      resolve(changed);
    }, { once: true });
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      if (applying) return;
      const axes = Object.fromEntries(fields.map(({ key, numeric }) => {
        const input = form.elements.namedItem(key);
        return [key, numeric ? input.valueAsNumber : input.value];
      }));
      if (fields.every(({ key }) => axes[key] === spec.axes[key])) {
        dialog.close();
        return;
      }
      applying = true;
      controls.disabled = submit.disabled = cancel.disabled = true;
      try {
        changed = await apply(axes);
        if (changed) {
          dialog.close();
          return;
        }
        error.textContent = "Enter axis values with a nonzero X interval and Y scale.";
      } catch (failure) {
        console.error("Unable to apply spectrum axes", failure);
        error.textContent = "The spectrum axes could not be saved.";
      } finally {
        applying = false;
        controls.disabled = submit.disabled = cancel.disabled = false;
      }
      error.hidden = false;
    });
    document.body.append(dialog);
    dialog.showModal();
  });
}

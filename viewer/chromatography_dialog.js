const positiveNumber = { type: "number", min: Number.MIN_VALUE };
const fraction = { type: "number", min: 0, max: 1 };

function button(text, action) {
  const element = document.createElement("button");
  element.type = "button";
  element.textContent = text;
  element.addEventListener("click", action);
  return element;
}

function fieldset(name) {
  const group = document.createElement("fieldset");
  const legend = document.createElement("legend");
  legend.textContent = name;
  group.append(legend);
  return group;
}

function field(group, record, key, name, settings = {}) {
  const label = document.createElement("label");
  const input = document.createElement("input");
  const { type = "checkbox", optional, min, max, fallback } = settings;
  input.type = type;
  if (type === "checkbox") {
    input.checked = record[key] ?? fallback ?? false;
  } else {
    const value = record[key] ?? fallback ?? "";
    input.value = type === "color" && /^#[0-9a-f]{3}$/i.test(value)
      ? value.replace(/[0-9a-f]/gi, digit => digit + digit)
      : value;
  }
  if (type === "number") {
    input.step = "any";
    input.required = !optional;
    if (min !== undefined) input.min = String(min);
    if (max !== undefined) input.max = String(max);
    if (optional) input.placeholder = "Automatic";
  }
  input.addEventListener("input", () => {
    if (type === "checkbox") {
      record[key] = input.checked;
    } else if (type === "text" || type === "color") {
      record[key] = input.value;
    } else if (optional && input.value === "") {
      delete record[key];
    } else {
      record[key] = input.valueAsNumber;
    }
  });
  label.append(name, input);
  group.append(label);
}

function plateFields(group, plate, isGel) {
  field(group, plate, "showBorders", "Show borders");
  if (isGel) {
    field(group, plate, "showScale", "Show scale");
    field(group, plate, "transparent", "Transparent background");
    field(group, plate, "labelText", "Scale label", { type: "text" });
    field(group, plate, "labelSize", "Label size (pt)", positiveNumber);
    field(group, plate, "startRange", "Start value", { type: "number" });
    field(group, plate, "endRange", "End value", { type: "number" });
  } else {
    field(group, plate, "showOrigin", "Show origin");
    field(group, plate, "showSolventFront", "Show solvent front");
    field(group, plate, "showSideTicks", "Show side ticks");
    field(group, plate, "originFraction", "Origin fraction", fraction);
    field(group, plate, "solventFrontFraction", "Solvent front fraction", fraction);
  }
}

function laneFields(group, lane, isGel) {
  field(group, lane, "visible", "Show lane", { fallback: true });
  if (isGel) {
    field(group, lane, "labelText", "Lane label", { type: "text" });
  } else {
    field(group, lane, "offset", "Horizontal position (0–1)", { ...fraction, optional: true });
  }
}

function markFields(group, mark, isGel, defaultColor) {
  field(group, mark, "visible", isGel ? "Show band" : "Show spot", { fallback: true });
  field(group, mark, isGel ? "showValue" : "showRf", isGel ? "Show value" : "Show Rf");
  field(group, mark, isGel ? "value" : "rf", isGel ? "Value" : "Rf",
    isGel ? { type: "number" } : fraction);
  field(group, mark, "width", "Width (pt)", { ...positiveNumber, optional: !isGel });
  field(group, mark, "height", "Height (pt)", { ...positiveNumber, optional: !isGel });
  field(group, mark, "color", isGel ? "Band color" : "Spot color", {
    type: "color", fallback: defaultColor,
  });
  field(group, mark, "alpha", "Opacity (0–1)", { ...fraction, fallback: 1 });
}

export function editChromatographyProperties(spec, apply, suggestValue) {
  const id = "chromatography-properties";
  if (!spec?.data || document.getElementById(id)) return Promise.resolve(false);

  const draft = structuredClone(spec.data);
  const isGel = spec.kind === "gel";
  const marksKey = isGel ? "bands" : "spots";
  const markName = isGel ? "band" : "spot";
  const dialog = document.createElement("dialog");
  dialog.id = id;
  dialog.className = "chromatography-dialog";
  dialog.addEventListener("keydown", (event) => event.stopPropagation());
  const title = document.createElement("h2");
  title.id = `${id}-title`;
  title.className = "numeric-dialog-title";
  title.textContent = spec.title;
  dialog.setAttribute("aria-labelledby", title.id);
  const form = document.createElement("form");
  const content = document.createElement("div");
  content.className = "chromatography-fields";
  const plate = fieldset("Plate");
  plateFields(plate, draft, isGel);
  const lanes = document.createElement("div");
  const error = document.createElement("p");
  error.className = "chromatography-error";
  error.setAttribute("role", "alert");
  error.hidden = true;
  form.addEventListener("input", () => { error.hidden = true; });

  function renderLanes(focusLane, focusMark) {
    lanes.replaceChildren();
    let nextFocus;
    for (const [laneIndex, lane] of draft.lanes.entries()) {
      const group = fieldset(`Lane ${laneIndex + 1}`);
      laneFields(group, lane, isGel);
      const controls = document.createElement("div");
      controls.className = "chromatography-lane-actions";
      if (isGel) {
        for (const [offset, name] of [[-1, "Move lane left"], [1, "Move lane right"]]) {
          const destination = laneIndex + offset;
          const move = button(name, () => {
            draft.lanes.splice(laneIndex, 1);
            draft.lanes.splice(destination, 0, lane);
            renderLanes(destination);
          });
          move.disabled = destination < 0 || destination >= draft.lanes.length;
          controls.append(move);
        }
      }
      controls.append(button("Remove lane", () => {
        draft.lanes.splice(laneIndex, 1);
        renderLanes(Math.min(laneIndex, draft.lanes.length - 1));
      }));
      group.append(controls);
      const marks = lane[marksKey] ??= [];
      for (const [markIndex, mark] of marks.entries()) {
        const row = fieldset(`${isGel ? "Band" : "Spot"} ${markIndex + 1}`);
        markFields(row, mark, isGel, spec.defaultMarkColor);
        row.append(button(`Remove ${markName}`, () => {
          marks.splice(markIndex, 1);
          renderLanes(laneIndex, Math.min(markIndex, marks.length - 1));
        }));
        if (laneIndex === focusLane && markIndex === focusMark) nextFocus = row.querySelector("input");
        group.append(row);
      }
      group.append(button(`Add ${markName}`, () => {
        const value = suggestValue(spec.kind, draft, laneIndex);
        if (!Number.isFinite(value)) {
          error.textContent = isGel
            ? "Enter different start and end values and check the band values before adding a band."
            : "Enter a valid Rf for each spot before adding another spot.";
          error.hidden = false;
          return;
        }
        const mark = structuredClone(spec.markTemplate);
        mark[isGel ? "value" : "rf"] = value;
        marks.push(mark);
        renderLanes(laneIndex, marks.length - 1);
      }));
      if (laneIndex === focusLane && !nextFocus) nextFocus = group.querySelector("input");
      lanes.append(group);
    }
    if (focusLane !== undefined) {
      error.hidden = true;
      (nextFocus ?? addLane).focus();
    }
  }

  const addLane = button("Add lane", () => {
    draft.lanes.push(structuredClone(spec.laneTemplate));
    renderLanes(draft.lanes.length - 1);
  });
  renderLanes();
  content.append(plate, lanes, addLane);
  const actions = document.createElement("div");
  actions.className = "numeric-dialog-actions";
  const cancel = button("Cancel", () => dialog.close());
  const submit = document.createElement("button");
  submit.type = "submit";
  submit.textContent = "Apply";
  actions.append(cancel, submit);
  form.append(title, content, error, actions);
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
      if (JSON.stringify(draft) === JSON.stringify(spec.data)) {
        dialog.close();
        return;
      }
      applying = true;
      submit.disabled = true;
      cancel.disabled = true;
      content.inert = true;
      try {
        changed = await apply(draft);
        if (changed) {
          dialog.close();
          return;
        }
        error.textContent = isGel
          ? "Use distinct range boundaries and keep band values within the range."
          : "Keep the origin and solvent front fractions below 1 in total, and use lane positions and Rf values from 0 to 1.";
      } catch (failure) {
        console.error("Unable to apply chromatography properties", failure);
        error.textContent = "The properties could not be saved.";
      } finally {
        applying = false;
        submit.disabled = false;
        cancel.disabled = false;
        content.inert = false;
      }
      error.hidden = false;
    });
    document.body.append(dialog);
    dialog.showModal();
  });
}

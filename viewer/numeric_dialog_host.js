export function createNumericDialogHost({ root = document.body, engine, commandEngine, onApply } = {}) {
  return {
    async choose(kind) {
      const targetEngine = engine?.();
      if (!targetEngine?.selectionNumericDialogJson || !targetEngine?.applySelectionNumericDialogJson) {
        return false;
      }
      const payload = JSON.parse(await targetEngine.selectionNumericDialogJson(kind));
      const dialog = new NumericDialog({
        root,
        payload,
        apply: async (value) => {
          const payloadJson = JSON.stringify({
            kind: payload.kind,
            value,
          });
          const result = commandEngine?.executeEngineCommand
            ? await commandEngine.executeEngineCommand(
              {
                type: "apply-selection-numeric",
                payload: {
                  kind: payload.kind,
                  value,
                },
              },
              () => targetEngine.applySelectionNumericDialogJson(payloadJson),
            )
            : { changed: !!(await targetEngine.applySelectionNumericDialogJson(payloadJson)) };
          const changed = !!result.changed;
          if (changed) {
            await onApply?.(result);
          }
          return changed;
        },
      });
      return dialog.open();
    },
    async choosePayload(payload, apply) {
      const dialog = new NumericDialog({
        root,
        payload,
        apply,
      });
      return dialog.open();
    },
  };
}

export function numericDialogMarkup(payload = {}) {
  const field = payload.field || {};
  const title = payload.title || "Value";
  const fieldLabel = field.label || "Value";
  const unitOptions = field.units?.length > 1 ? field.units : null;
  const unitControl = unitOptions
    ? '<select name="unit" aria-label="Unit">' + unitOptions.map((unit) =>
      '<option value="' + escapeHtml(unit) + '"' + (unit === field.unit ? ' selected' : '') + '>' +
      escapeHtml(unit) + '</option>').join("") + '</select>'
    : '<em>' + escapeHtml(field.unit || "") + '</em>';
  const value = field.preservePrecision ? field.value : formatFieldValue(field.value, field.inputMode);
  return `
    <div class="desktop-modal-window-drag-strip" data-desktop-window-drag-region aria-hidden="true"></div>
    <div class="numeric-dialog-backdrop" data-numeric-dialog-close></div>
    <form class="numeric-dialog-panel" role="dialog" aria-modal="true" aria-label="${escapeHtml(title)}">
      <div class="numeric-dialog-title" data-desktop-window-drag-region>${escapeHtml(title)}</div>
      <label class="numeric-dialog-field">
        <span>${escapeHtml(fieldLabel)}</span>
        <input name="value" aria-label="${escapeHtml(fieldLabel)}" type="text" inputmode="${escapeHtml(field.inputMode || "decimal")}" value="${escapeHtml(value)}">
        ${unitControl}
      </label>
      <div class="numeric-dialog-actions">
        <button type="button" data-numeric-dialog-close>Cancel</button>
        <button type="submit">Apply</button>
      </div>
    </form>
  `;
}

class NumericDialog {
  constructor({ root, payload, apply }) {
    this.root = root;
    this.payload = payload || {};
    this.apply = apply;
  }

  open() {
    document.querySelector(".numeric-dialog")?.remove();
    return new Promise((resolve) => {
      this.resolve = resolve;
      this.backdrop = document.createElement("div");
      this.backdrop.className = "numeric-dialog";
      this.backdrop.innerHTML = numericDialogMarkup(this.payload);
      this.root.appendChild(this.backdrop);
      this.bind();
      this.backdrop.querySelector("input")?.focus?.({ preventScroll: true });
      this.backdrop.querySelector("input")?.select?.();
    });
  }

  bind() {
    const field = this.payload.field;
    const selector = this.backdrop.querySelector('select[name="unit"]');
    if (selector && field?.unitValues && field.value !== "" && field.unit) {
      const input = this.backdrop.querySelector('input[name="value"]');
      const hint = document.createElement("div");
      hint.className = "numeric-unit-hint";
      hint.setAttribute("role", "status");
      selector.closest("label").after(hint);
      let previous = selector.value;
      let edited = false;
      const describe = () => {
        hint.textContent = edited
          ? "The selected unit applies to the number you entered."
          : "Changing the unit converts the current quantity.";
      };
      describe();
      input.addEventListener("input", () => {
        edited = true;
        describe();
      });
      selector.addEventListener("change", () => {
        if (!edited) {
          const next = selector.value === field.unit ? field.value : field.unitValues[selector.value];
          if (typeof next !== "string") {
            selector.value = previous;
            hint.textContent = "This value cannot be converted. The previous unit was kept.";
            return;
          }
          input.value = next;
        }
        previous = selector.value;
        describe();
      });
    }
    this.backdrop.addEventListener("contextmenu", (event) => {
      if (!event.target.closest("input, textarea, select, [contenteditable=true]")) {
        event.preventDefault();
      }
    });
    this.backdrop.addEventListener("click", (event) => {
      if (event.target.closest("[data-numeric-dialog-close]")) {
        this.close(false);
      }
    });
    this.backdrop.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        this.close(false);
      }
    });
    this.backdrop.querySelector("form").addEventListener("submit", (event) => {
      event.preventDefault();
      void this.submit();
    });
  }

  async submit() {
    const input = this.backdrop.querySelector("input");
    const unit = this.backdrop.querySelector('select[name="unit"]')?.value ?? this.payload.field?.unit;
    const rawValue = String(input?.value || "").trim();
    const value = rawValue === "" && this.payload.field?.allowEmpty
      ? ""
      : this.payload.field?.inputMode === "text"
        ? rawValue
        : Number(rawValue);
    try {
      if (typeof value === "number" && !Number.isFinite(value)) {
        throw new Error("A finite number is required.");
      }
      const changed = await this.apply(this.payload.field?.preservePrecision ? rawValue : value, unit);
      this.close(changed);
    } catch {
      input?.classList.add("is-invalid");
      input?.focus?.();
    }
  }

  close(result) {
    this.backdrop?.remove();
    this.resolve?.(result);
  }
}

function formatNumber(value) {
  const number = Number(value);
  return Number.isFinite(number) ? String(Math.round(number * 1000) / 1000) : "";
}

function formatFieldValue(value, inputMode) {
  return inputMode === "text" ? String(value ?? "") : formatNumber(value);
}

function escapeHtml(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

export function createDocumentPrintPreview(preparePages) {
  const dialog = document.getElementById("document-print-preview");
  const viewport = dialog.querySelector(".document-print-pages");
  const print = dialog.querySelector('[data-print-command="print"]');
  const close = dialog.querySelector('[data-print-command="close"]');
  const status = dialog.querySelector(".document-print-status");
  const pageCount = dialog.querySelector(".document-print-page-count");
  const pageSize = document.createElement("style");
  const imageUrls = [];
  let returnFocus = null;
  let activeRequest = 0;

  function clearPages() {
    viewport.replaceChildren();
    for (const url of imageUrls.splice(0)) URL.revokeObjectURL(url);
    pageSize.remove();
    print.disabled = true;
    pageCount.textContent = "";
  }

  function dismiss() {
    dialog.close();
    activeRequest += 1;
    clearPages();
    const target = returnFocus;
    returnFocus = null;
    target?.focus();
  }

  close.addEventListener("click", dismiss);
  dialog.addEventListener("cancel", (event) => {
    event.preventDefault();
    dismiss();
  });
  print.addEventListener("click", () => window.print());
  dialog.addEventListener("keydown", (event) => {
    event.stopPropagation();
    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "p") {
      event.preventDefault();
      if (!print.disabled && !event.repeat) window.print();
    }
  });

  return async function openDocumentPrintPreview(trigger = document.activeElement) {
    if (dialog.open || returnFocus) return false;
    returnFocus = trigger;
    const request = ++activeRequest;
    status.hidden = false;
    status.textContent = "Preparing pages…";
    dialog.showModal();
    try {
      const pages = await preparePages();
      if (!dialog.open || activeRequest !== request) return false;
      if (!pages.length) throw new Error("There are no pages to print.");
      const { widthPt, heightPt } = pages[0];
      if (!Number.isFinite(widthPt) || !Number.isFinite(heightPt) || widthPt <= 0 || heightPt <= 0) {
        throw new Error("The document has an invalid paper size.");
      }
      pageSize.textContent = '@page { size: ' + widthPt + 'pt ' + heightPt + 'pt; margin: 0; }';
      document.head.append(pageSize);
      const images = pages.map((page, index) => {
        const image = new Image();
        image.className = "document-print-page";
        image.alt = "Page " + (index + 1) + " of " + pages.length;
        const url = URL.createObjectURL(new Blob([page.svg], { type: "image/svg+xml" }));
        imageUrls.push(url);
        image.src = url;
        return image;
      });
      viewport.append(...images);
      await Promise.all(images.map((image) => image.decode()));
      if (!dialog.open || activeRequest !== request) return false;
      viewport.scrollTop = 0;
      status.hidden = true;
      pageCount.textContent = pages.length === 1 ? "1 page" : pages.length + " pages";
      print.disabled = false;
      return true;
    } catch (error) {
      if (!dialog.open || activeRequest !== request) return false;
      clearPages();
      status.textContent = error instanceof Error ? error.message : "Could not prepare print preview.";
      return false;
    }
  };
}

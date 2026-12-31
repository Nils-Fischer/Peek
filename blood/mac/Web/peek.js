// Typeset math once all parts are in. The renderer emits \( \) and \[ \];
// notebook outputs may also carry $$…$$ or \begin{…} environments.
// Then tell the web view that the page is painted (when the first part has
// math, the renderer leaves this to us, so Quick Look shows no raw TeX). The
// token, from this script's tag, names the document.
const peekScript = document.currentScript;
const token = peekScript?.dataset.token ?? "";
// The standalone HTML uses the browser's default for missing local images.
if (location.protocol === "peek:") {
  const placeholder = new URL("missing-image.svg", peekScript.src).href;
  document.addEventListener("error", ({ target: image }) => {
    // currentSrc: the candidate that failed may come from srcset, while
    // src is already the placeholder.
    if (!(image instanceof HTMLImageElement) || image.currentSrc === placeholder) return;
    image.removeAttribute("srcset");
    if (image.parentElement?.matches("picture")) {
      for (const source of image.parentElement.querySelectorAll(":scope > source")) {
        source.removeAttribute("srcset");
      }
    }
    image.src = placeholder;
  }, true);
}
document.addEventListener("DOMContentLoaded", () => {
  if (typeof renderMathInElement === "function") {
    const env = (name) => ({ left: `\\begin{${name}}`, right: `\\end{${name}}`, display: true });
    renderMathInElement(document.body, {
      delimiters: [
        { left: "\\[", right: "\\]", display: true },
        { left: "\\(", right: "\\)", display: false },
        { left: "$$", right: "$$", display: true },
        ...["equation", "equation*", "align", "align*", "gather", "gather*", "CD"].map(env),
      ],
      throwOnError: false,
    });
  }
  const host = window.webkit?.messageHandlers?.peek;
  host?.postMessage(`parsed:${token}`);
  requestAnimationFrame(() => setTimeout(() => host?.postMessage(`shown:${token}`)));
});

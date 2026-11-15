// Typeset math once all parts are in. The renderer emits \( \) and \[ \];
// notebook outputs may also carry $$…$$ or \begin{…} environments.
// Then tell the web view that the page is painted (when the first part has
// math, the renderer leaves this to us, so Quick Look shows no raw TeX). The
// token, from this script's tag, names the document.
const token = document.currentScript?.dataset.token ?? "";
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

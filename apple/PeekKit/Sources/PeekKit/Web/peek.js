// Typeset math after load. The renderer emits \( \) and \[ \]; notebook
// outputs may also carry $$…$$ or \begin{…} environments.
document.addEventListener("DOMContentLoaded", () => {
  if (typeof renderMathInElement !== "function") return;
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
});

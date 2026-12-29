// Draws the Mermaid blocks of a page in the colors of palette.css, and again when the reader's
// system changes between light and dark. A page without such a block does not load Mermaid.
(() => {
  const drawings = [...document.querySelectorAll("code.language-mermaid")].map((code) => {
    const place = document.createElement("div");
    place.className = "diagram";
    code.closest("pre").replaceWith(place);
    return { source: code.textContent, place };
  });
  if (drawings.length === 0) return;

  // Mermaid computes with colors and does not know light-dark().
  const probe = document.body.appendChild(document.createElement("span"));
  probe.hidden = true;
  const color = (name) => {
    probe.style.color = `var(${name})`;
    return getComputedStyle(probe).color;
  };

  const draw = async () => {
    const style = getComputedStyle(document.body);
    mermaid.initialize({
      startOnLoad: false,
      flowchart: {
        // On a phone a drawing scrolls and keeps the size of its words.
        useMaxWidth: false,
        wrappingWidth: 320,
        subGraphTitleMargin: { top: 4, bottom: 28 },
      },
      theme: "base",
      themeVariables: {
        fontFamily: style.fontFamily,
        fontSize: "16px",
        background: color("--color-surface"),
        primaryColor: color("--color-surface-alt"),
        primaryTextColor: color("--color-text"),
        primaryBorderColor: color("--color-text-muted"),
        lineColor: color("--color-text-muted"),
        textColor: color("--color-text"),
        clusterBkg: color("--color-surface"),
        clusterBorder: color("--color-separator"),
        edgeLabelBackground: color("--color-surface"),
      },
    });
    for (const [number, { source, place }] of drawings.entries()) {
      place.innerHTML = (await mermaid.render(`diagram-${number}`, source)).svg;
    }
  };

  const script = document.createElement("script");
  script.src = `${path_to_root}mermaid.min.js`;
  script.onload = async () => {
    // Mermaid measures the words, so their typeface has to be there.
    await Promise.all([document.fonts.load("16px 'New Computer Modern Sans'"), document.fonts.ready]);
    await draw();
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", draw);
  };
  document.head.append(script);
})();

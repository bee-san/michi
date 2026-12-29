// Runs before the page is drawn, so that it never flashes in the wrong look or
// in other colours than the last time. The look is kept in this browser: a
// phone and a PC can differ.
(() => {
  const system = matchMedia("(prefers-color-scheme: dark)");
  const root = document.documentElement;
  const chosen = () => {
    const look = localStorage.getItem("michi-look");
    return look === "light" || look === "dark" ? look : "system";
  };
  let worn;
  /** The ground of app.css, so that nobody has to ask for it: right after a change of
   * colours, that would work out the look of the whole page once more. */
  const OWN = { light: "#e6eaef", dark: "#121418" };
  /** The page of a title wears its cover, and begins with what the last one had. The
   * others have the colours that app.css begins with. */
  const kept = () => location.pathname !== "/" && new URLSearchParams(location.search).has("title") && "michi-colours";
  const apply = () => {
    const look = chosen();
    root.dataset.theme = look === "system" ? (system.matches ? "dark" : "light") : look;
    // The bar of a phone around the page.
    document.querySelector("meta[name=theme-color]").content = worn?.[root.dataset.theme].ground ?? OWN[root.dataset.theme];
  };
  /** The colours from the API, `{ light, dark }`, as the variables of app.css, or
   * null for those that it begins with. */
  const wear = (colours) => {
    if (!colours) {
      for (const name of Object.keys(worn?.light ?? {})) root.style.removeProperty(`--${name.replace("_", "-")}`);
      worn = null;
      return apply();
    }
    for (const [name, light] of Object.entries(colours.light)) root.style.setProperty(`--${name.replace("_", "-")}`, `light-dark(${light}, ${colours.dark[name]})`);
    if (kept()) localStorage.setItem(kept(), JSON.stringify(colours));
    worn = colours;
    apply();
  };
  system.addEventListener("change", apply);
  // Another tab changed it.
  addEventListener("storage", apply);
  window.look = {
    chosen,
    wear,
    choose(look) {
      localStorage.setItem("michi-look", look);
      apply();
    },
  };
  try {
    wear(kept() && JSON.parse(localStorage.getItem(kept())));
  } catch {
    // Nothing kept, or by another version: app.css has colours of its own.
    apply();
  }
})();

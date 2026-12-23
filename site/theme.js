// Resolve the appearance before the stylesheet loads, even if the scanner fails to load.
(() => {
  const key = "llm-guard.theme";
  const system = matchMedia("(prefers-color-scheme: dark)");
  const root = document.documentElement;
  const chrome = document.querySelector('meta[name="theme-color"]');
  let choice;
  try {
    const saved = localStorage.getItem(key);
    if (saved === "dark" || saved === "light") choice = saved;
  } catch {
    // Storage can be blocked. Keep the choice in memory for this page.
  }

  function apply() {
    const theme = choice ?? (system.matches ? "dark" : "light");
    root.dataset.theme = theme;
    chrome.content = theme === "dark" ? "#0b1014" : "#f6faf9";
    const button = document.getElementById("theme");
    if (button) {
      button.title = theme === "dark" ? "Switch to light theme" : "Switch to dark theme";
      button.setAttribute("aria-label", button.title);
      button.hidden = false;
    }
  }

  apply();
  system.addEventListener("change", apply);
  document.addEventListener("DOMContentLoaded", () => {
    apply();
    document.getElementById("theme").addEventListener("click", () => {
      choice = root.dataset.theme === "dark" ? "light" : "dark";
      apply();
      try {
        localStorage.setItem(key, choice);
      } catch {
        // The current page still uses the selected theme.
      }
    });
  });
})();

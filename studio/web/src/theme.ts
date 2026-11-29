export type Theme = "light" | "dark";
const KEY = "ff-theme";

const dark = () => window.matchMedia("(prefers-color-scheme: dark)");

function apply(t: Theme): Theme {
  document.documentElement.dataset["theme"] = t;
  return t;
}

/** The stored choice, else the system's; follows the system while nothing is stored. */
export function initTheme(): Theme {
  const stored = localStorage.getItem(KEY);
  if (stored === "light" || stored === "dark") return apply(stored);
  const q = dark();
  q.addEventListener("change", (e) => {
    if (localStorage.getItem(KEY) === null) apply(e.matches ? "dark" : "light");
  });
  return apply(q.matches ? "dark" : "light");
}

/** Flip the theme and remember it. */
export function toggleTheme(): Theme {
  const next: Theme = document.documentElement.dataset["theme"] === "dark" ? "light" : "dark";
  localStorage.setItem(KEY, next);
  return apply(next);
}

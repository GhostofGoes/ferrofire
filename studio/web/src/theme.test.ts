import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { initTheme, toggleTheme } from "./theme";

type Listener = (e: { matches: boolean }) => void;
let listeners: Listener[] = [];
const system = (dark: boolean) =>
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: dark && q.includes("dark"),
    addEventListener: (_: string, l: Listener) => listeners.push(l),
  }));

beforeEach(() => {
  localStorage.clear();
  listeners = [];
  delete document.documentElement.dataset["theme"];
});
afterEach(() => vi.unstubAllGlobals());

const attr = () => document.documentElement.dataset["theme"];

describe("theme", () => {
  it("follows prefers-color-scheme when no choice is stored", () => {
    system(true);
    expect(initTheme()).toBe("dark");
    expect(attr()).toBe("dark");
    listeners.forEach((l) => l({ matches: false })); // the system flips
    expect(attr()).toBe("light");
    delete document.documentElement.dataset["theme"];
    system(false);
    expect(initTheme()).toBe("light");
  });

  it("uses the stored choice over the system", () => {
    system(true);
    localStorage.setItem("ff-theme", "light");
    expect(initTheme()).toBe("light");
    expect(attr()).toBe("light");
    expect(listeners).toEqual([]);
  });

  it("stops following the system once a choice is stored", () => {
    system(false);
    initTheme();
    toggleTheme();
    listeners.forEach((l) => l({ matches: false }));
    expect(attr()).toBe("dark");
  });

  it("toggle stores ff-theme and sets data-theme", () => {
    system(false);
    initTheme();
    expect(toggleTheme()).toBe("dark");
    expect(localStorage.getItem("ff-theme")).toBe("dark");
    expect(attr()).toBe("dark");
    expect(toggleTheme()).toBe("light");
    expect(localStorage.getItem("ff-theme")).toBe("light");
    expect(attr()).toBe("light");
  });
});

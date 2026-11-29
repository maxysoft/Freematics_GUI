import { describe, it, expect, vi } from "vitest";

describe("greet", () => {
  it("returns hello", async () => {
    vi.resetModules();
    const { greet } = await import("./main");
    expect(greet()).toBe("hello");
  });
});

describe("app version", () => {
  it("shows the package.json version in the footer", async () => {
    vi.resetModules();
    document.body.innerHTML = '<div id="app"></div>';
    await import("./main");
    expect(document.querySelector(".app-footer")?.textContent).toContain(`v${__APP_VERSION__}`);
    expect(__APP_VERSION__).toMatch(/^\d+\.\d+\.\d+/);
  });
});

describe("app root", () => {
  it("renders an h1 containing Freematics into #app", async () => {
    vi.resetModules();
    document.body.innerHTML = '<div id="app"></div>';
    await import("./main");
    const h1 = document.querySelector("h1");
    expect(h1?.textContent).toContain("Freematics");
  });
});

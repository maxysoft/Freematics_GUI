import { describe, it, expect, beforeEach, vi } from "vitest";
import { listenFlashProgress, isFlashProgress } from "./events";

interface TauriEventGlobal {
  event: {
    listen: ReturnType<typeof vi.fn>;
  };
}

function setTauri(t: TauriEventGlobal | null): void {
  Object.defineProperty(window, "__TAURI__", {
    value: t,
    configurable: true,
    writable: true,
  });
}

describe("events helpers", () => {
  beforeEach(() => {
    setTauri(null);
  });

  describe("isFlashProgress", () => {
    it("accepts well-formed payload", () => {
      expect(isFlashProgress({ percentage: 42, stage: "writing" })).toBe(true);
    });
    it("rejects missing fields", () => {
      expect(isFlashProgress({ percentage: 42 })).toBe(false);
      expect(isFlashProgress({ stage: "x" })).toBe(false);
      expect(isFlashProgress(null)).toBe(false);
    });
  });

  describe("listenFlashProgress", () => {
    it("calls tauri listen and wires callback, returns unsubscribe", async () => {
      const unlisten = vi.fn();
      const listen = vi.fn().mockResolvedValue(unlisten);
      setTauri({ event: { listen } });

      const cb = vi.fn();
      const unsub = listenFlashProgress(cb);

      await new Promise((r) => setTimeout(r, 0));
      expect(listen).toHaveBeenCalledWith(
        "flash://progress",
        expect.any(Function)
      );

      const handler = listen.mock.calls[0][1];
      handler({ payload: { percentage: 50, stage: "erasing" } });
      expect(cb).toHaveBeenCalledWith({ percentage: 50, stage: "erasing" });

      unsub();
      expect(unlisten).toHaveBeenCalled();
    });

    it("ignores malformed payloads", async () => {
      const unlisten = vi.fn();
      const listen = vi.fn().mockResolvedValue(unlisten);
      setTauri({ event: { listen } });

      const cb = vi.fn();
      const unsub = listenFlashProgress(cb);
      await new Promise((r) => setTimeout(r, 0));

      const handler = listen.mock.calls[0][1];
      handler({ payload: { percentage: "x" } });
      expect(cb).not.toHaveBeenCalled();
      unsub();
    });

    it("returns no-op unsubscribe when tauri absent", () => {
      setTauri(null);
      const unsub = listenFlashProgress(() => {});
      expect(typeof unsub).toBe("function");
      expect(() => unsub()).not.toThrow();
    });
  });
});

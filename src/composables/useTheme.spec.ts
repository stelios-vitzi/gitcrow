import { describe, expect, it } from "vitest";
import { effectiveIsDark } from "./useTheme";

describe("effectiveIsDark", () => {
  it("respects explicit light and dark", () => {
    expect(effectiveIsDark("light", true)).toBe(false);
    expect(effectiveIsDark("dark", false)).toBe(true);
  });

  it("uses prefersDark when system", () => {
    expect(effectiveIsDark("system", true)).toBe(true);
    expect(effectiveIsDark("system", false)).toBe(false);
  });
});

import { describe, expect, it } from "vitest";

import { decideCheck, updateAvailableText } from "./updatePolicy";

describe("decideCheck", () => {
  it("checks whenever the build is configured", () => {
    expect(decideCheck(true, true)).toBe("check");
    expect(decideCheck(true, false)).toBe("check");
  });

  it("stays silent on unconfigured silent checks", () => {
    expect(decideCheck(false, true)).toBe("skip");
  });

  it("tells the user on unconfigured manual checks", () => {
    expect(decideCheck(false, false)).toBe("notConfigured");
  });
});

describe("updateAvailableText", () => {
  it("names the version without a leading v", () => {
    expect(updateAvailableText("1.2.0")).toBe("Tabula 1.2.0 is available");
    expect(updateAvailableText("v1.2.0")).toBe("Tabula 1.2.0 is available");
  });
});

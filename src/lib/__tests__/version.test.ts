import { describe, expect, it } from "vitest";
import { APP_VERSION, IS_DEV_VERSION, isDevelopmentVersion } from "../version";

describe("开发阶段版本约束", () => {
  it("当前版本号低于 1.0.0", () => {
    expect(IS_DEV_VERSION).toBe(true);
    expect(APP_VERSION.startsWith("0.")).toBe(true);
  });

  it("1.0.0 及以上不算开发阶段版本", () => {
    expect(isDevelopmentVersion("v0.10.4")).toBe(true);
    expect(isDevelopmentVersion("0.99.99")).toBe(true);
    expect(isDevelopmentVersion("1.0.0")).toBe(false);
    expect(isDevelopmentVersion("v1.2.3")).toBe(false);
  });
});

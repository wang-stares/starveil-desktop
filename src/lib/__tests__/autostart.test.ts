import { describe, expect, it } from "vitest";
import { parseAutostartPreference } from "../autostart";

describe("开机自启动偏好", () => {
  it("从未设置时默认开启", () => {
    expect(parseAutostartPreference(null)).toBe(true);
  });

  it("明确关闭后保持关闭，开启后保持开启", () => {
    expect(parseAutostartPreference("0")).toBe(false);
    expect(parseAutostartPreference("1")).toBe(true);
  });
});

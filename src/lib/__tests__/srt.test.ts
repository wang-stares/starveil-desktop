import { describe, expect, it } from "vitest";
import { parseSrt, toSrt } from "../srt";

const SAMPLE = `1
00:00:01,000 --> 00:00:03,500
你好，星幕
Hello, StarVeil

2
00:00:04,200 --> 00:00:06,000
第二句字幕
`;

describe("SRT", () => {
  it("parses bilingual cues into text + text2", () => {
    const caps = parseSrt(SAMPLE);
    expect(caps).toHaveLength(2);
    expect(caps[0]).toMatchObject({ start: 1, end: 3.5, text: "你好，星幕", text2: "Hello, StarVeil" });
    expect(caps[1]).toMatchObject({ start: 4.2, end: 6, text: "第二句字幕" });
    expect(caps[1].text2 ?? "").toBe("");
  });

  it("ignores malformed blocks and keeps valid ones", () => {
    const caps = parseSrt("garbage\n\n1\n00:00:05,000 --> 00:00:04,000\nend before start\n\n2\n00:00:07,000 --> 00:00:08,000\nok");
    expect(caps).toHaveLength(1);
    expect(caps[0].text).toBe("ok");
  });

  it("round-trips through toSrt", () => {
    const caps = parseSrt(SAMPLE);
    const out = toSrt(caps);
    expect(out).toContain("00:00:01,000 --> 00:00:03,500");
    expect(out).toContain("你好，星幕");
    expect(out).toContain("Hello, StarVeil");
    const again = parseSrt(out).map(({ id: _id, ...rest }) => rest);
    expect(again).toEqual(caps.map(({ id: _id, ...rest }) => rest));
  });
});

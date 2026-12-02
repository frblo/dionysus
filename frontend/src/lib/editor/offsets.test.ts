import { describe, expect, it } from "vitest";
import { utf16ToUtf8Offset, utf8ToUtf16Offset } from "./offsets";

// ASCII (1 byte), Swedish letters (2 bytes), en dash (3 bytes) and an emoji
// (4 bytes, a surrogate pair in UTF-16).
const text = "INT. KÖK – NATT\n\nÅSA 🎬\nHej då!\n";

/** Every UTF-16 offset that falls on a code point boundary, paired with its byte offset. */
function boundaries(s: string): [utf16: number, utf8: number][] {
  const result: [number, number][] = [[0, 0]];
  let utf16 = 0;
  let utf8 = 0;
  for (const ch of s) {
    utf16 += ch.length;
    utf8 += new TextEncoder().encode(ch).length;
    result.push([utf16, utf8]);
  }
  return result;
}

describe("offset conversion", () => {
  it("converts UTF-16 offsets to UTF-8 byte offsets", () => {
    expect(utf16ToUtf8Offset(text, 0)).toBe(0);
    expect(utf16ToUtf8Offset(text, 5)).toBe(5); // "INT. "
    expect(utf16ToUtf8Offset(text, 7)).toBe(8); // after "Ö"
    expect(utf16ToUtf8Offset(text, 10)).toBe(13); // after "–"
    expect(utf16ToUtf8Offset(text, text.length)).toBe(
      new TextEncoder().encode(text).length,
    );
  });

  it("round-trips at every character boundary", () => {
    for (const [utf16, utf8] of boundaries(text)) {
      expect(utf16ToUtf8Offset(text, utf16)).toBe(utf8);
      expect(utf8ToUtf16Offset(text, utf8)).toBe(utf16);
    }
  });

  it("counts an emoji as 2 UTF-16 units and 4 bytes", () => {
    const start = text.indexOf("🎬");
    const bytes = utf16ToUtf8Offset(text, start);
    expect(utf16ToUtf8Offset(text, start + 2)).toBe(bytes + 4);
    expect(utf8ToUtf16Offset(text, bytes + 4)).toBe(start + 2);
  });

  it("counts a lone surrogate as 3 bytes (U+FFFD), like wasm-bindgen", () => {
    const s = "a\uD800b";
    expect(utf16ToUtf8Offset(s, 2)).toBe(4);
    expect(utf8ToUtf16Offset(s, 4)).toBe(2);
  });
});

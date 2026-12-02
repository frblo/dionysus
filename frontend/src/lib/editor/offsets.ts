// Rustwell reports source positions (`data-start` / `data-end`) as UTF-8 byte
// offsets, while JS strings and CodeMirror use UTF-16 code unit offsets.
//
// Assumptions this relies on:
// - wasm-bindgen passes JS strings to Rust using `TextEncoder`, so encoding
//   with it here yields exactly the bytes rustwell saw. This includes lone
//   surrogates, which both encode as U+FFFD.
// - Byte offsets from rustwell always fall on character boundaries (they are
//   Rust `str` indices), so slicing the bytes never splits a character.
// - The offsets index into the exact string passed to `generate_html`, with no
//   normalisation (e.g. BOM or `\r\n` stripping) on the Rust side.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Converts a UTF-16 offset in `text` to the corresponding UTF-8 byte offset. */
export function utf16ToUtf8Offset(text: string, pos: number): number {
  return encoder.encode(text.slice(0, pos)).length;
}

/** Converts a UTF-8 byte offset in `text` to the corresponding UTF-16 offset. */
export function utf8ToUtf16Offset(text: string, byteOffset: number): number {
  return decoder.decode(encoder.encode(text).subarray(0, byteOffset)).length;
}

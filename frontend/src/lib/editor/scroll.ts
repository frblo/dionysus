import { utf16ToUtf8Offset } from "$lib/editor/offsets";

/**
 * Scrolls the preview to the element corresponding to `pos`, a UTF-16 offset
 * into `source` (the text the preview was generated from).
 */
export function scrollPreviewToPos(
  pos: number,
  source: string,
  previewEl: HTMLElement,
  scrollBehavior: ScrollLogicalPosition,
) {
  const newline = source.indexOf("\n", pos);
  const lineEnd = newline === -1 ? source.length : newline;
  const target = utf16ToUtf8Offset(source, lineEnd);

  const elements = previewEl.querySelectorAll<HTMLElement>("[data-start]");

  let best: HTMLElement | null = null;
  let bestStart = -1;

  for (const el of elements) {
    const start = parseInt(el.dataset.start!);
    if (start <= target && start >= bestStart) {
      bestStart = start;
      best = el;
    }
  }

  best?.scrollIntoView({ behavior: "smooth", block: scrollBehavior });
}

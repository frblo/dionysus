<script lang="ts">
  import { onMount, onDestroy, untrack } from "svelte";

  import { preview, converterReady } from "$lib/state/preview.svelte";
  import { get_css } from "$lib/converter/pkg/converter";
  import { scrollPreviewToPos } from "$lib/editor/scroll";
  import { utf8ToUtf16Offset } from "$lib/editor/offsets";
  import { editor } from "$lib/state/editor.svelte";

  let styleEl: Element;
  let previewEl = $state(<HTMLElement | null>null);

  onMount(async () => {
    styleEl = document.createElement("style");
    await converterReady;
    styleEl.textContent = get_css();
    document.head.appendChild(styleEl);
  });

  onDestroy(() => styleEl?.remove());

  $effect(() => {
    if (previewEl) {
      preview.scrollTick;
      // Only re-run on explicit scroll requests, not on every regeneration
      // (which would scroll on remote changes too).
      untrack(() =>
        scrollPreviewToPos(
          preview.targetPos,
          preview.source,
          previewEl!,
          preview.scrollBehavior,
        ),
      );
    }
  });
</script>

<!-- Not a critical function, more important to look clean. -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={previewEl}
  class="w-full h-full border-none bg-white overflow-y-auto text-black"
  onclick={(e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-start]");
    if (!el) return;
    const byteOffset = parseInt(el.dataset.start!);
    editor.scrollToPos(utf8ToUtf16Offset(preview.source, byteOffset));
  }}
>
  {@html preview.html}
</div>

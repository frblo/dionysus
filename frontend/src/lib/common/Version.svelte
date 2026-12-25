<script lang="ts">
  import { commitUrl, releaseUrl, shortCommit, version } from "$lib/version";

  let { class: className = "text-xs text-gray-500" }: { class?: string } =
    $props();

  const linkClass =
    "underline decoration-dotted underline-offset-2 hover:text-gray-300";
</script>

<span class="font-mono {className}">
  {#if releaseUrl}
    <a href={releaseUrl} target="_blank" rel="noreferrer" class={linkClass}>
      {version}
    </a>
  {:else}
    {version}
  {/if}
  {#if shortCommit}
    {" "}
    ({#if commitUrl}
      <a href={commitUrl} target="_blank" rel="noreferrer" class={linkClass}>
        {shortCommit}
      </a>
    {:else}
      {shortCommit}
    {/if})
  {/if}
</span>

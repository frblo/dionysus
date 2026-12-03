<script lang="ts">
  import { goto } from "$app/navigation";
  import Header from "$lib/common/Header.svelte";
  import Sidebar from "$lib/common/Sidebar.svelte";
  import type { RoomRole } from "$lib/api/generated/RoomRole";
  import type { PageData } from "./$types";

  let { data }: { data: PageData } = $props();

  // Mirrors `RoomRole::includes` on the backend.
  const RANK: Record<RoomRole, number> = { viewer: 0, editor: 1, owner: 2 };

  const preview = $derived(data.preview);
  const alreadyHasAccess = $derived(
    preview?.current_role != null &&
      RANK[preview.current_role] >= RANK[preview.role],
  );

  let pending = $state(false);
  let errorMessage = $state("");

  async function join() {
    pending = true;
    errorMessage = "";

    const response = await fetch(`/api/rooms/join/${data.token}`, {
      method: "POST",
      credentials: "include",
    });

    if (response.ok) {
      const roomId: string = await response.json();
      await goto(`/document/${roomId}`);
    } else if (response.status === 404) {
      errorMessage = "This invite link is no longer valid.";
    } else {
      errorMessage = "Failed to join. Please try again.";
    }

    pending = false;
  }
</script>

<Header title="Invite"></Header>

<div class="flex flex-1 h-[calc(100vh-64px)] overflow-hidden">
  <Sidebar />

  <main class="flex-1 overflow-auto bg-[#1e1e1e] p-6">
    <div class="max-w-md text-sm text-gray-300">
      {#if !preview}
        <p>This invite link is invalid or has been disabled.</p>
        <p class="text-xs text-gray-500 mt-2">
          Ask the person who shared it for a new link.
        </p>
      {:else if alreadyHasAccess}
        <p>
          You already have access to
          <span class="font-semibold">{preview.room_name}</span>
          as <span class="uppercase">{preview.current_role}</span>.
        </p>
        <a
          href={`/document/${preview.room_id}`}
          class="inline-block mt-4 px-3 py-1.5 rounded bg-blue-600/80 hover:bg-blue-500 text-white text-xs"
        >
          Open screenplay
        </a>
      {:else}
        <p>
          You've been invited to
          <span class="font-semibold">{preview.room_name}</span>
          as <span class="uppercase">{preview.role}</span>.
        </p>
        {#if errorMessage}
          <p class="text-red-400 text-xs mt-3">{errorMessage}</p>
        {/if}
        <button
          class="mt-4 px-3 py-1.5 rounded bg-blue-600/80 hover:bg-blue-500 text-white text-xs disabled:opacity-50"
          disabled={pending}
          onclick={join}
        >
          {pending ? "Joining…" : "Join"}
        </button>
      {/if}
    </div>
  </main>
</div>

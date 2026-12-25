<script lang="ts">
  import Modal from "$lib/common/Modal.svelte";
  import { GalleryModals, galleryState } from "$lib/state/gallery.svelte";
  import type { RoomMember } from "$lib/api/generated/RoomMember";
  import type { RoomRole } from "$lib/api/generated/RoomRole";
  import type { Candidate } from "$lib/api/generated/rooms/members/Candidate";
  import type { RoomInvite } from "$lib/api/generated/rooms/invites/RoomInvite";
  import { debounce } from "$lib/utils/debounce";

  const ROLES: RoomRole[] = ["viewer", "editor", "owner"];
  const LINK_ROLES: RoomRole[] = ["viewer", "editor"];

  let members = $state<RoomMember[]>([]);
  let searchInput = $state("");
  let searchResults = $state<Candidate[]>([]);
  let selectedRole = $state<Record<string, RoomRole>>({});
  let invites = $state<RoomInvite[]>([]);
  let copiedRole = $state<RoomRole | null>(null);
  let errorMessage = $state("");

  function closeShareModal() {
    galleryState.modalOpen = GalleryModals.None;
    searchInput = "";
    searchResults = [];
    copiedRole = null;
    errorMessage = "";
  }

  async function loadMembers() {
    const response = await fetch(
      `/api/rooms/members/${galleryState.targetedId}`,
      { credentials: "include" },
    );
    if (response.ok) {
      members = await response.json();
    }
  }

  const runSearch = debounce(async (q: string) => {
    if (q.trim().length < 3) {
      searchResults = [];
      return;
    }
    const response = await fetch(
      `/api/rooms/members_search/${galleryState.targetedId}?q=${encodeURIComponent(q)}`,
      { credentials: "include" },
    );
    searchResults = response.ok ? await response.json() : [];
  }, 300);

  function onSearchInput() {
    runSearch(searchInput);
  }

  $effect(() => {
    if (galleryState.modalOpen === GalleryModals.Share) {
      loadMembers();
      loadInvites();
    }
  });

  async function loadInvites() {
    const response = await fetch(
      `/api/rooms/invites/${galleryState.targetedId}`,
      { credentials: "include" },
    );
    if (response.ok) {
      invites = await response.json();
    }
  }

  function inviteFor(role: RoomRole): RoomInvite | undefined {
    return invites.find((i) => i.role === role);
  }

  function inviteUrl(invite: RoomInvite): string {
    return `${location.origin}/join/${invite.token}`;
  }

  let copiedTimeout: ReturnType<typeof setTimeout> | undefined;

  async function copyInvite(invite: RoomInvite) {
    await navigator.clipboard.writeText(inviteUrl(invite));
    copiedRole = invite.role;
    clearTimeout(copiedTimeout);
    copiedTimeout = setTimeout(() => (copiedRole = null), 2000);
  }

  // Creates the link for `role`, or replaces it if one exists.
  async function resetInvite(role: RoomRole) {
    if (
      inviteFor(role) &&
      !confirm(`Reset the ${role} link? The current link will stop working.`)
    ) {
      return;
    }
    errorMessage = "";

    const response = await fetch(
      `/api/rooms/invites/${galleryState.targetedId}/${role}`,
      { method: "PUT", credentials: "include" },
    );

    if (response.ok) {
      copiedRole = null;
      await loadInvites();
    } else {
      errorMessage = "Failed to create link.";
    }
  }

  async function disableInvite(role: RoomRole) {
    if (!confirm(`Disable the ${role} link? It will stop working.`)) {
      return;
    }
    errorMessage = "";

    const response = await fetch(
      `/api/rooms/invites/${galleryState.targetedId}/${role}`,
      { method: "DELETE", credentials: "include" },
    );

    if (response.ok) {
      await loadInvites();
    } else {
      errorMessage = "Failed to disable link.";
    }
  }

  async function addMember(userId: string) {
    errorMessage = "";
    const role = selectedRole[userId] ?? "viewer";

    const response = await fetch(
      `/api/rooms/members/${galleryState.targetedId}`,
      {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ user_id: userId, role }),
      },
    );

    if (response.ok) {
      searchResults = searchResults.filter((c) => c.id !== userId);
      await loadMembers();
    } else {
      errorMessage = "Failed to add member.";
    }
  }

  async function removeMember(userId: string) {
    errorMessage = "";

    const response = await fetch(
      `/api/rooms/members/${galleryState.targetedId}/${userId}`,
      { method: "DELETE", credentials: "include" },
    );

    if (response.ok) {
      await loadMembers();
    } else {
      errorMessage = "Failed to remove member.";
    }
  }
</script>

{#if galleryState.modalOpen === GalleryModals.Share}
  <Modal title="Share screenplay" closeModal={closeShareModal}>
    {#if errorMessage}
      <p class="text-red-400 text-xs mb-3">{errorMessage}</p>
    {/if}

    <div class="mb-4">
      <h3 class="text-xs uppercase text-gray-500 mb-2">Members</h3>
      {#if members.length === 0}
        <p class="text-xs text-gray-500">No members yet.</p>
      {/if}
      <ul class="space-y-1">
        {#each members as member (member.user_id)}
          <li class="flex items-center justify-between text-xs text-gray-300">
            <span class="font-mono truncate">{member.display_name}</span>
            <span class="flex items-center gap-2 shrink-0">
              <span class="uppercase text-gray-500">{member.role}</span>
              <button
                class="text-red-400 hover:text-red-300"
                onclick={() => removeMember(member.user_id)}
              >
                Remove
              </button>
            </span>
          </li>
        {/each}
      </ul>
    </div>

    <div>
      <h3 class="text-xs uppercase text-gray-500 mb-2">Add someone</h3>
      <input
        type="text"
        placeholder="Search by email (3+ characters)"
        bind:value={searchInput}
        oninput={onSearchInput}
        class="w-full px-3 py-2 rounded border border-gray-600 bg-[#1e1e1e] text-gray-200 text-sm placeholder-gray-500 focus:outline-none focus:border-gray-400 mb-2"
      />
      <p class="text-[10px] text-gray-500 mb-2">
        Type the start of their email. Only people who have logged in with a
        verified email can be found.
      </p>
      <ul class="space-y-1 max-h-40 overflow-auto">
        {#each searchResults as candidate (candidate.id)}
          <li
            class="flex items-center justify-between text-xs text-gray-300 gap-2"
          >
            <span class="font-mono truncate">
              {candidate.display_name}
              <span class="text-gray-500">· {candidate.masked_email}</span>
            </span>
            <span class="flex items-center gap-1 shrink-0">
              <select
                class="px-1 py-0.5 rounded border border-gray-600 bg-[#252526] text-gray-200 text-xs"
                bind:value={selectedRole[candidate.id]}
              >
                {#each ROLES as role}
                  <option value={role}>{role}</option>
                {/each}
              </select>
              <button
                class="px-2 py-0.5 rounded bg-blue-600/80 hover:bg-blue-500 text-white text-xs"
                onclick={() => addMember(candidate.id)}
              >
                Add
              </button>
            </span>
          </li>
        {/each}
      </ul>
    </div>

    <div class="mt-4">
      <h3 class="text-xs uppercase text-gray-500 mb-2">Invite links</h3>
      <ul class="space-y-1">
        {#each LINK_ROLES as role (role)}
          {@const invite = inviteFor(role)}
          <li class="flex items-center justify-between text-xs text-gray-300">
            <span class="uppercase text-gray-500">{role}</span>
            <span class="flex items-center gap-2 shrink-0">
              {#if invite}
                <button
                  class="text-blue-400 hover:text-blue-300"
                  onclick={() => copyInvite(invite)}
                >
                  {copiedRole === role ? "Copied!" : "Copy link"}
                </button>
                <button
                  class="text-gray-400 hover:text-gray-300"
                  onclick={() => resetInvite(role)}
                >
                  Reset
                </button>
                <button
                  class="text-red-400 hover:text-red-300"
                  onclick={() => disableInvite(role)}
                >
                  Disable
                </button>
              {:else}
                <button
                  class="text-blue-400 hover:text-blue-300"
                  onclick={() => resetInvite(role)}
                >
                  Create link
                </button>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
      <p class="text-[10px] text-gray-500 mt-2">
        Anyone with a link can join after logging in. Resetting or disabling a
        link doesn't remove people who already joined.
      </p>
    </div>
  </Modal>
{/if}

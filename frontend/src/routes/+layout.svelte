<script lang="ts">
  import "../app.css";
  import favicon from "$lib/assets/favicon.svg";
  import { invalidate } from "$app/navigation";
  import { page } from "$app/state";
  import type { LayoutData } from "./$types";
  import { sessionState } from "$lib/state/session.svelte";
  import type {
    DisplayNameChangedEvent,
    RoleChangedEvent,
    RoomRoleChangedEvent,
  } from "$lib/api/generated/UserEvents";

  let { data, children }: { data: LayoutData; children: any } = $props();

  $effect(() => {
    sessionState.current = data.session;
  });

  // Only logged in users hold an sse session for auth.
  let loggedIn = $derived(data.session !== null);
  $effect(() => {
    if (!loggedIn) return;

    const eventSource = new EventSource("/auth/sse");

    // The live editor connection only checks permissions when it opens, so
    // reload an open document to reconnect with the new role (or get bounced
    // if access was removed).
    const reloadDocument = (message: string) => {
      alert(`${message} The page will reload.`);
      location.reload();
    };

    eventSource.addEventListener("role-changed", (event) => {
      const { global_role }: RoleChangedEvent = JSON.parse(event.data);
      if (!sessionState.current) return;
      const wasAdmin = sessionState.current.global_role === "admin";
      sessionState.current.global_role = global_role;
      // Admins can edit every document, so gaining or losing admin changes
      // access to whatever document is open.
      if (page.params.uuid && wasAdmin !== (global_role === "admin")) {
        reloadDocument(
          global_role === "admin"
            ? "You've been made an admin."
            : "You're no longer an admin.",
        );
      }
    });

    eventSource.addEventListener("display-name-changed", (event) => {
      const { display_name }: DisplayNameChangedEvent = JSON.parse(event.data);
      if (sessionState.current)
        sessionState.current.user.display_name = display_name;
    });

    eventSource.addEventListener("room-role-changed", (event) => {
      const { room_id, role }: RoomRoleChangedEvent = JSON.parse(event.data);
      if (page.params.uuid !== room_id) return;
      reloadDocument(
        role === null
          ? "You've lost access to this document."
          : `Your role in this document is now ${role}.`,
      );
    });

    eventSource.addEventListener("resync", () => {
      invalidate("dionysus:session");
    });

    return () => {
      eventSource.close();
    };
  });
</script>

<svelte:head>
  <link rel="icon" href={favicon} />
  <title>Dionysus</title>
</svelte:head>

<div
  class="fixed inset-0 flex flex-col overflow-hidden bg-[#1e1e1e] text-gray-200"
>
  {@render children()}
</div>

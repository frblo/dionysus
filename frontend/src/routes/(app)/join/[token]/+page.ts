import type { PageLoad } from "./$types";
import { error } from "@sveltejs/kit";
import type { InvitePreview } from "$lib/api/generated/rooms/invites/InvitePreview";

export const load: PageLoad = async ({ params, fetch }) => {
  const response = await fetch(`/api/rooms/join/${params.token}`);
  // Unknown, reset and disabled links all look the same.
  if (response.status === 404 || response.status === 400) {
    return { token: params.token, preview: null };
  }
  if (!response.ok) throw error(response.status, "Failed to load invite");
  const preview: InvitePreview = await response.json();

  return { token: params.token, preview };
};

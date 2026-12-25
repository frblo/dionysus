<script lang="ts">
  import { afterNavigate } from "$app/navigation";
  import { page } from "$app/state";

  import {
    Download,
    FileText,
    ClockHistory,
    BoxArrowInDownRight,
    ArrowCounterclockwise,
    ArrowClockwise,
    TypeBold,
    TypeItalic,
    TypeUnderline,
    CodeSlash,
    PersonPlus,
  } from "svelte-bootstrap-icons";

  import Editor from "$lib/editor/Editor.svelte";
  import Outline from "$lib/editor/Outline.svelte";
  import Settings from "$lib/editor/Settings.svelte";
  import ExportMenu from "$lib/export/ExportMenu.svelte";
  import Preview from "$lib/editor/Preview.svelte";
  import ShareModal from "$lib/gallery/ShareModal.svelte";
  import { GalleryModals, galleryState } from "$lib/state/gallery.svelte";

  import {
    editorViewSettings,
    userSettings,
    SidebarMenus,
    PanelFocus,
  } from "$lib/state/settings.svelte";
  import { preview } from "$lib/state/preview.svelte";
  import { sessionState } from "$lib/state/session.svelte";
  import Header from "$lib/common/Header.svelte";
  import Sidebar from "$lib/common/Sidebar.svelte";

  const COLORS = [
    "#e83d84", // cerise
    "#4fc4cf", // cyan
    "#f4a261", // warm orange
    "#7bed9f", // mint green
    "#a29bfe", // lavender
    "#ffd32a", // yellow
    "#ff6b6b", // coral red
    "#48dbfb", // sky blue
    "#ff9ff3", // light pink
    "#54a0ff", // blue
    "#5f27cd", // purple
    "#00d2d3", // teal
    "#ff9f43", // peach
    "#c8d6e5", // steel blue-grey
    "#01abc2", // deep cyan
    "#fd79a8", // rose
  ];

  let editorRef = $state(<Editor | null>null);

  const name = $derived(sessionState.current?.user.display_name);
  const color = COLORS[Math.floor(Math.random() * COLORS.length)];

  const roomId = page.data.roomInfo?.room_id;
  const readOnly =
    page.data.roomInfo?.role === "viewer" &&
    sessionState.current?.global_role !== "admin";
  const canShare =
    page.data.roomInfo?.role === "owner" ||
    sessionState.current?.global_role === "admin";

  const editorWidth = $derived(
    editorViewSettings.panelFocus === PanelFocus.EditorOnly
      ? "100%"
      : editorViewSettings.panelFocus === PanelFocus.PreviewOnly
        ? "0%"
        : "50%",
  );

  const previewWidth = $derived(
    editorViewSettings.panelFocus === PanelFocus.PreviewOnly
      ? "100%"
      : editorViewSettings.panelFocus === PanelFocus.EditorOnly
        ? "0%"
        : "50%",
  );

  function toggleSidebarMenu(menu: SidebarMenus) {
    editorViewSettings.sidebarMenuOpen =
      editorViewSettings.sidebarMenuOpen === menu ? SidebarMenus.None : menu;
  }

  function openShareModal() {
    if (!roomId) return;

    galleryState.targetedId = roomId;
    galleryState.modalOpen = GalleryModals.Share;
  }

  afterNavigate(() => preview.reset());
</script>

<svelte:head>
  <title>{page.data.roomInfo?.room_name} - Dionysus</title>
</svelte:head>

<Header title={page.data.roomInfo?.room_name}>
  {#snippet leftChildren()}
    {#if !readOnly && editorViewSettings.panelFocus !== PanelFocus.PreviewOnly}
      <button
        class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
        onclick={() => editorRef?.surroundSelection("*", "*")}
        title="Italic"
      >
        <TypeItalic />
      </button>

      <button
        class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
        onclick={() => editorRef?.surroundSelection("**", "**")}
        title="Bold"
      >
        <TypeBold />
      </button>

      <button
        class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
        onclick={() => editorRef?.surroundSelection("_", "_")}
        title="Underline"
      >
        <TypeUnderline />
      </button>

      <div class="w-px h-5 bg-gray-600"></div>
      <button
        class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
        onclick={() => editorRef?.surroundSelection("/*", "*/")}
        title="Boneyard"
      >
        <CodeSlash />
      </button>

      <div class="w-px h-5 bg-gray-600"></div>

      <button
        class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
        onclick={() => editorRef?.undo()}
        title="Undo"
      >
        <ArrowCounterclockwise />
      </button>

      <button
        class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
        onclick={() => editorRef?.redo()}
        title="Redo"
      >
        <ArrowClockwise />
      </button>
    {:else}
      <p class="text-sm font-medium text-gray-400 truncate">READ ONLY</p>
    {/if}
  {/snippet}

  {#if editorViewSettings.panelFocus === PanelFocus.Both}
    <button
      class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
      onclick={() =>
        preview.jumpToPos(editorRef ? editorRef.getCursorPos() : 0)}
      title="Sync preview to cursor position"
    >
      <BoxArrowInDownRight />
    </button>
  {/if}

  <select
    class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium bg-[#252526] hover:bg-[#3c3c3c] transition h-8 cursor-pointer"
    bind:value={editorViewSettings.panelFocus}
  >
    <option value={PanelFocus.Both}>Split</option>
    <option value={PanelFocus.EditorOnly}>Editor only</option>
    <option value={PanelFocus.PreviewOnly}>Preview only</option>
  </select>

  <button
    class="px-3 py-1 rounded border border-gray-600 text-gray-400 text-xs font-medium hover:bg-[#3c3c3c] transition h-8"
    onclick={() =>
      (editorViewSettings.exportMenuOpen = !editorViewSettings.exportMenuOpen)}
    title="Export"
  >
    <Download />
  </button>

  <ExportMenu {editorRef} name={page.data.roomInfo?.room_name ?? "script"} />
</Header>

<div class="flex flex-1 h-[calc(100vh-64px)] overflow-hidden">
  <Sidebar>
    <button
      class="p-2 text-gray-400 hover:text-white transition-colors"
      class:text-white={editorViewSettings.sidebarMenuOpen ===
        SidebarMenus.Outline}
      title="Document outline"
      onclick={() => toggleSidebarMenu(SidebarMenus.Outline)}
    >
      <FileText />
    </button>
    {#if roomId}
      <a href="/document/{roomId}/history" title="Version history">
        <button class="p-2 text-gray-400 hover:text-white transition-colors">
          <ClockHistory />
        </button>
      </a>

      {#if canShare}
        <button
          class="p-2 text-gray-400 hover:text-white transition-colors"
          title="Share screenplay"
          onclick={openShareModal}
        >
          <PersonPlus />
        </button>
      {/if}
    {/if}
  </Sidebar>
  <Outline {editorRef} />
  <Settings />

  <main class="flex flex-1 overflow-hidden bg-[#1e1e1e]">
    <section
      class="flex flex-col overflow-hidden transition-all duration-200 border-r border-gray-700"
      style="width: {editorWidth}"
    >
      <div class="flex-1 overflow-auto">
        <Editor
          bind:this={editorRef}
          room_info={page.data.roomInfo}
          {readOnly}
          user={{ name, color }}
        />
      </div>
    </section>

    <section
      class="flex flex-col overflow-hidden transition-all duration-200"
      style="width: {previewWidth}"
    >
      <Preview />
    </section>
  </main>
</div>

<ShareModal />

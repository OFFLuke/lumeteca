<script lang="ts">
  // Icone disegnate a mano, stile tratto sottile.
  let { name, size = 18, fill = false }: { name: string; size?: number; fill?: boolean } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={fill ? "currentColor" : "none"}
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === "library"}
    <rect x="3" y="3" width="7.5" height="7.5" rx="1.5" />
    <rect x="13.5" y="3" width="7.5" height="7.5" rx="1.5" />
    <rect x="3" y="13.5" width="7.5" height="7.5" rx="1.5" />
    <rect x="13.5" y="13.5" width="7.5" height="7.5" rx="1.5" />
  {:else if name === "heart"}
    <path d="M12 20s-7.5-4.6-7.5-10.1A4.4 4.4 0 0 1 12 7.2a4.4 4.4 0 0 1 7.5 2.7C19.5 15.4 12 20 12 20Z" />
  {:else if name === "video"}
    <rect x="3" y="5" width="18" height="14" rx="3" />
    <path d="m10 9 5 3-5 3Z" fill="currentColor" />
  {:else if name === "people"}
    <circle cx="9" cy="8.5" r="3.2" />
    <path d="M3 19.5c.9-3.3 3.2-5 6-5s5.1 1.7 6 5" />
    <circle cx="16.5" cy="9.5" r="2.6" />
    <path d="M16.5 14.6c2.2 0 3.9 1.3 4.5 4" />
  {:else if name === "back"}
    <path d="m15 5-7 7 7 7" />
  {:else if name === "selfie"}
    <circle cx="12" cy="9" r="3.6" />
    <path d="M5 20c1.2-3.6 4-5.4 7-5.4s5.8 1.8 7 5.4" />
  {:else if name === "screenshots"}
    <rect x="6.5" y="2.5" width="11" height="19" rx="2.5" />
    <path d="M10.5 18.5h3" />
  {:else if name === "panoramas"}
    <path d="M3 7c6-2 12-2 18 0v10c-6-2-12-2-18 0Z" />
  {:else if name === "info"}
    <circle cx="12" cy="12" r="9" />
    <path d="M12 11v6M12 7.6v.2" />
  {:else if name === "close"}
    <path d="M6 6l12 12M18 6 6 18" />
  {:else if name === "left"}
    <path d="m14.5 5-7 7 7 7" />
  {:else if name === "right"}
    <path d="m9.5 5 7 7-7 7" />
  {:else if name === "gear"}
    <circle cx="12" cy="12" r="3.1" />
    <path d="m10.3 3.2-.5 2.3-1.7 1-2.3-.8-1.7 3 1.8 1.6v2l-1.8 1.6 1.7 3 2.3-.8 1.7 1 .5 2.3h3.4l.5-2.3 1.7-1 2.3.8 1.7-3-1.8-1.6v-2l1.8-1.6-1.7-3-2.3.8-1.7-1-.5-2.3Z" />
  {:else if name === "refresh"}
    <path d="M20 11a8 8 0 1 0-2.3 5.7M20 5v6h-6" />
  {:else if name === "folder"}
    <path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2h7.5A2.5 2.5 0 0 1 21 9.5v7A2.5 2.5 0 0 1 18.5 19h-13A2.5 2.5 0 0 1 3 16.5Z" />
  {:else if name === "cloud"}
    <path d="M7 18a4.5 4.5 0 0 1-.6-9 6 6 0 0 1 11.4 1.6A3.8 3.8 0 0 1 17.5 18Z" />
  {:else if name === "globe"}
    <circle cx="12" cy="12" r="9" />
    <path d="M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18" />
  {:else if name === "minus"}
    <path d="M6 12h12" />
  {:else if name === "plus"}
    <path d="M12 6v12M6 12h12" />
  {:else if name === "square"}
    <rect x="4" y="4" width="16" height="16" rx="2.5" />
  {:else if name === "aspect"}
    <rect x="3" y="6.5" width="18" height="11" rx="2.5" />
  {:else if name === "calendar"}
    <rect x="3.5" y="5" width="17" height="15" rx="2.5" />
    <path d="M3.5 9.5h17M8 3v4M16 3v4" />
  {:else if name === "nodate"}
    <rect x="3.5" y="5" width="17" height="15" rx="2.5" />
    <path d="M3.5 9.5h17M8 3v4M16 3v4M10.2 13.2a1.9 1.9 0 1 1 2.6 1.8c-.5.2-.8.6-.8 1.1v.3M12 18.4h.01" />
  {:else if name === "portrait"}
    <circle cx="12" cy="9" r="3.6" />
    <path d="M5 20c1.2-3.6 4-5.4 7-5.4s5.8 1.8 7 5.4" />
    <path d="M9 6h6M12 3v6" stroke-width="1.2" />
  {:else if name === "long-exposure"}
    <circle cx="12" cy="12" r="2" />
    <path d="M12 4v2M12 18v2M4 12h2M18 12h2" />
    <path d="M7 7l1.4 1.4M15.6 15.6l1.4 1.4M7 17l1.4-1.4M15.6 8.4l1.4-1.4" stroke-width="1.2" />
  {:else if name === "timelapse"}
    <circle cx="12" cy="12" r="8" />
    <path d="M12 7v5l4 2" />
    <path d="M12 12l3-3 3 3" />
  {:else if name === "slow-motion"}
    <path d="M4 12h16" stroke-width="1.5" />
    <path d="M12 4v16" stroke-width="1.5" stroke-dasharray="3 2" />
  {:else if name === "cinematic"}
    <rect x="5" y="5" width="14" height="14" rx="2" />
    <path d="M12 9v6M9 12h6" />
  {:else if name === "burst"}
    <rect x="2" y="7" width="8" height="10" rx="1" />
    <rect x="7" y="7" width="8" height="10" rx="1" />
    <rect x="12" y="7" width="8" height="10" rx="1" />
    <rect x="17" y="7" width="8" height="10" rx="1" />
  {:else if name === "screen-recording"}
    <rect x="3" y="3" width="18" height="18" rx="3" />
    <circle cx="12" cy="12" r="3" fill="currentColor" />
  {:else if name === "trash"}
    <path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.8 12.5h9.4L17.5 7M10.3 10.5v5.5M13.7 10.5v5.5" />
  {:else if name === "restore"}
    <path d="M4 12a8 8 0 1 0 2.3-5.7M4 4.5V10h5.5" />
  {:else if name === "hide"}
    <path d="M3 12s3.3-6 9-6 9 6 9 6-3.3 6-9 6-9-6-9-6ZM4 4l16 16" />
  {:else if name === "eye"}
    <path d="M3 12s3.3-6 9-6 9 6 9 6-3.3 6-9 6-9-6-9-6Z" />
    <circle cx="12" cy="12" r="2.6" />
  {:else if name === "album"}
    <rect x="3.5" y="7" width="17" height="13" rx="2.5" />
    <path d="M6 4.5h12" />
  {:else if name === "smart-album"}
    <rect x="3.5" y="7" width="17" height="13" rx="2.5" />
    <path d="M6 4.5h12M12 10.3l1 2.2 2.2 1-2.2 1-1 2.2-1-2.2-2.2-1 2.2-1Z" />
  {:else if name === "search"}
    <circle cx="10.5" cy="10.5" r="6.5" />
    <path d="m15.5 15.5 5 5" />
  {:else if name === "map"}
    <path d="M12 21s-6.5-5.8-6.5-11a6.5 6.5 0 0 1 13 0c0 5.2-6.5 11-6.5 11Z" />
    <circle cx="12" cy="10" r="2.3" />
  {:else if name === "memories"}
    <circle cx="12" cy="12" r="8.5" />
    <path d="m10 8.5 5.5 3.5-5.5 3.5Z" />
  {:else if name === "duplicates"}
    <rect x="3.5" y="3.5" width="12" height="12" rx="2" />
    <path d="M19 8.5a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5h-9a1.5 1.5 0 0 1-1.5-1.5" />
  {:else if name === "export"}
    <path d="M12 15V3.5M7.5 8 12 3.5 16.5 8M5 12v6.5A2 2 0 0 0 7 20.5h10a2 2 0 0 0 2-2V12" />
  {:else if name === "import"}
    <path d="M12 3.5V15M7.5 10.5 12 15l4.5-4.5M5 14v4.5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V14" />
  {:else if name === "copy"}
    <rect x="8" y="8" width="12" height="12" rx="2" />
    <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
  {:else if name === "edit"}
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  {:else if name === "crop"}
    <path d="M7 2.5V17h14.5M2.5 7H17v14.5" />
  {:else if name === "rotate"}
    <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3M4.5 4v4.5H9" />
  {:else if name === "flip"}
    <path d="M12 3v18M9 7 3.5 17H9ZM15 7l5.5 10H15Z" />
  {:else if name === "wand"}
    <path d="m4 20 10.5-10.5M17 3l.8 2.2L20 6l-2.2.8L17 9l-.8-2.2L14 6l2.2-.8ZM19 13l.5 1.5 1.5.5-1.5.5L19 17l-.5-1.5L17 15l1.5-.5Z" />
  {:else if name === "play"}
    <path d="M7.5 4.5 19 12 7.5 19.5Z" />
  {:else if name === "pause"}
    <path d="M8.5 5v14M15.5 5v14" />
  {:else if name === "check"}
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  {:else if name === "more"}
    <path d="M6 12h.01M12 12h.01M18 12h.01" stroke-width="2.6" />
  {:else if name === "tag"}
    <path d="M3.5 4.5v7l9 9 8-8-9-9h-7a1 1 0 0 0-1 1ZM8 8h.01" />
  {:else if name === "filmstrip"}
    <rect x="3" y="4" width="18" height="10" rx="2" />
    <path d="M4 18.5h3M10.5 18.5h3M17 18.5h3" />
  {:else if name === "raw"}
    <rect x="3" y="6" width="18" height="12" rx="2" />
    <text x="12" y="15.5" text-anchor="middle" font-size="7" font-weight="bold" fill="currentColor">RAW</text>
  {:else if name === "dual-camera"}
    <circle cx="8" cy="12" r="4.5" />
    <circle cx="16" cy="12" r="4.5" />
    <path d="M8 16.5c0 1.4 1.1 2.5 2.5 2.5M16 7.5c0-1.4-1.1-2.5-2.5-2.5" />
  {/if}
</svg>

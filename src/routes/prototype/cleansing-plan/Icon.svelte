<script lang="ts">
  type Props = { name: string; size?: number; stroke?: number };
  let { name, size = 16, stroke = 1.8 }: Props = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === "trim"}
    <path d="M3 6h18M3 12h12M3 18h18" />
  {:else if name === "case"}
    <path d="M4 18 8 6l4 12M5.5 14h5M14 18l3-8 3 8M15 15h4" />
  {:else if name === "replace"}
    <path d="M4 7h11l-3-3M20 17H9l3 3" />
  {:else if name === "truncate"}
    <path d="M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM20 4 8.5 15.5M14.5 14.5 20 20" />
  {:else if name === "lookup"}
    <path d="M3 5h18v14H3zM3 10h18M9 5v14" />
  {:else if name === "pattern"}
    <path d="M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM21 21l-4.3-4.3" />
  {:else if name === "fill"}
    <path d="M12 3s6 7 6 11a6 6 0 0 1-12 0c0-4 6-11 6-11Z" />
  {:else if name === "dedupe"}
    <path d="M8 8h12v12H8zM4 16V4h12" />
  {:else if name === "check"}
    <path d="m4 12 5 5L20 6" />
  {:else if name === "table"}
    <path d="M3 5h18v14H3zM3 10h18M9 5v14" />
  {:else if name === "save"}
    <path d="M5 3h11l3 3v15H5zM8 3v6h7V3M8 21v-7h8v7" />
  {:else if name === "plus"}
    <path d="M12 5v14M5 12h14" />
  {:else if name === "close"}
    <path d="M6 6l12 12M18 6 6 18" />
  {:else if name === "arrow-up"}
    <path d="M12 19V5M6 11l6-6 6 6" />
  {:else if name === "arrow-down"}
    <path d="M12 5v14M18 13l-6 6-6-6" />
  {:else if name === "chevron-left"}
    <path d="m15 18-6-6 6-6" />
  {:else if name === "chevron-right"}
    <path d="m9 18 6-6-6-6" />
  {:else if name === "search"}
    <path d="M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM21 21l-4.3-4.3" />
  {:else if name === "warning"}
    <path d="M12 3 2 21h20L12 3ZM12 9v5M12 18h.01" />
  {:else if name === "file"}
    <path d="M6 2h8l5 5v15H6zM14 2v6h5" />
  {:else if name === "layers"}
    <path d="m12 2 9 5-9 5-9-5 9-5ZM3 12l9 5 9-5M3 17l9 5 9-5" />
  {:else if name === "play"}
    <path d="m8 5 11 7-11 7V5Z" />
  {:else if name === "sparkles"}
    <path d="m12 3 1.6 4.4L18 9l-4.4 1.6L12 15l-1.6-4.4L6 9l4.4-1.6L12 3ZM19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8L19 15Z" />
  {:else if name === "dots"}
    <path d="M12 6h.01M12 12h.01M12 18h.01" stroke-width="3" />
  {:else}
    <circle cx="12" cy="12" r="8" />
  {/if}
</svg>

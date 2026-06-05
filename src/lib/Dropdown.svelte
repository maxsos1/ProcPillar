<script lang="ts">
  let {
    value,
    options,
    onChange,
    align = "right",
  }: {
    value: string;
    options: { value: string; label: string }[];
    onChange: (v: string) => void;
    align?: "left" | "right";
  } = $props();

  let open = $state(false);
  let root: HTMLDivElement | undefined = $state();
  let current = $derived(options.find((o) => o.value === value)?.label ?? "");

  function pick(v: string) {
    open = false;
    onChange(v);
  }

  $effect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (root && !root.contains(e.target as Node)) open = false;
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  });
</script>

<div class="dd" bind:this={root}>
  <button type="button" class="dd-btn" onclick={() => (open = !open)}>
    <span class="dd-cur">{current}</span>
    <svg class="dd-chev" viewBox="0 0 11 7" width="10" height="6" fill="none" stroke="currentColor"
      stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M1 1.5l4.5 4 4.5-4" /></svg>
  </button>
  {#if open}
    <div class="dd-menu" class:left={align === "left"}>
      {#each options as o}
        <button type="button" class="dd-item" class:sel={o.value === value} onclick={() => pick(o.value)}>
          {o.label}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .dd { position: relative; flex: 0 0 auto; }
  .dd-btn {
    display: inline-flex; align-items: center; gap: 7px;
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, sans-serif;
    font-size: 12px; font-weight: 500; color: var(--fg); background: var(--hov);
    border: 1px solid var(--line); border-radius: 8px; padding: 6px 9px; cursor: default;
    white-space: nowrap; max-width: 160px;
  }
  .dd-btn:hover { border-color: color-mix(in srgb, var(--fg) 22%, transparent); }
  .dd-cur { overflow: hidden; text-overflow: ellipsis; }
  .dd-chev { color: var(--dim); flex: 0 0 auto; }
  .dd-menu {
    position: absolute; top: calc(100% + 5px); right: 0; z-index: 70;
    min-width: 150px; max-height: 300px; overflow-y: auto; padding: 5px;
    background: #ffffff; border: 1px solid rgba(0, 0, 0, 0.1); border-radius: 11px;
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.28);
  }
  .dd-menu.left { right: auto; left: 0; }
  .dd-item {
    display: block; width: 100%; text-align: start;
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, sans-serif;
    font-size: 13px; font-weight: 500; color: #1c1c1e; background: transparent; border: 0;
    border-radius: 7px; padding: 8px 11px; cursor: default; white-space: nowrap;
  }
  .dd-item:hover { background: rgba(0, 0, 0, 0.06); }
  .dd-item.sel { color: #0a84ff; }
  @media (prefers-color-scheme: dark) {
    .dd-menu { background: #2c2c2e; border-color: rgba(255, 255, 255, 0.12); }
    .dd-item { color: #f2f2f7; }
    .dd-item:hover { background: rgba(255, 255, 255, 0.09); }
  }
</style>

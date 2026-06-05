<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getVersion } from "@tauri-apps/api/app";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { isPermissionGranted, requestPermission, onAction } from "@tauri-apps/plugin-notification";
  import { t, getLang, setLang, isRTL, LANGS } from "$lib/i18n.svelte";
  import Dropdown from "$lib/Dropdown.svelte";
  import {
    siNodedotjs, siPython, siRust, siGo, siRuby, siPhp, siDotnet, siDocker,
    siVite, siNextdotjs, siReact, siVuedotjs, siSvelte, siDjango, siFlask,
    siLaravel, siDeno, siBun, siAngular, siAstro, siNestjs, siRubyonrails,
    siSpring, siFastapi, siStorybook, siElectron, siGnubash, siCloudflare,
    siNgrok, siOpenjdk,
    siNginx, siPostgresql, siRedis, siMysql, siMariadb, siMongodb, siSqlite,
    siCaddy, siApache, siElasticsearch, siRabbitmq, siApachekafka,
    siGunicorn, siCelery,
  } from "simple-icons";

  const GITHUB_URL = "https://github.com/procpillar/procpillar"; // placeholder

  type SI = { path: string; hex: string; title: string };
  const KIND_SI: Record<string, SI> = {
    vite: siVite, next: siNextdotjs, cra: siReact, angular: siAngular, vue: siVuedotjs,
    sveltekit: siSvelte, astro: siAstro, nest: siNestjs, storybook: siStorybook,
    electron: siElectron, django: siDjango, flask: siFlask, fastapi: siFastapi,
    laravel: siLaravel, rails: siRubyonrails, spring: siSpring, dotnet: siDotnet,
    deno: siDeno, bun: siBun, compose: siDocker, ngrok: siNgrok, cloudflared: siCloudflare,
    nginx: siNginx, postgres: siPostgresql, redis: siRedis, mysql: siMysql,
    mariadb: siMariadb, mongod: siMongodb, sqlite: siSqlite, caddy: siCaddy,
    apache: siApache, gunicorn: siGunicorn, celery: siCelery,
  };
  const ECO_SI: Record<string, SI> = {
    node: siNodedotjs, python: siPython, rust: siRust, go: siGo, ruby: siRuby,
    php: siPhp, jvm: siOpenjdk, dotnet: siDotnet, docker: siDocker,
  };
  const kindSI = (p: { kind_id: string; eco: string }): SI | null =>
    KIND_SI[p.kind_id] ?? ECO_SI[p.eco] ?? null;
  function siFill(si: SI): string {
    const h = si.hex;
    const l =
      (0.2126 * parseInt(h.slice(0, 2), 16) +
        0.7152 * parseInt(h.slice(2, 4), 16) +
        0.0722 * parseInt(h.slice(4, 6), 16)) / 255;
    return l < 0.22 || l > 0.93 ? "var(--fg)" : "#" + h;
  }

  type Proc = {
    pid: number; ppid: number; name: string; exe: string; cmd: string; cwd: string;
    cpu: number; mem: number; uptime: number; user: string; ports: number[];
    source_id: string; source_label: string;
    kind_id: string; kind_label: string; eco: string;
    category: "dev" | "app" | "system"; managed: boolean; restartable: boolean;
  };

  let procs = $state<Proc[]>([]);
  let view = $state<"main" | "settings">("main");
  let scope = $state<"dev" | "apps" | "all">("dev");
  let selectedSource = $state<string | null>(null);
  let search = $state("");
  let onlyPorts = $state(false);
  let openLogPid = $state<number | null>(null);
  let logsMap = $state<Record<number, Seg[][]>>({});
  let busy = $state<number | null>(null);
  let logEl: HTMLDivElement | null = $state(null);
  let srcIcons = $state<Record<string, string>>({});
  let confirmCapture = $state<Proc | null>(null);
  let version = $state("0.1.0");
  let logoOk = $state(true);

  // ---- persisted settings ----
  const loadBool = (k: string, d: boolean) => {
    try { const v = localStorage.getItem(k); return v === null ? d : v === "1"; } catch { return d; }
  };
  type SortMode = "normal" | "old" | "new" | "heavy" | "light" | "path";
  const loadSort = (): SortMode => {
    try { return (localStorage.getItem("procpillar.sort") as SortMode) || "normal"; } catch { return "normal"; }
  };
  let captureInTerminal = $state(loadBool("procpillar.capTerm", false));
  let confirmSys = $state(loadBool("procpillar.confirmSys", true));
  let stopAllEnabled = $state(loadBool("procpillar.stopAll", true));
  let notifyPorts = $state(loadBool("procpillar.notify", false));
  let sortMode = $state<SortMode>(loadSort());
  let stopAll = $state<{ id: string; label: string; visible: number[]; all: number[] } | null>(null);
  $effect(() => { try { localStorage.setItem("procpillar.capTerm", captureInTerminal ? "1" : "0"); } catch {} });
  $effect(() => { try { localStorage.setItem("procpillar.confirmSys", confirmSys ? "1" : "0"); } catch {} });
  $effect(() => { try { localStorage.setItem("procpillar.stopAll", stopAllEnabled ? "1" : "0"); } catch {} });
  $effect(() => { try { localStorage.setItem("procpillar.notify", notifyPorts ? "1" : "0"); } catch {} });
  $effect(() => { try { localStorage.setItem("procpillar.sort", sortMode); } catch {} });
  $effect(() => { if (notifyPorts) ensureNotifyPerm(); });

  const askedIcons = new Set<string>();
  async function ensureIcon(id: string) {
    if (id === "unknown" || id === "launchd" || askedIcons.has(id)) return;
    askedIcons.add(id);
    try {
      const url = await invoke<string | null>("source_icon", { sourceId: id });
      if (url) srcIcons[id] = url;
    } catch {}
  }

  // ---- new-port notifications ----
  let knownPortPids = new Set<number>();
  let portsBaselined = false;
  let lastNotifiedSource: string | null = null;
  async function ensureNotifyPerm() {
    try {
      let granted = await isPermissionGranted();
      if (!granted) granted = (await requestPermission()) === "granted";
      return granted;
    } catch { return false; }
  }
  function checkNewPorts(list: Proc[]) {
    const fresh: Proc[] = [];
    for (const p of list) if (p.ports.length && !knownPortPids.has(p.pid)) fresh.push(p);
    knownPortPids = new Set(list.filter((p) => p.ports.length).map((p) => p.pid));
    if (!portsBaselined) { portsBaselined = true; return; } // don't notify for what's already running
    if (!notifyPorts) return;
    for (const p of fresh) notifyNewPort(p);
  }
  async function notifyNewPort(p: Proc) {
    lastNotifiedSource = p.source_id;
    try {
      await invoke("notify", {
        title: t("notif_title", { port: p.ports[0] }),
        body: t("notif_body", { name: title(p), src: srcLabel(p.source_id, p.source_label) }),
      });
    } catch (e) { console.error(e); }
  }

  onMount(() => {
    invoke<Proc[]>("get_snapshot").then((p) => { procs = p; checkNewPorts(p); }).catch(() => {});
    getVersion().then((v) => (version = v)).catch(() => {});
    const unA = onAction((notif: any) => {
      const sid = notif?.extra?.sourceId ?? lastNotifiedSource;
      getCurrentWindow().show().catch(() => {});
      getCurrentWindow().setFocus().catch(() => {});
      view = "main";
      if (sid) selectedSource = sid;
    });
    const un1 = listen<Proc[]>("snapshot", (e) => { procs = e.payload; checkNewPorts(e.payload); });
    const un2 = listen<{ pid: number; line: string }>("proc-log", (e) => {
      const { pid, line } = e.payload;
      (logsMap[pid] ??= []).push(ansi(line));
      if (logsMap[pid].length > 5000) logsMap[pid].shift();
    });
    return () => { un1.then((f) => f()); un2.then((f) => f()); unA.then((f) => f()); };
  });

  // ---- filtering / grouping ----
  function inScope(p: Proc) {
    if (scope === "all") return true;
    if (scope === "apps") return p.category !== "system";
    return p.category === "dev";
  }
  function matchSearch(p: Proc) {
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (p.name + " " + p.cmd + " " + p.cwd + " " + p.kind_label + " " +
      p.source_label + " " + p.ports.join(",")).toLowerCase().includes(q);
  }
  function rank(p: Proc) {
    let r = 0;
    if (p.managed) r += 1000;
    if (p.category === "dev") r += 100;
    if (p.ports.length) r += 40;
    r += Math.min(p.cpu, 30);
    return r;
  }

  let captured = $derived(procs.filter((p) => p.managed));
  let visible = $derived(
    procs
      .filter((p) => {
        if (onlyPorts && p.ports.length === 0) return false;
        if (selectedSource === "__captured__") return p.managed && matchSearch(p);
        if (!inScope(p)) return false;
        if (selectedSource && p.source_id !== selectedSource) return false;
        return matchSearch(p);
      })
      .sort((a, b) => rank(b) - rank(a) || a.name.localeCompare(b.name))
  );

  function cmpSort(a: Proc, b: Proc) {
    switch (sortMode) {
      case "old": return b.uptime - a.uptime;
      case "new": return a.uptime - b.uptime;
      case "heavy": return b.mem - a.mem;
      case "light": return a.mem - b.mem;
      case "path": return (a.cwd || a.exe).localeCompare(b.cwd || b.exe);
      default: return rank(b) - rank(a) || a.name.localeCompare(b.name);
    }
  }
  // Ungroup + parent badge only on the "All" tab with a non-default sort.
  let useFlat = $derived(sortMode !== "normal" && selectedSource === null);
  let sortedFlat = $derived([...visible].sort(cmpSort));

  let sources = $derived.by(() => {
    const m = new Map<string, { id: string; label: string; count: number }>();
    for (const p of procs) {
      if (!inScope(p)) continue;
      const cur = m.get(p.source_id) ?? { id: p.source_id, label: p.source_label, count: 0 };
      // With "ports only" on, the chip counts port-listening processes (0 if none).
      if (!(onlyPorts && p.ports.length === 0)) cur.count++;
      m.set(p.source_id, cur);
    }
    return [...m.values()].sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
  });

  let groups = $derived.by(() => {
    const m = new Map<string, { id: string; label: string; items: Proc[] }>();
    for (const p of visible) {
      if (!m.has(p.source_id)) m.set(p.source_id, { id: p.source_id, label: p.source_label, items: [] });
      m.get(p.source_id)!.items.push(p);
    }
    for (const g of m.values()) g.items.sort(cmpSort);
    return [...m.values()].sort((a, b) => b.items.length - a.items.length || a.label.localeCompare(b.label));
  });

  $effect(() => {
    const _ = openLogPid !== null ? logsMap[openLogPid]?.length : 0;
    if (logEl) logEl.scrollTop = logEl.scrollHeight;
  });
  $effect(() => { for (const s of sources) ensureIcon(s.id); });
  $effect(() => { if (selectedSource === "__captured__" && captured.length === 0) selectedSource = null; });

  // ---- actions ----
  async function stop(p: Proc) {
    const isSys = p.category === "system" || p.user === "root";
    if (confirmSys) {
      const msg = isSys
        ? t("stop_title", { name: p.name, user: p.user || "system" })
        : t("stop_one", { name: p.name });
      if (!confirm(msg)) return;
    }
    try { await invoke("stop_process", { pid: p.pid }); } catch (e) { console.error(e); }
  }
  function openStopAll(g: { id: string; label: string; items: Proc[] }) {
    const all = procs.filter((p) => p.source_id === g.id).map((p) => p.pid);
    stopAll = { id: g.id, label: srcLabel(g.id, g.label), visible: g.items.map((p) => p.pid), all };
  }
  async function doStopMany(pids: number[]) {
    stopAll = null;
    for (const pid of pids) {
      try { await invoke("stop_process", { pid }); } catch (e) { console.error(e); }
    }
  }

  function onLogsClick(p: Proc) {
    if (p.managed) return openManaged(p.pid);
    if (!p.restartable) {
      if (confirmSys) { confirmCapture = p; return; }
      return startCapture(p, true);
    }
    startCapture(p, false);
  }
  function startCapture(p: Proc, force: boolean) {
    if (captureInTerminal) {
      invoke("terminal_run", { pid: p.pid, force }).catch((e) => console.error(e));
    } else {
      doCapture(p, force);
    }
  }
  async function openManaged(pid: number) {
    openLogPid = pid;
    try { logsMap[pid] = (await invoke<string[]>("get_logs", { pid })).map(ansi); } catch {}
  }
  async function doCapture(p: Proc, force: boolean) {
    busy = p.pid;
    try {
      const newPid = await invoke<number>("restart_capture", { pid: p.pid, force });
      openLogPid = newPid;
      logsMap[newPid] = (await invoke<string[]>("get_logs", { pid: newPid })).map(ansi);
    } catch (e) { console.error(e); }
    busy = null;
  }
  const openTarget = (target: string) => invoke("open_target", { target }).catch((e) => console.error(e));
  const openFolder = (p: Proc) => p.cwd && openTarget(p.cwd);
  const openPort = (port: number) => openTarget(`http://localhost:${port}`);

  async function restartOpen() {
    if (openLogPid === null) return;
    const pid = openLogPid;
    busy = pid;
    try {
      const newPid = await invoke<number>("restart_capture", { pid, force: true });
      openLogPid = newPid;
      logsMap[newPid] = (await invoke<string[]>("get_logs", { pid: newPid })).map(ansi);
    } catch (e) { console.error(e); }
    busy = null;
  }
  async function toTerminal() {
    if (openLogPid === null) return;
    try { await invoke("to_terminal", { pid: openLogPid }); openLogPid = null; } catch (e) { console.error(e); }
  }

  // ---- presentation helpers ----
  const SRC: Record<string, { glyph: string; color: string }> = {
    "claude-code": { glyph: "✦", color: "#D97757" },
    codex: { glyph: "◇", color: "#10A37F" },
    aider: { glyph: "✱", color: "#33B074" },
    cursor: { glyph: "⌖", color: "#6E6E73" },
    vscode: { glyph: "VS", color: "#2D9CDB" },
    windsurf: { glyph: "≈", color: "#27AE60" },
    zed: { glyph: "Z", color: "#3B6EF5" },
    jetbrains: { glyph: "JB", color: "#E0529C" },
    iterm: { glyph: "›_", color: "#8E8E93" },
    "apple-terminal": { glyph: "›_", color: "#7C7C82" },
    warp: { glyph: "W", color: "#01A4FF" },
    ghostty: { glyph: "G", color: "#9B6DFF" },
    tmux: { glyph: "T", color: "#1BA672" },
    launchd: { glyph: "⚙", color: "#8E8E93" },
    unknown: { glyph: "•", color: "#8E8E93" },
  };
  const ECO: Record<string, { glyph: string; color: string }> = {
    node: { glyph: "⬢", color: "#3C873A" }, python: { glyph: "py", color: "#3776AB" },
    rust: { glyph: "⚙", color: "#C77B43" }, go: { glyph: "go", color: "#00ADD8" },
    ruby: { glyph: "◆", color: "#CC342D" }, php: { glyph: "php", color: "#777BB4" },
    jvm: { glyph: "☕", color: "#E76F00" }, dotnet: { glyph: ".N", color: "#7C5CFF" },
    docker: { glyph: "▭", color: "#2496ED" }, net: { glyph: "◈", color: "#0AA" },
  };
  const srcMeta = (id: string) => SRC[id] ?? SRC.unknown;
  const ecoMeta = (id: string) => ECO[id] ?? { glyph: "•", color: "#8E8E93" };
  function srcLabel(id: string, label: string) {
    if (id === "unknown") return t("src_unknown");
    if (id === "launchd") return t("src_services");
    return label;
  }

  // ---- ANSI → styled segments (terminal-like colored logs) ----
  type Seg = { text: string; style: string };
  const ANSI_FG: Record<number, string> = {
    30: "#5c6370", 31: "#ff6b66", 32: "#3fc463", 33: "#e2b341", 34: "#4ea1ff",
    35: "#c678dd", 36: "#56b6c2", 37: "#d7d7d7",
    90: "#7f8896", 91: "#ff7b73", 92: "#5af78e", 93: "#f4f49d", 94: "#74b6ff",
    95: "#d99ae8", 96: "#7fdbe6", 97: "#ffffff",
  };
  function xterm256(n: number): string {
    if (n < 16) return ANSI_FG[n < 8 ? 30 + n : 82 + n] ?? "#d7d7d7";
    if (n >= 232) { const v = 8 + (n - 232) * 10; return `rgb(${v},${v},${v})`; }
    const i = n - 16;
    const r = Math.floor(i / 36), g = Math.floor((i % 36) / 6), b = i % 6;
    const c = (x: number) => (x ? x * 40 + 55 : 0);
    return `rgb(${c(r)},${c(g)},${c(b)})`;
  }
  function sgr(params: string, st: any) {
    const codes = params.split(";").map((x) => (x === "" ? 0 : parseInt(x, 10)));
    for (let k = 0; k < codes.length; k++) {
      const n = codes[k];
      if (n === 0) { st.fg = ""; st.bold = st.dim = st.italic = st.underline = false; }
      else if (n === 1) st.bold = true;
      else if (n === 2) st.dim = true;
      else if (n === 3) st.italic = true;
      else if (n === 4) st.underline = true;
      else if (n === 22) { st.bold = false; st.dim = false; }
      else if (n === 23) st.italic = false;
      else if (n === 24) st.underline = false;
      else if (n === 39) st.fg = "";
      else if (ANSI_FG[n]) st.fg = ANSI_FG[n];
      else if (n === 38) {
        const mode = codes[k + 1];
        if (mode === 5) { st.fg = xterm256(codes[k + 2]); k += 2; }
        else if (mode === 2) { st.fg = `rgb(${codes[k + 2]},${codes[k + 3]},${codes[k + 4]})`; k += 4; }
      } else if (n === 48) {
        const mode = codes[k + 1];
        if (mode === 5) k += 2; else if (mode === 2) k += 4;
      }
    }
  }
  function ansi(raw: string): Seg[] {
    const cr = raw.lastIndexOf("\r");
    const line = cr >= 0 ? raw.slice(cr + 1) : raw;
    const segs: Seg[] = [];
    const st = { fg: "", bold: false, dim: false, italic: false, underline: false };
    let buf = "";
    const style = () => {
      let s = "";
      if (st.fg) s += `color:${st.fg};`;
      if (st.bold) s += "font-weight:600;";
      if (st.dim) s += "opacity:.6;";
      if (st.italic) s += "font-style:italic;";
      if (st.underline) s += "text-decoration:underline;";
      return s;
    };
    const flush = () => { if (buf) { segs.push({ text: buf, style: style() }); buf = ""; } };
    let i = 0;
    while (i < line.length) {
      const c = line[i];
      if (c === "\x1b") {
        if (line[i + 1] === "[") {
          let j = i + 2, p = "";
          while (j < line.length && !/[A-Za-z]/.test(line[j])) { p += line[j]; j++; }
          if (line[j] === "m") { flush(); sgr(p, st); }
          i = j + 1; continue;
        }
        if (line[i + 1] === "]") {
          let j = i + 2;
          while (j < line.length && line[j] !== "\x07") {
            if (line[j] === "\x1b" && line[j + 1] === "\\") { j++; break; }
            j++;
          }
          i = j + 1; continue;
        }
        i++; continue;
      }
      const code = c.charCodeAt(0);
      if (code < 32 && c !== "\t") { i++; continue; }
      buf += c; i++;
    }
    flush();
    if (segs.length === 0) segs.push({ text: "", style: "" });
    return segs;
  }

  function fmtMem(b: number) {
    const mb = b / 1048576;
    return mb >= 1024 ? (mb / 1024).toFixed(1) + " GB" : mb.toFixed(0) + " MB";
  }
  function fmtUptime(s: number) {
    if (s < 60) return s + "s";
    if (s < 3600) return Math.floor(s / 60) + "m";
    if (s < 86400) return Math.floor(s / 3600) + "h " + Math.floor((s % 3600) / 60) + "m";
    return Math.floor(s / 86400) + "d";
  }
  const baseName = (p: string) => (p ? p.split("/").filter(Boolean).pop() ?? p : "");
  const title = (p: Proc) => p.kind_label || p.name;
  const SCOPE_IDS = ["dev", "apps", "all"] as const;
</script>

<div class="app" dir={isRTL() ? "rtl" : "ltr"}>
  {#if view === "main"}
    <header data-tauri-drag-region>
      <div class="toprow" data-tauri-drag-region>
        <div class="brand" data-tauri-drag-region>
          {#if logoOk}
            <img class="logo-img" src="/logo.png" alt="" data-tauri-drag-region onerror={() => (logoOk = false)} />
          {:else}
            <span class="logo">▍▌▏</span>
          {/if}
          <div data-tauri-drag-region>
            <div class="ttl">ProcPillar</div>
            <div class="sub">{t("procCount", { n: visible.length, m: procs.length })}</div>
          </div>
        </div>
        <button class="iconbtn" title={t("settings")} aria-label={t("settings")} onclick={() => (view = "settings")}>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
        </button>
      </div>
      <div class="seg">
        {#each SCOPE_IDS as id}
          <button class:active={scope === id} onclick={() => (scope = id)}>{t("scope_" + id)}</button>
        {/each}
      </div>
    </header>

    <div class="chips">
      <button class="chip" class:active={selectedSource === null} onclick={() => (selectedSource = null)}>
        <span class="cdot" style="background:#8E8E9322;color:#8E8E93">≡</span>
        {t("all")}
      </button>
      {#if captured.length > 0}
        <button class="chip cap" class:active={selectedSource === "__captured__"}
          onclick={() => (selectedSource = "__captured__")}>
          <span class="cdot capdot">●</span>
          {t("captured")}
          <span class="cnt">{captured.length}</span>
        </button>
      {/if}
      {#each sources as s}
        <button class="chip" class:active={selectedSource === s.id} onclick={() => (selectedSource = s.id)}>
          {#if srcIcons[s.id]}
            <img class="cimg" src={srcIcons[s.id]} alt="" />
          {:else}
            {@const m = srcMeta(s.id)}
            <span class="cdot" style="background:{m.color}22;color:{m.color}">{m.glyph}</span>
          {/if}
          {srcLabel(s.id, s.label)}
          <span class="cnt">{s.count}</span>
        </button>
      {/each}
    </div>

    <div class="search">
      <input placeholder={t("search_ph")} bind:value={search} />
      <Dropdown
        value={sortMode}
        align="right"
        onChange={(v) => (sortMode = v as SortMode)}
        options={[
          { value: "normal", label: t("sort_normal") },
          { value: "old", label: t("sort_old") },
          { value: "new", label: t("sort_new") },
          { value: "heavy", label: t("sort_heavy") },
          { value: "light", label: t("sort_light") },
          { value: "path", label: t("sort_path") },
        ]}
      />
      <div class="toggle" role="switch" tabindex="0" aria-checked={onlyPorts}
        onclick={() => (onlyPorts = !onlyPorts)}
        onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (onlyPorts = !onlyPorts)}>
        <span class="lbl">{t("only_ports")}</span>
        <span class="switch" class:on={onlyPorts}><span class="knob"></span></span>
      </div>
    </div>

    {#snippet pbadge(p: Proc, show: boolean)}
      {#if show}
        {#if srcIcons[p.source_id]}
          <img class="pbadge pbimg" src={srcIcons[p.source_id]} alt="" />
        {:else}
          {@const m = srcMeta(p.source_id)}
          <span class="pbadge pbglyph" style="background:{m.color}">{m.glyph}</span>
        {/if}
      {/if}
    {/snippet}

    {#snippet procRow(p: Proc, badge: boolean)}
      {@const si = kindSI(p)}
      <div class="row" class:managed={p.managed}>
        {#if si}
          {@const fill = siFill(si)}
          <span class="eicon" style="background:color-mix(in srgb, {fill} 16%, transparent)">
            <svg viewBox="0 0 24 24" width="15" height="15" fill={fill}><path d={si.path} /></svg>
            {@render pbadge(p, badge)}
          </span>
        {:else}
          {@const e = ecoMeta(p.eco)}
          <span class="eicon" style="background:{e.color}1f;color:{e.color}" title={p.eco}>{e.glyph}{@render pbadge(p, badge)}</span>
        {/if}
        <div class="info">
          <div class="line1">
            <span class="pname">{title(p)}</span>
            {#if p.kind_label && p.name !== p.kind_label}<span class="pdim">{p.name}</span>{/if}
            {#if p.managed}<span class="rec">● {t("recording")}</span>{/if}
          </div>
          <div class="line2">
            {#each p.ports as port}<button class="port" title={t("tip_open_port", { port })} onclick={() => openPort(port)}>:{port}</button>{/each}
            {#if p.cwd}<button class="cwd" onclick={() => openFolder(p)} title={p.cwd}>⌂ {baseName(p.cwd)}</button>{/if}
            <span class="meta">{fmtUptime(p.uptime)}</span>
            <span class="meta">{p.cpu.toFixed(0)}%</span>
            <span class="meta">{fmtMem(p.mem)}</span>
            <span class="meta pidn">#{p.pid}</span>
          </div>
        </div>
        <div class="acts">
          <button class="act" onclick={() => onLogsClick(p)} disabled={busy === p.pid}
            title={p.managed ? t("tip_open_logs") : p.restartable ? t("tip_capture") : t("tip_capture_sys")}>
            {#if busy === p.pid}…{:else}
              <svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4.5" width="18" height="15" rx="2.4"/><path d="M7 10l2.4 2.4L7 14.8"/><path d="M12.6 14.8H17"/></svg>
            {/if}
          </button>
          <button class="act stop" title={t("tip_stop")} onclick={() => stop(p)}>◼</button>
        </div>
      </div>
    {/snippet}

    <main>
      {#if visible.length === 0}<div class="empty">{t("empty")}</div>{/if}
      {#if !useFlat}
        {#each groups as g}
          <div class="group">
            <div class="ghead">
              {#if srcIcons[g.id]}
                <img class="simg" src={srcIcons[g.id]} alt="" />
              {:else}
                {@const m = srcMeta(g.id)}
                <span class="sicon" style="background:{m.color}22;color:{m.color}">{m.glyph}</span>
              {/if}
              <span class="glabel">{srcLabel(g.id, g.label)}</span>
              <span class="gcount">{g.items.length}</span>
              {#if stopAllEnabled}
                <button class="stopall" onclick={() => openStopAll(g)}>{t("stop_all")}</button>
              {/if}
            </div>
            {#each g.items as p (p.pid)}{@render procRow(p, false)}{/each}
          </div>
        {/each}
      {:else}
        {#each sortedFlat as p (p.pid)}{@render procRow(p, true)}{/each}
      {/if}
    </main>

    {#if openLogPid !== null}
      <div class="logs">
        <div class="lhead">
          <span class="ldot">●</span>
          <span class="ltitle">{t("logs")} · #{openLogPid}</span>
          <div class="lspace"></div>
          <button class="lbtn" onclick={restartOpen} disabled={busy === openLogPid}>↻ {t("btn_restart")}</button>
          <button class="lbtn" onclick={toTerminal}>⌃ {t("btn_terminal")}</button>
          <button class="lclose" onclick={() => (openLogPid = null)}>✕</button>
        </div>
        <div class="lbody" bind:this={logEl}>
          {#each logsMap[openLogPid] ?? [] as segs}<div class="lln">{#each segs as s}<span style={s.style}>{s.text}</span>{/each}</div>{/each}
          {#if (logsMap[openLogPid] ?? []).length === 0}
            <div class="lempty">{t("waiting_output")}</div>
          {/if}
        </div>
      </div>
    {/if}

    {#if confirmCapture}
      <div class="modal-bg" role="presentation" onclick={() => (confirmCapture = null)}>
        <div class="modal" role="dialog" aria-modal="true" onclick={(e) => e.stopPropagation()}>
          <div class="m-ic">⚠️</div>
          <div class="m-title">{t("sys_title")}</div>
          <div class="m-body">{t("sys_body", { name: confirmCapture.name })}</div>
          <div class="m-acts">
            <button class="m-btn" onclick={() => (confirmCapture = null)}>{t("cancel")}</button>
            <button class="m-btn danger"
              onclick={() => { const p = confirmCapture; confirmCapture = null; if (p) startCapture(p, true); }}>
              {t("capture_anyway")}
            </button>
          </div>
        </div>
      </div>
    {/if}

    {#if stopAll}
      <div class="modal-bg" role="presentation" onclick={() => (stopAll = null)}>
        <div class="modal" role="dialog" aria-modal="true" onclick={(e) => e.stopPropagation()}>
          <div class="m-ic" style="color:#ff453a">■</div>
          <div class="m-title">{t("sa_title")}</div>
          <div class="m-body">{t("sa_body", { app: stopAll.label })}</div>
          <div class="m-acts col">
            <button class="m-btn danger" onclick={() => doStopMany(stopAll!.all)}>{t("sa_every", { n: stopAll.all.length })}</button>
            {#if stopAll.visible.length < stopAll.all.length}
              <button class="m-btn" onclick={() => doStopMany(stopAll!.visible)}>{t("sa_visible", { n: stopAll.visible.length })}</button>
            {/if}
            <button class="m-btn" onclick={() => (stopAll = null)}>{t("cancel")}</button>
          </div>
        </div>
      </div>
    {/if}
  {:else}
    <header class="shead" data-tauri-drag-region>
      <div class="ttl">{t("settings")}</div>
      <button class="iconbtn" title={t("back")} aria-label={t("back")} onclick={() => (view = "main")}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 18l-6-6 6-6"/></svg>
      </button>
    </header>

    <div class="settings">
      <div class="sec">
        <div class="sec-h">{t("sec_general")}</div>
        <div class="srow">
          <div class="srow-t">{t("language")}</div>
          <Dropdown
            value={getLang()}
            align="right"
            onChange={setLang}
            options={LANGS.map((l) => ({ value: l.code, label: l.name }))}
          />
        </div>
        <div class="srow" role="switch" tabindex="0" aria-checked={captureInTerminal}
          onclick={() => (captureInTerminal = !captureInTerminal)}
          onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (captureInTerminal = !captureInTerminal)}>
          <div class="srow-txt">
            <div class="srow-t">{t("cap_term")}</div>
            <div class="srow-d">{t("cap_term_desc")}</div>
          </div>
          <span class="switch" class:on={captureInTerminal}><span class="knob"></span></span>
        </div>
        <div class="srow" role="switch" tabindex="0" aria-checked={confirmSys}
          onclick={() => (confirmSys = !confirmSys)}
          onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (confirmSys = !confirmSys)}>
          <div class="srow-txt">
            <div class="srow-t">{t("confirm_sys")}</div>
            <div class="srow-d">{t("confirm_sys_desc")}</div>
          </div>
          <span class="switch" class:on={confirmSys}><span class="knob"></span></span>
        </div>
        <div class="srow" role="switch" tabindex="0" aria-checked={stopAllEnabled}
          onclick={() => (stopAllEnabled = !stopAllEnabled)}
          onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (stopAllEnabled = !stopAllEnabled)}>
          <div class="srow-txt">
            <div class="srow-t">{t("set_stopall")}</div>
            <div class="srow-d">{t("set_stopall_desc")}</div>
          </div>
          <span class="switch" class:on={stopAllEnabled}><span class="knob"></span></span>
        </div>
        <div class="srow" role="switch" tabindex="0" aria-checked={notifyPorts}
          onclick={() => (notifyPorts = !notifyPorts)}
          onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (notifyPorts = !notifyPorts)}>
          <div class="srow-txt">
            <div class="srow-t">{t("set_notify")}</div>
            <div class="srow-d">{t("set_notify_desc")}</div>
          </div>
          <span class="switch" class:on={notifyPorts}><span class="knob"></span></span>
        </div>
      </div>

      <div class="sec">
        <div class="sec-h">{t("sec_about")}</div>
        <div class="srow">
          <div class="srow-t">{t("version")}</div>
          <div class="srow-v">{version}</div>
        </div>
        <button class="srow srow-btn" onclick={() => openTarget(GITHUB_URL)}>
          <div class="srow-t">{t("github")}</div>
          <span class="srow-v">↗</span>
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  :global(html), :global(body) {
    margin: 0; height: 100%; background: transparent; overflow: hidden;
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, sans-serif;
    -webkit-font-smoothing: antialiased;
  }
  :global(::-webkit-scrollbar) { width: 9px; height: 9px; }
  :global(::-webkit-scrollbar-track) { background: transparent; }
  :global(::-webkit-scrollbar-thumb) {
    background: var(--scroll); border-radius: 9px;
    border: 2px solid transparent; background-clip: padding-box;
  }
  :global(::-webkit-scrollbar-thumb:hover) { background: var(--scroll-h); }
  :global(::-webkit-scrollbar-corner) { background: transparent; }
  .lbody::-webkit-scrollbar-thumb { background: rgba(255,255,255,.22); }
  .lbody::-webkit-scrollbar-thumb:hover { background: rgba(255,255,255,.42); }
  :root {
    --fg: #1c1c1e; --dim: rgba(60,60,67,.6); --line: rgba(0,0,0,.07);
    --hov: rgba(0,0,0,.05); --elev: rgba(255,255,255,.7); --accent: #0a84ff;
    --segbg: rgba(120,120,128,.12);
    --scroll: rgba(0,0,0,.22); --scroll-h: rgba(0,0,0,.4);
  }
  @media (prefers-color-scheme: dark) {
    :root {
      --fg: #f2f2f7; --dim: rgba(235,235,245,.6); --line: rgba(255,255,255,.09);
      --hov: rgba(255,255,255,.06); --elev: rgba(120,120,128,.28); --accent: #0a84ff;
      --segbg: rgba(120,120,128,.24);
      --scroll: rgba(255,255,255,.22); --scroll-h: rgba(255,255,255,.42);
    }
  }
  .app { display: flex; flex-direction: column; height: 100vh; color: var(--fg); font-size: 13px; }

  header { padding: 12px 14px 8px; display: flex; flex-direction: column; gap: 10px; }
  .toprow { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .brand { display: flex; align-items: center; gap: 9px; min-width: 0; }
  .logo { font-size: 15px; letter-spacing: -2px; color: var(--accent); }
  .logo-img { width: 34px; height: 23px; object-fit: cover; flex: 0 0 auto; }
  .ttl { font-weight: 600; font-size: 14px; line-height: 1; }
  .sub { color: var(--dim); font-size: 11px; margin-top: 2px; }

  .iconbtn { width: 30px; height: 30px; border-radius: 8px; border: 0; background: transparent;
    color: var(--fg); display: grid; place-items: center; cursor: default; flex: 0 0 auto;
    opacity: .65; transition: .12s; }
  .iconbtn:hover { background: var(--hov); opacity: 1; }
  .iconbtn svg { width: 19px; height: 19px; }

  .seg { display: flex; background: var(--segbg); border-radius: 8px; padding: 2px; }
  .seg button {
    flex: 1; border: 0; background: transparent; color: var(--fg); font-size: 12px;
    font-weight: 500; padding: 5px 0; border-radius: 6px; cursor: default; transition: .12s;
  }
  .seg button.active { background: var(--elev); box-shadow: 0 1px 2px rgba(0,0,0,.18); }

  .chips { display: flex; gap: 6px; padding: 2px 14px 8px; overflow-x: auto; scrollbar-width: none; }
  .chips::-webkit-scrollbar { display: none; }
  .chip {
    display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; flex: 0 0 auto;
    border: 1px solid var(--line); background: transparent; color: var(--fg);
    border-radius: 999px; padding: 4px 9px; font-size: 12px; cursor: default; transition: .12s;
  }
  .chip.active { background: var(--accent); border-color: transparent; color: #fff; }
  .chip.active .cdot, .chip.active .cnt { background: rgba(255,255,255,.25) !important; color: #fff !important; }
  .chip.cap { background: color-mix(in srgb, var(--accent) 13%, transparent); border-color: color-mix(in srgb, var(--accent) 38%, transparent); }
  .chip.cap.active { background: var(--accent); border-color: transparent; }
  .capdot { background: transparent !important; color: var(--accent); }
  .chip.cap.active .capdot { color: #fff; }
  .cdot { width: 16px; height: 16px; border-radius: 5px; display: grid; place-items: center; font-size: 12px; line-height: 1; font-weight: 700; }
  .cimg { width: 16px; height: 16px; border-radius: 4px; object-fit: contain; flex: 0 0 auto; }
  .simg { width: 18px; height: 18px; border-radius: 5px; object-fit: contain; flex: 0 0 auto; }
  .eicon svg { display: block; }
  .cnt { font-size: 10px; color: var(--dim); background: var(--hov); border-radius: 999px; padding: 0 5px; }

  .search { padding: 0 14px 8px; display: flex; align-items: center; gap: 12px; }
  .search input {
    flex: 1; min-width: 0; box-sizing: border-box; border: 1px solid var(--line); background: var(--hov);
    color: var(--fg); border-radius: 8px; padding: 6px 10px; font-size: 12px; outline: none;
  }
  .sort-select { appearance: none; -webkit-appearance: none; flex: 0 0 auto; max-width: 100px;
    font-size: 12px; font-weight: 500; color: var(--fg); background-color: var(--hov);
    border: 1px solid var(--line); border-radius: 8px; padding: 6px 23px 6px 9px; outline: none; cursor: default;
    background-image: url('data:image/svg+xml;utf8,<svg xmlns="http://www.w3.org/2000/svg" width="10" height="6" viewBox="0 0 11 7" fill="none" stroke="%238e8e93" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M1 1.5l4.5 4 4.5-4"/></svg>');
    background-repeat: no-repeat; background-position: right 8px center;
    text-overflow: ellipsis; white-space: nowrap; }
  .toggle { display: flex; align-items: center; gap: 7px; flex: 0 0 auto; cursor: default; user-select: none; }
  .toggle .lbl { font-size: 12px; color: var(--dim); white-space: nowrap; }
  .switch { width: 38px; height: 23px; border-radius: 999px; background: rgba(120,120,128,.32);
    position: relative; flex: 0 0 auto; transition: background .18s ease; }
  .switch.on { background: #34c759; }
  .switch .knob { position: absolute; top: 2px; left: 2px; width: 19px; height: 19px; border-radius: 50%;
    background: #fff; box-shadow: 0 1px 2px rgba(0,0,0,.35); transition: transform .18s ease; }
  .switch.on .knob { transform: translateX(15px); }
  [dir="rtl"] .switch .knob { left: auto; right: 2px; }
  [dir="rtl"] .switch.on .knob { transform: translateX(-15px); }

  main { flex: 1; overflow-y: auto; padding: 0 8px 10px; }
  .empty { text-align: center; color: var(--dim); padding: 36px 0; font-size: 12px; }

  .group { margin-bottom: 6px; }
  .ghead { display: flex; align-items: center; gap: 7px; padding: 7px 8px 4px; }
  .sicon { width: 18px; height: 18px; border-radius: 5px; display: grid; place-items: center; font-size: 13px; line-height: 1; font-weight: 700; }
  .glabel { font-size: 11px; font-weight: 600; color: var(--dim); text-transform: uppercase; letter-spacing: .04em; }
  .gcount { font-size: 10px; color: var(--dim); }
  .stopall { margin-left: auto; border: 0; background: transparent; color: var(--dim);
    font-size: 11px; font-weight: 500; padding: 3px 8px; border-radius: 6px; cursor: default;
    opacity: 0; transition: .12s; flex: 0 0 auto; white-space: nowrap; }
  .group:hover .stopall { opacity: 1; }
  .stopall:hover { background: color-mix(in srgb, #ff453a 15%, transparent); color: #ff453a; }

  .row { display: flex; align-items: center; gap: 9px; padding: 7px 8px; border-radius: 9px; }
  .row:hover { background: var(--hov); }
  .row.managed { box-shadow: inset 2px 0 0 var(--accent); }
  .eicon { width: 26px; height: 26px; border-radius: 7px; display: grid; place-items: center; font-size: 11px; font-weight: 700; flex: 0 0 auto; position: relative; }
  .pbadge { position: absolute; top: -4px; left: -4px; width: 14px; height: 14px; border-radius: 4px;
    display: grid; place-items: center; font-size: 8px; font-weight: 700; line-height: 1;
    box-shadow: 0 0 0 1.5px rgba(0,0,0,.3); }
  .pbimg { object-fit: contain; background: rgba(255,255,255,.92); }
  .pbglyph { color: #fff; }
  [dir="rtl"] .pbadge { left: auto; right: -4px; }
  .info { flex: 1; min-width: 0; }
  .line1 { display: flex; align-items: baseline; gap: 7px; }
  .pname { font-weight: 600; font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pdim { color: var(--dim); font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rec { color: var(--accent); font-size: 10px; font-weight: 600; margin-left: auto; flex: 0 0 auto; }
  .line2 { display: flex; align-items: center; gap: 7px; margin-top: 2px; overflow: hidden; }
  .port { font-family: ui-monospace, SFMono-Regular, monospace; font-size: 11px; font-weight: 600;
    color: var(--accent); background: color-mix(in srgb, var(--accent) 14%, transparent);
    border: 0; border-radius: 5px; padding: 1px 5px; cursor: default; transition: .12s; }
  .port:hover { background: var(--accent); color: #fff; }
  .cwd { border: 0; background: transparent; color: var(--dim); font-size: 11px; padding: 0; cursor: default;
    max-width: 140px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .cwd:hover { color: var(--fg); }
  .meta { color: var(--dim); font-size: 11px; white-space: nowrap; }
  .pidn { font-family: ui-monospace, monospace; }

  .acts { display: flex; gap: 4px; opacity: 0; transition: .12s; flex: 0 0 auto; }
  .row:hover .acts, .row.managed .acts { opacity: 1; }
  .act { width: 26px; height: 26px; box-sizing: border-box; padding: 0; border-radius: 7px;
    border: 1px solid var(--line); background: var(--elev); color: var(--fg); font-size: 13px;
    cursor: default; display: grid; place-items: center; }
  .act:hover { background: var(--accent); color: #fff; border-color: transparent; }
  .act.stop:hover { background: #ff453a; }
  .act:disabled { opacity: .5; }
  .act .ic { width: 15px; height: 15px; display: block; }

  .logs { position: absolute; left: 0; right: 0; bottom: 0; height: 56%;
    background: rgba(20,20,22,.92); backdrop-filter: blur(20px);
    border-top: 1px solid rgba(255,255,255,.12); border-radius: 12px 12px 0 0;
    display: flex; flex-direction: column; box-shadow: 0 -8px 30px rgba(0,0,0,.4); }
  .lhead { display: flex; align-items: center; gap: 7px; padding: 9px 12px; color: #eaeaea; }
  .ldot { color: #ff453a; font-size: 10px; }
  .ltitle { font-size: 12px; font-weight: 600; }
  .lspace { flex: 1; }
  .lbtn { border: 0; background: rgba(255,255,255,.12); color: #eaeaea; font-size: 11px;
    padding: 4px 9px; border-radius: 6px; cursor: default; margin-left: 6px; }
  .lbtn:hover { background: rgba(255,255,255,.22); }
  .lbtn:disabled { opacity: .5; }
  .lclose { border: 0; background: rgba(255,255,255,.1); color: #fff; width: 22px; height: 22px; border-radius: 6px; cursor: default; margin-left: 6px; }
  .lbody { flex: 1; overflow-y: auto; padding: 4px 12px 12px; }
  .lln { font-family: ui-monospace, SFMono-Regular, monospace; font-size: 11px; line-height: 1.5;
    color: #d6d6d6; white-space: pre-wrap; word-break: break-all; }
  .lempty { color: #888; font-size: 11px; padding: 10px 0; }

  /* settings */
  .shead { padding: 14px 14px 8px; display: flex; flex-direction: row; align-items: center; justify-content: space-between; gap: 6px; }
  .shead .ttl { font-weight: 700; font-size: 17px; }
  .settings { flex: 1; overflow-y: auto; padding: 4px 16px 20px; display: flex; flex-direction: column; gap: 18px; }
  .sec { display: flex; flex-direction: column; }
  .sec-h { font-size: 11px; font-weight: 600; color: var(--dim); text-transform: uppercase; letter-spacing: .04em; padding: 0 2px 7px; }
  .srow { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 11px 12px;
    background: var(--hov); border-radius: 10px; cursor: default; text-align: start; width: 100%;
    box-sizing: border-box; border: 0; color: var(--fg); }
  .srow + .srow { margin-top: 6px; }
  .srow-btn:hover { background: var(--line); }
  .srow-t { font-size: 13px; font-weight: 500; }
  .srow-d { font-size: 11px; color: var(--dim); margin-top: 3px; max-width: 220px; line-height: 1.4; }
  .srow-v { font-size: 12px; color: var(--dim); flex: 0 0 auto; }
  .lang-select { appearance: none; -webkit-appearance: none; font-size: 13px; font-weight: 500;
    color: var(--fg); background-color: var(--elev); border: 1px solid var(--line);
    border-radius: 8px; padding: 7px 30px 7px 12px; outline: none; cursor: default; max-width: 60%;
    background-image: url('data:image/svg+xml;utf8,<svg xmlns="http://www.w3.org/2000/svg" width="11" height="7" viewBox="0 0 11 7" fill="none" stroke="%238e8e93" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M1 1.5l4.5 4 4.5-4"/></svg>');
    background-repeat: no-repeat; background-position: right 10px center; }
  .lang-select:hover { border-color: color-mix(in srgb, var(--fg) 22%, transparent); }
  .sort-select option, .lang-select option { font-size: 14px; font-weight: 400; color: #1c1c1e; background: #ffffff; }
  @media (prefers-color-scheme: dark) {
    .sort-select option, .lang-select option { color: #f2f2f7; background: #2c2c2e; }
  }

  .modal-bg { position: absolute; inset: 0; background: rgba(0,0,0,.42); backdrop-filter: blur(4px);
    display: grid; place-items: center; z-index: 50; }
  .modal { width: 300px; border-radius: 14px; padding: 18px 18px 14px; text-align: center;
    background: rgba(248,248,250,.98); box-shadow: 0 16px 48px rgba(0,0,0,.45); }
  .m-ic { font-size: 26px; line-height: 1; }
  .m-title { font-size: 14px; font-weight: 700; margin: 8px 0; color: var(--fg); }
  .m-body { font-size: 12px; line-height: 1.5; color: var(--dim); margin-bottom: 16px; }
  .m-acts { display: flex; gap: 8px; }
  .m-acts.col { flex-direction: column; }
  .m-acts.col .m-btn { width: 100%; flex: none; }
  .m-btn { flex: 1; border: 1px solid var(--line); background: var(--hov); color: var(--fg);
    border-radius: 8px; padding: 8px 0; font-size: 12px; font-weight: 600; cursor: default; }
  .m-btn:hover { background: var(--line); }
  .m-btn.danger { background: #ff453a; border-color: transparent; color: #fff; }
  .m-btn.danger:hover { background: #e0382e; }
  @media (prefers-color-scheme: dark) {
    .modal { background: rgba(44,44,48,.98); }
  }
</style>

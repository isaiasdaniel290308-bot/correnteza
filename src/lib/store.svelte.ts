import { qbt, sys, isTauri, type Torrent, type ServerState, type Category } from "./api";
import { classify } from "./organize";
import { statusOf, type Status } from "./format";

// ---------------- ajustes salvos ----------------

export interface Settings {
  url: string;
  username: string;
  password: string;
  qbtPath: string;
  autoLaunch: boolean;
  /** o Correnteza abre o qBittorrent sem janela e fecha ele junto */
  hiddenQbt: boolean;
  /** torrent aberto pelo navegador/Explorador entra direto, sem a janela de adicionar */
  addDirect: boolean;
  player: string;
  autoOrganize: boolean;
  notifyDone: boolean;
  closeToTray: boolean;
  refreshMs: number;
  bufferMB: number;
  density: "confortavel" | "compacta";
  playerMode: "lampiao" | "mpv";
  lampiaoPath: string;
}

const DEFAULTS: Settings = {
  url: "http://127.0.0.1:8080",
  username: "admin",
  password: "",
  qbtPath: "",
  autoLaunch: true,
  hiddenQbt: true,
  addDirect: false,
  player: "",
  autoOrganize: true,
  notifyDone: true,
  closeToTray: true,
  refreshMs: 1000,
  bufferMB: 40,
  density: "confortavel",
  playerMode: "lampiao",
  lampiaoPath: "",
};

function migrate(s: Settings): Settings {
  // versões antigas tinham o player interno
  if ((s.playerMode as string) !== "mpv") s.playerMode = "lampiao";
  return s;
}

function load<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v ? { ...fallback, ...JSON.parse(v) } : fallback;
  } catch {
    return fallback;
  }
}

// ---------------- tipos de UI ----------------

export type View = "torrents" | "busca" | "stats" | "ajustes";
export type Filter =
  | { kind: "status"; value: "todos" | "ativos" | Status }
  | { kind: "category"; value: string }
  | { kind: "tag"; value: string };

export type SortKey = "added_on" | "name" | "size" | "progress" | "dlspeed" | "upspeed" | "eta" | "ratio";

export interface Toast {
  id: number;
  text: string;
  tone: "info" | "ok" | "erro";
  progress?: number;
  action?: { label: string; run: () => void };
}

export interface Sample {
  t: number;
  dl: number;
  up: number;
}

const HISTORY = 600; // 10 min a 1 amostra/s

// ---------------- estado ----------------

class Store {
  settings = $state<Settings>(migrate(load("correnteza.settings", DEFAULTS)));
  conn = $state<"desconectado" | "conectando" | "ok" | "erro">("desconectado");
  connError = $state("");
  version = $state({ app: "", api: "" });

  torrents = $state<Record<string, Torrent>>({});
  categories = $state<Record<string, Category>>({});
  tags = $state<string[]>([]);
  server = $state<Partial<ServerState>>({});

  history = $state<Sample[]>([]);
  torrentHistory: Record<string, Sample[]> = {};
  historyTick = $state(0);

  view = $state<View>("torrents");
  filter = $state<Filter>({ kind: "status", value: "todos" });
  query = $state("");
  sort = $state<{ key: SortKey; desc: boolean }>(load("correnteza.sort", { key: "added_on", desc: true }));
  selected = $state<string[]>([]);
  focused = $state<string | null>(null);
  toasts = $state<Toast[]>([]);
  addOpen = $state<{ urls?: string; files?: string[] } | null>(null);

  private rid = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private launched = false;
  private launchedAt = 0;
  private hidOnce = false;
  private failures = 0;
  private processed = new Set<string>(JSON.parse(localStorage.getItem("correnteza.organized") || "null") ?? []);
  private firstOrganizeRun = localStorage.getItem("correnteza.organized") === null;
  private organizing = false;
  private toastId = 0;

  // ---------- derivados ----------

  list = $derived.by(() => {
    const q = this.query.trim().toLowerCase();
    const f = this.filter;
    let arr = Object.values(this.torrents);
    if (f.kind === "status") {
      if (f.value === "ativos") arr = arr.filter((t) => t.dlspeed > 1024 || t.upspeed > 1024);
      else if (f.value !== "todos") arr = arr.filter((t) => statusOf(t.state, t.progress) === f.value);
    } else if (f.kind === "category") {
      arr = arr.filter((t) => (t.category || "") === f.value);
    } else {
      arr = arr.filter((t) => splitTags(t.tags).includes(f.value));
    }
    if (q) arr = arr.filter((t) => t.name.toLowerCase().includes(q));
    const { key, desc } = this.sort;
    const dir = desc ? -1 : 1;
    arr.sort((a, b) => {
      let va: number | string = a[key] as number | string;
      let vb: number | string = b[key] as number | string;
      if (key === "eta") {
        va = (a.eta as number) >= 8640000 ? Infinity : a.eta;
        vb = (b.eta as number) >= 8640000 ? Infinity : b.eta;
      }
      if (typeof va === "string") return va.localeCompare(vb as string, "pt-BR") * dir;
      return ((va as number) - (vb as number)) * dir;
    });
    return arr;
  });

  counts = $derived.by(() => {
    const c: Record<string, number> = { todos: 0, ativos: 0 };
    const cat: Record<string, number> = {};
    const tag: Record<string, number> = {};
    for (const t of Object.values(this.torrents)) {
      c.todos++;
      if (t.dlspeed > 1024 || t.upspeed > 1024) c.ativos++;
      const s = statusOf(t.state, t.progress);
      c[s] = (c[s] || 0) + 1;
      cat[t.category || ""] = (cat[t.category || ""] || 0) + 1;
      for (const g of splitTags(t.tags)) tag[g] = (tag[g] || 0) + 1;
    }
    return { status: c, cat, tag };
  });

  focusedTorrent = $derived(this.focused ? this.torrents[this.focused] ?? null : null);

  // ---------- ciclo de vida ----------

  saveSettings() {
    localStorage.setItem("correnteza.settings", JSON.stringify(this.settings));
    sys.setCloseToTray(this.settings.closeToTray);
  }

  saveSort() {
    localStorage.setItem("correnteza.sort", JSON.stringify(this.sort));
  }

  async start() {
    if (this.timer) clearTimeout(this.timer);
    this.conn = "conectando";
    this.connError = "";
    this.rid = 0;
    this.torrents = {};
    sys.setCloseToTray(this.settings.closeToTray);
    if (isTauri && (!this.settings.qbtPath || !this.settings.lampiaoPath)) {
      const d = await sys.findDefaults();
      if (d.qbittorrent && !this.settings.qbtPath) this.settings.qbtPath = d.qbittorrent;
      if (!this.settings.player && d.player) this.settings.player = d.player;
      if (d.lampiao && !this.settings.lampiaoPath) this.settings.lampiaoPath = d.lampiao;
      this.saveSettings();
    }
    await this.tryConnect();
  }

  private async tryConnect() {
    try {
      await qbt.connect(this.settings.url);
      await qbt.login(this.settings.username, this.settings.password);
      this.version = await qbt.version();
      this.conn = "ok";
      this.failures = 0;
      if (isTauri) {
        if (this.settings.hiddenQbt && !this.hidOnce) {
          this.hidOnce = true;
          sys.qbtHideNow(); // já estava aberto: some com a janela dele
        } else if (!this.settings.hiddenQbt) sys.qbtSetManaged(false);
      }
      this.poll();
    } catch (e) {
      const msg = String((e as Error).message ?? e);
      const unreachable = /error sending|connect|Failed to fetch|refused|timed out|ECONN|502|504/i.test(msg);
      if (unreachable && isTauri && this.settings.hiddenQbt) {
        if (!this.settings.qbtPath) {
          this.conn = "erro";
          this.connError = "semqbt";
          return;
        }
        if (!this.launched) {
          this.launched = true;
          this.launchedAt = Date.now();
          this.hidOnce = true;
          this.conn = "conectando";
          this.connError = "Iniciando o qBittorrent escondido…";
          try {
            const port = await sys.qbtStartHidden(this.settings.qbtPath, portOf(this.settings.url));
            const url = `http://127.0.0.1:${port}`;
            if (portOf(this.settings.url) !== port || !/127\.0\.0\.1|localhost/.test(this.settings.url)) {
              this.settings.url = url;
              this.saveSettings();
            }
          } catch (err) {
            this.conn = "erro";
            this.connError = String(err);
            return;
          }
          this.timer = setTimeout(() => this.tryConnect(), 1500);
          return;
        }
        // o qBittorrent pode levar alguns segundos para subir
        if (Date.now() - this.launchedAt < 40000) {
          this.conn = "conectando";
          this.timer = setTimeout(() => this.tryConnect(), 1000);
          return;
        }
      }
      if (unreachable && isTauri && !this.settings.hiddenQbt && this.settings.autoLaunch && this.settings.qbtPath && !this.launched) {
        this.launched = true;
        this.conn = "conectando";
        this.connError = "Abrindo o qBittorrent…";
        try {
          await sys.launchQbt(this.settings.qbtPath);
        } catch (err) {
          this.connError = String(err);
        }
        this.timer = setTimeout(() => this.tryConnect(), 2500);
        return;
      }
      this.failures++;
      this.conn = this.failures > 2 || !unreachable ? "erro" : "conectando";
      this.connError = unreachable
        ? "Não consegui falar com o qBittorrent. Ele está aberto e com a interface web ligada?"
        : msg;
      if (unreachable) this.timer = setTimeout(() => this.tryConnect(), Math.min(10000, 1500 * this.failures));
    }
  }

  private async poll() {
    try {
      const d = await qbt.maindata(this.rid);
      this.apply(d);
      this.failures = 0;
      if (this.conn !== "ok") this.conn = "ok";
    } catch (e) {
      this.failures++;
      if ((e as { status?: number }).status === 403) {
        this.tryConnect();
        return;
      }
      if (this.failures > 3) {
        this.conn = "erro";
        this.connError = "Conexão com o qBittorrent perdida. Tentando de novo…";
      }
    }
    this.timer = setTimeout(() => this.poll(), this.failures ? 3000 : this.settings.refreshMs);
  }

  private apply(d: import("./api").MainData) {
    const full = d.full_update || this.rid === 0;
    this.rid = d.rid;
    const finished: Torrent[] = [];

    if (full) {
      const next: Record<string, Torrent> = {};
      for (const [h, t] of Object.entries(d.torrents ?? {})) next[h] = { ...(t as Torrent), hash: h };
      this.torrents = next;
      this.categories = (d.categories as Record<string, Category>) ?? {};
      this.tags = d.tags ?? [];
      this.server = d.server_state ?? {};
    } else {
      for (const [h, patch] of Object.entries(d.torrents ?? {})) {
        const cur = this.torrents[h];
        if (cur) {
          const wasDone = cur.progress >= 1;
          Object.assign(cur, patch);
          if (!wasDone && cur.progress >= 1) finished.push(cur);
        } else this.torrents[h] = { ...(patch as Torrent), hash: h };
      }
      for (const h of d.torrents_removed ?? []) {
        delete this.torrents[h];
        delete this.torrentHistory[h];
      }
      for (const [n, c] of Object.entries(d.categories ?? {}))
        this.categories[n] = { ...(this.categories[n] ?? { name: n, savePath: "" }), ...c } as Category;
      for (const n of d.categories_removed ?? []) delete this.categories[n];
      if (d.tags) this.tags = [...new Set([...this.tags, ...d.tags])];
      if (d.tags_removed) this.tags = this.tags.filter((t) => !d.tags_removed!.includes(t));
      if (d.server_state) Object.assign(this.server, d.server_state);
    }

    // limpa seleção de torrents que sumiram
    if (this.selected.some((h) => !this.torrents[h])) this.selected = this.selected.filter((h) => this.torrents[h]);
    if (this.focused && !this.torrents[this.focused]) this.focused = null;

    this.record();
    for (const t of finished) this.notifyDone(t);
    if (this.settings.autoOrganize) this.organizeNew();
    sys.setTrayTooltip(
      `Correnteza\n↓ ${fmtSpeed(this.server.dl_info_speed)}   ↑ ${fmtSpeed(this.server.up_info_speed)}`
    );
  }

  private record() {
    const now = Date.now();
    this.history.push({ t: now, dl: this.server.dl_info_speed ?? 0, up: this.server.up_info_speed ?? 0 });
    if (this.history.length > HISTORY) this.history.splice(0, this.history.length - HISTORY);
    for (const t of Object.values(this.torrents)) {
      const active = t.dlspeed > 0 || t.upspeed > 0;
      const arr = this.torrentHistory[t.hash];
      if (!arr && !active && t.hash !== this.focused) continue;
      const a = arr ?? (this.torrentHistory[t.hash] = []);
      a.push({ t: now, dl: t.dlspeed, up: t.upspeed });
      if (a.length > 300) a.splice(0, a.length - 300);
    }
    this.historyTick++;
  }

  private async notifyDone(t: Torrent) {
    this.toast(`Download concluído: ${t.name}`, "ok");
    if (!this.settings.notifyDone || !isTauri) return;
    try {
      const n = await import("@tauri-apps/plugin-notification");
      let ok = await n.isPermissionGranted();
      if (!ok) ok = (await n.requestPermission()) === "granted";
      if (ok) n.sendNotification({ title: "Download concluído", body: t.name });
    } catch {
      /* sem notificação, sem problema */
    }
  }

  // ---------- organização automática ----------

  private async organizeNew() {
    if (this.organizing) return;
    if (this.firstOrganizeRun) {
      // primeira vez: não mexe na biblioteca que já existe
      for (const h of Object.keys(this.torrents)) this.processed.add(h);
      this.firstOrganizeRun = false;
      this.persistOrganized();
      return;
    }
    const pending = Object.values(this.torrents).filter(
      (t) => !this.processed.has(t.hash) && !t.state.includes("meta")
    );
    if (!pending.length) return;
    this.organizing = true;
    try {
      for (const t of pending) {
        this.processed.add(t.hash);
        if (t.category) continue;
        await this.organizeOne(t);
      }
    } finally {
      this.persistOrganized();
      this.organizing = false;
    }
  }

  /** Organiza agora todos os que estão sem categoria. Devolve quantos mudaram. */
  async organizeExisting(): Promise<number> {
    let n = 0;
    for (const t of Object.values(this.torrents)) {
      if (t.category || t.state.includes("meta")) continue;
      if (await this.organizeOne(t)) n++;
      this.processed.add(t.hash);
    }
    this.persistOrganized();
    return n;
  }

  private async organizeOne(t: Torrent): Promise<string | null> {
    let files: { name: string; size: number }[] = [];
    try {
      files = await qbt.files(t.hash);
    } catch {
      /* usa só o nome */
    }
    const kind = classify(t.name, files);
    if (!kind) return null;
    try {
      if (!this.categories[kind]) await qbt.createCategory(kind);
      await qbt.setCategory([t.hash], kind);
      if (this.categories[kind]?.savePath) await qbt.setAutoManagement([t.hash], true);
      return kind;
    } catch {
      return null;
    }
  }

  private persistOrganized() {
    // guarda só os que ainda existem para o arquivo não crescer para sempre
    const alive = [...this.processed].filter((h) => this.torrents[h] || Object.keys(this.torrents).length === 0);
    this.processed = new Set(alive);
    localStorage.setItem("correnteza.organized", JSON.stringify(alive));
  }

  // ---------- torrents que chegam de fora (navegador, Explorador) ----------

  /** Espera a conexão com o qBittorrent (até ~60s) */
  async waitReady(): Promise<boolean> {
    for (let i = 0; i < 120; i++) {
      if (this.conn === "ok") return true;
      await new Promise((r) => setTimeout(r, 500));
    }
    return this.conn === "ok";
  }

  async addFromOutside(urls: string[], files: string[]) {
    if (!this.settings.addDirect) {
      this.addOpen = { urls: urls.join("\n"), files };
      return;
    }
    const n = urls.length + files.length;
    const tid = this.toast(n > 1 ? `Adicionando ${n} torrents…` : "Adicionando torrent…", "info", 0);
    if (!(await this.waitReady())) {
      this.dismiss(tid);
      this.addOpen = { urls: urls.join("\n"), files };
      return;
    }
    try {
      if (urls.length) await qbt.addUrls(urls, {});
      if (files.length) await qbt.addFiles(files, {});
      this.dismiss(tid);
      this.toast(n > 1 ? `${n} torrents adicionados` : "Torrent adicionado", "ok", 3000);
      this.view = "torrents";
    } catch (e) {
      this.dismiss(tid);
      this.toast(`Não deu pra adicionar: ${(e as Error).message ?? e}`, "erro", 7000);
      this.addOpen = { urls: urls.join("\n"), files };
    }
  }

  // ---------- utilidades de UI ----------

  toast(text: string, tone: Toast["tone"] = "info", ms = 4500, action?: Toast["action"]) {
    const id = ++this.toastId;
    this.toasts.push({ id, text, tone, action });
    if (ms > 0) setTimeout(() => this.dismiss(id), ms);
    return id;
  }

  updateToast(id: number, patch: Partial<Toast>) {
    const t = this.toasts.find((x) => x.id === id);
    if (t) Object.assign(t, patch);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  targets(): string[] {
    if (this.selected.length) return [...this.selected];
    return this.focused ? [this.focused] : [];
  }

  async run(label: string, fn: () => Promise<unknown>) {
    try {
      await fn();
    } catch (e) {
      this.toast(`${label}: ${(e as Error).message ?? e}`, "erro", 7000);
    }
  }
}

function portOf(url: string): number {
  try {
    const u = new URL(url);
    return Number(u.port) || (u.protocol === "https:" ? 443 : 80);
  } catch {
    return 8080;
  }
}

/** Liga/desliga o modo escondido. Desligar fecha o qBittorrent, devolve a janela dele e abre de novo normal. */
export async function setHiddenQbt(on: boolean) {
  store.settings.hiddenQbt = on;
  store.saveSettings();
  if (!isTauri) return;
  if (on) {
    await sys.qbtSetManaged(true);
    await sys.qbtHideNow();
    store.toast("Pronto: o qBittorrent vai ficar escondido e fechar junto com o Correnteza", "ok");
    return;
  }
  await sys.qbtSetManaged(false);
  const exe = store.settings.qbtPath;
  try {
    await qbt.shutdown();
  } catch {
    /* já estava fechado */
  }
  // espera ele fechar e regravar a configuração
  for (let i = 0; i < 20; i++) {
    await new Promise((r) => setTimeout(r, 500));
    try {
      await qbt.version();
    } catch {
      break;
    }
  }
  await new Promise((r) => setTimeout(r, 1200));
  try {
    if (exe) {
      await sys.qbtRestoreWindow(exe);
      await sys.launchQbt(exe);
    }
    store.toast("O qBittorrent voltou a abrir com a janela dele", "ok");
  } catch (e) {
    store.toast(`Não deu para reabrir o qBittorrent: ${e}`, "erro", 7000);
  }
  store.start();
}

export function splitTags(tags: string | undefined): string[] {
  return (tags || "")
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
}

function fmtSpeed(n?: number) {
  if (!n) return "0 KB/s";
  return n > 1048576 ? `${(n / 1048576).toFixed(1)} MB/s` : `${Math.round(n / 1024)} KB/s`;
}

export const store = new Store();

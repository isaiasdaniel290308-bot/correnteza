// Ponte com a WebUI do qBittorrent (API v2).
// No app desktop as chamadas passam pelo Rust (cookie + CSRF);
// no navegador (npm run dev) passam pelo proxy do Vite.

import { invoke } from "@tauri-apps/api/core";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Params = Record<string, string | number | boolean | undefined>;

export class ApiError extends Error {
  constructor(public status: number, msg: string) {
    super(msg);
  }
}

function toPairs(p: Params): [string, string][] {
  return Object.entries(p)
    .filter(([, v]) => v !== undefined)
    .map(([k, v]) => [k, String(v)]);
}

async function raw(method: "GET" | "POST", path: string, params: Params = {}, multipart = false) {
  if (isTauri) {
    const r = await invoke<{ status: number; body: string }>("qbt_request", {
      method,
      path,
      params: toPairs(params),
      multipart,
    });
    return r;
  }
  const pairs = toPairs(params);
  let res: Response;
  if (method === "GET") {
    const qs = new URLSearchParams(pairs).toString();
    res = await fetch(`/api/v2/${path}${qs ? "?" + qs : ""}`, { credentials: "include" });
  } else if (multipart) {
    const fd = new FormData();
    for (const [k, v] of pairs) fd.append(k, v);
    res = await fetch(`/api/v2/${path}`, { method: "POST", body: fd, credentials: "include" });
  } else {
    res = await fetch(`/api/v2/${path}`, {
      method: "POST",
      body: new URLSearchParams(pairs),
      credentials: "include",
    });
  }
  return { status: res.status, body: await res.text() };
}

async function call(method: "GET" | "POST", path: string, params: Params = {}, multipart = false) {
  const r = await raw(method, path, params, multipart);
  if (r.status === 403) throw new ApiError(403, "Sem permissão (faça login de novo)");
  if (r.status >= 400) throw new ApiError(r.status, r.body || `Erro ${r.status}`);
  return r.body;
}

async function json<T>(path: string, params: Params = {}): Promise<T> {
  const body = await call("GET", path, params);
  return JSON.parse(body) as T;
}

const post = (path: string, params: Params = {}) => call("POST", path, params);

// ---------- tipos ----------

export interface Torrent {
  hash: string;
  name: string;
  state: string;
  progress: number;
  dlspeed: number;
  upspeed: number;
  size: number;
  total_size: number;
  downloaded: number;
  uploaded: number;
  amount_left: number;
  eta: number;
  num_seeds: number;
  num_complete: number;
  num_leechs: number;
  num_incomplete: number;
  ratio: number;
  category: string;
  tags: string;
  added_on: number;
  completion_on: number;
  save_path: string;
  download_path?: string;
  content_path: string;
  seq_dl: boolean;
  f_l_piece_prio: boolean;
  magnet_uri: string;
  tracker: string;
  auto_tmm: boolean;
  availability: number;
  time_active: number;
  dl_limit: number;
  up_limit: number;
}

export interface ServerState {
  dl_info_speed: number;
  up_info_speed: number;
  dl_info_data: number;
  up_info_data: number;
  dl_rate_limit: number;
  up_rate_limit: number;
  alltime_dl: number;
  alltime_ul: number;
  global_ratio: string;
  free_space_on_disk: number;
  dht_nodes: number;
  total_peer_connections: number;
  connection_status: string;
  use_alt_speed_limits: boolean;
}

export interface Category {
  name: string;
  savePath: string;
}

export interface MainData {
  rid: number;
  full_update?: boolean;
  torrents?: Record<string, Partial<Torrent>>;
  torrents_removed?: string[];
  categories?: Record<string, Partial<Category>>;
  categories_removed?: string[];
  tags?: string[];
  tags_removed?: string[];
  server_state?: Partial<ServerState>;
}

export interface TorrentFile {
  index: number;
  name: string;
  size: number;
  progress: number;
  priority: number;
  piece_range: [number, number];
  availability: number;
}

export interface Properties {
  save_path: string;
  download_path?: string;
  piece_size: number;
  pieces_num: number;
  pieces_have: number;
  creation_date: number;
  comment: string;
  total_wasted: number;
  addition_date: number;
  completion_date: number;
  created_by: string;
  dl_speed_avg: number;
  up_speed_avg: number;
  time_elapsed: number;
  seeding_time: number;
  nb_connections: number;
  share_ratio: number;
  reannounce: number;
  total_downloaded: number;
  total_uploaded: number;
}

export interface Tracker {
  url: string;
  status: number;
  tier: number;
  num_peers: number;
  num_seeds: number;
  num_leeches: number;
  msg: string;
}

export interface Peer {
  ip: string;
  port: number;
  client: string;
  country?: string;
  country_code?: string;
  progress: number;
  dl_speed: number;
  up_speed: number;
  connection: string;
  flags: string;
}

export interface SearchResult {
  fileName: string;
  fileUrl: string;
  fileSize: number;
  nbSeeders: number;
  nbLeechers: number;
  siteUrl: string;
  descrLink: string;
}

export interface SearchPlugin {
  name: string;
  fullName: string;
  enabled: boolean;
  version: string;
  url: string;
  supportedCategories: { id: string; name: string }[] | string[];
}

// ---------- chamadas ----------

let webApi = "2.11";
/** qBittorrent 5 trocou pause/resume por stop/start */
const v5 = () => {
  const [a, b] = webApi.split(".").map(Number);
  return a > 2 || (a === 2 && b >= 11);
};

export const qbt = {
  async connect(url: string) {
    if (isTauri) await invoke("qbt_connect", { baseUrl: url });
  },
  async login(username: string, password: string) {
    const r = await raw("POST", "auth/login", { username, password });
    if (r.status === 403) throw new ApiError(403, "IP bloqueado por tentativas demais");
    if (r.body.trim() !== "Ok.") {
      // Pode estar sem login (bypass de localhost): testa direto
      const t = await raw("GET", "app/version");
      if (t.status !== 200) throw new ApiError(401, "Usuário ou senha incorretos");
    }
  },
  async version() {
    const [app, api] = await Promise.all([call("GET", "app/version"), call("GET", "app/webapiVersion")]);
    webApi = api.trim();
    return { app: app.trim(), api: webApi };
  },
  preferences: () => json<Record<string, unknown>>("app/preferences"),
  shutdown: () => post("app/shutdown"),
  setPreferences: (prefs: Record<string, unknown>) => post("app/setPreferences", { json: JSON.stringify(prefs) }),
  maindata: (rid: number) => json<MainData>("sync/maindata", { rid }),
  files: (hash: string) => json<TorrentFile[]>("torrents/files", { hash }),
  properties: (hash: string) => json<Properties>("torrents/properties", { hash }),
  trackers: (hash: string) => json<Tracker[]>("torrents/trackers", { hash }),
  peers: (hash: string) =>
    json<{ peers?: Record<string, Peer> }>("sync/torrentPeers", { hash, rid: 0 }),
  pieceStates: (hash: string) => json<number[]>("torrents/pieceStates", { hash }),

  start: (hashes: string[]) => post(v5() ? "torrents/start" : "torrents/resume", { hashes: hashes.join("|") }),
  stop: (hashes: string[]) => post(v5() ? "torrents/stop" : "torrents/pause", { hashes: hashes.join("|") }),
  startAll: () => post(v5() ? "torrents/start" : "torrents/resume", { hashes: "all" }),
  stopAll: () => post(v5() ? "torrents/stop" : "torrents/pause", { hashes: "all" }),
  remove: (hashes: string[], deleteFiles: boolean) =>
    post("torrents/delete", { hashes: hashes.join("|"), deleteFiles }),
  recheck: (hashes: string[]) => post("torrents/recheck", { hashes: hashes.join("|") }),
  reannounce: (hashes: string[]) => post("torrents/reannounce", { hashes: hashes.join("|") }),
  toggleSequential: (hashes: string[]) => post("torrents/toggleSequentialDownload", { hashes: hashes.join("|") }),
  toggleFirstLast: (hashes: string[]) => post("torrents/toggleFirstLastPiecePrio", { hashes: hashes.join("|") }),
  setForceStart: (hashes: string[], value: boolean) =>
    post("torrents/setForceStart", { hashes: hashes.join("|"), value }),
  filePrio: (hash: string, ids: number[], priority: number) =>
    post("torrents/filePrio", { hash, id: ids.join("|"), priority }),
  setCategory: (hashes: string[], category: string) =>
    post("torrents/setCategory", { hashes: hashes.join("|"), category }),
  setAutoManagement: (hashes: string[], enable: boolean) =>
    post("torrents/setAutoManagement", { hashes: hashes.join("|"), enable }),
  createCategory: (category: string, savePath = "") => post("torrents/createCategory", { category, savePath }),
  editCategory: (category: string, savePath: string) => post("torrents/editCategory", { category, savePath }),
  removeCategories: (names: string[]) => post("torrents/removeCategories", { categories: names.join("\n") }),
  addTags: (hashes: string[], tags: string[]) =>
    post("torrents/addTags", { hashes: hashes.join("|"), tags: tags.join(",") }),
  removeTags: (hashes: string[], tags: string[]) =>
    post("torrents/removeTags", { hashes: hashes.join("|"), tags: tags.join(",") }),
  createTags: (tags: string[]) => post("torrents/createTags", { tags: tags.join(",") }),
  deleteTags: (tags: string[]) => post("torrents/deleteTags", { tags: tags.join(",") }),
  rename: (hash: string, name: string) => post("torrents/rename", { hash, name }),
  toggleAltSpeed: () => post("transfer/toggleSpeedLimitsMode"),
  setDlLimit: (limit: number) => post("transfer/setDownloadLimit", { limit }),
  setUpLimit: (limit: number) => post("transfer/setUploadLimit", { limit }),

  async addUrls(urls: string[], opts: AddOptions) {
    const body = await call(
      "POST",
      "torrents/add",
      { urls: urls.join("\n"), ...addFields(opts) },
      true
    );
    if (body.trim().startsWith("Fails")) throw new ApiError(400, "O qBittorrent recusou o link");
  },
  async addFiles(paths: string[], opts: AddOptions) {
    if (!isTauri) throw new Error("Envio de arquivo só no app desktop");
    const r = await invoke<{ status: number; body: string }>("qbt_add_files", {
      paths,
      fields: toPairs(addFields(opts)),
    });
    if (r.status >= 400 || r.body.trim().startsWith("Fails"))
      throw new ApiError(r.status, "O qBittorrent recusou o arquivo");
  },

  search: {
    plugins: () => json<SearchPlugin[]>("search/plugins"),
    start: (pattern: string, category = "all", plugins = "enabled") =>
      call("POST", "search/start", { pattern, category, plugins }).then((b) => JSON.parse(b) as { id: number }),
    status: (id: number) => json<{ id: number; status: string; total: number }[]>("search/status", { id }),
    results: (id: number, offset = 0, limit = 500) =>
      json<{ results: SearchResult[]; status: string; total: number }>("search/results", { id, offset, limit }),
    stop: (id: number) => post("search/stop", { id }),
    remove: (id: number) => post("search/delete", { id }),
    install: (url: string) => post("search/installPlugin", { sources: url }),
    update: () => post("search/updatePlugins"),
    enable: (names: string[], enable: boolean) => post("search/enablePlugin", { names: names.join("|"), enable }),
  },
};

export interface AssocStatus {
  magnet: "correnteza" | "outro" | "nenhum";
  torrent: "correnteza" | "outro" | "nenhum";
  magnetOwner: string;
  torrentOwner: string;
  supported: boolean;
}

export interface AddOptions {
  savepath?: string;
  category?: string;
  tags?: string;
  paused?: boolean;
  sequential?: boolean;
  firstLast?: boolean;
}

function addFields(o: AddOptions): Params {
  return {
    savepath: o.savepath || undefined,
    category: o.category || undefined,
    tags: o.tags || undefined,
    paused: o.paused ? "true" : undefined,
    stopped: o.paused ? "true" : undefined,
    sequentialDownload: o.sequential ? "true" : undefined,
    firstLastPiecePrio: o.firstLast ? "true" : undefined,
  };
}

// ---------- coisas do sistema (só no app desktop) ----------

export const sys = {
  findDefaults: () =>
    isTauri
      ? invoke<{ qbittorrent: string | null; player: string | null; lampiao: string | null }>("find_defaults")
      : Promise.resolve({ qbittorrent: null, player: null, lampiao: null }),
  launchApp: (exe: string, args: string[]) => invoke("launch_app", { exe, args }),
  qbtStartHidden: (exe: string, port: number) => invoke<number>("qbt_start_hidden", { exe, port }),
  qbtHideNow: () => (isTauri ? invoke<number>("qbt_hide_now") : Promise.resolve(0)),
  qbtSetManaged: (value: boolean) => (isTauri ? invoke("qbt_set_managed", { value }) : Promise.resolve()),
  qbtRestoreWindow: (exe: string) => invoke("qbt_restore_window", { exe }),
  assocStatus: () =>
    isTauri ? invoke<AssocStatus>("assoc_status") : Promise.resolve({ magnet: "nenhum", torrent: "nenhum", magnetOwner: "", torrentOwner: "", supported: false } as AssocStatus),
  assocRegister: () => invoke<AssocStatus>("assoc_register"),
  assocOpenSettings: () => invoke("assoc_open_settings"),
  launchQbt: (path: string) => invoke("launch_qbittorrent", { path }),
  resolveFile: (dirs: string[], rel: string) =>
    isTauri ? invoke<string | null>("resolve_file", { dirs, rel }) : Promise.resolve(null),
  openPlayer: (player: string, file: string, title: string, start = 0) =>
    invoke("open_player", { player, file, title, start: Math.floor(start) }),
  reveal: (path: string) => (isTauri ? invoke("reveal_path", { path }) : Promise.resolve()),
  setCloseToTray: (value: boolean) => (isTauri ? invoke("set_close_to_tray", { value }) : Promise.resolve()),
  takePendingArgs: () => (isTauri ? invoke<string[]>("take_pending_args") : Promise.resolve([] as string[])),
  setTrayTooltip: (text: string) => (isTauri ? invoke("set_tray_tooltip", { text }) : Promise.resolve()),
};

export function openUrl(url: string) {
  if (isTauri) return invoke("open_url", { url });
  window.open(url, "_blank");
  return Promise.resolve();
}

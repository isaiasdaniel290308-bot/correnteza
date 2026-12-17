const UNITS = ["B", "KB", "MB", "GB", "TB", "PB"];

export function bytes(n: number | undefined, digits = 1): string {
  if (n === undefined || n === null || isNaN(n) || n < 0) return "—";
  if (n < 1024) return `${n} B`;
  let i = 0;
  let v = n;
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v >= 100 ? 0 : digits).replace(".", ",")} ${UNITS[i]}`;
}

export function speed(n: number | undefined): string {
  if (!n) return "0 B/s";
  return `${bytes(n)}/s`;
}

export function eta(s: number | undefined): string {
  if (s === undefined || s < 0 || s >= 8640000) return "∞";
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}min`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h ${m % 60}min`;
  const d = Math.floor(h / 24);
  return `${d}d ${h % 24}h`;
}

export function duration(s: number | undefined): string {
  if (!s || s < 0) return "—";
  return eta(s);
}

export function percent(p: number | undefined, digits = 1): string {
  if (p === undefined) return "—";
  if (p >= 1) return "100%";
  return `${(p * 100).toFixed(digits).replace(".", ",")}%`;
}

export function ratio(r: number | undefined): string {
  if (r === undefined || r < 0) return "—";
  if (r > 9999) return "∞";
  return r.toFixed(2).replace(".", ",");
}

export function date(ts: number | undefined): string {
  if (!ts || ts <= 0) return "—";
  return new Date(ts * 1000).toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function relative(ts: number | undefined): string {
  if (!ts || ts <= 0) return "—";
  const diff = Date.now() / 1000 - ts;
  if (diff < 60) return "agora";
  if (diff < 3600) return `há ${Math.floor(diff / 60)} min`;
  if (diff < 86400) return `há ${Math.floor(diff / 3600)} h`;
  if (diff < 86400 * 30) return `há ${Math.floor(diff / 86400)} d`;
  return new Date(ts * 1000).toLocaleDateString("pt-BR");
}

/** Agrupamento dos ~20 estados do qBittorrent em poucos estados legíveis */
export type Status = "baixando" | "semeando" | "pausado" | "concluido" | "fila" | "parado" | "verificando" | "erro" | "metadados";

export function statusOf(state: string, progress: number): Status {
  switch (state) {
    case "error":
    case "missingFiles":
      return "erro";
    case "metaDL":
    case "forcedMetaDL":
      return "metadados";
    case "downloading":
    case "forcedDL":
      return "baixando";
    case "stalledDL":
      return "parado";
    case "uploading":
    case "forcedUP":
      return "semeando";
    case "stalledUP":
      return "concluido";
    case "pausedDL":
    case "stoppedDL":
      return "pausado";
    case "pausedUP":
    case "stoppedUP":
      return "concluido";
    case "queuedDL":
    case "queuedUP":
      return "fila";
    case "checkingDL":
    case "checkingUP":
    case "checkingResumeData":
    case "allocating":
    case "moving":
      return "verificando";
    default:
      return progress >= 1 ? "concluido" : "parado";
  }
}

export const statusLabel: Record<Status, string> = {
  baixando: "Baixando",
  semeando: "Semeando",
  pausado: "Pausado",
  concluido: "Concluído",
  fila: "Na fila",
  parado: "Sem fontes",
  verificando: "Verificando",
  erro: "Erro",
  metadados: "Buscando dados",
};

export function isPaused(state: string) {
  return state.startsWith("paused") || state.startsWith("stopped");
}

export function isActive(t: { dlspeed: number; upspeed: number }) {
  return t.dlspeed > 1024 || t.upspeed > 1024;
}

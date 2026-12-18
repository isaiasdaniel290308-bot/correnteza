// Ponte com o servidor de vídeo do Rust (player interno)
import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "./api";

export interface MkvTrack {
  number: number;
  kind: "video" | "audio" | "subtitle" | "other";
  codec: string;
  language: string;
  name: string;
  default: boolean;
  forced: boolean;
  width: number;
  height: number;
}

export interface SubTrack {
  id: string;
  label: string;
  language: string;
  languageName: string;
  codec: string;
  default: boolean;
  forced: boolean;
  content: string;
  external: boolean;
}

export interface Probe {
  container: string;
  tracks: MkvTrack[];
  durationMs: number;
  subtitles: SubTrack[];
  fonts: string[];
  readUntil: number;
  complete: boolean;
}

export const media = {
  open: (args: {
    hash: string;
    dirs: string[];
    rel: string;
    fileOffset: number;
    size: number;
    pieceSize: number;
    complete: boolean;
  }) => invoke<{ token: string; url: string }>("media_open", args),
  close: (token: string) => (isTauri ? invoke("media_close", { token }) : Promise.resolve()),
  probe: (token: string, limit: number | null) => invoke<Probe>("media_probe", { token, limit }),
};

// ---------- o que o player interno consegue tocar ----------

const VIDEO_OK = ["V_MPEG4/ISO/AVC", "V_VP8", "V_VP9", "V_AV1"];
const AUDIO_OK = ["A_AAC", "A_OPUS", "A_VORBIS", "A_FLAC", "A_MPEG/L3", "A_MPEG/L2", "A_PCM"];

const AUDIO_NAMES: Record<string, string> = {
  A_AC3: "AC3 (Dolby Digital)",
  A_EAC3: "E-AC3 (Dolby Digital Plus)",
  A_DTS: "DTS",
  A_TRUEHD: "Dolby TrueHD",
  A_MLP: "Dolby TrueHD",
};

function hevcSupported() {
  const v = document.createElement("video");
  return (
    v.canPlayType('video/mp4; codecs="hvc1.1.6.L93.B0"') !== "" ||
    v.canPlayType('video/mp4; codecs="hev1.1.6.L93.B0"') !== ""
  );
}

/** Devolve o motivo se o player interno não der conta, ou null se der. */
export function unsupportedReason(p: Probe | null): string | null {
  if (!p || p.container !== "matroska") return null;
  const video = p.tracks.find((t) => t.kind === "video");
  const audios = p.tracks.filter((t) => t.kind === "audio");
  const audio = audios.find((t) => t.default) ?? audios[0];
  if (video) {
    const ok = VIDEO_OK.some((c) => video.codec.startsWith(c)) || (video.codec.startsWith("V_MPEGH/ISO/HEVC") && hevcSupported());
    if (!ok) {
      const name = video.codec.startsWith("V_MPEGH") ? "HEVC (H.265)" : video.codec.replace(/^V_/, "");
      return `o vídeo é ${name}`;
    }
  }
  if (audio && !AUDIO_OK.some((c) => audio.codec.startsWith(c))) {
    const name = Object.entries(AUDIO_NAMES).find(([k]) => audio.codec.startsWith(k))?.[1] ?? audio.codec.replace(/^A_/, "");
    return `o áudio é ${name}`;
  }
  return null;
}

const LANGS: Record<string, string> = {
  por: "Português", pt: "Português", "pt-br": "Português", eng: "Inglês", en: "Inglês", jpn: "Japonês", ja: "Japonês",
  spa: "Espanhol", es: "Espanhol", fre: "Francês", fra: "Francês", fr: "Francês", ger: "Alemão", deu: "Alemão", de: "Alemão",
  ita: "Italiano", it: "Italiano", rus: "Russo", ru: "Russo", kor: "Coreano", ko: "Coreano", chi: "Chinês", zho: "Chinês", zh: "Chinês",
};

export function langName(code: string) {
  const c = (code || "").toLowerCase();
  return LANGS[c] ?? LANGS[c.split("-")[0]] ?? (c === "und" || !c ? "" : code.toUpperCase());
}

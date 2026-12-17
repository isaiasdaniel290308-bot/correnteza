// Organização automática: descobre o tipo de conteúdo de um torrent
// pelo nome e pelas extensões dos arquivos e sugere uma categoria.

export interface Kind {
  id: string;
  label: string;
  color: string;
}

export const KINDS: Kind[] = [
  { id: "Anime", label: "Anime", color: "#e8a33d" },
  { id: "Séries", label: "Séries", color: "#c97b63" },
  { id: "Filmes", label: "Filmes", color: "#b9a36a" },
  { id: "Jogos", label: "Jogos", color: "#8fb07a" },
  { id: "Música", label: "Música", color: "#a58fc4" },
  { id: "Leitura", label: "Leitura", color: "#6fa3b5" },
  { id: "Programas", label: "Programas", color: "#8a96a8" },
];

const VIDEO = /\.(mkv|mp4|avi|webm|m4v|mov|ts|m2ts|wmv|flv)$/i;
const AUDIO = /\.(flac|mp3|m4a|aac|ogg|opus|wav|alac|ape|wv)$/i;
const BOOK = /\.(epub|pdf|cbz|cbr|mobi|azw3|djvu)$/i;
const EXEC = /\.(exe|msi|iso|bin|img|dmg|apk|appimage)$/i;

export const isVideo = (name: string) => VIDEO.test(name);

const ANIME_GROUPS =
  /\[(subsplease|erai-raws|horriblesubs|judas|ember|asw|yameii|sallysubs|toonshub|anime time|commie|gjm|coalgirls|seed of might|kienzan|df68|beatrice-raws|vcb-studio|moozzi2|ohys-raws|neko-raws)\]/i;
const GAME_WORDS = /\b(fitgirl|dodi|repack|gog|codex|empress|tenoke|rune|elamigos|kaos|razor1911|skidrow|plaza|steamrip|flt)\b/i;
const EPISODE = /\bS\d{1,2}E\d{1,3}\b|\bS\d{1,2}\b|\b(season|temporada)\s*\d+|\b\d{1,2}x\d{2}\b|complete series/i;
const YEAR = /[\[(. ]((19|20)\d{2})[\]). ]/;
const RES = /\b(2160p|1080p|720p|480p|4k|bluray|blu-ray|web-?dl|webrip|bdrip|hdrip|remux|x264|x265|hevc)\b/i;
const MUSIC_WORDS = /\b(discography|discografia|album|flac|320\s?kbps|ost|soundtrack|vinyl)\b/i;
const BOOK_WORDS = /\b(epub|ebook|e-book|manga|mangá|comics?|quadrinhos|volume|vol\.\s?\d+)\b/i;
const ANIME_EP = /\s-\s\d{1,4}(v\d)?\s*[\[(]/; // "Nome - 05 [1080p]"

/**
 * @param name nome do torrent
 * @param files nomes dos arquivos (opcional, melhora o palpite)
 */
export function classify(name: string, files: { name: string; size: number }[] = []): string | null {
  // tamanho por tipo de arquivo
  const weight = { video: 0, audio: 0, book: 0, exec: 0 };
  for (const f of files) {
    if (VIDEO.test(f.name)) weight.video += f.size;
    else if (AUDIO.test(f.name)) weight.audio += f.size;
    else if (BOOK.test(f.name)) weight.book += f.size;
    else if (EXEC.test(f.name)) weight.exec += f.size;
  }
  const total = files.reduce((s, f) => s + f.size, 0) || 1;
  const main = (Object.entries(weight) as [keyof typeof weight, number][]).sort((a, b) => b[1] - a[1])[0];
  const dominant = main[1] / total > 0.5 ? main[0] : null;
  const videoCount = files.filter((f) => VIDEO.test(f.name)).length;

  if (GAME_WORDS.test(name)) return "Jogos";
  if (ANIME_GROUPS.test(name) || /\banime\b/i.test(name)) return "Anime";
  if (/^\[[^\]]+\]/.test(name) && (ANIME_EP.test(name) || dominant === "video" || RES.test(name))) return "Anime";

  if (dominant === "audio" || (!files.length && MUSIC_WORDS.test(name))) return "Música";
  if (dominant === "book" || (!files.length && BOOK_WORDS.test(name))) return "Leitura";

  if (dominant === "video" || (!files.length && RES.test(name))) {
    if (EPISODE.test(name) || videoCount > 3) return "Séries";
    return "Filmes";
  }
  if (EPISODE.test(name) && RES.test(name)) return "Séries";
  if (YEAR.test(name) && RES.test(name)) return "Filmes";

  if (dominant === "exec") return /setup|install/i.test(files.map((f) => f.name).join(" ")) && /game|jogo/i.test(name) ? "Jogos" : "Programas";
  return null;
}

/** Cor estável para categorias que não são dos tipos padrão */
export function categoryColor(name: string): string {
  const k = KINDS.find((k) => k.id === name);
  if (k) return k.color;
  if (!name) return "#5d626b";
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const hues = [28, 12, 48, 96, 200, 265, 330, 170];
  return `hsl(${hues[h % hues.length]} 38% 62%)`;
}

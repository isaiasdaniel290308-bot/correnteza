// "Assistir enquanto baixa": liga download sequencial, dá prioridade máxima
// ao arquivo escolhido, espera um pedaço contínuo do começo e abre no player
// interno (com ambient light) ou no MPV.

import { qbt, sys, isTauri, type TorrentFile } from "./api";
import { media } from "./media";
import { isVideo } from "./organize";
import { isPaused } from "./format";
import { store } from "./store.svelte";

const running = new Set<string>();

export function videoFiles(files: TorrentFile[]) {
  return files.filter((f) => isVideo(f.name)).sort((a, b) => a.name.localeCompare(b.name, "pt-BR", { numeric: true }));
}

export async function watchBiggest(hash: string) {
  const files = await qbt.files(hash);
  const vids = videoFiles(files);
  if (!vids.length) {
    store.toast("Esse torrent não tem arquivo de vídeo", "erro");
    return;
  }
  const biggest = [...vids].sort((a, b) => b.size - a.size)[0];
  // se for série, pega o primeiro episódio que ainda não terminou
  const target = vids.length > 2 ? vids.find((v) => v.progress < 1) ?? vids[0] : biggest;
  return watch(hash, target);
}

const shortName = (n: string) => n.split(/[/\\]/).pop() ?? n;

export async function watch(hash: string, file: TorrentFile, opts: { forceMpv?: boolean } = {}) {
  if (!isTauri) {
    store.toast("Assistir só funciona no app desktop", "erro");
    return;
  }
  const key = `${hash}:${file.index}`;
  if (running.has(key)) return;
  running.add(key);
  const short = shortName(file.name);
  const internal = store.settings.playerMode === "interno" && !opts.forceMpv;
  const tid = store.toast(`Preparando ${short}…`, "info", 0);
  let cancelled = false;
  store.updateToast(tid, { action: { label: "Cancelar", run: () => (cancelled = true) } });

  try {
    const t = store.torrents[hash];
    const props = await qbt.properties(hash);
    const pieceSize = props.piece_size || 1 << 20;

    if (file.progress < 1) {
      if (t && !t.seq_dl) await qbt.toggleSequential([hash]);
      if (t && !t.f_l_piece_prio) await qbt.toggleFirstLast([hash]);
      if (file.priority !== 7) await qbt.filePrio(hash, [file.index], 7);
      if (t && isPaused(t.state)) await qbt.start([hash]);

      const [first, last] = file.piece_range;
      const total = last - first + 1;
      // o player interno espera sozinho pelas próximas partes; precisa de menos folga
      const wantMB = internal ? Math.min(store.settings.bufferMB, 16) : store.settings.bufferMB;
      const wantBytes = Math.min(file.size * 0.05, wantMB * 1024 * 1024);
      const need = Math.max(2, Math.min(total, Math.ceil(wantBytes / pieceSize)));

      for (;;) {
        if (cancelled) throw new Error("cancelado");
        const states = await qbt.pieceStates(hash);
        let have = 0;
        for (let i = first; i <= last && states[i] === 2; i++) have++;
        const lastOk = states[last] === 2 || total <= need;
        const p = Math.min(1, have / need);
        store.updateToast(tid, {
          text: `Carregando ${short} · ${Math.round(p * 100)}%${lastOk ? "" : " (aguardando fim do arquivo)"}`,
          progress: p,
        });
        if (have >= need && lastOk) break;
        await new Promise((r) => setTimeout(r, 1000));
      }
    }

    const tor = store.torrents[hash];
    const dirs = [props.download_path ?? "", tor?.download_path ?? "", props.save_path, tor?.save_path ?? ""].filter(Boolean);
    let path: string | null = null;
    for (let i = 0; i < 10 && !path; i++) {
      path = await sys.resolveFile(dirs, file.name);
      if (!path) await new Promise((r) => setTimeout(r, 800));
    }
    if (!path) throw new Error("Não achei o arquivo no disco");

    if (internal) {
      const files = await qbt.files(hash);
      const ordered = [...files].sort((a, b) => a.index - b.index);
      let offset = 0;
      for (const f of ordered) {
        if (f.index === file.index) break;
        offset += f.size;
      }
      const opened = await media.open({
        hash,
        dirs,
        rel: file.name,
        fileOffset: offset,
        size: file.size,
        pieceSize,
        complete: file.progress >= 1,
      });
      if (store.player) await closePlayer();
      store.player = {
        hash,
        fileIndex: file.index,
        title: short.replace(/\.[^.]+$/, ""),
        torrentName: tor?.name ?? "",
        url: opened.url,
        token: opened.token,
        complete: file.progress >= 1,
        fileOffset: offset,
        pieceSize,
        size: file.size,
        dirs,
        rel: file.name,
        videos: videoFiles(files),
      };
      store.dismiss(tid);
    } else {
      await sys.openPlayer(store.settings.player, path, short);
      store.dismiss(tid);
      store.toast(`Abrindo ${short}`, "ok", 3000);
    }
  } catch (e) {
    store.dismiss(tid);
    const msg = (e as Error).message ?? String(e);
    if (msg !== "cancelado") store.toast(`Não deu pra abrir: ${msg}`, "erro", 7000);
  } finally {
    running.delete(key);
  }
}

export async function closePlayer() {
  const p = store.player;
  store.player = null;
  if (p) await media.close(p.token);
}

/** Troca o player interno pelo MPV no mesmo arquivo */
export async function openCurrentInMpv(at = 0) {
  const p = store.player;
  if (!p) return;
  const path = await sys.resolveFile(p.dirs, p.rel);
  await closePlayer();
  if (!path) {
    store.toast("Não achei o arquivo no disco", "erro");
    return;
  }
  await sys.openPlayer(store.settings.player, path, p.title, at);
}

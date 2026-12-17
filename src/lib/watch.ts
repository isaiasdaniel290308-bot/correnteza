// "Assistir enquanto baixa": liga download sequencial, dá prioridade máxima
// ao arquivo escolhido, espera um pedaço contínuo do começo e abre no MPV.

import { qbt, sys, isTauri, type TorrentFile } from "./api";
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

export async function watch(hash: string, file: TorrentFile) {
  if (!isTauri) {
    store.toast("Abrir no player só funciona no app desktop", "erro");
    return;
  }
  const key = `${hash}:${file.index}`;
  if (running.has(key)) return;
  running.add(key);
  const short = file.name.split(/[/\\]/).pop() ?? file.name;
  const tid = store.toast(`Preparando ${short}…`, "info", 0);
  let cancelled = false;
  store.updateToast(tid, { action: { label: "Cancelar", run: () => (cancelled = true) } });

  try {
    const t = store.torrents[hash];
    if (file.progress < 1) {
      if (t && !t.seq_dl) await qbt.toggleSequential([hash]);
      if (t && !t.f_l_piece_prio) await qbt.toggleFirstLast([hash]);
      if (file.priority !== 7) await qbt.filePrio(hash, [file.index], 7);
      if (t && isPaused(t.state)) await qbt.start([hash]);

      const props = await qbt.properties(hash);
      const pieceSize = props.piece_size || 1 << 20;
      const [first, last] = file.piece_range;
      const total = last - first + 1;
      const wantBytes = Math.min(file.size * 0.05, store.settings.bufferMB * 1024 * 1024);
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
    const props = await qbt.properties(hash);
    const dirs = [props.download_path ?? "", tor?.download_path ?? "", props.save_path, tor?.save_path ?? ""];
    let path: string | null = null;
    for (let i = 0; i < 10 && !path; i++) {
      path = await sys.resolveFile(dirs, file.name);
      if (!path) await new Promise((r) => setTimeout(r, 800));
    }
    if (!path) throw new Error("Não achei o arquivo no disco");
    await sys.openPlayer(store.settings.player, path, short);
    store.dismiss(tid);
    store.toast(`Abrindo ${short}`, "ok", 3000);
  } catch (e) {
    store.dismiss(tid);
    const msg = (e as Error).message ?? String(e);
    if (msg !== "cancelado") store.toast(`Não deu pra abrir: ${msg}`, "erro", 7000);
  } finally {
    running.delete(key);
  }
}

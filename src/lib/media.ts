// Servidor de vídeo do Correnteza: entrega o arquivo ainda baixando
// para o Lampião (ele espera as partes que faltam chegarem).
import { invoke } from "@tauri-apps/api/core";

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
};

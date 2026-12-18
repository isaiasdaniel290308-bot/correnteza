# Correnteza

Interface nova para o qBittorrent. O qBittorrent continua fazendo o download por trás; o Correnteza só troca a cara e adiciona recursos.

## Como instalar

1. Precisa ter **Node.js** (nodejs.org, versão LTS) e **Rust** (rustup.rs, com o Visual Studio Build Tools que ele pede).
2. Dê dois cliques em `COMPILAR.bat`. No fim abre a pasta com o instalador `Correnteza_0.1.0_x64-setup.exe`.

## Ligar a interface web do qBittorrent (uma vez só)

No qBittorrent: **Ferramentas → Opções → Interface Web**

- marque a interface web, porta **8080**
- marque **Ignorar autenticação para clientes no localhost** (ou ponha usuário e senha no Correnteza)

Em **Comportamento**, ligue *mostrar ícone na área de notificação*, *minimizar para a área de notificação* e *iniciar minimizado* para o qBittorrent ficar escondido. O Correnteza abre o qBittorrent sozinho se ele estiver fechado.

## O que tem

- **Lista organizada**: status agrupados em poucos estados legíveis, categorias com cor, tags, filtro por nome, ordenação clicando nos títulos das colunas, seleção com Ctrl/Shift e menu de botão direito.
- **Organização automática**: torrents novos vão para Anime, Séries, Filmes, Jogos, Música, Leitura ou Programas pelo nome e pelos arquivos. Os que você já tinha não são mexidos (tem um botão em Ajustes para organizar os sem categoria). Se a categoria tiver pasta definida, o arquivo vai para lá.
- **Assistir enquanto baixa no Lampião**: o Correnteza liga o download em ordem, prioriza o episódio e abre no Lampião (player baseado no VLC, com ambient light, que fica na pasta `lampiao/`). Enquanto o arquivo baixa, o Lampião lê pelo Correnteza, que segura cada pedaço até ele chegar. Também dá para usar o MPV em Ajustes.
- **Busca**: usa os sites de busca do qBittorrent (precisa do Python instalado).
- **Estatísticas**: gráfico de velocidade dos últimos 10 minutos, totais, ratio, espaço por categoria.
- **Bandeja**: fechar a janela deixa o app na bandeja, com pausar/retomar tudo e limite alternativo.
- Arrastar `.torrent` para a janela, colar link magnet com Ctrl+V, e abrir `.torrent` com dois cliques (o instalador associa a extensão).

## Atalhos

| Tecla | Ação |
| --- | --- |
| Ctrl+V | adicionar link magnet copiado |
| Espaço | pausar/retomar selecionados |
| Delete | remover selecionados |
| Ctrl+A | selecionar todos |
| ↑ ↓ | andar pela lista |
| Esc | limpar seleção |


## Desenvolvimento

`npm run tauri dev` abre com recarga automática. `npm run dev` abre só a interface no navegador (usa o qBittorrent em `http://127.0.0.1:8080`; troque com a variável `QBT_URL`).

Estrutura: `src-tauri/src/lib.rs` é a ponte com o qBittorrent, player, bandeja; `src/lib/` tem a API, o estado, a organização e o "assistir"; `src/components/` são as telas.

## Lampião (player)

Fica em `lampiao/`. É um player próprio feito em Rust que usa a libVLC por baixo, então toca tudo que o VLC toca (H.265, AC3/DTS, legendas ASS de anime com as fontes do .mkv, troca de áudio e legenda). O vídeo é desenhado pelo app, o que permite o ambient light: o brilho em volta acompanha as cores da cena.

Atalhos: Espaço pausa · ← → 10s (Shift 3s, Ctrl 1min) · ↑ ↓ volume · M mudo · F ou duplo clique tela cheia · N/P próximo/anterior · V troca legenda · B troca áudio · G/H atraso da legenda · J/L atraso do áudio · [ ] velocidade · A ambient light · Home volta ao início · Ctrl+O abrir.

Ele continua de onde você parou, monta a lista com os outros vídeos da mesma pasta e passa sozinho para o próximo episódio. O instalador sai em Releases junto com o do Correnteza.

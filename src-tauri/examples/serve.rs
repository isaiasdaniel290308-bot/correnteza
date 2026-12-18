// Servidor de teste: cargo run --example serve -- <arquivo> <tamanho_peça>
// O estado das peças vem de /tmp/pieces.json (simula o qBittorrent).
use std::sync::Arc;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::PathBuf::from(&args[1]);
    let piece: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(262144);
    let size = std::fs::metadata(&path).unwrap().len();
    let fetch: correnteza_lib::media::PieceFetcher = Arc::new(|_h: &str| {
        let s = std::fs::read_to_string("/tmp/pieces.json").ok()?;
        serde_json::from_str(&s).ok()
    });
    let media = correnteza_lib::media::start(8790, fetch);
    let dir = path.parent().unwrap().to_string_lossy().to_string();
    let rel = path.file_name().unwrap().to_string_lossy().to_string();
    let o = media.open("teste".into(), vec![dir], rel, 0, size, piece, false);
    let probe = media.probe(&o.token, None).unwrap();
    let out = serde_json::json!({ "url": o.url, "probe": probe });
    std::fs::write("/tmp/serve.json", out.to_string()).unwrap();
    println!("{}", o.url);
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

// Teste rápido do leitor de .mkv: cargo run --example probe -- arquivo.mkv [limite_bytes]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let limit = args.get(2).and_then(|s| s.parse().ok());
    let t = std::time::Instant::now();
    let p = correnteza_lib::mkv::parse(std::path::Path::new(&args[1]), limit).unwrap();
    println!(
        "lido até {} (completo: {}) em {:?}",
        p.read_until,
        p.complete,
        t.elapsed()
    );
    println!(
        "duração {} ms, {} eventos, {} fontes",
        p.duration_ms,
        p.events.len(),
        p.fonts.len()
    );
    for f in &p.fonts {
        println!("  fonte {} ({} bytes)", f.name, f.data.len());
    }
    for tr in &p.tracks {
        println!(
            "faixa {} {} {} {} '{}' default={}",
            tr.number, tr.kind, tr.codec, tr.language, tr.name, tr.default
        );
        if tr.kind == "subtitle" {
            println!("{}", correnteza_lib::mkv::build_ass(tr, &p.events));
        }
    }
}

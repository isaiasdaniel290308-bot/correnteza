// Teste: prepara o .ini do qBittorrent e abre ele. cargo run --example hostprep -- <exe> <porta>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let port = correnteza_lib::qbt_host::prepare_hidden(&a[1], a[2].parse().unwrap()).unwrap();
    println!("porta {}", port);
    correnteza_lib::qbt_host::launch(&a[1]).unwrap();
}

fn main() {
    // ícone e nome do .exe no Windows
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "Lampião");
        res.set("ProductName", "Lampião");
        res.compile().expect("recurso do Windows");
    }
}

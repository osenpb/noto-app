fn main() {
    // Incrusta el icono en el .exe (el que ve el Explorador, Inicio y la barra de tareas).
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Noto");
        res.set("CompanyName", "Osen");
        res.set("LegalCopyright", "Creado por Osen");
        res.set("FileDescription", "Noto - notas rápidas");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no se pudo incrustar el icono: {e}");
        }
    }
}

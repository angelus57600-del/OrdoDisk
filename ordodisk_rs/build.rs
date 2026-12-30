// winresource n'est disponible que lorsque la compilation se fait sous Windows.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        let ico = std::path::Path::new("../OrdoDisk.ico");
        if ico.exists() {
            res.set_icon("../OrdoDisk.ico");
        }
        res.set("ProductName", "OrdoDisk");
        res.set("FileDescription", "OrdoDisk - Organisateur intelligent de disque");
        let _ = res.compile();
    }
}

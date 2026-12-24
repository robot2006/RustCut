fn main() {
    if cfg!(target_os = "windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("FileDescription", "RustCut");
        res.set("ProductName", "RustCut");
        res.set("LegalCopyright", "RustCut Team");
        res.set("FileVersion", "1.0");
        res.set("ProductVersion", "1.0");
        res.compile().unwrap();
    }
}
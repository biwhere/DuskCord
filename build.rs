fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/app.ico");
        println!("cargo:rerun-if-changed=assets/duskcord.manifest");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set_manifest_file("assets/duskcord.manifest");
        res.set("ProductName", "DuskCord");
        res.set("FileDescription", "DuskCord — Lightweight Discord Client");
        res.set("OriginalFilename", "duskcord.exe");
        res.set("LegalCopyright", "DuskCord");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows resources: {}", e);
        }
    }
}

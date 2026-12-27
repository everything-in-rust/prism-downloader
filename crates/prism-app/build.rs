fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "Prism Downloader");
        res.set(
            "FileDescription",
            "Fast, lightweight multi-connection download manager and parallel ZIP extractor",
        );
        res.set("CompanyName", "Everything in Rust");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Everything in Rust Contributors (MIT)",
        );
        res.set("OriginalFilename", "prism-app.exe");
        res.set("InternalName", "prism-app");
        res.set_icon("assets/prism.ico");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed Windows version metadata: {err}");
        }
    }
}

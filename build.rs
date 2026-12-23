fn main() {
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico");
        r.set("ProductName", "JW Video Downloader");
        r.set("FileDescription", "JW Video Downloader");
        r.set("CompanyName", "tst");
        r.set("LegalCopyright", "© 2026 tst-jw, licence MIT");
        // Français (France) : remplit la ligne « Langue » des propriétés Windows.
        r.set_language(0x040C);
        r.set("OriginalFilename", "jw-video-downloader.exe");
        r.set_manifest_file("assets/app.manifest");
        r.compile().unwrap();
    }
}

fn main() {
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico");
        r.set("ProductName", "JW Video Downloader");
        r.set("FileDescription", "Téléchargeur de vidéos jw.org");
        r.set("CompanyName", "tst");
        r.set("LegalCopyright", "© tst");
        r.set("OriginalFilename", "jw-video-downloader.exe");
        r.set_manifest_file("assets/app.manifest");
        r.compile().unwrap();
    }
}

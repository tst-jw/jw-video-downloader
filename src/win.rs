//! Fonctions de Windows appelées directement, sans passer par PowerShell, rundll32 ni explorer :
//! un programme qui lance ces outils en cachette ressemble à un virus pour Windows Defender.
use std::path::Path;

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[repr(C)]
    struct FileOp {
        hwnd: *mut c_void,
        func: u32,
        from: *const u16,
        to: *const u16,
        flags: u16,
        aborted: i32,
        mappings: *mut c_void,
        title: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(hwnd: *mut c_void, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
        fn SHFileOperationW(op: *mut FileOp) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(mem: *mut c_void) -> i32;
        fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> { s.encode_wide().chain(Some(0)).collect() }

    /// Comme un double-clic : fichier, dossier ou adresse (https:, mailto:, jwlibrary:).
    pub fn open(target: &std::ffi::OsStr) -> bool {
        let (verb, target) = (wide("open".as_ref()), wide(target));
        unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), 1) > 32 }
    }

    /// Corbeille de Windows, sans confirmation (déjà demandée par l'application).
    pub fn to_bin(f: &Path) -> bool {
        let full = std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf());
        // Liste terminée par deux zéros.
        let from: Vec<u16> = full.as_os_str().encode_wide().chain([0, 0]).collect();
        const FO_DELETE: u32 = 3;
        const FOF_SILENT: u16 = 0x4;
        const FOF_NOCONFIRMATION: u16 = 0x10;
        const FOF_ALLOWUNDO: u16 = 0x40;
        let mut op = FileOp {
            hwnd: std::ptr::null_mut(), func: FO_DELETE, from: from.as_ptr(), to: std::ptr::null(),
            flags: FOF_SILENT | FOF_NOCONFIRMATION | FOF_ALLOWUNDO, aborted: 0,
            mappings: std::ptr::null_mut(), title: std::ptr::null(),
        };
        unsafe { SHFileOperationW(&mut op) == 0 && op.aborted == 0 }
    }

    /// Met le fichier lui-même dans le presse-papiers, comme « Copier » dans l'Explorateur.
    pub fn copy_file(f: &Path) -> bool {
        let full = std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf());
        let path: Vec<u16> = full.as_os_str().encode_wide().chain([0, 0]).collect();
        // En-tête DROPFILES : position de la liste (20 octets), point, zone, texte large.
        let mut data: Vec<u8> = Vec::with_capacity(20 + path.len() * 2);
        for v in [20u32, 0, 0, 0, 1] { data.extend_from_slice(&v.to_le_bytes()); }
        for c in &path { data.extend_from_slice(&c.to_le_bytes()); }
        const CF_HDROP: u32 = 15;
        const GMEM_MOVEABLE: u32 = 0x2;
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, data.len());
            if mem.is_null() { return false; }
            let dest = GlobalLock(mem) as *mut u8;
            if dest.is_null() { GlobalFree(mem); return false; }
            std::ptr::copy_nonoverlapping(data.as_ptr(), dest, data.len());
            GlobalUnlock(mem);
            if OpenClipboard(std::ptr::null_mut()) == 0 { GlobalFree(mem); return false; }
            EmptyClipboard();
            // Une fois accepté, le presse-papiers garde la mémoire : il ne faut plus la libérer.
            let ok = !SetClipboardData(CF_HDROP, mem).is_null();
            if !ok { GlobalFree(mem); }
            CloseClipboard();
            ok
        }
    }
}

/// Ouvre un fichier ou un dossier avec le programme choisi dans Windows.
pub fn open(p: &Path) {
    #[cfg(windows)]
    sys::open(p.as_os_str());
    #[cfg(not(windows))]
    let _ = p;
}

/// Ouvre une adresse (mailto:, jwlibrary:, https:) avec le programme choisi dans Windows.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    sys::open(url.as_ref());
    #[cfg(not(windows))]
    let _ = url;
}

/// Met le fichier à la corbeille. Faux si Windows a refusé.
pub fn to_bin(f: &Path) -> bool {
    #[cfg(windows)]
    return sys::to_bin(f);
    #[cfg(not(windows))]
    { let _ = f; false }
}

/// Copie le fichier dans le presse-papiers (à coller dans un mail ou une messagerie).
pub fn copy_file(f: &Path) -> bool {
    #[cfg(windows)]
    return sys::copy_file(f);
    #[cfg(not(windows))]
    { let _ = f; false }
}

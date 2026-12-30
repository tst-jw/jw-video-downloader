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
        fn GetCurrentProcess() -> *mut c_void;
        fn GetPriorityClass(process: *mut c_void) -> u32;
        fn SetPriorityClass(process: *mut c_void, class: u32) -> i32;
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> { s.encode_wide().chain(Some(0)).collect() }

    /// Comme un double-clic : fichier, dossier ou adresse (https:, mailto:, jwlibrary:).
    /// Priorité du programme : `None` = « inférieure à la normale ». Renvoie l'ancienne.
    pub fn priority(class: Option<u32>) -> u32 {
        const BELOW_NORMAL: u32 = 0x4000;
        unsafe {
            let old = GetPriorityClass(GetCurrentProcess());
            SetPriorityClass(GetCurrentProcess(), class.unwrap_or(BELOW_NORMAL));
            old
        }
    }

    pub fn open(target: &std::ffi::OsStr) -> bool {
        let (verb, target) = (wide("open".as_ref()), wide(target));
        unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), 1) > 32 }
    }

    /// Corbeille de Windows, sans confirmation (déjà demandée par l'application).
    pub fn to_bin(files: &[std::path::PathBuf]) -> bool {
        if files.is_empty() { return true; }
        // Chemins complets séparés par un zéro, liste terminée par deux zéros.
        let mut from: Vec<u16> = Vec::new();
        for f in files {
            let full = std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf());
            from.extend(full.as_os_str().encode_wide().chain(Some(0)));
        }
        from.push(0);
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

/// Fait produire le PDF par Microsoft Word (COM), sans fenêtre et sans PowerShell ; par LibreOffice
/// sous Linux et macOS. Faux si le logiciel est absent ou a échoué.
pub fn word_pdf(source: &Path, dest: &Path) -> bool {
    #[cfg(windows)]
    {
        let (source, dest) = (source.to_path_buf(), dest.to_path_buf());
        // Fil à part : COM y est initialisé à notre façon, sans gêner la fenêtre.
        return std::thread::spawn(move || word::pdf(&source, &dest).is_ok()).join().unwrap_or(false);
    }
    #[cfg(not(windows))]
    crate::unix::office_pdf(source, dest)
}

#[cfg(windows)]
mod word {
    use std::path::Path;
    use windows::core::{BSTR, GUID, HSTRING, PCWSTR, VARIANT};
    use windows::Win32::System::Com::*;

    const LOCALE: u32 = 0x0400;

    fn call(obj: &IDispatch, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> windows::core::Result<VARIANT> {
        let wide = HSTRING::from(name);
        let names = [PCWSTR(wide.as_ptr())];
        let mut id = 0;
        unsafe { obj.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, LOCALE, &mut id)? };
        // COM attend les arguments dans l'ordre inverse.
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let params = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        let mut result = VARIANT::default();
        unsafe { obj.Invoke(id, &GUID::zeroed(), LOCALE, flags, &params, Some(&mut result), None, None)? };
        Ok(result)
    }

    fn object(v: &VARIANT) -> windows::core::Result<IDispatch> { IDispatch::try_from(v) }

    pub fn pdf(source: &Path, dest: &Path) -> windows::core::Result<()> {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let clsid = unsafe { CLSIDFromProgID(windows::core::w!("Word.Application"))? };
        let word: IDispatch = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER)? };
        let done = (|| {
            let documents = object(&call(&word, "Documents", DISPATCH_PROPERTYGET, &[])?)?;
            let source = VARIANT::from(BSTR::from(source.display().to_string()));
            // Open(FileName, ConfirmConversions = faux, ReadOnly = vrai)
            let doc = object(&call(&documents, "Open", DISPATCH_METHOD, &[source, VARIANT::from(false), VARIANT::from(true)])?)?;
            // 17 = wdExportFormatPDF
            let out = VARIANT::from(BSTR::from(dest.display().to_string()));
            let r = call(&doc, "ExportAsFixedFormat", DISPATCH_METHOD, &[out, VARIANT::from(17i32)]);
            let _ = call(&doc, "Close", DISPATCH_METHOD, &[VARIANT::from(false)]);
            r.map(|_| ())
        })();
        let _ = call(&word, "Quit", DISPATCH_METHOD, &[]);
        drop(word);
        unsafe { CoUninitialize(); }
        done
    }
}

/// Tant qu'il existe, l'application laisse passer les autres programmes avant elle (priorité plus basse).
pub struct LowPriority(#[allow(dead_code)] u32);

impl LowPriority {
    pub fn new() -> Self {
        #[cfg(windows)]
        return Self(sys::priority(None));
        #[cfg(not(windows))]
        { crate::unix::low_priority(); Self(0) }
    }
}

impl Drop for LowPriority {
    fn drop(&mut self) {
        // 0 : la priorité de départ n'a pas pu être lue, on remet la normale (0x20).
        #[cfg(windows)]
        sys::priority(Some(if self.0 == 0 { 0x20 } else { self.0 }));
    }
}

/// Ouvre un fichier ou un dossier avec le programme choisi dans Windows.
pub fn open(p: &Path) {
    #[cfg(windows)]
    sys::open(p.as_os_str());
    #[cfg(not(windows))]
    crate::unix::open(p.as_os_str());
}

/// Ouvre une adresse (mailto:, jwlibrary:, https:) avec le programme choisi dans Windows.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    sys::open(url.as_ref());
    #[cfg(not(windows))]
    crate::unix::open(url.as_ref());
}

/// Met les fichiers à la corbeille, en une seule opération. Faux si Windows a refusé.
pub fn to_bin(files: &[std::path::PathBuf]) -> bool {
    #[cfg(windows)]
    return sys::to_bin(files);
    #[cfg(not(windows))]
    crate::unix::to_bin(files)
}

/// Copie le fichier dans le presse-papiers (à coller dans un mail ou une messagerie).
pub fn copy_file(f: &Path) -> bool {
    #[cfg(windows)]
    return sys::copy_file(f);
    #[cfg(not(windows))]
    crate::unix::copy_file(f)
}

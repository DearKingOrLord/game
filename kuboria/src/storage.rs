//! Save-game persistence: a file on desktop, browser localStorage on the web.

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    // On Android the working directory is not writable; use the app's private files folder.
    #[cfg(target_os = "android")]
    const BASE: &str = "/data/data/rust.kuboria/files/";
    #[cfg(not(target_os = "android"))]
    const BASE: &str = "";

    const DIR: &str = "kuboria_worlds";
    const LEGACY_PATH: &str = "kuboria_world.dat";

    fn dir() -> String {
        format!("{}{}", BASE, DIR)
    }

    fn path(id: u32) -> String {
        format!("{}/{}.dat", dir(), id)
    }

    /// Ids of all saved worlds. A save from older versions becomes world 1.
    pub fn list() -> Vec<u32> {
        let _ = std::fs::create_dir_all(dir());
        let legacy = format!("{}{}", BASE, LEGACY_PATH);
        if std::path::Path::new(&legacy).exists() && !std::path::Path::new(&path(1)).exists() {
            let _ = std::fs::rename(&legacy, path(1));
        }
        let mut ids: Vec<u32> = std::fs::read_dir(dir())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().to_str()?.strip_suffix(".dat")?.parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        ids
    }

    pub fn save(id: u32, data: &[u8]) -> Result<(), String> {
        std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        std::fs::write(path(id), data).map_err(|e| e.to_string())
    }

    pub fn load(id: u32) -> Option<Vec<u8>> {
        std::fs::read(path(id)).ok()
    }

    pub fn delete(id: u32) {
        let _ = std::fs::remove_file(path(id));
    }

    pub fn location() -> &'static str {
        DIR
    }

    fn settings_path() -> String {
        format!("{}kuboria_settings.txt", BASE)
    }

    /// Graphics quality: 0 normal, 1 high, 2 ultra.
    pub fn quality() -> u8 {
        std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| s.trim().strip_prefix("quality=").and_then(|v| v.parse().ok()))
            .unwrap_or(1)
            .min(2)
    }

    pub fn set_quality(q: u8) {
        let _ = std::fs::write(settings_path(), format!("quality={}\n", q));
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    // Implemented in JavaScript (see web/index.html, the "kuboria_storage" plugin).
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        fn kuboria_storage_save(id: i32, ptr: *const u8, len: u32) -> i32;
        fn kuboria_storage_len(id: i32) -> i32;
        fn kuboria_storage_read(ptr: *mut u8, len: u32);
        fn kuboria_storage_delete(id: i32);
        fn kuboria_storage_count() -> i32;
        fn kuboria_storage_id(i: i32) -> i32;
        fn kuboria_quality_get() -> i32;
        fn kuboria_quality_set(q: i32);
    }

    /// Graphics quality: 0 normal, 1 high, 2 ultra.
    pub fn quality() -> u8 {
        let q = unsafe { kuboria_quality_get() };
        if q < 0 { 1 } else { (q as u8).min(2) }
    }

    pub fn set_quality(q: u8) {
        unsafe { kuboria_quality_set(q as i32) }
    }

    pub fn list() -> Vec<u32> {
        let n = unsafe { kuboria_storage_count() };
        let mut ids: Vec<u32> = (0..n.max(0)).map(|i| unsafe { kuboria_storage_id(i) } as u32).collect();
        ids.sort();
        ids
    }

    pub fn save(id: u32, data: &[u8]) -> Result<(), String> {
        let ok = unsafe { kuboria_storage_save(id as i32, data.as_ptr(), data.len() as u32) };
        if ok == 1 {
            Ok(())
        } else {
            Err("память браузера недоступна или переполнена".into())
        }
    }

    pub fn load(id: u32) -> Option<Vec<u8>> {
        let len = unsafe { kuboria_storage_len(id as i32) };
        if len <= 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        unsafe { kuboria_storage_read(buf.as_mut_ptr(), len as u32) };
        Some(buf)
    }

    pub fn delete(id: u32) {
        unsafe { kuboria_storage_delete(id as i32) }
    }

    pub fn location() -> &'static str {
        "память браузера"
    }

    /// Lets the JS plugin loader confirm the plugin is wired up.
    #[unsafe(no_mangle)]
    pub extern "C" fn kuboria_storage_crate_version() -> u32 {
        1
    }
}

pub use imp::*;

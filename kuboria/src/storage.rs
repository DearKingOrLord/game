//! Save-game persistence: a file on desktop, browser localStorage on the web.

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    const SAVE_PATH: &str = "kuboria_world.dat";

    pub fn save(data: &[u8]) -> Result<(), String> {
        std::fs::write(SAVE_PATH, data).map_err(|e| e.to_string())
    }

    pub fn load() -> Option<Vec<u8>> {
        std::fs::read(SAVE_PATH).ok()
    }

    pub fn location() -> &'static str {
        SAVE_PATH
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    // Implemented in JavaScript (see web/index.html, the "kuboria_storage" plugin).
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        fn kuboria_storage_save(ptr: *const u8, len: u32) -> i32;
        fn kuboria_storage_len() -> i32;
        fn kuboria_storage_read(ptr: *mut u8, len: u32);
    }

    pub fn save(data: &[u8]) -> Result<(), String> {
        let ok = unsafe { kuboria_storage_save(data.as_ptr(), data.len() as u32) };
        if ok == 1 {
            Ok(())
        } else {
            Err("browser storage is unavailable".into())
        }
    }

    pub fn load() -> Option<Vec<u8>> {
        let len = unsafe { kuboria_storage_len() };
        if len <= 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        unsafe { kuboria_storage_read(buf.as_mut_ptr(), len as u32) };
        Some(buf)
    }

    pub fn location() -> &'static str {
        "browser storage"
    }

    /// Lets the JS plugin loader confirm the plugin is wired up.
    #[unsafe(no_mangle)]
    pub extern "C" fn kuboria_storage_crate_version() -> u32 {
        1
    }
}

pub use imp::*;

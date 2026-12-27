//! `ament_index_cpp::get_resources_by_name` の代わり。C++のライブラリに依存しないよう、ここで持つ。
//!
//! 失敗したときに返す文は、upstreamが投げる例外の `what()` と同じ。
use std::collections::BTreeSet;
use std::ffi::{CString, OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

/// `AMENT_PREFIX_PATH` の各所に登録された `resource_type` の名前。順番はupstreamの `std::map` と同じ
/// バイト順で、見つかった場所には依らない。
pub fn resources_by_name(resource_type: &str) -> Result<BTreeSet<CString>, CString> {
    let prefixes = std::env::var_os("AMENT_PREFIX_PATH").unwrap_or_default();
    if prefixes.is_empty() {
        return Err(c"Environment variable 'AMENT_PREFIX_PATH' is not set or empty".into());
    }
    let mut names = BTreeSet::new();
    for prefix in prefixes.as_bytes().split(|&c| c == b':') {
        let prefix = Path::new(OsStr::from_bytes(prefix));
        if prefix.as_os_str().is_empty() || !is_directory(prefix)? {
            continue;
        }
        let index = prefix.join("share/ament_index/resource_index").join(resource_type);
        if status(&index)?.is_none() {
            continue;
        }
        let entries = fs::read_dir(&index).map_err(|e| {
            filesystem_error("directory iterator cannot open directory", &e, &index)
        })?;
        for entry in entries {
            let entry = entry
                .map_err(|e| filesystem_error("directory iterator cannot advance", &e, &index))?;
            let name: OsString = entry.file_name();
            if is_directory(&entry.path())? || name.as_bytes().starts_with(b".") {
                continue;
            }
            names.extend(CString::new(name.into_vec()));
        }
    }
    Ok(names)
}

/// `std::filesystem::status`。無いときは `None`。
fn status(path: &Path) -> Result<Option<fs::Metadata>, CString> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(e) if matches!(e.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR)) => Ok(None),
        Err(e) => Err(filesystem_error("status", &e, path)),
    }
}

fn is_directory(path: &Path) -> Result<bool, CString> {
    Ok(status(path)?.is_some_and(|metadata| metadata.is_dir()))
}

/// `std::filesystem::filesystem_error::what()`（libstdc++）
fn filesystem_error(what: &str, error: &io::Error, path: &Path) -> CString {
    let mut reason = [0; 256];
    // SAFETY: 書き込み先の長さを渡している。strerror_r は必ずNUL終端する。
    unsafe {
        libc::strerror_r(error.raw_os_error().unwrap_or(0), reason.as_mut_ptr(), reason.len());
    }
    // SAFETY: 上で書いたか、ゼロのままなので、NUL終端している。
    let reason = unsafe { std::ffi::CStr::from_ptr(reason.as_ptr()) };
    let text = [
        format!("filesystem error: {what}: ").as_bytes(),
        reason.to_bytes(),
        b" [",
        path.as_os_str().as_bytes(),
        b"]",
    ]
    .concat();
    CString::new(text).unwrap_or_default()
}

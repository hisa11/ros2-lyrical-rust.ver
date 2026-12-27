//! ビルドしたときと違う版の ROS 2 の上で動かされたら、`rcl_init` で止める。
//!
//! 構造体の配置や関数の約束が変わったまま動くと、使用中の思わぬ所で壊れる。起動時に分かるほうがよい。
//! 版はビルドのときに `tools/installed_versions.py` が調べ、環境変数 `ROS2_CORE_RUST_BUILT_FOR` で渡す。
use core::ffi::CStr;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

use ros2_abi::rcl::*;
use ros2_abi::set_error_fmt;

/// `rcutils=7.1.5 rcl=10.4.6 ...`。調べずにビルドしたときは空で、照合もしない。
const BUILT_FOR: &str = match option_env!("ROS2_CORE_RUST_BUILT_FOR") {
    Some(versions) => versions,
    None => "",
};
const SKIP: &CStr = c"ROS2_CORE_RUST_SKIP_VERSION_CHECK";

const PATH_CAPACITY: usize = libc::PATH_MAX as usize;

/// `<prefix>/share/<package>/package.xml` を NUL 終端で書く。
fn manifest_path(buffer: &mut [u8; PATH_CAPACITY], prefix: &[u8], package: &[u8]) -> bool {
    let parts = [prefix, b"/share/", package, b"/package.xml\0"];
    if parts.iter().map(|part| part.len()).sum::<usize>() > buffer.len() {
        return false;
    }
    for (out, byte) in buffer.iter_mut().zip(parts.into_iter().flatten()) {
        *out = *byte;
    }
    true
}

/// ファイルの先頭を読む。読めなければ `None`。
unsafe fn read_head<'a>(path: &[u8], buffer: &'a mut [u8]) -> Option<&'a [u8]> {
    let file = libc::open(path.as_ptr().cast(), libc::O_RDONLY | libc::O_CLOEXEC);
    if file < 0 {
        return None;
    }
    let length = libc::read(file, buffer.as_mut_ptr().cast(), buffer.len());
    libc::close(file);
    buffer.get(..usize::try_from(length).ok()?)
}

fn position(text: &[u8], pattern: &[u8]) -> Option<usize> {
    text.windows(pattern.len()).position(|window| window == pattern)
}

/// `<version>10.4.6</version>` の中身。`<version compatibility="...">` も読む。
fn version(manifest: &[u8]) -> Option<&[u8]> {
    let rest = manifest.get(position(manifest, b"<version")?..)?;
    let rest = rest.get(rest.iter().position(|&byte| byte == b'>')? + 1..)?;
    let text = rest.get(..rest.iter().position(|&byte| byte == b'<')?)?;
    Some(text.trim_ascii())
}

/// 版が違えばエラー文を設定して `RCL_RET_ERROR`。見つからないパッケージは調べない。
pub unsafe fn check_versions() -> rcl_ret_t {
    static CHECKED: AtomicBool = AtomicBool::new(false);
    if BUILT_FOR.is_empty() || CHECKED.load(Ordering::Relaxed) {
        return RCL_RET_OK;
    }
    let skip = libc::getenv(SKIP.as_ptr());
    let prefixes = libc::getenv(c"AMENT_PREFIX_PATH".as_ptr());
    if (!skip.is_null() && CStr::from_ptr(skip) == c"1") || prefixes.is_null() {
        return RCL_RET_OK;
    }
    let prefixes = CStr::from_ptr(prefixes).to_bytes();
    let mut path = [0; PATH_CAPACITY];
    let mut head = MaybeUninit::<[u8; 2048]>::zeroed().assume_init();
    for (package, built) in BUILT_FOR.split(' ').filter_map(|entry| entry.split_once('=')) {
        for prefix in prefixes.split(|&byte| byte == b':').filter(|prefix| !prefix.is_empty()) {
            if !manifest_path(&mut path, prefix, package.as_bytes()) {
                continue;
            }
            let Some(installed) = read_head(&path, &mut head).and_then(version) else {
                continue;
            };
            if installed != built.as_bytes() {
                set_error_fmt!(
                    c"ros2_core_rust was built for %.*s %.*s, but %.*s is installed in '%.*s'. Rebuild ros2_core_rust, or set %s=1 to run anyway",
                    package.len() as i32,
                    package.as_ptr(),
                    built.len() as i32,
                    built.as_ptr(),
                    installed.len() as i32,
                    installed.as_ptr(),
                    prefix.len().min(200) as i32,
                    prefix.as_ptr(),
                    SKIP.as_ptr()
                );
                return RCL_RET_ERROR;
            }
            // 先に見つかったものが使われる。
            break;
        }
    }
    CHECKED.store(true, Ordering::Relaxed);
    RCL_RET_OK
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn reads_the_version_tag() {
        assert_eq!(version(b"<name>rcl</name>\n <version>10.4.6</version>"), Some(&b"10.4.6"[..]));
        assert_eq!(version(b"<version compatibility=\"1\"> 2.0.0 </version>"), Some(&b"2.0.0"[..]));
        assert_eq!(version(b"<version>10.4"), None);
        assert_eq!(version(b""), None);
    }
}

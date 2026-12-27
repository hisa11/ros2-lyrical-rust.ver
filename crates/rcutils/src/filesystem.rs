//! `rcutils/filesystem.h`
use core::ffi::{CStr, c_char, c_void};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{
    check_allocator, check_arg, check_null_msg, set_error, set_error_fmt, write_stderr,
    write_stderr_fmt,
};

use crate::env::rcutils_get_home_dir;
use crate::strings::{rcutils_repl_str, rcutils_strdup};
use crate::util::bytes;

unsafe fn stat(path: *const c_char) -> Option<libc::stat> {
    if path.is_null() {
        return None;
    }
    let mut buffer: libc::stat = core::mem::zeroed();
    (libc::stat(path, &raw mut buffer) >= 0).then_some(buffer)
}

unsafe fn mode_matches(path: *const c_char, test: impl Fn(libc::mode_t) -> bool) -> bool {
    stat(path).is_some_and(|info| test(info.st_mode))
}

fn is_directory(mode: libc::mode_t) -> bool {
    mode & libc::S_IFMT == libc::S_IFDIR
}
fn is_regular(mode: libc::mode_t) -> bool {
    mode & libc::S_IFMT == libc::S_IFREG
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_get_cwd(buffer: *mut c_char, max_length: usize) -> bool {
    !buffer.is_null() && max_length != 0 && !libc::getcwd(buffer, max_length).is_null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_is_directory(abs_path: *const c_char) -> bool {
    mode_matches(abs_path, is_directory)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_is_file(abs_path: *const c_char) -> bool {
    mode_matches(abs_path, is_regular)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_exists(abs_path: *const c_char) -> bool {
    stat(abs_path).is_some()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_is_readable(abs_path: *const c_char) -> bool {
    mode_matches(abs_path, |mode| mode & libc::S_IRUSR != 0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_is_writable(abs_path: *const c_char) -> bool {
    mode_matches(abs_path, |mode| mode & libc::S_IWUSR != 0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_is_readable_and_writable(abs_path: *const c_char) -> bool {
    mode_matches(abs_path, |mode| mode & libc::S_IRUSR != 0 && mode & libc::S_IWUSR != 0)
}

/// 部品をつないだ文字列を確保して返す。
unsafe fn concat(allocator: &rcutils_allocator_t, parts: [&[u8]; 3]) -> *mut c_char {
    check_allocator!(allocator, null_mut());
    let total: usize = parts.iter().map(|part| part.len()).sum();
    let joined = allocator.alloc(total + 1).cast::<u8>();
    if joined.is_null() {
        return null_mut();
    }
    let mut out = joined;
    for part in parts {
        core::ptr::copy_nonoverlapping(part.as_ptr(), out, part.len());
        out = out.add(part.len());
    }
    *out = 0;
    joined.cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_join_path(
    left_hand_path: *const c_char,
    right_hand_path: *const c_char,
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    if left_hand_path.is_null() || right_hand_path.is_null() {
        return null_mut();
    }
    concat(&allocator, [bytes(left_hand_path), b"/", bytes(right_hand_path)])
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_to_native_path(
    path: *const c_char,
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    if path.is_null() {
        return null_mut();
    }
    rcutils_repl_str(path, c"/".as_ptr(), c"/".as_ptr(), &allocator)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_expand_user(
    path: *const c_char,
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    if path.is_null() {
        return null_mut();
    }
    if *path as u8 != b'~' {
        return rcutils_strdup(path, allocator);
    }
    let home = rcutils_get_home_dir();
    if home.is_null() {
        return null_mut();
    }
    concat(&allocator, [bytes(home), bytes(path.add(1)), b""])
}

/// 絶対パスだけを受け付ける。既に存在するディレクトリは成功扱い。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_mkdir(abs_path: *const c_char) -> bool {
    if abs_path.is_null() || *abs_path as u8 != b'/' {
        return false;
    }
    libc::mkdir(abs_path, 0o775) == 0
        || (*libc::__errno_location() == libc::EEXIST && rcutils_is_directory(abs_path))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_calculate_directory_size(
    directory_path: *const c_char,
    size: *mut u64,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    rcutils_calculate_directory_size_with_recursion(directory_path, 1, size, allocator)
}

/// 未処理のディレクトリ。先頭が処理中のもの。
struct PendingDir {
    path: *mut c_char,
    depth: usize,
    next: *mut PendingDir,
}

unsafe fn pop_dir(list: &mut *mut PendingDir, allocator: &rcutils_allocator_t) {
    let head = *list;
    *list = (*head).next;
    allocator.free((*head).path.cast());
    allocator.free(head.cast());
}

unsafe fn add_entry_size(
    name: *const c_char,
    size: &mut u64,
    max_depth: usize,
    current: *mut PendingDir,
    allocator: &rcutils_allocator_t,
) -> rcutils_ret_t {
    if name.is_null() || matches!(bytes(name), b"." | b"..") {
        return RCUTILS_RET_OK;
    }
    let path = rcutils_join_path((*current).path, name, *allocator);
    if path.is_null() {
        write_stderr!(c"rcutils_join_path return NULL !\n");
        return RCUTILS_RET_BAD_ALLOC;
    }
    // 1エントリにつき stat は1回だけ（upstreamは最大3回）。
    match stat(path) {
        Some(info) if is_directory(info.st_mode) => {
            let depth = (*current).depth + 1;
            if max_depth == 0 || depth <= max_depth {
                let dir = allocator.alloc(size_of::<PendingDir>()).cast::<PendingDir>();
                if dir.is_null() {
                    write_stderr_fmt!(c"Failed to allocate memory for path %s !\n", path);
                    allocator.free(path.cast());
                    return RCUTILS_RET_BAD_ALLOC;
                }
                dir.write(PendingDir { path, depth, next: (*current).next });
                (*current).next = dir;
                return RCUTILS_RET_OK;
            }
        }
        Some(info) if is_regular(info.st_mode) => *size += info.st_size as u64,
        _ => write_stderr_fmt!(c"Path is not a file: %s\n", path),
    }
    allocator.free(path.cast());
    RCUTILS_RET_OK
}

/// `max_depth` が0なら深さの制限なし。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_calculate_directory_size_with_recursion(
    directory_path: *const c_char,
    max_depth: usize,
    size: *mut u64,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    if directory_path.is_null() {
        write_stderr!(c"directory_path is NULL !");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if size.is_null() {
        write_stderr!(c"size pointer is NULL !");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if !rcutils_is_directory(directory_path) {
        write_stderr_fmt!(c"Path is not a directory: %s\n", directory_path);
        return RCUTILS_RET_ERROR;
    }
    check_allocator!(&allocator, RCUTILS_RET_INVALID_ARGUMENT);

    let mut pending = allocator.zalloc(1, size_of::<PendingDir>()).cast::<PendingDir>();
    if pending.is_null() {
        write_stderr!(c"Failed to allocate memory !\n");
        return RCUTILS_RET_BAD_ALLOC;
    }
    let path = rcutils_strdup(directory_path, allocator);
    if path.is_null() {
        write_stderr!(c"Failed to duplicate directory path !\n");
        allocator.free(pending.cast());
        return RCUTILS_RET_BAD_ALLOC;
    }
    pending.write(PendingDir { path, depth: 1, next: null_mut() });

    *size = 0;
    let mut ret = RCUTILS_RET_OK;
    while ret == RCUTILS_RET_OK && !pending.is_null() {
        let iter = rcutils_dir_iter_start((*pending).path, allocator);
        if iter.is_null() {
            ret = RCUTILS_RET_ERROR;
            break;
        }
        loop {
            ret = add_entry_size((*iter).entry_name, &mut *size, max_depth, pending, &allocator);
            if ret != RCUTILS_RET_OK || !rcutils_dir_iter_next(iter) {
                break;
            }
        }
        rcutils_dir_iter_end(iter);
        pop_dir(&mut pending, &allocator);
    }
    while !pending.is_null() {
        pop_dir(&mut pending, &allocator);
    }
    ret
}

/// `rcutils_dir_iter_t::state` の中身。
struct DirState {
    dir: *mut libc::DIR,
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_dir_iter_start(
    directory_path: *const c_char,
    allocator: rcutils_allocator_t,
) -> *mut rcutils_dir_iter_t {
    check_arg!(directory_path, null_mut());
    check_allocator!(&allocator, c"allocator is invalid", null_mut());
    let iter = allocator.zalloc(1, size_of::<rcutils_dir_iter_t>()).cast::<rcutils_dir_iter_t>();
    if iter.is_null() {
        return null_mut();
    }
    (*iter).allocator = allocator;
    let state = allocator.zalloc(1, size_of::<DirState>()).cast::<DirState>();
    (*iter).state = state.cast::<c_void>();
    if state.is_null() {
        set_error!(c"Failed to allocate memory.\n");
        rcutils_dir_iter_end(iter);
        return null_mut();
    }
    let errno = libc::__errno_location();
    let failure: &CStr;
    (*state).dir = libc::opendir(directory_path);
    if (*state).dir.is_null() {
        failure = c"Can't open directory %s. Error code: %d\n";
    } else {
        *errno = 0;
        let entry = libc::readdir((*state).dir);
        if !entry.is_null() {
            (*iter).entry_name = (*entry).d_name.as_ptr();
            return iter;
        }
        if *errno == 0 {
            return iter;
        }
        failure = c"Can't iterate directory %s. Error code: %d\n";
    }
    set_error_fmt!(failure, directory_path, *errno);
    rcutils_dir_iter_end(iter);
    null_mut()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_dir_iter_next(iter: *mut rcutils_dir_iter_t) -> bool {
    check_arg!(iter, false);
    check_null_msg!((*iter).state, c"iter is invalid", false);
    let entry = libc::readdir((*(*iter).state.cast::<DirState>()).dir);
    (*iter).entry_name = if entry.is_null() { core::ptr::null() } else { (*entry).d_name.as_ptr() };
    !entry.is_null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_dir_iter_end(iter: *mut rcutils_dir_iter_t) {
    if iter.is_null() {
        return;
    }
    let allocator = (*iter).allocator;
    check_allocator!(&allocator, c"allocator is invalid", ());
    let state = (*iter).state.cast::<DirState>();
    if !state.is_null() {
        if !(*state).dir.is_null() {
            libc::closedir((*state).dir);
        }
        allocator.free(state.cast());
    }
    allocator.free(iter.cast());
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_get_file_size(file_path: *const c_char) -> usize {
    match stat(file_path) {
        Some(info) if is_regular(info.st_mode) => info.st_size as usize,
        _ => {
            write_stderr_fmt!(c"Path is not a file: %s\n", file_path);
            0
        }
    }
}

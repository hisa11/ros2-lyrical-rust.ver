//! `rcutils/process.h`
use core::ffi::{c_char, c_int};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, set_error, set_error_fmt, write_stderr_fmt};

use crate::util::bytes;

unsafe extern "C-unwind" {
    static program_invocation_name: *const c_char;
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_pid() -> c_int {
    // SAFETY: 引数も失敗もない。
    unsafe { libc::getpid() }
}

/// `basename(3)`（XPG版）と同じ規則。
fn basename(path: &[u8]) -> &[u8] {
    let Some(last) = path.iter().rposition(|&c| c != b'/') else {
        return if path.is_empty() { b"." } else { b"/" };
    };
    let path = path.get(..=last).unwrap_or(path);
    path.rsplit(|&c| c == b'/').next().unwrap_or(path)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_get_executable_name(
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    check_allocator!(&allocator, c"invalid allocator", null_mut());
    let full = bytes(program_invocation_name);
    // 作業用の複製は要らないが、確保の回数もupstreamのテストが確かめる挙動なので合わせる。
    let intermediate = allocator.dup_bytes(full.as_ptr().cast(), full.len());
    if intermediate.is_null() {
        return null_mut();
    }
    let name = basename(bytes(intermediate));
    let executable_name = allocator.dup_bytes(name.as_ptr().cast(), name.len());
    allocator.free(intermediate.cast());
    executable_name
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_start_process(
    args: *const rcutils_string_array_t,
    allocator: *mut rcutils_allocator_t,
) -> *mut rcutils_process_t {
    check_arg!(args, null_mut());
    check_arg!(allocator, null_mut());
    if (*args).size < 1 {
        set_error!(c"args list is empty");
        return null_mut();
    }
    check_allocator!(allocator, c"allocator is invalid", null_mut());
    let allocator = *allocator;
    let process = allocator.zalloc(1, size_of::<rcutils_process_t>()).cast::<rcutils_process_t>();
    if process.is_null() {
        return null_mut();
    }
    (*process).allocator = allocator;
    let count = (*args).size;
    let argv = allocator.zalloc(count + 1, size_of::<*mut c_char>()).cast::<*const c_char>();
    if argv.is_null() {
        rcutils_process_close(process);
        return null_mut();
    }
    core::ptr::copy_nonoverlapping((*args).data.cast(), argv, count);

    let pid = libc::fork();
    if pid == 0 {
        libc::execvp(*argv, argv);
        exec_failed(*libc::__errno_location());
    }
    let error = *libc::__errno_location();
    allocator.free(argv.cast());
    if pid == -1 {
        set_error_fmt!(c"Failed to fork process: %d (%s)", error, libc::strerror(error));
        rcutils_process_close(process);
        return null_mut();
    }
    (*process).pid = pid;
    process
}

/// 子プロセス側。親の他スレッドがstdioのロックを握ったままforkした可能性があるので、
/// `write(2)` で直接書き、`atexit` を走らせずに終える。
unsafe fn exec_failed(error: c_int) -> ! {
    let mut message = [0 as c_char; 512];
    libc::snprintf(
        message.as_mut_ptr(),
        message.len(),
        c"Failed to execute process: %d (%s)".as_ptr(),
        error,
        libc::strerror(error),
    );
    libc::write(
        libc::STDERR_FILENO,
        message.as_ptr().cast(),
        libc::strnlen(message.as_ptr(), message.len()),
    );
    libc::_exit(127)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_process_close(process: *mut rcutils_process_t) {
    if process.is_null() {
        return;
    }
    let allocator = (*process).allocator;
    check_allocator!(&allocator, c"allocator is invalid", ());
    allocator.free(process.cast());
}

/// シグナルで終わった・止まった場合の終了コードは、その番号の符号を反転したもの。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_process_wait(
    process: *const rcutils_process_t,
    exit_code: *mut c_int,
) -> rcutils_ret_t {
    check_arg!(process, RCUTILS_RET_INVALID_ARGUMENT);
    let mut status = 0;
    if libc::waitpid((*process).pid, &raw mut status, 0) == -1 {
        let error = *libc::__errno_location();
        write_stderr_fmt!(
            c"Failed to wait for process %d: %d (%s)",
            (*process).pid,
            error,
            libc::strerror(error)
        );
        return RCUTILS_RET_ERROR;
    }
    if !exit_code.is_null() {
        *exit_code = if libc::WIFSIGNALED(status) {
            -libc::WTERMSIG(status)
        } else if libc::WIFEXITED(status) {
            libc::WEXITSTATUS(status)
        } else if libc::WIFSTOPPED(status) {
            -libc::WSTOPSIG(status)
        } else {
            return RCUTILS_RET_ERROR;
        };
    }
    RCUTILS_RET_OK
}

//! `rcutils/error_handling.h` — スレッドごとのエラー状態。
use core::cell::{Cell, UnsafeCell};
use core::ffi::{CStr, c_char};
use ros2_abi::rcutils::*;
use ros2_abi::{set_error, write_stderr};

use crate::util::Digits;

const EMPTY_STATE: rcutils_error_state_t = rcutils_error_state_t {
    message: [0; RCUTILS_ERROR_STATE_MESSAGE_MAX_LENGTH],
    file: [0; RCUTILS_ERROR_STATE_FILE_MAX_LENGTH],
    line_number: 0,
};
const EMPTY_STRING: rcutils_error_string_t =
    rcutils_error_string_t { str: [0; RCUTILS_ERROR_MESSAGE_MAX_LENGTH] };

struct ErrorTls {
    initialized: Cell<bool>,
    is_set: Cell<bool>,
    is_formatted: Cell<bool>,
    state: UnsafeCell<rcutils_error_state_t>,
    string: UnsafeCell<rcutils_error_string_t>,
}

thread_local! {
    // const初期化かつDropなし。スレッド終了処理やatexitの中から呼ばれても安全に触れる。
    static TLS: ErrorTls = const {
        ErrorTls {
            initialized: Cell::new(false),
            is_set: Cell::new(false),
            is_formatted: Cell::new(false),
            state: UnsafeCell::new(EMPTY_STATE),
            string: UnsafeCell::new(EMPTY_STRING),
        }
    };
}

/// `dst` に収まるだけコピーしてNUL終端する。切り詰めたらupstreamと同じ警告を出す。
unsafe fn copy_string(dst: &mut [c_char], src: *const c_char) -> usize {
    let length = libc::strlen(src);
    let mut to_copy = length;
    if length >= dst.len() {
        to_copy = dst.len() - 1;
        write_stderr!(
            c"[rcutils|error_handling] an error string (message, file name, or formatted message) will be truncated\n"
        );
    }
    // srcはTLS内（dstと同じ領域）を指していることがあるためmemmove相当。
    core::ptr::copy(src, dst.as_mut_ptr(), to_copy);
    dst[to_copy] = 0;
    to_copy
}

/// `"<message>, at <file>:<line>"`。長さの上限は型の大きさで保証される。
unsafe fn format_error_string(out: &mut rcutils_error_string_t, state: &rcutils_error_state_t) {
    let mut line = Digits::<{ RCUTILS_ERROR_STATE_LINE_NUMBER_STR_MAX_LENGTH }>::new();
    line.push_u64(state.line_number, 1);
    let message = CStr::from_ptr(state.message.as_ptr()).to_bytes();
    let file = CStr::from_ptr(state.file.as_ptr()).to_bytes();
    let mut len = 0;
    for part in [message, b", at ", file, b":", line.as_bytes()] {
        core::ptr::copy_nonoverlapping(
            part.as_ptr().cast(),
            out.str.as_mut_ptr().add(len),
            part.len(),
        );
        len += part.len();
    }
    *out.str.as_mut_ptr().add(len) = 0;
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_initialize_error_handling_thread_local_storage(
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    if TLS.with(|tls| tls.initialized.get()) {
        return RCUTILS_RET_OK;
    }
    if !allocator_is_valid(&allocator) {
        write_stderr!(
            c"[rcutils|error_handling] rcutils_initialize_error_handling_thread_local_storage() given invalid allocator\n"
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    // TLSブロックの遅延確保をここで済ませ、以後のエラー処理でメモリ確保が起きないようにする。
    TLS.with(|tls| tls.initialized.set(true));
    rcutils_reset_error();
    set_error!(c"no error - initializing thread-local storage");
    let _ = rcutils_get_error_string();
    rcutils_reset_error();
    RCUTILS_RET_OK
}

/// 未処理のエラーを上書きするときの警告。
#[cold]
unsafe fn warn_overwriting(old: &rcutils_error_string_t, new_state: &rcutils_error_state_t) {
    let mut new = EMPTY_STRING;
    format_error_string(&mut new, new_state);
    let mut buffer = [0 as c_char; 4096];
    libc::snprintf(
        buffer.as_mut_ptr(),
        buffer.len(),
        c"\n>>> [rcutils|error_handling] rcutils_set_error_state()\nThis error state is being overwritten:\n\n  '%s'\n\nwith this new error message:\n\n  '%s'\n\nrcutils_reset_error() should be called after error handling to avoid this.\n<<<\n".as_ptr(),
        old.str.as_ptr(),
        new.str.as_ptr(),
    );
    write_stderr_ptr(buffer.as_ptr());
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_set_error_state(
    error_string: *const c_char,
    file: *const c_char,
    line_number: usize,
) {
    if error_string.is_null() {
        write_stderr!(
            c"[rcutils|error_handling] rcutils_set_error_state() given null pointer for error_string, error was not set\n"
        );
        return;
    }
    if file.is_null() {
        write_stderr!(
            c"[rcutils|error_handling] rcutils_set_error_state() given null pointer for file string, error was not set\n"
        );
        return;
    }
    let mut state = EMPTY_STATE;
    copy_string(&mut state.message, error_string);
    copy_string(&mut state.file, file);
    state.line_number = line_number as u64;

    TLS.with(|tls| {
        if tls.is_set.get() {
            // 前のエラーを文面に含めて設定し直した場合（よくある使い方）は警告しない。
            let n = libc::strnlen(error_string, RCUTILS_ERROR_MESSAGE_MAX_LENGTH);
            let same = |other: *const c_char| {
                core::ptr::eq(error_string, other) || libc::strncmp(error_string, other, n) == 0
            };
            if !same((*tls.string.get()).str.as_ptr()) && !same((*tls.state.get()).message.as_ptr())
            {
                let old = rcutils_get_error_string();
                warn_overwriting(&old, &state);
            }
        }
        *tls.state.get() = state;
        (*tls.string.get()).str[0] = 0;
        tls.is_formatted.set(false);
        tls.is_set.set(true);
    })
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_error_is_set() -> bool {
    TLS.with(|tls| tls.is_set.get())
}

/// 返すポインタは呼び出したスレッドが生きている間だけ有効。
#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_error_state() -> *const rcutils_error_state_t {
    TLS.with(|tls| tls.state.get().cast_const())
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_get_error_string() -> rcutils_error_string_t {
    TLS.with(|tls| {
        if !tls.is_set.get() {
            let mut not_set = EMPTY_STRING;
            for (dst, src) in not_set.str.iter_mut().zip(b"error not set") {
                *dst = *src as c_char;
            }
            return not_set;
        }
        if !tls.is_formatted.get() {
            format_error_string(&mut *tls.string.get(), &*tls.state.get());
            tls.is_formatted.set(true);
        }
        *tls.string.get()
    })
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_reset_error() {
    TLS.with(|tls| {
        // エラーが無いときの呼び出しが大半なので、約2KBのゼロ埋めは立っているときだけ行う。
        if tls.is_set.replace(false) {
            tls.is_formatted.set(false);
            // SAFETY: TLSの内容はこのスレッドだけが触り、参照を外へ貸し出していない。
            unsafe {
                *tls.state.get() = EMPTY_STATE;
                (*tls.string.get()).str[0] = 0;
            }
        }
    })
}

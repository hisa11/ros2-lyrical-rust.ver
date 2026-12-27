//! 文字列まわりの小さなAPI：`find.h`, `strdup.h`, `join.h`, `repl_str.h`, `strcasecmp.h`,
//! `strnlen.h`, `format_string.h`, `snprintf.h`, `cmdline_parser.h`, `strerror.h`
use core::ffi::{CStr, VaList, c_char, c_int, c_void};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{
    can_fail_with, can_return_with, check_allocator, check_arg, check_null_msg, set_error,
};

use crate::util::{bytes, vsnprintf};

const NOT_FOUND: usize = usize::MAX;

// ---- find.h ----

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_find(str: *const c_char, delimiter: c_char) -> usize {
    if str.is_null() {
        return NOT_FOUND;
    }
    rcutils_findn(str, delimiter, libc::strlen(str))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_findn(
    str: *const c_char,
    delimiter: c_char,
    string_length: usize,
) -> usize {
    if str.is_null() || string_length == 0 {
        return NOT_FOUND;
    }
    let found = libc::memchr(str.cast(), delimiter.into(), string_length);
    if found.is_null() { NOT_FOUND } else { found as usize - str as usize }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_find_last(str: *const c_char, delimiter: c_char) -> usize {
    if str.is_null() {
        return NOT_FOUND;
    }
    rcutils_find_lastn(str, delimiter, libc::strlen(str))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_find_lastn(
    str: *const c_char,
    delimiter: c_char,
    string_length: usize,
) -> usize {
    if str.is_null() || string_length == 0 {
        return NOT_FOUND;
    }
    let found = libc::memrchr(str.cast(), delimiter.into(), string_length);
    if found.is_null() { NOT_FOUND } else { found as usize - str as usize }
}

// ---- strdup.h ----

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_strdup(
    str: *const c_char,
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    can_return_with!(null_mut());
    if str.is_null() {
        return null_mut();
    }
    rcutils_strndup(str, libc::strlen(str), allocator)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_strndup(
    str: *const c_char,
    max_length: usize,
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    can_return_with!(null_mut());
    if str.is_null() {
        return null_mut();
    }
    check_allocator!(&allocator, null_mut());
    allocator.dup_bytes(str, libc::strnlen(str, max_length))
}

// ---- join.h ----

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_join(
    string_array: *const rcutils_string_array_t,
    separator: *const c_char,
    allocator: rcutils_allocator_t,
) -> *mut c_char {
    can_return_with!(null_mut());
    check_arg!(string_array, null_mut());
    check_arg!(separator, null_mut());
    check_allocator!(&allocator, c"allocator is invalid", null_mut());
    let count = (*string_array).size;
    if count < 1 {
        return rcutils_strdup(c"".as_ptr(), allocator);
    }
    let items = core::slice::from_raw_parts((*string_array).data, count);
    let separator = bytes(separator);
    // 要素のnullは空文字列として扱う。
    let text = |item: &*mut c_char| {
        if item.is_null() { &[][..] } else { bytes(*item) }
    };

    let total: usize =
        separator.len() * (count - 1) + items.iter().map(|item| text(item).len()).sum::<usize>();
    let joined = allocator.alloc(total + 1).cast::<u8>();
    if joined.is_null() {
        set_error!(c"failed to allocate memory for new string");
        return null_mut();
    }
    let mut out = joined;
    for (i, item) in items.iter().enumerate() {
        for part in [if i == 0 { &[][..] } else { separator }, text(item)] {
            core::ptr::copy_nonoverlapping(part.as_ptr(), out, part.len());
            out = out.add(part.len());
        }
    }
    *out = 0;
    joined.cast()
}

// ---- repl_str.h ----

/// `str` 中の `from` を左から順に全て `to` に置き換えた文字列を確保して返す。
///
/// upstreamは一致位置を可変長配列に溜めるが、こちらは数えてから1回だけ確保する。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_repl_str(
    str: *const c_char,
    from: *const c_char,
    to: *const c_char,
    allocator: *const rcutils_allocator_t,
) -> *mut c_char {
    check_allocator!(allocator, null_mut());
    if str.is_null() || from.is_null() || to.is_null() {
        return null_mut();
    }
    let (from_len, to_len, total) = (libc::strlen(from), libc::strlen(to), libc::strlen(str));
    let next_match = |at: *const c_char| {
        // 空の検索文字列はどこにも一致しないものとする（upstreamでは無限ループになる）。
        if from_len == 0 { null_mut() } else { libc::strstr(at, from) }
    };

    let mut count = 0;
    let mut at = next_match(str);
    while !at.is_null() {
        count += 1;
        at = next_match(at.add(from_len));
    }
    let kept = total - from_len * count;
    let Some(size) =
        to_len.checked_mul(count).and_then(|n| n.checked_add(kept)).and_then(|n| n.checked_add(1))
    else {
        return null_mut();
    };
    let replaced = (*allocator).alloc(size).cast::<c_char>();
    if replaced.is_null() {
        return null_mut();
    }
    let (mut source, mut out) = (str, replaced);
    for _ in 0..count {
        let found = next_match(source);
        let before = found as usize - source as usize;
        core::ptr::copy_nonoverlapping(source, out, before);
        out = out.add(before);
        core::ptr::copy_nonoverlapping(to, out, to_len);
        out = out.add(to_len);
        source = found.add(from_len);
    }
    let rest = total - (source as usize - str as usize);
    core::ptr::copy_nonoverlapping(source, out, rest);
    *out.add(rest) = 0;
    replaced
}

// ---- strcasecmp.h / strnlen.h ----

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_strcasecmp(
    s1: *const c_char,
    s2: *const c_char,
    value: *mut c_int,
) -> c_int {
    if s1.is_null() || s2.is_null() || value.is_null() {
        return -1;
    }
    *value = libc::strcasecmp(s1, s2);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_strncasecmp(
    s1: *const c_char,
    s2: *const c_char,
    n: usize,
    value: *mut c_int,
) -> c_int {
    if s1.is_null() || s2.is_null() || value.is_null() {
        return -1;
    }
    *value = libc::strncasecmp(s1, s2, n);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_strnlen(s: *const c_char, maxlen: usize) -> usize {
    libc::strnlen(s, maxlen)
}

// ---- snprintf.h / format_string.h ----

unsafe fn set_errno(value: c_int) {
    *libc::__errno_location() = value;
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_vsnprintf(
    buffer: *mut c_char,
    buffer_size: usize,
    format: *const c_char,
    args: VaList<'_>,
) -> c_int {
    can_fail_with!({
        set_errno(libc::EINVAL);
        return -1;
    });
    // 長さだけを問い合わせる呼び方（null, 0）は許し、片方だけの指定は誤用として弾く。
    if format.is_null() || (buffer.is_null() != (buffer_size == 0)) {
        set_errno(libc::EINVAL);
        return -1;
    }
    vsnprintf(buffer, buffer_size, format, args)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_snprintf(
    buffer: *mut c_char,
    buffer_size: usize,
    format: *const c_char,
    args: ...
) -> c_int {
    rcutils_vsnprintf(buffer, buffer_size, format, args)
}

/// 整形結果を確保して返す。NUL込みで `limit` バイトを超える分は切り捨てる。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_format_string_limit(
    allocator: rcutils_allocator_t,
    limit: usize,
    format_string: *const c_char,
    args: ...
) -> *mut c_char {
    if format_string.is_null() || limit == 0 {
        return null_mut();
    }
    check_allocator!(&allocator, null_mut());
    let length = rcutils_vsnprintf(null_mut(), 0, format_string, args.clone());
    let Ok(length) = usize::try_from(length) else {
        return null_mut();
    };
    let length = length.min(limit - 1);
    let output = allocator.alloc(length + 1).cast::<c_char>();
    if output.is_null() {
        return null_mut();
    }
    if rcutils_vsnprintf(output, length + 1, format_string, args) < 0 {
        allocator.free(output.cast());
        return null_mut();
    }
    output
}

// ---- cmdline_parser.h ----

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_cli_option_exist(
    begin: *mut *mut c_char,
    end: *mut *mut c_char,
    option: *const c_char,
) -> bool {
    let count = (end as usize).saturating_sub(begin as usize) / size_of::<*mut c_char>();
    (0..count).any(|i| {
        let arg = *begin.add(i);
        !arg.is_null() && libc::strcmp(arg, option) == 0
    })
}

/// `option` で始まる引数の次の引数を返す。無ければnull。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_cli_get_option(
    begin: *mut *mut c_char,
    end: *mut *mut c_char,
    option: *const c_char,
) -> *mut c_char {
    let count = (end as usize).saturating_sub(begin as usize) / size_of::<*mut c_char>();
    let option_len = libc::strlen(option);
    for i in 0..count {
        let arg = *begin.add(i);
        if !arg.is_null() && libc::strncmp(arg, option, option_len) == 0 {
            return if i + 1 < count { *begin.add(i + 1) } else { null_mut() };
        }
    }
    null_mut()
}

// ---- strerror.h ----

unsafe extern "C-unwind" {
    // GNU版。libc crate の `strerror_r` はXSI版（`__xpg_strerror_r`）に束縛されている。
    fn strerror_r(errnum: c_int, buffer: *mut c_char, length: usize) -> *mut c_char;
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_strerror(buffer: *mut c_char, buffer_length: usize) {
    if buffer.is_null() || buffer_length == 0 {
        return;
    }
    let message = strerror_r(*libc::__errno_location(), buffer, buffer_length);
    if !message.is_null() && !core::ptr::eq(message, buffer) {
        crate::util::copy_truncated(buffer, buffer_length, CStr::from_ptr(message).to_bytes());
    }
}

// ---- qsort.h ----

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_qsort(
    ptr: *mut c_void,
    count: usize,
    size: usize,
    comp: Option<unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int>,
) -> rcutils_ret_t {
    if comp.is_none() {
        set_error!(c"comp is null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if count <= 1 {
        return RCUTILS_RET_OK;
    }
    check_null_msg!(ptr, c"ptr is null", RCUTILS_RET_INVALID_ARGUMENT);
    unsafe extern "C-unwind" {
        fn qsort(
            base: *mut c_void,
            count: usize,
            size: usize,
            comp: Option<unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int>,
        );
    }
    qsort(ptr, count, size, comp);
    RCUTILS_RET_OK
}

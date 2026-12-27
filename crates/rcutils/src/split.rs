//! `rcutils/split.h`
use core::ffi::c_char;
use ros2_abi::rcutils::*;
use ros2_abi::{check_null_msg, log_named, set_error, write_stderr};

use crate::error::{rcutils_get_error_string, rcutils_reset_error};
use crate::string_array::{rcutils_string_array_fini, rcutils_string_array_init};
use crate::util::bytes;

/// 先頭と末尾の区切り文字を1つずつ除いた範囲。`"/"` のように重なる場合は空。
fn inner_range(str: &[u8], delimiter: u8) -> (usize, usize) {
    let start = usize::from(str.first() == Some(&delimiter));
    let end = str.len() - usize::from(str.last() == Some(&delimiter));
    (start, end.max(start))
}

unsafe fn dup(allocator: &rcutils_allocator_t, token: &[u8]) -> *mut c_char {
    allocator.dup_bytes(token.as_ptr().cast(), token.len())
}

/// `delimiter` で区切る。空の要素は結果に含めない。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_split(
    str: *const c_char,
    delimiter: c_char,
    allocator: rcutils_allocator_t,
    string_array: *mut rcutils_string_array_t,
) -> rcutils_ret_t {
    check_null_msg!(string_array, c"string_array is null", RCUTILS_RET_INVALID_ARGUMENT);
    if str.is_null() || *str == 0 {
        *string_array = rcutils_string_array_t::ZERO;
        return RCUTILS_RET_OK;
    }
    let str = bytes(str);
    let delimiter = delimiter as u8;
    let (start, end) = inner_range(str, delimiter);
    let inner = &str[start..end];

    let upper_bound = 1 + inner.iter().filter(|&&c| c == delimiter).count();
    let ret = rcutils_string_array_init(string_array, upper_bound, &allocator);
    if ret != RCUTILS_RET_OK {
        return ret;
    }
    let mut count = 0;
    for token in inner.split(|&c| c == delimiter).filter(|token| !token.is_empty()) {
        let copy = dup(&allocator, token);
        if copy.is_null() {
            (*string_array).size = count;
            if rcutils_string_array_fini(string_array) != RCUTILS_RET_OK {
                write_stderr!(c"failed to finalize string array during error handling: ");
                write_stderr_ptr(rcutils_get_error_string().str.as_ptr());
                write_stderr!(c"\n");
                rcutils_reset_error();
            }
            set_error!(c"unable to allocate memory for string array data");
            return RCUTILS_RET_BAD_ALLOC;
        }
        *(*string_array).data.add(count) = copy;
        count += 1;
    }
    (*string_array).size = count;
    RCUTILS_RET_OK
}

/// 最後の `delimiter` で2つに分ける。区切りが無ければ1要素。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_split_last(
    str: *const c_char,
    delimiter: c_char,
    allocator: rcutils_allocator_t,
    string_array: *mut rcutils_string_array_t,
) -> rcutils_ret_t {
    check_null_msg!(string_array, c"string_array is null", RCUTILS_RET_INVALID_ARGUMENT);
    if str.is_null() || *str == 0 {
        *string_array = rcutils_string_array_t::ZERO;
        return RCUTILS_RET_OK;
    }
    let str = bytes(str);
    let delimiter = delimiter as u8;
    let (start, end) = inner_range(str, delimiter);

    let (first, second) = match str[start..end].iter().rposition(|&c| c == delimiter) {
        // 区切りが末尾にしか無いとき、その文字は残る（upstreamと同じ）。
        None => (&str[start..], None),
        Some(at) => {
            let at = start + at;
            let doubled = at > start && str[at - 1] == delimiter;
            (&str[start..at - usize::from(doubled)], Some(&str[at + 1..end]))
        }
    };

    let count = 1 + usize::from(second.is_some());
    let mut ret = rcutils_string_array_init(string_array, count, &allocator);
    if ret == RCUTILS_RET_OK {
        for (i, token) in core::iter::once(first).chain(second).enumerate() {
            let copy = dup(&allocator, token);
            if copy.is_null() {
                ret = RCUTILS_RET_BAD_ALLOC;
                break;
            }
            *(*string_array).data.add(i) = copy;
        }
    }
    if ret != RCUTILS_RET_OK && rcutils_string_array_fini(string_array) != RCUTILS_RET_OK {
        let reason = rcutils_get_error_string();
        log_named!(
            rcutils_split_last,
            RCUTILS_LOG_SEVERITY_ERROR,
            core::ptr::null(),
            c"failed to clean up on error (leaking memory): '%s'",
            reason.str.as_ptr()
        );
    }
    ret
}

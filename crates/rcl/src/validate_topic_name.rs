//! トピック名の検査（`rcl/validate_topic_name.h`）
use core::ffi::{c_char, c_int};
use core::ptr::null;
use ros2_abi::check_arg;
use ros2_abi::rcl::*;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_validate_topic_name(
    topic_name: *const c_char,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rcl_ret_t {
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    rcl_validate_topic_name_with_size(
        topic_name,
        libc::strlen(topic_name),
        validation_result,
        invalid_index,
    )
}

/// 最初に見つかった問題と、その位置。
fn first_problem(name: &[u8]) -> Option<(c_int, usize)> {
    let (Some(first), Some(last)) = (name.first(), name.last()) else {
        return Some((RCL_TOPIC_NAME_INVALID_IS_EMPTY_STRING, 0));
    };
    if first.is_ascii_digit() {
        return Some((RCL_TOPIC_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER, 0));
    }
    if *last == b'/' {
        return Some((RCL_TOPIC_NAME_INVALID_ENDS_WITH_FORWARD_SLASH, name.len() - 1));
    }

    let mut opening_brace = None;
    for (i, byte) in name.iter().enumerate() {
        let problem = match (byte, opening_brace) {
            (b'0'..=b'9', Some(opening)) if opening + 1 == i => {
                RCL_TOPIC_NAME_INVALID_SUBSTITUTION_STARTS_WITH_NUMBER
            }
            (b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_', _) | (b'/', None) => continue,
            (b'~', _) if i == 0 => continue,
            (b'~', _) => RCL_TOPIC_NAME_INVALID_MISPLACED_TILDE,
            (b'{', None) => {
                opening_brace = Some(i);
                continue;
            }
            (b'}', Some(_)) => {
                opening_brace = None;
                continue;
            }
            (b'}', None) => RCL_TOPIC_NAME_INVALID_UNMATCHED_CURLY_BRACE,
            (_, Some(_)) => RCL_TOPIC_NAME_INVALID_SUBSTITUTION_CONTAINS_UNALLOWED_CHARACTERS,
            (_, None) => RCL_TOPIC_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS,
        };
        return Some((problem, i));
    }
    if let Some(opening) = opening_brace {
        return Some((RCL_TOPIC_NAME_INVALID_UNMATCHED_CURLY_BRACE, opening));
    }

    for (i, pair) in name.windows(2).enumerate() {
        if pair[0] == b'/' {
            if pair[1].is_ascii_digit() {
                return Some((RCL_TOPIC_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER, i + 1));
            }
        } else if i == 1 && *first == b'~' {
            // 2文字目が末尾だとここに来ないので `~a` は通る。上流と同じ。
            return Some((RCL_TOPIC_NAME_INVALID_TILDE_NOT_FOLLOWED_BY_FORWARD_SLASH, 1));
        }
    }
    None
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_validate_topic_name_with_size(
    topic_name: *const c_char,
    topic_name_length: usize,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rcl_ret_t {
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(validation_result, RCL_RET_INVALID_ARGUMENT);
    // SAFETY: 呼び出し側が `topic_name_length` バイト読めることを保証する。
    let name = core::slice::from_raw_parts(topic_name.cast::<u8>(), topic_name_length);
    match first_problem(name) {
        Some((problem, index)) => {
            *validation_result = problem;
            if !invalid_index.is_null() {
                *invalid_index = index;
            }
        }
        // 有効なときは `invalid_index` に触らない。
        None => *validation_result = RCL_TOPIC_NAME_VALID,
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_topic_name_validation_result_string(
    validation_result: c_int,
) -> *const c_char {
    let message = match validation_result {
        RCL_TOPIC_NAME_VALID => return null(),
        RCL_TOPIC_NAME_INVALID_IS_EMPTY_STRING => c"topic name must not be empty string",
        RCL_TOPIC_NAME_INVALID_ENDS_WITH_FORWARD_SLASH => {
            c"topic name must not end with a forward slash"
        }
        RCL_TOPIC_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS => {
            c"topic name must not contain characters other than alphanumerics, '_', '~', '{', or '}'"
        }
        RCL_TOPIC_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER => {
            c"topic name token must not start with a number"
        }
        RCL_TOPIC_NAME_INVALID_UNMATCHED_CURLY_BRACE => {
            c"topic name must not have unmatched (unbalanced) curly braces '{}'"
        }
        RCL_TOPIC_NAME_INVALID_MISPLACED_TILDE => {
            c"topic name must not have tilde '~' unless it is the first character"
        }
        RCL_TOPIC_NAME_INVALID_TILDE_NOT_FOLLOWED_BY_FORWARD_SLASH => {
            c"topic name must not have a tilde '~' that is not followed by a forward slash '/'"
        }
        RCL_TOPIC_NAME_INVALID_SUBSTITUTION_CONTAINS_UNALLOWED_CHARACTERS => {
            c"substitution name must not contain characters other than alphanumerics or '_'"
        }
        RCL_TOPIC_NAME_INVALID_SUBSTITUTION_STARTS_WITH_NUMBER => {
            c"substitution name must not start with a number"
        }
        _ => c"unknown result code for rcl topic name validation",
    };
    message.as_ptr()
}

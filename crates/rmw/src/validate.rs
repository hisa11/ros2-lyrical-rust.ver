//! `rmw/validate_full_topic_name.h`, `rmw/validate_namespace.h`, `rmw/validate_node_name.h`
use core::ffi::{c_char, c_int};
use core::ptr::null;
use ros2_abi::check_arg;
use ros2_abi::rmw::*;

/// 不正な点（検証結果の番号と位置）。検査の順番で、複数の誤りがあるときの報告が決まる。
type Problem = Option<(c_int, usize)>;

/// `invalid_index` は、不正なときだけ書く。
unsafe fn report(
    problem: Problem,
    valid: c_int,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    let Some((result, index)) = problem else {
        *validation_result = valid;
        return RMW_RET_OK;
    };
    *validation_result = result;
    if !invalid_index.is_null() {
        *invalid_index = index;
    }
    RMW_RET_OK
}

fn topic_problem(name: &[u8]) -> Problem {
    match name {
        [] => return Some((RMW_TOPIC_INVALID_IS_EMPTY_STRING, 0)),
        [b'/', ..] => {}
        _ => return Some((RMW_TOPIC_INVALID_NOT_ABSOLUTE, 0)),
    }
    // "/" だけの場合もここに入る。
    if name.ends_with(b"/") {
        return Some((RMW_TOPIC_INVALID_ENDS_WITH_FORWARD_SLASH, name.len() - 1));
    }
    let allowed = |c: &u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'/');
    if let Some(i) = name.iter().position(|c| !allowed(c)) {
        return Some((RMW_TOPIC_INVALID_CONTAINS_UNALLOWED_CHARACTERS, i));
    }
    for (i, pair) in name.windows(2).enumerate() {
        match pair {
            b"//" => return Some((RMW_TOPIC_INVALID_CONTAINS_REPEATED_FORWARD_SLASH, i + 1)),
            [b'/', b'0'..=b'9'] => {
                return Some((RMW_TOPIC_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER, i + 1));
            }
            _ => {}
        }
    }
    // 長すぎるだけなら使える場合もあるので、最後に調べる。
    (name.len() > RMW_TOPIC_MAX_NAME_LENGTH)
        .then_some((RMW_TOPIC_INVALID_TOO_LONG, RMW_TOPIC_MAX_NAME_LENGTH - 1))
}

fn namespace_problem(namespace: &[u8]) -> Problem {
    if namespace == b"/" {
        return None;
    }
    match topic_problem(namespace) {
        // 長さ以外の番号はトピック名と名前空間で共通。
        Some((result, index)) if result != RMW_TOPIC_INVALID_TOO_LONG => Some((result, index)),
        _ => (namespace.len() > RMW_NAMESPACE_MAX_LENGTH)
            .then_some((RMW_NAMESPACE_INVALID_TOO_LONG, RMW_NAMESPACE_MAX_LENGTH - 1)),
    }
}

fn node_name_problem(name: &[u8]) -> Problem {
    if name.is_empty() {
        return Some((RMW_NODE_NAME_INVALID_IS_EMPTY_STRING, 0));
    }
    let allowed = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_';
    if let Some(i) = name.iter().position(|c| !allowed(c)) {
        return Some((RMW_NODE_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS, i));
    }
    if matches!(name, [b'0'..=b'9', ..]) {
        return Some((RMW_NODE_NAME_INVALID_STARTS_WITH_NUMBER, 0));
    }
    (name.len() > RMW_NODE_NAME_MAX_NAME_LENGTH)
        .then_some((RMW_NODE_NAME_INVALID_TOO_LONG, RMW_NODE_NAME_MAX_NAME_LENGTH - 1))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_validate_full_topic_name(
    topic_name: *const c_char,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    // トピック名とノード名の検証は、upstreamと同じくnullでもエラー文を設定しない。
    if topic_name.is_null() {
        return RMW_RET_INVALID_ARGUMENT;
    }
    let length = libc::strlen(topic_name);
    rmw_validate_full_topic_name_with_size(topic_name, length, validation_result, invalid_index)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_validate_full_topic_name_with_size(
    topic_name: *const c_char,
    topic_name_length: usize,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    if topic_name.is_null() || validation_result.is_null() {
        return RMW_RET_INVALID_ARGUMENT;
    }
    let name = core::slice::from_raw_parts(topic_name.cast(), topic_name_length);
    report(topic_problem(name), RMW_TOPIC_VALID, validation_result, invalid_index)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_full_topic_name_validation_result_string(
    validation_result: c_int,
) -> *const c_char {
    match validation_result {
        RMW_TOPIC_VALID => return null(),
        RMW_TOPIC_INVALID_IS_EMPTY_STRING => c"topic name must not be empty",
        RMW_TOPIC_INVALID_NOT_ABSOLUTE => c"topic name must be absolute, it must lead with a '/'",
        RMW_TOPIC_INVALID_ENDS_WITH_FORWARD_SLASH => c"topic name must not end with a '/'",
        RMW_TOPIC_INVALID_CONTAINS_UNALLOWED_CHARACTERS => {
            c"topic name must not contain characters other than alphanumerics, '_', or '/'"
        }
        RMW_TOPIC_INVALID_CONTAINS_REPEATED_FORWARD_SLASH => {
            c"topic name must not contain repeated '/'"
        }
        RMW_TOPIC_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER => {
            c"topic name must not have a token that starts with a number"
        }
        // upstreamのマクロは式のまま文字列になる。
        RMW_TOPIC_INVALID_TOO_LONG => c"topic length should not exceed '255U - 8U'",
        _ => c"unknown result code for rmw topic name validation",
    }
    .as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_validate_namespace(
    namespace_: *const c_char,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    check_arg!(namespace_, RMW_RET_INVALID_ARGUMENT);
    let length = libc::strlen(namespace_);
    rmw_validate_namespace_with_size(namespace_, length, validation_result, invalid_index)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_validate_namespace_with_size(
    namespace_: *const c_char,
    namespace_length: usize,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    check_arg!(namespace_, RMW_RET_INVALID_ARGUMENT);
    check_arg!(validation_result, RMW_RET_INVALID_ARGUMENT);
    let namespace = core::slice::from_raw_parts(namespace_.cast(), namespace_length);
    report(namespace_problem(namespace), RMW_NAMESPACE_VALID, validation_result, invalid_index)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_namespace_validation_result_string(
    validation_result: c_int,
) -> *const c_char {
    match validation_result {
        RMW_NAMESPACE_VALID => return null(),
        RMW_NAMESPACE_INVALID_IS_EMPTY_STRING => c"namespace must not be empty",
        RMW_NAMESPACE_INVALID_NOT_ABSOLUTE => {
            c"namespace must be absolute, it must lead with a '/'"
        }
        RMW_NAMESPACE_INVALID_ENDS_WITH_FORWARD_SLASH => {
            c"namespace must not end with a '/', unless only a '/'"
        }
        RMW_NAMESPACE_INVALID_CONTAINS_UNALLOWED_CHARACTERS => {
            c"namespace must not contain characters other than alphanumerics, '_', or '/'"
        }
        RMW_NAMESPACE_INVALID_CONTAINS_REPEATED_FORWARD_SLASH => {
            c"namespace must not contain repeated '/'"
        }
        RMW_NAMESPACE_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER => {
            c"namespace must not have a token that starts with a number"
        }
        // upstreamは未定義のマクロを参照していて、名前がそのまま出る。
        RMW_NAMESPACE_INVALID_TOO_LONG => {
            c"namespace should not exceed 'RMW_NAMESPACE_MAX_NAME_LENGTH'"
        }
        _ => c"unknown result code for rmw namespace validation",
    }
    .as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_validate_node_name(
    node_name: *const c_char,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    if node_name.is_null() {
        return RMW_RET_INVALID_ARGUMENT;
    }
    let length = libc::strlen(node_name);
    rmw_validate_node_name_with_size(node_name, length, validation_result, invalid_index)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_validate_node_name_with_size(
    node_name: *const c_char,
    node_name_length: usize,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rmw_ret_t {
    if node_name.is_null() || validation_result.is_null() {
        return RMW_RET_INVALID_ARGUMENT;
    }
    let name = core::slice::from_raw_parts(node_name.cast(), node_name_length);
    report(node_name_problem(name), RMW_NODE_NAME_VALID, validation_result, invalid_index)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_node_name_validation_result_string(
    validation_result: c_int,
) -> *const c_char {
    match validation_result {
        RMW_NODE_NAME_VALID => return null(),
        RMW_NODE_NAME_INVALID_IS_EMPTY_STRING => c"node name must not be empty",
        RMW_NODE_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS => {
            c"node name must not contain characters other than alphanumerics or '_'"
        }
        RMW_NODE_NAME_INVALID_STARTS_WITH_NUMBER => c"node name must not start with a number",
        RMW_NODE_NAME_INVALID_TOO_LONG => c"node name length should not exceed '255'",
        _ => c"unknown result code for rmw node name validation",
    }
    .as_ptr()
}

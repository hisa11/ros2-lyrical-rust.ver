//! `type_hash.h`
//!
//! 文字列形式は `RIHS` ＋ 版（16進2桁）＋ `_` ＋ 値（16進64桁）。
use core::ffi::{CStr, c_char};
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::{ROSIDL_TYPE_HASH_SIZE, rosidl_type_hash_t};
use ros2_abi::{check_allocator, check_arg, set_error};

const PREFIX: &[u8] = b"RIHS01_";
const LENGTH: usize = PREFIX.len() + 2 * ROSIDL_TYPE_HASH_SIZE;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rosidl_get_zero_initialized_type_hash() -> rosidl_type_hash_t {
    rosidl_type_hash_t::ZERO
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_stringify_type_hash(
    type_hash: *const rosidl_type_hash_t,
    allocator: rcutils_allocator_t,
    output_string: *mut *mut c_char,
) -> rcutils_ret_t {
    check_arg!(type_hash, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"Invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(output_string, RCUTILS_RET_INVALID_ARGUMENT);

    let mut text = [0; LENGTH];
    let (prefix, digits) = text.split_at_mut(PREFIX.len());
    prefix.copy_from_slice(PREFIX);
    for (pair, byte) in digits.chunks_exact_mut(2).zip((*type_hash).value) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        pair.copy_from_slice(&[HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0xf)]]);
    }
    *output_string = allocator.dup_bytes(text.as_ptr().cast(), text.len());
    if (*output_string).is_null() {
        set_error!(c"Unable to allocate space for type hash string.");
        return RCUTILS_RET_BAD_ALLOC;
    }
    RCUTILS_RET_OK
}

/// 16進2桁を1バイトにする。大文字も受け付ける。
fn parse_byte(pair: &[u8]) -> Option<u8> {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    Some(digit(pair[0])? << 4 | digit(pair[1])?)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_parse_type_hash_string(
    type_hash_string: *const c_char,
    hash_out: *mut rosidl_type_hash_t,
) -> rcutils_ret_t {
    check_arg!(type_hash_string, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(hash_out, RCUTILS_RET_INVALID_ARGUMENT);
    (*hash_out).version = 0;
    let text = CStr::from_ptr(type_hash_string).to_bytes();

    if text.len() < PREFIX.len() {
        set_error!(c"Hash string not long enough to contain RIHS prefix.");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if !text.starts_with(b"RIHS") {
        set_error!(c"Hash string doesn't start with RIHS.");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let Some(version) = parse_byte(&text[4..6]) else {
        set_error!(c"RIHS version is not a 2-digit hex string.");
        return RCUTILS_RET_INVALID_ARGUMENT;
    };
    (*hash_out).version = version;
    if version != 1 {
        set_error!(c"Do not know how to parse RIHS version.");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if text.len() != LENGTH {
        set_error!(c"RIHS string is the incorrect size to contain a RIHS01 value.");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    for (i, pair) in text[PREFIX.len()..].chunks_exact(2).enumerate() {
        let Some(byte) = parse_byte(pair) else {
            set_error!(c"Type hash string value contained non-hexdigit character.");
            return RCUTILS_RET_INVALID_ARGUMENT;
        };
        (*hash_out).value[i] = byte;
    }
    RCUTILS_RET_OK
}

//! `rcutils/base64.h`
use core::ffi::c_char;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, set_error};

use crate::uint8_array::{rcutils_uint8_array_fini, rcutils_uint8_array_init};

const MAX_ENCODED: usize = 64 * 1024 * 1024;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const INVALID: u8 = 0xff;

static DECODE: [u8; 256] = {
    let mut map = [INVALID; 256];
    let mut i = 0;
    while i < ALPHABET.len() {
        map[ALPHABET[i] as usize] = i as u8;
        i += 1;
    }
    map
};

#[inline]
fn sextets(chars: [u8; 4]) -> Option<[u8; 3]> {
    let [a, b, c, d] = chars.map(|c| DECODE[c as usize]);
    if (a | b | c | d) & 0xc0 != 0 {
        return None;
    }
    let block = u32::from(a) << 18 | u32::from(b) << 12 | u32::from(c) << 6 | u32::from(d);
    let [_, x, y, z] = block.to_be_bytes();
    Some([x, y, z])
}

/// デコードできなかったブロックの理由を、文字の並び順に見て決める。
#[cold]
unsafe fn report_invalid(chars: [u8; 4], last_block: bool) {
    for (i, c) in chars.into_iter().enumerate() {
        if c == b'=' {
            if !last_block || i < 2 {
                set_error!(c"invalid base64 padding position");
                return;
            }
            if i == 2 && chars[3] != b'=' {
                set_error!(c"invalid base64 padding");
                return;
            }
        } else if DECODE[c as usize] == INVALID {
            set_error!(c"invalid base64 character");
            return;
        }
    }
}

unsafe fn decode(input: &[[u8; 4]], output: &mut [u8]) -> bool {
    let Some((last, body)) = input.split_last() else {
        return true;
    };
    let Some((blocks, tail)) = output.split_at_mut_checked(body.len() * 3) else {
        return false;
    };
    for (chars, out) in body.iter().zip(blocks.as_chunks_mut::<3>().0) {
        match sextets(*chars) {
            Some(octets) => *out = octets,
            None => {
                report_invalid(*chars, false);
                return false;
            }
        }
    }
    // 末尾の '=' は値0として扱い、必要なバイト数だけ取り出す。
    let mut chars = *last;
    if chars[3] == b'=' {
        chars[3] = b'A';
        if chars[2] == b'=' {
            chars[2] = b'A';
        }
    }
    match sextets(chars) {
        Some(octets) => {
            for (out, octet) in tail.iter_mut().zip(octets) {
                *out = octet;
            }
            true
        }
        None => {
            report_invalid(*last, true);
            false
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_decode_base64(
    base64_str: *const c_char,
    byte_array: *mut rcutils_uint8_array_t,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(base64_str, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(byte_array, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(
        allocator,
        c"base64 decode function has no valid allocator",
        RCUTILS_RET_INVALID_ARGUMENT
    );
    if !(*byte_array).buffer.is_null()
        || (*byte_array).buffer_length != 0
        || (*byte_array).buffer_capacity != 0
    {
        set_error!(c"byte_array must be zero-initialized before decoding");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let length = libc::strnlen(base64_str, MAX_ENCODED);
    if length == MAX_ENCODED {
        set_error!(c"base64 string length exceeds limit");
        return RCUTILS_RET_ERROR;
    }
    let input = core::slice::from_raw_parts(base64_str.cast::<u8>(), length);
    let (blocks, rest) = input.as_chunks::<4>();
    if !rest.is_empty() {
        set_error!(c"base64 string length is not a multiple of 4");
        return RCUTILS_RET_ERROR;
    }
    let Some(last) = blocks.last() else {
        return RCUTILS_RET_OK;
    };
    let padding = match (last[2], last[3]) {
        (b'=', b'=') => 2,
        (_, b'=') => 1,
        _ => 0,
    };
    let decoded = blocks.len() * 3 - padding;
    let ret = rcutils_uint8_array_init(byte_array, decoded, allocator);
    if ret != RCUTILS_RET_OK {
        return ret;
    }
    (*byte_array).buffer_length = decoded;
    // 確保直後の領域は未初期化なので、参照を作る前に0で埋める。
    (*byte_array).buffer.write_bytes(0, decoded);
    let output = core::slice::from_raw_parts_mut((*byte_array).buffer, decoded);
    if decode(blocks, output) {
        return RCUTILS_RET_OK;
    }
    if rcutils_uint8_array_fini(byte_array) != RCUTILS_RET_OK {
        set_error!(c"failed to finalize byte_array during cleanup");
    }
    RCUTILS_RET_ERROR
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_encode_base64(
    byte_array: *const rcutils_uint8_array_t,
    base64_str: *mut *mut c_char,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(byte_array, RCUTILS_RET_INVALID_ARGUMENT);
    if (*byte_array).buffer.is_null() {
        set_error!(c"byte_array->buffer argument is null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if (*byte_array).buffer_length == 0 {
        set_error!(c"byte_array length is zero");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    check_arg!(base64_str, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(
        allocator,
        c"base64 encode function has no valid allocator",
        RCUTILS_RET_INVALID_ARGUMENT
    );
    *base64_str = null_mut();
    if (*byte_array).buffer_length > MAX_ENCODED / 4 * 3 {
        set_error!(c"byte_array length exceeds limit for base64 encoding");
        return RCUTILS_RET_ERROR;
    }
    let input = core::slice::from_raw_parts((*byte_array).buffer, (*byte_array).buffer_length);
    let encoded = input.len().div_ceil(3) * 4;
    let output = (*allocator).alloc(encoded + 1).cast::<u8>();
    if output.is_null() {
        set_error!(c"failed to allocate memory for base64 encode");
        return RCUTILS_RET_BAD_ALLOC;
    }
    let mut out = output.cast::<[u8; 4]>();
    let mut emit = |octets: [u8; 3], used: usize| {
        let block = u32::from_be_bytes([0, octets[0], octets[1], octets[2]]);
        let mut chars = [18, 12, 6, 0].map(|shift| ALPHABET[(block >> shift) as usize & 0x3f]);
        chars[used + 1..].fill(b'=');
        out.write(chars);
        out = out.add(1);
    };
    let (blocks, rest) = input.as_chunks::<3>();
    for block in blocks {
        emit(*block, 3);
    }
    match *rest {
        [a] => emit([a, 0, 0], 1),
        [a, b] => emit([a, b, 0], 2),
        _ => {}
    }
    *output.add(encoded) = 0;
    *base64_str = output.cast();
    RCUTILS_RET_OK
}

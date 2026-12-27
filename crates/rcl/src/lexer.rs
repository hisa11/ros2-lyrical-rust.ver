//! 名前とリマップ規則の字句解析（`rcl/lexer.h`）
//!
//! 上流は32状態の遷移表で書いてあるが、先頭の1文字で字句の種類がほぼ決まるので、そのまま分岐にする。
//! 受け付ける言語と長さは同じ。どの字句にもならないときは、合わなかった文字までを長さに含める。
use core::ffi::c_char;
use ros2_abi::rcl::*;
use ros2_abi::{can_set_msg_and_return_with, check_arg};

/// `text` と `pattern` が先頭から何文字一致するか。NULは一致しないので、終端の先は読まない。
unsafe fn common_prefix(text: *const u8, pattern: &[u8]) -> usize {
    let mut length = 0;
    while length < pattern.len() && *text.add(length) == pattern[length] {
        length += 1;
    }
    length
}

/// 英数字と、連続しない `_` の並び。`length` 文字目までは読み終えている。
unsafe fn token(text: *const u8, mut length: usize) -> (rcl_lexeme_t, usize) {
    let mut after_underscore = *text.add(length - 1) == b'_';
    loop {
        match *text.add(length) {
            b'_' if !after_underscore => after_underscore = true,
            byte if byte.is_ascii_alphanumeric() => after_underscore = false,
            _ => return (RCL_LEXEME_TOKEN, length),
        }
        length += 1;
    }
}

/// `length` 文字目で行き詰まった。
unsafe fn none(text: *const u8, length: usize) -> (rcl_lexeme_t, usize) {
    (RCL_LEXEME_NONE, length + usize::from(*text.add(length) != 0))
}

unsafe fn analyze(text: *const u8) -> (rcl_lexeme_t, usize) {
    match *text {
        0 => (RCL_LEXEME_EOF, 0),
        b'/' => (RCL_LEXEME_FORWARD_SLASH, 1),
        b'.' => (RCL_LEXEME_DOT, 1),
        b'\\' => match *text.add(1) {
            digit @ b'1'..=b'9' => (RCL_LEXEME_BR1 + rcl_lexeme_t::from(digit - b'1'), 2),
            _ => none(text, 1),
        },
        b'~' => match *text.add(1) {
            b'/' => (RCL_LEXEME_TILDE_SLASH, 2),
            _ => none(text, 1),
        },
        b'*' => match *text.add(1) {
            b'*' => (RCL_LEXEME_WILD_MULTI, 2),
            _ => (RCL_LEXEME_WILD_ONE, 1),
        },
        b':' => match *text.add(1) {
            b'=' => (RCL_LEXEME_SEPARATOR, 2),
            _ => (RCL_LEXEME_COLON, 1),
        },
        b'_' if *text.add(1) == b'_' => {
            let mut longest = 0;
            for (keyword, lexeme) in [
                (b"__ns".as_slice(), RCL_LEXEME_NS),
                (b"__node", RCL_LEXEME_NODE),
                (b"__name", RCL_LEXEME_NODE),
            ] {
                let length = common_prefix(text, keyword);
                if length == keyword.len() {
                    return (lexeme, length);
                }
                longest = longest.max(length);
            }
            none(text, longest)
        }
        first => {
            if first == b'r' {
                for (scheme, lexeme) in [
                    (b"rostopic://".as_slice(), RCL_LEXEME_URL_TOPIC),
                    (b"rosservice://", RCL_LEXEME_URL_SERVICE),
                ] {
                    if common_prefix(text, scheme) == scheme.len() {
                        return (lexeme, scheme.len());
                    }
                }
            }
            if first == b'_' || first.is_ascii_alphabetic() {
                token(text, 1)
            } else {
                (RCL_LEXEME_NONE, 1)
            }
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_analyze(
    text: *const c_char,
    lexeme: *mut rcl_lexeme_t,
    length: *mut usize,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(text, RCL_RET_INVALID_ARGUMENT);
    check_arg!(lexeme, RCL_RET_INVALID_ARGUMENT);
    check_arg!(length, RCL_RET_INVALID_ARGUMENT);
    (*lexeme, *length) = analyze(text.cast());
    RCL_RET_OK
}

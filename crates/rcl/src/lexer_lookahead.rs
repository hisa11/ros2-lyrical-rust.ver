//! 2字句の先読みバッファ（`rcl/lexer_lookahead.h`）
use core::ffi::c_char;
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::rcl_lexer_lookahead2_impl_t;
use ros2_abi::{
    can_set_msg_and_return_with, check_allocator, check_arg, check_null_msg, set_error,
    set_error_fmt,
};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_lexer_lookahead2() -> rcl_lexer_lookahead2_t {
    rcl_lexer_lookahead2_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_init(
    buffer: *mut rcl_lexer_lookahead2_t,
    text: *const c_char,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(buffer, RCL_RET_INVALID_ARGUMENT);
    check_arg!(text, RCL_RET_INVALID_ARGUMENT);
    if !(*buffer).r#impl.is_null() {
        set_error!(c"buffer must be zero initialized");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let lookahead = allocator
        .alloc(size_of::<rcl_lexer_lookahead2_impl_t>())
        .cast::<rcl_lexer_lookahead2_impl_t>();
    (*buffer).r#impl = lookahead;
    check_null_msg!(lookahead, c"Failed to allocate lookahead impl", RCL_RET_BAD_ALLOC);
    lookahead.write(rcl_lexer_lookahead2_impl_t {
        text,
        text_idx: 0,
        start: [0; 2],
        end: [0; 2],
        r#type: [RCL_LEXEME_NONE; 2],
        allocator,
    });
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_fini(
    buffer: *mut rcl_lexer_lookahead2_t,
) -> rcl_ret_t {
    check_arg!(buffer, RCL_RET_INVALID_ARGUMENT);
    let lookahead = (*buffer).r#impl;
    check_null_msg!(lookahead, c"buffer finalized twice", RCL_RET_INVALID_ARGUMENT);
    let allocator = (*lookahead).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    allocator.free(lookahead.cast());
    (*buffer).r#impl = null_mut();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_peek(
    buffer: *mut rcl_lexer_lookahead2_t,
    next_type: *mut rcl_lexeme_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_arg!(buffer, RCL_RET_INVALID_ARGUMENT);
    let lookahead = (*buffer).r#impl;
    check_null_msg!(lookahead, c"buffer not initialized", RCL_RET_INVALID_ARGUMENT);
    check_arg!(next_type, RCL_RET_INVALID_ARGUMENT);

    if (*lookahead).text_idx >= (*lookahead).end[0] {
        let mut length = 0;
        let ret = rcl_lexer_analyze(
            rcl_lexer_lookahead2_get_text(buffer),
            &raw mut (*lookahead).r#type[0],
            &raw mut length,
        );
        if ret != RCL_RET_OK {
            return ret;
        }
        (*lookahead).start[0] = (*lookahead).text_idx;
        (*lookahead).end[0] = (*lookahead).start[0] + length;
    }
    *next_type = (*lookahead).r#type[0];
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_peek2(
    buffer: *mut rcl_lexer_lookahead2_t,
    next_type1: *mut rcl_lexeme_t,
    next_type2: *mut rcl_lexeme_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    // `buffer` と `next_type1` の検査は peek に任せる。
    let ret = rcl_lexer_lookahead2_peek(buffer, next_type1);
    if ret != RCL_RET_OK {
        return ret;
    }
    check_arg!(next_type2, RCL_RET_INVALID_ARGUMENT);
    if matches!(*next_type1, RCL_LEXEME_NONE | RCL_LEXEME_EOF) {
        *next_type2 = *next_type1;
        return RCL_RET_OK;
    }

    let lookahead = (*buffer).r#impl;
    // peek2 → accept → peek2 と呼ぶと2つ目に1つ目と同じ字句が返るが、上流に合わせている。
    if (*lookahead).text_idx >= (*lookahead).end[1] {
        let mut length = 0;
        let ret = rcl_lexer_analyze(
            (*lookahead).text.add((*lookahead).end[0]),
            &raw mut (*lookahead).r#type[1],
            &raw mut length,
        );
        if ret != RCL_RET_OK {
            return ret;
        }
        (*lookahead).start[1] = (*lookahead).end[0];
        (*lookahead).end[1] = (*lookahead).start[1] + length;
    }
    *next_type2 = (*lookahead).r#type[1];
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_accept(
    buffer: *mut rcl_lexer_lookahead2_t,
    lexeme_text: *mut *const c_char,
    lexeme_text_length: *mut usize,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(buffer, RCL_RET_INVALID_ARGUMENT);
    let lookahead = (*buffer).r#impl;
    check_null_msg!(lookahead, c"buffer not initialized", RCL_RET_INVALID_ARGUMENT);
    if lexeme_text.is_null() != lexeme_text_length.is_null() {
        set_error!(c"text and length must both be set or both be NULL");
        return RCL_RET_INVALID_ARGUMENT;
    }

    if (*lookahead).r#type[0] == RCL_LEXEME_EOF {
        if !lexeme_text.is_null() {
            *lexeme_text = rcl_lexer_lookahead2_get_text(buffer);
            *lexeme_text_length = 0;
        }
        return RCL_RET_OK;
    }
    if (*lookahead).text_idx >= (*lookahead).end[0] {
        set_error!(c"no lexeme to accept");
        return RCL_RET_ERROR;
    }
    if !lexeme_text.is_null() {
        *lexeme_text = (*lookahead).text.add((*lookahead).start[0]);
        *lexeme_text_length = (*lookahead).end[0] - (*lookahead).start[0];
    }

    (*lookahead).text_idx = (*lookahead).end[0];
    (*lookahead).start[0] = (*lookahead).start[1];
    (*lookahead).end[0] = (*lookahead).end[1];
    (*lookahead).r#type[0] = (*lookahead).r#type[1];
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_expect(
    buffer: *mut rcl_lexer_lookahead2_t,
    r#type: rcl_lexeme_t,
    lexeme_text: *mut *const c_char,
    lexeme_text_length: *mut usize,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_WRONG_LEXEME);
    let mut lexeme = RCL_LEXEME_NONE;
    let ret = rcl_lexer_lookahead2_peek(buffer, &raw mut lexeme);
    if ret != RCL_RET_OK {
        return ret;
    }
    if r#type == lexeme {
        return rcl_lexer_lookahead2_accept(buffer, lexeme_text, lexeme_text_length);
    }
    let index = (*(*buffer).r#impl).text_idx;
    if matches!(lexeme, RCL_LEXEME_NONE | RCL_LEXEME_EOF) {
        set_error_fmt!(
            c"Expected lexeme type (%d) not found, search ended at index %zu",
            r#type,
            index
        );
    } else {
        set_error_fmt!(c"Expected lexeme type %d, got %d at index %zu", r#type, lexeme, index);
    }
    RCL_RET_WRONG_LEXEME
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lexer_lookahead2_get_text(
    buffer: *const rcl_lexer_lookahead2_t,
) -> *const c_char {
    // ヘッダは「nullまたは未初期化ならNULL」と約束しているが、上流の実装は検査せずに落ちる。
    if buffer.is_null() || (*buffer).r#impl.is_null() {
        return null();
    }
    (*(*buffer).r#impl).text.add((*(*buffer).r#impl).text_idx)
}

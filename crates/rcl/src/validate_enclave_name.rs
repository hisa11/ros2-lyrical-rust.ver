//! エンクレーブ名の検査（`rcl/validate_enclave_name.h`）
use core::ffi::{c_char, c_int};
use core::ptr::null;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::rcl_convert_rmw_ret_to_rcl_ret;
use ros2_abi::rmw::*;
use ros2_abi::{can_set_msg_and_return_with, check_arg, set_error_fmt};

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_validate_enclave_name(
    enclave: *const c_char,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rcl_ret_t {
    check_arg!(enclave, RCL_RET_INVALID_ARGUMENT);
    rcl_validate_enclave_name_with_size(
        enclave,
        libc::strlen(enclave),
        validation_result,
        invalid_index,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_validate_enclave_name_with_size(
    enclave: *const c_char,
    enclave_length: usize,
    validation_result: *mut c_int,
    invalid_index: *mut usize,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(enclave, RCL_RET_INVALID_ARGUMENT);
    check_arg!(validation_result, RCL_RET_INVALID_ARGUMENT);

    let mut namespace_result = RMW_NAMESPACE_VALID;
    let mut index = 0;
    let ret = rmw_validate_namespace_with_size(
        enclave,
        enclave_length,
        &raw mut namespace_result,
        &raw mut index,
    );
    if ret != RMW_RET_OK {
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    let result = match namespace_result {
        RMW_NAMESPACE_VALID => RCL_ENCLAVE_NAME_VALID,
        // エンクレーブ名は名前空間より長くてよい。
        RMW_NAMESPACE_INVALID_TOO_LONG if enclave_length <= RCL_ENCLAVE_NAME_MAX_LENGTH => {
            RCL_ENCLAVE_NAME_VALID
        }
        RMW_NAMESPACE_INVALID_TOO_LONG => {
            index = RCL_ENCLAVE_NAME_MAX_LENGTH - 1;
            RCL_ENCLAVE_NAME_INVALID_TOO_LONG
        }
        RMW_NAMESPACE_INVALID_IS_EMPTY_STRING => RCL_ENCLAVE_NAME_INVALID_IS_EMPTY_STRING,
        RMW_NAMESPACE_INVALID_NOT_ABSOLUTE => RCL_ENCLAVE_NAME_INVALID_NOT_ABSOLUTE,
        RMW_NAMESPACE_INVALID_ENDS_WITH_FORWARD_SLASH => {
            RCL_ENCLAVE_NAME_INVALID_ENDS_WITH_FORWARD_SLASH
        }
        RMW_NAMESPACE_INVALID_CONTAINS_UNALLOWED_CHARACTERS => {
            RCL_ENCLAVE_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS
        }
        RMW_NAMESPACE_INVALID_CONTAINS_REPEATED_FORWARD_SLASH => {
            RCL_ENCLAVE_NAME_INVALID_CONTAINS_REPEATED_FORWARD_SLASH
        }
        RMW_NAMESPACE_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER => {
            RCL_ENCLAVE_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER
        }
        unknown => {
            set_error_fmt!(
                c"rcl_validate_enclave_name_with_size(): unknown rmw_validate_namespace_with_size() result '%d'",
                unknown
            );
            return RCL_RET_ERROR;
        }
    };
    *validation_result = result;
    if result != RCL_ENCLAVE_NAME_VALID && !invalid_index.is_null() {
        *invalid_index = index;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_enclave_name_validation_result_string(
    validation_result: c_int,
) -> *const c_char {
    let message = match validation_result {
        RCL_ENCLAVE_NAME_VALID => return null(),
        RCL_ENCLAVE_NAME_INVALID_IS_EMPTY_STRING => c"context name must not be empty",
        RCL_ENCLAVE_NAME_INVALID_NOT_ABSOLUTE => {
            c"context name must be absolute, it must lead with a '/'"
        }
        RCL_ENCLAVE_NAME_INVALID_ENDS_WITH_FORWARD_SLASH => {
            c"context name must not end with a '/', unless only a '/'"
        }
        RCL_ENCLAVE_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS => {
            c"context name must not contain characters other than alphanumerics, '_', or '/'"
        }
        RCL_ENCLAVE_NAME_INVALID_CONTAINS_REPEATED_FORWARD_SLASH => {
            c"context name must not contain repeated '/'"
        }
        RCL_ENCLAVE_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER => {
            c"context name must not have a token that starts with a number"
        }
        // 上流は未定義のマクロを文字列化していて、上限の数値ではなくマクロ名が出る。
        RCL_ENCLAVE_NAME_INVALID_TOO_LONG => {
            c"context name should not exceed 'RCL_ENCLAVE_NAME_MAX_NAME_LENGTH'"
        }
        _ => c"unknown result code for rcl context name validation",
    };
    message.as_ptr()
}

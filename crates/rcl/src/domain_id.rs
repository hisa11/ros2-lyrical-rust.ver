//! `rcl/domain_id.h`
use core::ffi::{CStr, c_char};
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{can_set_msg_and_return_with, check_arg, set_error, set_error_fmt};

const VARIABLE: &CStr = c"ROS_DOMAIN_ID";

#[repr(transparent)]
pub struct StaticString(*const c_char);
// SAFETY: 書き換えられない文字列リテラルを指すだけ。
unsafe impl Sync for StaticString {}

// 配布版の `librcl.so` はこの変数を公開していないので、同じように隠す。
hidden!(RCL_DOMAIN_ID_ENV_VAR);

#[unsafe(no_mangle)]
pub static RCL_DOMAIN_ID_ENV_VAR: StaticString = StaticString(VARIABLE.as_ptr());

/// 環境変数が無いか空なら `domain_id` を変えない。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_default_domain_id(domain_id: *mut usize) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(domain_id, RCL_RET_INVALID_ARGUMENT);

    let mut value = core::ptr::null();
    let failure = rcutils_get_env(VARIABLE.as_ptr(), &mut value);
    if !failure.is_null() {
        set_error_fmt!(c"Error getting env var 'RCL_DOMAIN_ID_ENV_VAR': %s\n", failure);
        return RCL_RET_ERROR;
    }
    if value.is_null() || *value == 0 {
        return RCL_RET_OK;
    }
    let mut end = null_mut();
    // 以前の呼び出しが残した ERANGE を、今回の範囲外と取り違えないようにする。
    *libc::__errno_location() = 0;
    let number = libc::strtoul(value, &mut end, 0);
    if number == 0 && *end != 0 {
        set_error!(c"ROS_DOMAIN_ID is not an integral number");
        return RCL_RET_ERROR;
    }
    if number == libc::c_ulong::MAX && *libc::__errno_location() == libc::ERANGE {
        set_error!(c"ROS_DOMAIN_ID is out of range");
        return RCL_RET_ERROR;
    }
    *domain_id = number as usize;
    RCL_RET_OK
}

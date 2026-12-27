//! `rcl/dynamic_message_type_support.h`
use core::ffi::c_char;
use core::mem::MaybeUninit;
use core::ptr::null;
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, set_error_fmt};

/// `rosidl_dynamic_typesupport_serialization_support_t` を置く場所。
/// 関数ポインタの表なので版によって伸びうる。いまの実物は1632バイトで、余裕を持たせてある。
type SupportStorage = MaybeUninit<[u64; 512]>;

/// `description` は複製されるので、呼び出し側が持ち続けてよい。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_dynamic_message_type_support_handle_init(
    serialization_lib_name: *const c_char,
    description: *const rosidl_runtime_c__type_description__TypeDescription,
    allocator: *mut rcl_allocator_t,
    ts: *mut rosidl_message_type_support_t,
) -> rcl_ret_t {
    check_arg!(ts, RCL_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, c"allocator is invalid", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(
        description,
        c"Deferred type description is not currently supported. You must provide a type description.",
        RCL_RET_INVALID_ARGUMENT
    );

    let mut storage = SupportStorage::zeroed();
    let support: *mut rosidl_dynamic_typesupport_serialization_support_t =
        storage.as_mut_ptr().cast();
    let ret = rcl_convert_rmw_ret_to_rcl_ret(rmw_serialization_support_init(
        serialization_lib_name,
        allocator,
        support,
    ));
    if ret != RCL_RET_OK {
        set_error!(c"failed to get serialization support");
        return ret;
    }

    let mut type_hash = MaybeUninit::uninit();
    let ret = rcl_calculate_type_hash(description, type_hash.as_mut_ptr());
    if ret != RCL_RET_OK {
        // まだ誰にも渡していないので、ここで片付ける。
        rosidl_dynamic_typesupport_serialization_support_fini(support);
        set_error!(c"failed to get type hash");
        return ret;
    }

    let ret = rcl_convert_rcutils_ret_to_rcl_ret(rosidl_dynamic_message_type_support_handle_init(
        support,
        type_hash.as_ptr(),
        description,
        null(),
        allocator,
        ts,
    ));
    if ret != RCL_RET_OK {
        let error = rcutils_get_error_string();
        rcutils_reset_error();
        set_error_fmt!(c"failed to init rosidl_message_type_support:\n%s", error.str.as_ptr());
        return ret;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_dynamic_message_type_support_handle_fini(
    ts: *mut rosidl_message_type_support_t,
) -> rcl_ret_t {
    check_arg!(ts, RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rcutils_ret_to_rcl_ret(rosidl_dynamic_message_type_support_handle_fini(ts))
}

//! `rcl/node_options.h`
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{can_set_msg_and_return_with, check_allocator, check_arg, set_error};

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_default_options() -> rcl_node_options_t {
    rcl_node_options_t {
        allocator: rcutils_get_default_allocator(),
        use_global_arguments: true,
        arguments: rcl_get_zero_initialized_arguments(),
        enable_rosout: true,
        rosout_qos: rmw_qos_profile_rosout_default,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_options_copy(
    options: *const rcl_node_options_t,
    options_out: *mut rcl_node_options_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    check_arg!(options_out, RCL_RET_INVALID_ARGUMENT);
    if options_out.cast_const() == options {
        set_error!(c"Attempted to copy options into itself");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if !(*options_out).arguments.r#impl.is_null() {
        set_error!(c"Options out must be zero initialized");
        return RCL_RET_INVALID_ARGUMENT;
    }
    (*options_out).allocator = (*options).allocator;
    (*options_out).use_global_arguments = (*options).use_global_arguments;
    (*options_out).enable_rosout = (*options).enable_rosout;
    (*options_out).rosout_qos = (*options).rosout_qos;
    if (*options).arguments.r#impl.is_null() {
        return RCL_RET_OK;
    }
    rcl_arguments_copy(&raw const (*options).arguments, &raw mut (*options_out).arguments)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_options_fini(
    options: *mut rcl_node_options_t,
) -> rcl_ret_t {
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&raw const (*options).allocator, RCL_RET_INVALID_ARGUMENT);
    if !(*options).arguments.r#impl.is_null() {
        let ret = rcl_arguments_fini(&raw mut (*options).arguments);
        if ret != RCL_RET_OK {
            set_error!(c"Failed to fini rcl arguments");
            return ret;
        }
    }
    RCL_RET_OK
}

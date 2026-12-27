//! 戻り値の読み替え（`src/rcl/common.h`）
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;

hidden!(rcl_convert_rmw_ret_to_rcl_ret, rcl_convert_rcutils_ret_to_rcl_ret);

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_convert_rmw_ret_to_rcl_ret(rmw_ret: rmw_ret_t) -> rcl_ret_t {
    match rmw_ret {
        RMW_RET_OK => RCL_RET_OK,
        RMW_RET_INVALID_ARGUMENT => RCL_RET_INVALID_ARGUMENT,
        RMW_RET_BAD_ALLOC => RCL_RET_BAD_ALLOC,
        RMW_RET_UNSUPPORTED => RCL_RET_UNSUPPORTED,
        RMW_RET_NODE_NAME_NON_EXISTENT => RCL_RET_NODE_NAME_NON_EXISTENT,
        _ => RCL_RET_ERROR,
    }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_convert_rcutils_ret_to_rcl_ret(
    rcutils_ret: rcutils_ret_t,
) -> rcl_ret_t {
    match rcutils_ret {
        RCUTILS_RET_OK => RCL_RET_OK,
        RCUTILS_RET_BAD_ALLOC => RCL_RET_BAD_ALLOC,
        RCUTILS_RET_INVALID_ARGUMENT => RCL_RET_INVALID_ARGUMENT,
        RCUTILS_RET_NOT_INITIALIZED => RCL_RET_NOT_INIT,
        RCUTILS_RET_NOT_FOUND => RCL_RET_NOT_FOUND,
        _ => RCL_RET_ERROR,
    }
}

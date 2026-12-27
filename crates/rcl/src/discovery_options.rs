//! `rcl/discovery_options.h`
use core::ffi::{CStr, c_char, c_int};
use core::ptr::null;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{can_set_msg_and_return_with, check_arg, set_error_fmt};

const STATIC_PEERS: &CStr = c"ROS_STATIC_PEERS";
const DISCOVERY_RANGE: &CStr = c"ROS_AUTOMATIC_DISCOVERY_RANGE";

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_automatic_discovery_range(
    discovery_options: *mut rmw_discovery_options_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(discovery_options, RCL_RET_INVALID_ARGUMENT);

    let mut value = c"".as_ptr();
    let failure = rcutils_get_env(DISCOVERY_RANGE.as_ptr(), &mut value);
    if !failure.is_null() {
        set_error_fmt!(c"Error getting env var '%s': %s", DISCOVERY_RANGE.as_ptr(), failure);
        return RCL_RET_ERROR;
    }
    (*discovery_options).automatic_discovery_range = match CStr::from_ptr(value).to_bytes() {
        // 配布版のビルドは `RCL_DEFAULT_DISCOVERY_RANGE` を指定していない。
        b"" | b"SUBNET" => RMW_AUTOMATIC_DISCOVERY_RANGE_SUBNET,
        b"OFF" => RMW_AUTOMATIC_DISCOVERY_RANGE_OFF,
        b"LOCALHOST" => RMW_AUTOMATIC_DISCOVERY_RANGE_LOCALHOST,
        b"SYSTEM_DEFAULT" => RMW_AUTOMATIC_DISCOVERY_RANGE_SYSTEM_DEFAULT,
        _ => {
            log!(
                rcl_get_automatic_discovery_range,
                RCUTILS_LOG_SEVERITY_WARN,
                c"Invalid value '%s' specified for '%s', assuming localhost only",
                value,
                DISCOVERY_RANGE.as_ptr(),
            );
            RMW_AUTOMATIC_DISCOVERY_RANGE_LOCALHOST
        }
    };
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_automatic_discovery_range_to_string(
    automatic_discovery_range: rmw_automatic_discovery_range_t,
) -> *const c_char {
    let name = match automatic_discovery_range {
        RMW_AUTOMATIC_DISCOVERY_RANGE_NOT_SET => c"RMW_AUTOMATIC_DISCOVERY_RANGE_NOT_SET",
        RMW_AUTOMATIC_DISCOVERY_RANGE_OFF => c"RMW_AUTOMATIC_DISCOVERY_RANGE_OFF",
        RMW_AUTOMATIC_DISCOVERY_RANGE_LOCALHOST => c"RMW_AUTOMATIC_DISCOVERY_RANGE_LOCALHOST",
        RMW_AUTOMATIC_DISCOVERY_RANGE_SUBNET => c"RMW_AUTOMATIC_DISCOVERY_RANGE_SUBNET",
        RMW_AUTOMATIC_DISCOVERY_RANGE_SYSTEM_DEFAULT => {
            c"RMW_AUTOMATIC_DISCOVERY_RANGE_SYSTEM_DEFAULT"
        }
        _ => return null(),
    };
    name.as_ptr()
}

/// `ROS_STATIC_PEERS` を `;` で分けて入れる。長すぎる名前は警告して飛ばすが、空の項目として数には残る。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_discovery_static_peers(
    discovery_options: *mut rmw_discovery_options_t,
    allocator: *mut rcutils_allocator_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(discovery_options, RCL_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);

    let mut value = null();
    let failure = rcutils_get_env(STATIC_PEERS.as_ptr(), &mut value);
    if !failure.is_null() {
        set_error_fmt!(
            c"Error getting environment variable '%s': %s",
            STATIC_PEERS.as_ptr(),
            failure
        );
        return RCL_RET_ERROR;
    }
    if value.is_null() {
        set_error_fmt!(
            c"Environment variable value unexpectedly NULL when checking '%s'",
            STATIC_PEERS.as_ptr()
        );
        return RCL_RET_ERROR;
    }

    let mut peers = rcutils_get_zero_initialized_string_array();
    if rcutils_split(value, b';' as c_char, *allocator, &mut peers) != RCUTILS_RET_OK {
        forward_error!();
        return RCL_RET_ERROR;
    }
    let ret = rmw_discovery_options_init(discovery_options, peers.size, allocator);
    if ret != RMW_RET_OK {
        forward_error!();
        if rcutils_string_array_fini(&mut peers) != RCUTILS_RET_OK {
            rcutils_reset_error();
        }
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }

    for i in 0..peers.size {
        const MAX_LENGTH: usize = RMW_DISCOVERY_OPTIONS_STATIC_PEERS_MAX_LENGTH - 1;
        let peer = CStr::from_ptr(*peers.data.add(i));
        if peer.count_bytes() > MAX_LENGTH {
            log!(
                rcl_get_discovery_static_peers,
                RCUTILS_LOG_SEVERITY_WARN,
                c"Static peer %s specified to '%s' is too long (maximum of %d); skipping",
                peer.as_ptr(),
                STATIC_PEERS.as_ptr(),
                MAX_LENGTH as c_int,
            );
            continue;
        }
        let slot = (*discovery_options).static_peers.add(i);
        core::ptr::copy_nonoverlapping(
            peer.as_ptr(),
            (&raw mut (*slot).peer_address).cast(),
            peer.count_bytes() + 1,
        );
    }

    if rcutils_string_array_fini(&mut peers) != RCUTILS_RET_OK {
        forward_error!();
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

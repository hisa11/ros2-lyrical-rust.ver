//! `rmw/topic_endpoint_info.h`, `rmw/service_endpoint_info.h` と、それぞれの配列。
use core::ffi::c_char;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::rosidl_type_hash_t;
use ros2_abi::{can_return_with, check_arg, check_null_msg, set_error};

use crate::util::alloc_array;

unsafe fn copy_str(
    field: *mut *const c_char,
    str: *const c_char,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    can_return_with!(RMW_RET_BAD_ALLOC);
    check_null_msg!(str, c"str is null", RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    *field = rcutils_strdup(str, *allocator);
    if (*field).is_null() { RMW_RET_BAD_ALLOC } else { RMW_RET_OK }
}

macro_rules! string_setters {
    ($($name:ident($info:ident: $ty:ty, $field:ident), $null:literal;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(
            $info: *mut $ty,
            $field: *const c_char,
            allocator: *mut rcutils_allocator_t,
        ) -> rmw_ret_t {
            can_return_with!(RMW_RET_INVALID_ARGUMENT);
            check_null_msg!($info, $null, RMW_RET_INVALID_ARGUMENT);
            copy_str(&raw mut (*$info).$field, $field, allocator)
        }
    )*};
}

string_setters! {
    rmw_topic_endpoint_info_set_topic_type(
        topic_endpoint_info: rmw_topic_endpoint_info_t, topic_type), c"topic_endpoint_info is null";
    rmw_topic_endpoint_info_set_node_name(
        topic_endpoint_info: rmw_topic_endpoint_info_t, node_name), c"topic_endpoint_info is null";
    rmw_topic_endpoint_info_set_node_namespace(
        topic_endpoint_info: rmw_topic_endpoint_info_t, node_namespace), c"topic_endpoint_info is null";
    rmw_service_endpoint_info_set_service_type(
        service_endpoint_info: rmw_service_endpoint_info_t, service_type), c"service_endpoint_info is null";
    rmw_service_endpoint_info_set_node_name(
        service_endpoint_info: rmw_service_endpoint_info_t, node_name), c"service_endpoint_info is null";
    rmw_service_endpoint_info_set_node_namespace(
        service_endpoint_info: rmw_service_endpoint_info_t, node_namespace), c"service_endpoint_info is null";
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_topic_endpoint_info_fini(
    topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(topic_endpoint_info, c"topic_endpoint_info is null", RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    let allocator = *allocator;
    let info = *topic_endpoint_info;
    for string in [info.node_name, info.node_namespace, info.topic_type] {
        allocator.free(string.cast_mut().cast());
    }
    *topic_endpoint_info = rmw_topic_endpoint_info_t::ZERO;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_topic_endpoint_info_set_topic_type_hash(
    topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
    type_hash: *const rosidl_type_hash_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_arg!(topic_endpoint_info, RMW_RET_INVALID_ARGUMENT);
    check_arg!(type_hash, RMW_RET_INVALID_ARGUMENT);
    (*topic_endpoint_info).topic_type_hash = *type_hash;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_topic_endpoint_info_set_endpoint_type(
    topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
    r#type: rmw_endpoint_type_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(topic_endpoint_info, c"topic_endpoint_info is null", RMW_RET_INVALID_ARGUMENT);
    (*topic_endpoint_info).endpoint_type = r#type;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_topic_endpoint_info_set_gid(
    topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
    gid: *const u8,
    size: usize,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(topic_endpoint_info, c"topic_endpoint_info is null", RMW_RET_INVALID_ARGUMENT);
    if size > RMW_GID_STORAGE_SIZE {
        set_error!(c"size is more than RMW_GID_STORAGE_SIZE");
        return RMW_RET_INVALID_ARGUMENT;
    }
    let mut padded = [0; RMW_GID_STORAGE_SIZE];
    if size > 0 {
        check_null_msg!(gid, c"gid is null", RMW_RET_INVALID_ARGUMENT);
        core::ptr::copy_nonoverlapping(gid, padded.as_mut_ptr(), size);
    }
    (*topic_endpoint_info).endpoint_gid = padded;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_topic_endpoint_info_set_qos_profile(
    topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
    qos_profile: *const rmw_qos_profile_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(topic_endpoint_info, c"topic_endpoint_info is null", RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(qos_profile, c"qos_profile is null", RMW_RET_INVALID_ARGUMENT);
    (*topic_endpoint_info).qos_profile = *qos_profile;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_service_endpoint_info_fini(
    service_endpoint_info: *mut rmw_service_endpoint_info_t,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(
        service_endpoint_info,
        c"service_endpoint_info is null",
        RMW_RET_INVALID_ARGUMENT
    );
    check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    let allocator = *allocator;
    let info = *service_endpoint_info;
    for string in [info.node_name, info.node_namespace, info.service_type] {
        allocator.free(string.cast_mut().cast());
    }
    allocator.free(info.endpoint_gids.cast());
    allocator.free(info.qos_profiles.cast());
    *service_endpoint_info = rmw_service_endpoint_info_t::ZERO;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_service_endpoint_info_set_service_type_hash(
    service_endpoint_info: *mut rmw_service_endpoint_info_t,
    type_hash: *const rosidl_type_hash_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_arg!(service_endpoint_info, RMW_RET_INVALID_ARGUMENT);
    check_arg!(type_hash, RMW_RET_INVALID_ARGUMENT);
    (*service_endpoint_info).service_type_hash = *type_hash;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_service_endpoint_info_set_endpoint_type(
    service_endpoint_info: *mut rmw_service_endpoint_info_t,
    r#type: rmw_endpoint_type_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(
        service_endpoint_info,
        c"service_endpoint_info is null",
        RMW_RET_INVALID_ARGUMENT
    );
    (*service_endpoint_info).endpoint_type = r#type;
    RMW_RET_OK
}

/// サービスの端点は1個（zenohなど）か、読み書きの2個（DDS）。
macro_rules! check_endpoint_count {
    ($count:ident) => {
        if !matches!($count, 1 | 2) {
            set_error!(c"endpoint_count must be either 1 or 2");
            return RMW_RET_INVALID_ARGUMENT;
        }
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_service_endpoint_info_set_endpoint_count(
    service_endpoint_info: *mut rmw_service_endpoint_info_t,
    endpoint_count: usize,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(
        service_endpoint_info,
        c"service_endpoint_info is null",
        RMW_RET_INVALID_ARGUMENT
    );
    check_endpoint_count!(endpoint_count);
    (*service_endpoint_info).endpoint_count = endpoint_count;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_service_endpoint_info_set_gids(
    service_endpoint_info: *mut rmw_service_endpoint_info_t,
    gids: *const u8,
    endpoint_count: usize,
    size: usize,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(
        service_endpoint_info,
        c"service_endpoint_info is null",
        RMW_RET_INVALID_ARGUMENT
    );
    if size > RMW_GID_STORAGE_SIZE {
        set_error!(c"size is more than RMW_GID_STORAGE_SIZE");
        return RMW_RET_INVALID_ARGUMENT;
    }
    check_endpoint_count!(endpoint_count);
    check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(gids, c"gids is null", RMW_RET_INVALID_ARGUMENT);
    let copy: *mut [u8; RMW_GID_STORAGE_SIZE] = alloc_array(&*allocator, endpoint_count);
    (*service_endpoint_info).endpoint_gids = copy;
    check_null_msg!(copy, c"failed to allocate memory for endpoint_gids", RMW_RET_BAD_ALLOC);
    for i in 0..endpoint_count {
        // 並びの間隔はupstreamと同じ16バイト。各gidは申告された `size` までしか読まない。
        let mut padded = [0; RMW_GID_STORAGE_SIZE];
        let gid = gids.add(i * RMW_GID_STORAGE_SIZE);
        core::ptr::copy_nonoverlapping(gid, padded.as_mut_ptr(), size);
        copy.add(i).write(padded);
    }
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_service_endpoint_info_set_qos_profiles(
    service_endpoint_info: *mut rmw_service_endpoint_info_t,
    qos_profiles: *const rmw_qos_profile_t,
    endpoint_count: usize,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(
        service_endpoint_info,
        c"service_endpoint_info is null",
        RMW_RET_INVALID_ARGUMENT
    );
    check_null_msg!(qos_profiles, c"qos_profile is null", RMW_RET_INVALID_ARGUMENT);
    check_endpoint_count!(endpoint_count);
    check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    let copy: *mut rmw_qos_profile_t = alloc_array(&*allocator, endpoint_count);
    (*service_endpoint_info).qos_profiles = copy;
    check_null_msg!(copy, c"failed to allocate memory for qos_profiles", RMW_RET_BAD_ALLOC);
    core::ptr::copy_nonoverlapping(qos_profiles, copy, endpoint_count);
    RMW_RET_OK
}

macro_rules! info_array_functions {
    ($array:ident: $array_ty:ty, $info_ty:ty, $info_fini:ident;
     $check_zero:ident, $init:ident, $fini:ident; $null:literal, $not_zero:literal) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $check_zero($array: *mut $array_ty) -> rmw_ret_t {
            check_null_msg!($array, $null, RMW_RET_INVALID_ARGUMENT);
            if (*$array).size != 0 || !(*$array).info_array.is_null() {
                set_error!($not_zero);
                return RMW_RET_ERROR;
            }
            RMW_RET_OK
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $init(
            $array: *mut $array_ty,
            size: usize,
            allocator: *mut rcutils_allocator_t,
        ) -> rmw_ret_t {
            check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
            check_null_msg!($array, $null, RMW_RET_INVALID_ARGUMENT);
            let info_array: *mut $info_ty = alloc_array(&*allocator, size);
            (*$array).info_array = info_array;
            check_null_msg!(
                info_array,
                c"failed to allocate memory for info_array",
                RMW_RET_BAD_ALLOC
            );
            for i in 0..size {
                info_array.add(i).write(<$info_ty>::ZERO);
            }
            (*$array).size = size;
            RMW_RET_OK
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $fini(
            $array: *mut $array_ty,
            allocator: *mut rcutils_allocator_t,
        ) -> rmw_ret_t {
            check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
            check_null_msg!($array, $null, RMW_RET_INVALID_ARGUMENT);
            for i in 0..(*$array).size {
                let ret = $info_fini((*$array).info_array.add(i), allocator);
                if ret != RMW_RET_OK {
                    return ret;
                }
            }
            (*allocator).free((*$array).info_array.cast());
            (*$array).info_array = null_mut();
            (*$array).size = 0;
            RMW_RET_OK
        }
    };
}

info_array_functions! {
    topic_endpoint_info_array: rmw_topic_endpoint_info_array_t, rmw_topic_endpoint_info_t,
    rmw_topic_endpoint_info_fini;
    rmw_topic_endpoint_info_array_check_zero, rmw_topic_endpoint_info_array_init_with_size,
    rmw_topic_endpoint_info_array_fini;
    c"topic_endpoint_info_array is null", c"topic_endpoint_info_array is not zeroed"
}

info_array_functions! {
    service_endpoint_info_array: rmw_service_endpoint_info_array_t, rmw_service_endpoint_info_t,
    rmw_service_endpoint_info_fini;
    rmw_service_endpoint_info_array_check_zero, rmw_service_endpoint_info_array_init_with_size,
    rmw_service_endpoint_info_array_fini;
    c"service_endpoint_info_array is null", c"service_endpoint_info_array is not zeroed"
}

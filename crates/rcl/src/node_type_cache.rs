//! `rcl/node_type_cache.h`
//!
//! ノードが使っている型の一覧。型ごとに登録回数を数え、0になったら型記述を捨てる。
//! 同じノードに複数のスレッドから端点を作ったり消したりできるよう、表の操作はロックで守る。端点の作成と
//! 破棄のときしか通らないので、ロックはノードごとに分けない。
use core::ffi::{c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr::null;

use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_arg, check_null_msg, set_error, set_error_fmt};

use crate::util::lock_type_cache;

hidden!(rcl_node_type_cache_init, rcl_node_type_cache_fini);

/// 表の値。
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    registrations: usize,
    type_info: rcl_type_info_t,
}

unsafe extern "C-unwind" fn hash_of(key: *const c_void) -> usize {
    let hash: *const rosidl_type_hash_t = key.cast();
    // `value` は1バイト目から始まるので、usize としては整列していない。
    (&raw const (*hash).value).cast::<usize>().read_unaligned()
}

unsafe extern "C-unwind" fn compare(left: *const c_void, right: *const c_void) -> c_int {
    libc::memcmp(left, right, size_of::<rosidl_type_hash_t>())
}

macro_rules! check_node {
    ($node:ident) => {
        check_arg!($node, RCL_RET_INVALID_ARGUMENT);
        check_null_msg!((*$node).r#impl, c"node->impl argument is null", RCL_RET_NODE_INVALID);
    };
}

unsafe fn types(node: *const rcl_node_t) -> *mut rcutils_hash_map_t {
    &raw mut (*(*node).r#impl).registered_types_by_type_hash
}

unsafe fn get(
    node: *const rcl_node_t,
    type_hash: *const rosidl_type_hash_t,
) -> Result<Entry, rcutils_ret_t> {
    let mut entry = MaybeUninit::<Entry>::uninit();
    let ret = rcutils_hash_map_get(types(node), type_hash.cast(), entry.as_mut_ptr().cast());
    if ret == RCUTILS_RET_OK { Ok(entry.assume_init()) } else { Err(ret) }
}

unsafe fn destroy(type_info: rcl_type_info_t) {
    type_description_interfaces__msg__TypeDescription__destroy(type_info.type_description);
    type_description_interfaces__msg__TypeSource__Sequence__destroy(type_info.type_sources);
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_cache_init(node: *mut rcl_node_t) -> rcl_ret_t {
    check_node!(node);
    if !(*types(node)).r#impl.is_null() {
        return RCL_RET_OK;
    }
    let ret = rcutils_hash_map_init(
        types(node),
        2,
        size_of::<rosidl_type_hash_t>(),
        size_of::<Entry>(),
        Some(hash_of),
        Some(compare),
        &raw const (*(*(*node).context).r#impl).allocator,
    );
    if ret != RCUTILS_RET_OK {
        rcutils_reset_error();
        set_error!(c"Failed to initialize type cache hash map");
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_cache_fini(node: *mut rcl_node_t) -> rcl_ret_t {
    check_node!(node);
    let _guard = lock_type_cache();
    let mut key = MaybeUninit::<rosidl_type_hash_t>::uninit();
    let mut entry = MaybeUninit::<Entry>::uninit();
    loop {
        let ret = rcutils_hash_map_get_next_key_and_data(
            types(node),
            null(),
            key.as_mut_ptr().cast(),
            entry.as_mut_ptr().cast(),
        );
        if ret == RCUTILS_RET_NOT_INITIALIZED {
            return RCL_RET_NOT_INIT;
        }
        if ret != RCUTILS_RET_OK {
            break;
        }
        if rcutils_hash_map_unset(types(node), key.as_ptr().cast()) != RCUTILS_RET_OK {
            let reason = rcutils_get_error_string();
            set_error_fmt!(
                c"Failed to clear out type informations [%s] during shutdown; memory will be leaked.",
                reason.str.as_ptr(),
            );
            break;
        }
        destroy(entry.assume_init().type_info);
    }
    if rcutils_hash_map_fini(types(node)) == RCUTILS_RET_OK { RCL_RET_OK } else { RCL_RET_ERROR }
}

/// 返す型記述は表が持ち続ける。最後の登録が消えるまで有効。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_cache_get_type_info(
    node: *const rcl_node_t,
    type_hash: *const rosidl_type_hash_t,
    type_info: *mut rcl_type_info_t,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(type_hash, RCL_RET_INVALID_ARGUMENT);
    check_arg!(type_info, RCL_RET_INVALID_ARGUMENT);
    let _guard = lock_type_cache();
    match get(node, type_hash) {
        Ok(entry) => {
            *type_info = entry.type_info;
            RCL_RET_OK
        }
        Err(RCUTILS_RET_NOT_INITIALIZED) => RCL_RET_NOT_INIT,
        Err(_) => RCL_RET_ERROR,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_cache_register_type(
    node: *const rcl_node_t,
    type_hash: *const rosidl_type_hash_t,
    type_description: *const rosidl_runtime_c__type_description__TypeDescription,
    type_description_sources: *const rosidl_runtime_c__type_description__TypeSource__Sequence,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(type_hash, RCL_RET_INVALID_ARGUMENT);
    check_arg!(type_description, RCL_RET_INVALID_ARGUMENT);
    check_arg!(type_description_sources, RCL_RET_INVALID_ARGUMENT);

    let _guard = lock_type_cache();
    let entry = match get(node, type_hash) {
        Ok(entry) => Entry { registrations: entry.registrations + 1, ..entry },
        Err(RCUTILS_RET_NOT_FOUND) => {
            let description = rcl_convert_type_description_runtime_to_msg(type_description);
            if description.is_null() {
                return RCL_RET_ERROR;
            }
            let sources = rcl_convert_type_source_sequence_runtime_to_msg(type_description_sources);
            if sources.is_null() {
                type_description_interfaces__msg__TypeDescription__destroy(description);
                return RCL_RET_ERROR;
            }
            Entry {
                registrations: 1,
                type_info: rcl_type_info_t { type_description: description, type_sources: sources },
            }
        }
        Err(_) => return RCL_RET_ERROR,
    };
    let ret = rcutils_hash_map_set(types(node), type_hash.cast(), (&raw const entry).cast());
    if ret != RCUTILS_RET_OK {
        rcutils_reset_error();
        set_error!(c"Failed to update type info");
        // 登録済みだった型の記述は、表がまだ指している。
        if entry.registrations == 1 {
            destroy(entry.type_info);
        }
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_cache_unregister_type(
    node: *const rcl_node_t,
    type_hash: *const rosidl_type_hash_t,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(type_hash, RCL_RET_INVALID_ARGUMENT);
    let _guard = lock_type_cache();
    let Ok(mut entry) = get(node, type_hash) else {
        set_error!(c"Failed to unregister type, hash not present in map.");
        return RCL_RET_ERROR;
    };
    entry.registrations -= 1;
    if entry.registrations > 0 {
        let ret = rcutils_hash_map_set(types(node), type_hash.cast(), (&raw const entry).cast());
        if ret != RCUTILS_RET_OK {
            set_error!(c"Failed to update type info");
            return RCL_RET_ERROR;
        }
    } else {
        if rcutils_hash_map_unset(types(node), type_hash.cast()) != RCUTILS_RET_OK {
            set_error!(c"Failed to unregister type info");
            return RCL_RET_ERROR;
        }
        destroy(entry.type_info);
    }
    RCL_RET_OK
}

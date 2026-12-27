//! アクションのクライアントとサーバで共通の処理。
use core::ffi::{CStr, c_char};
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::set_error;

/// アクション名の解決の失敗を、初期化が返してよい値に直す。
pub fn resolve_failure(ret: rcl_ret_t) -> rcl_ret_t {
    match ret {
        RCL_RET_TOPIC_NAME_INVALID | RCL_RET_UNKNOWN_SUBSTITUTION => RCL_RET_ACTION_NAME_INVALID,
        RCL_RET_BAD_ALLOC => RCL_RET_BAD_ALLOC,
        _ => RCL_RET_ERROR,
    }
}

/// アクション名から端点の名前を作る関数（`rcl_action/names.h`）
pub type DeriveName =
    unsafe extern "C-unwind" fn(*const c_char, rcl_allocator_t, *mut *mut c_char) -> rcl_ret_t;

/// 端点の名前を作り、それを使って `create` で端点を作る。名前が作れなければ `failure` をエラー文にする。
pub unsafe fn create_endpoint(
    action_name: *const c_char,
    allocator: &rcl_allocator_t,
    derive_name: DeriveName,
    failure: &CStr,
    create: impl FnOnce(*const c_char) -> rcl_ret_t,
) -> rcl_ret_t {
    let mut name = null_mut();
    let ret = derive_name(action_name, *allocator, &mut name);
    if ret != RCL_RET_OK {
        rcutils_reset_error();
        set_error!(failure);
        return ret;
    }
    let ret = create(name);
    allocator.free(name.cast());
    match ret {
        RCL_RET_SERVICE_NAME_INVALID | RCL_RET_TOPIC_NAME_INVALID => RCL_RET_ACTION_NAME_INVALID,
        _ => ret,
    }
}

/// アクションの型をノードの型一覧に登録し、ハッシュを `registered` に入れる。
pub unsafe fn register_type(
    node: *const rcl_node_t,
    type_support: *const rosidl_action_type_support_t,
    registered: *mut rosidl_type_hash_t,
) -> rcl_ret_t {
    macro_rules! get {
        ($getter:ident) => {
            (*type_support).$getter.map_or(core::ptr::null(), |get| get(type_support))
        };
    }
    let hash = get!(get_type_hash_func);
    let ret = rcl_node_type_cache_register_type(
        node,
        hash,
        get!(get_type_description_func),
        get!(get_type_description_sources_func),
    );
    if ret != RCL_RET_OK {
        rcutils_reset_error();
        set_error!(c"Failed to register type for action");
        return ret;
    }
    *registered = *hash;
    RCL_RET_OK
}

/// 抜けるときに解放する、allocator で確保した配列。
pub struct Buffer<T> {
    pub pointer: *mut T,
    allocator: rcl_allocator_t,
}

impl<T> Buffer<T> {
    /// 確保に失敗したら `None`。`count` が0でも確保する。
    pub unsafe fn new(allocator: &rcl_allocator_t, count: usize) -> Option<Self> {
        let pointer: *mut T = allocator.alloc(size_of::<T>() * count).cast();
        (!pointer.is_null()).then_some(Self { pointer, allocator: *allocator })
    }
}

impl<T> Drop for Buffer<T> {
    fn drop(&mut self) {
        // SAFETY: `new` が同じ allocator で確保したもの。
        unsafe { self.allocator.free(self.pointer.cast()) }
    }
}

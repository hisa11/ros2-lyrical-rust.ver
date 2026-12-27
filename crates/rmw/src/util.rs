//! クレート内で共有する小物。
use core::ptr::null_mut;
use ros2_abi::rcutils::rcutils_allocator_t;

/// `allocator->allocate(sizeof(T) * count)`。積が桁あふれするときは確保失敗にする。
pub unsafe fn alloc_array<T>(allocator: &rcutils_allocator_t, count: usize) -> *mut T {
    match count.checked_mul(size_of::<T>()) {
        Some(size) => allocator.alloc(size).cast(),
        None => null_mut(),
    }
}

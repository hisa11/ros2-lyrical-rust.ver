//! `rmw/discovery_options.h`
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{can_return_with, check_allocator, check_arg, check_null_msg, set_error};

const PEER_LENGTH: usize = RMW_DISCOVERY_OPTIONS_STATIC_PEERS_MAX_LENGTH;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_discovery_options_init(
    discovery_options: *mut rmw_discovery_options_t,
    size: usize,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    can_return_with!(RMW_RET_BAD_ALLOC);
    check_arg!(discovery_options, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    if (*discovery_options).static_peers_count != 0 || !(*discovery_options).static_peers.is_null()
    {
        set_error!(c"discovery_options must be zero initialized");
        return RMW_RET_INVALID_ARGUMENT;
    }
    if (*discovery_options).automatic_discovery_range == RMW_AUTOMATIC_DISCOVERY_RANGE_NOT_SET {
        (*discovery_options).automatic_discovery_range = RMW_AUTOMATIC_DISCOVERY_RANGE_LOCALHOST;
    }
    if size == 0 {
        return RMW_RET_OK;
    }
    let allocator = *allocator;
    (*discovery_options).static_peers =
        allocator.zalloc(size, size_of::<rmw_peer_address_t>()).cast();
    check_null_msg!(
        (*discovery_options).static_peers,
        c"failed to allocate memory for static_peers",
        RMW_RET_BAD_ALLOC
    );
    (*discovery_options).static_peers_count = size;
    (*discovery_options).allocator = allocator;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_discovery_options_equal(
    left: *const rmw_discovery_options_t,
    right: *const rmw_discovery_options_t,
    result: *mut bool,
) -> rmw_ret_t {
    // upstreamと同じく、引数の誤りでもエラー文は設定しない。
    if left.is_null() || right.is_null() || result.is_null() {
        return RMW_RET_INVALID_ARGUMENT;
    }
    let count = (*left).static_peers_count;
    if (*left).automatic_discovery_range != (*right).automatic_discovery_range
        || count != (*right).static_peers_count
    {
        *result = false;
        return RMW_RET_OK;
    }
    if count == 0 {
        *result = true;
        return RMW_RET_OK;
    }
    let (left_peers, right_peers) = ((*left).static_peers, (*right).static_peers);
    if left_peers.is_null() || right_peers.is_null() {
        return RMW_RET_INVALID_ARGUMENT;
    }
    *result = (0..count).all(|i| {
        libc::strncmp(left_peers.add(i).cast(), right_peers.add(i).cast(), PEER_LENGTH) == 0
    });
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_discovery_options_copy(
    src: *const rmw_discovery_options_t,
    allocator: *mut rcutils_allocator_t,
    dst: *mut rmw_discovery_options_t,
) -> rmw_ret_t {
    check_arg!(src, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    check_arg!(dst, RMW_RET_INVALID_ARGUMENT);
    if core::ptr::eq(src, dst) {
        set_error!(c"src and dst must be different");
        return RMW_RET_INVALID_ARGUMENT;
    }
    let count = (*src).static_peers_count;
    let ret = rmw_discovery_options_init(dst, count, allocator);
    if ret != RMW_RET_OK {
        return ret;
    }
    (*dst).automatic_discovery_range = (*src).automatic_discovery_range;
    for i in 0..count {
        // 末尾の1バイトは init がゼロで確保しているので、必ずNUL終端になる。
        libc::strncpy(
            (*dst).static_peers.add(i).cast(),
            (*src).static_peers.add(i).cast(),
            PEER_LENGTH - 1,
        );
    }
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_discovery_options_fini(
    discovery_options: *mut rmw_discovery_options_t,
) -> rmw_ret_t {
    check_arg!(discovery_options, RMW_RET_INVALID_ARGUMENT);
    if (*discovery_options).static_peers_count > 0 {
        let allocator = (*discovery_options).allocator;
        check_allocator!(&allocator, RMW_RET_INVALID_ARGUMENT);
        allocator.free((*discovery_options).static_peers.cast());
    }
    *discovery_options = rmw_discovery_options_t::ZERO;
    RMW_RET_OK
}

//! `rcutils/types/hash_map.h`
//!
//! 1エントリを1回の確保（ヘッダ・キー・値）にまとめ、バケットは単方向リストにする。
//! 容量・成長の条件・反復順（バケット順、その中は挿入順）はupstreamと同じ。
use core::ffi::{c_char, c_int, c_void};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, log_named, set_error};

/// `malloc` と同じ境界。キーと値はどの型でも置けるようにこれに揃える。
const ALIGN: usize = 16;

#[repr(C, align(16))]
struct Node {
    hash: usize,
    next: *mut Node,
}

struct Impl {
    buckets: *mut *mut Node,
    capacity: usize,
    size: usize,
    key_size: usize,
    data_size: usize,
    /// ノード先頭から値までの距離。
    value_offset: usize,
    node_size: usize,
    hasher: unsafe extern "C-unwind" fn(*const c_void) -> usize,
    cmp: unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int,
    allocator: rcutils_allocator_t,
}

impl Impl {
    unsafe fn key(node: *mut Node) -> *mut c_void {
        node.add(1).cast()
    }

    unsafe fn value(&self, node: *mut Node) -> *mut c_void {
        node.byte_add(self.value_offset).cast()
    }

    unsafe fn bucket(&self, hash: usize) -> *mut *mut Node {
        // 容量は常に2の冪。
        self.buckets.add(hash & (self.capacity - 1))
    }

    /// 一致するノードを指すリンクを返す。無ければ末尾のリンク（nullを指す）を返す。
    unsafe fn find(&self, hash: usize, key: *const c_void) -> *mut *mut Node {
        let mut link = self.bucket(hash);
        while !(*link).is_null() {
            if (**link).hash == hash && (self.cmp)(Self::key(*link), key) == 0 {
                break;
            }
            link = &raw mut (**link).next;
        }
        link
    }

    unsafe fn lookup(&self, key: *const c_void) -> *mut Node {
        if self.size == 0 { null_mut() } else { *self.find((self.hasher)(key), key) }
    }

    unsafe fn allocate_buckets(allocator: &rcutils_allocator_t, capacity: usize) -> *mut *mut Node {
        let Some(bytes) = capacity.checked_mul(size_of::<*mut Node>()) else {
            return null_mut();
        };
        let buckets = allocator.alloc(bytes).cast::<*mut Node>();
        if !buckets.is_null() {
            core::slice::from_raw_parts_mut(buckets.cast::<core::mem::MaybeUninit<_>>(), capacity)
                .fill(core::mem::MaybeUninit::new(null_mut::<Node>()));
        }
        buckets
    }

    /// 負荷率3/4に達していたら容量を2倍にする。
    unsafe fn grow_if_needed(&mut self) -> rcutils_ret_t {
        if self.size < self.capacity * 3 / 4 {
            return RCUTILS_RET_OK;
        }
        let old = self.capacity;
        let buckets = Self::allocate_buckets(&self.allocator, old * 2);
        if buckets.is_null() {
            return RCUTILS_RET_BAD_ALLOC;
        }
        for i in 0..old {
            // 旧バケット i の中身は新しい i か i+old にしか行かないので、順序を保って振り分ける。
            let mut tails = [buckets.add(i), buckets.add(i + old)];
            let mut node = *self.buckets.add(i);
            while !node.is_null() {
                let next = (*node).next;
                let tail = &mut tails[usize::from((*node).hash & old != 0)];
                (*node).next = null_mut();
                **tail = node;
                *tail = &raw mut (*node).next;
                node = next;
            }
        }
        self.allocator.free(self.buckets.cast());
        self.buckets = buckets;
        self.capacity = old * 2;
        RCUTILS_RET_OK
    }

    unsafe fn copy_out(&self, node: *mut Node, key: *mut c_void, data: *mut c_void) {
        core::ptr::copy(Self::key(node).cast::<u8>(), key.cast(), self.key_size);
        core::ptr::copy(self.value(node).cast::<u8>(), data.cast(), self.data_size);
    }
}

macro_rules! validated {
    ($hash_map:ident) => {{
        check_arg!($hash_map, RCUTILS_RET_INVALID_ARGUMENT);
        let this = (*$hash_map).r#impl.cast::<Impl>();
        if this.is_null() {
            set_error!(c"map is not initialized");
            return RCUTILS_RET_NOT_INITIALIZED;
        }
        this
    }};
}

/// djb2。Cの `char` は符号付きなので、0x80以上のバイトは負の値として足す。
#[inline]
pub fn djb2_step(hash: usize, byte: u8) -> usize {
    hash.wrapping_mul(33).wrapping_add(byte as i8 as usize)
}
pub const DJB2_INIT: usize = 5381;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_string_hash_func(key_str: *const c_void) -> usize {
    crate::util::bytes(*key_str.cast::<*const c_char>())
        .iter()
        .fold(DJB2_INIT, |hash, &byte| djb2_step(hash, byte))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_string_cmp_func(
    val1: *const c_void,
    val2: *const c_void,
) -> c_int {
    libc::strcmp(*val1.cast::<*const c_char>(), *val2.cast::<*const c_char>())
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_hash_map() -> rcutils_hash_map_t {
    rcutils_hash_map_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_init(
    hash_map: *mut rcutils_hash_map_t,
    initial_capacity: usize,
    key_size: usize,
    data_size: usize,
    key_hashing_func: rcutils_hash_map_key_hasher_t,
    key_cmp_func: rcutils_hash_map_key_cmp_t,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(hash_map, RCUTILS_RET_INVALID_ARGUMENT);
    let Some(hasher) = key_hashing_func else {
        set_error!(c"key_hashing_func argument is null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    };
    let Some(cmp) = key_cmp_func else {
        set_error!(c"key_cmp_func argument is null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    };
    check_allocator!(allocator, RCUTILS_RET_INVALID_ARGUMENT);
    if initial_capacity < 1 {
        set_error!(c"initial_capacity cannot be less than 1");
        return RCUTILS_RET_INVALID_ARGUMENT;
    } else if key_size < 1 {
        set_error!(c"key_size cannot be less than 1");
        return RCUTILS_RET_INVALID_ARGUMENT;
    } else if data_size < 1 {
        set_error!(c"data_size cannot be less than 1");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let allocator = *allocator;
    let this = allocator.alloc(size_of::<Impl>()).cast::<Impl>();
    if this.is_null() {
        set_error!(c"failed to allocate memory for hash map impl");
        return RCUTILS_RET_BAD_ALLOC;
    }
    let value_offset = key_size
        .checked_next_multiple_of(ALIGN)
        .and_then(|padded| padded.checked_add(size_of::<Node>()));
    let node_size = value_offset.and_then(|offset| offset.checked_add(data_size));
    let capacity = initial_capacity.checked_next_power_of_two();
    let buckets = match (capacity, node_size) {
        (Some(capacity), Some(_)) => Impl::allocate_buckets(&allocator, capacity),
        _ => null_mut(),
    };
    if buckets.is_null() {
        allocator.free(this.cast());
        set_error!(c"failed to allocate memory for map data");
        return RCUTILS_RET_BAD_ALLOC;
    }
    this.write(Impl {
        buckets,
        capacity: capacity.unwrap_or_default(),
        size: 0,
        key_size,
        data_size,
        value_offset: value_offset.unwrap_or_default(),
        node_size: node_size.unwrap_or_default(),
        hasher,
        cmp,
        allocator,
    });
    (*hash_map).r#impl = this.cast();
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_fini(
    hash_map: *mut rcutils_hash_map_t,
) -> rcutils_ret_t {
    let this = &mut *validated!(hash_map);
    let allocator = this.allocator;
    for i in 0..this.capacity {
        let mut node = *this.buckets.add(i);
        while !node.is_null() {
            let next = (*node).next;
            allocator.free(node.cast());
            node = next;
        }
    }
    allocator.free(this.buckets.cast());
    allocator.free((*hash_map).r#impl);
    (*hash_map).r#impl = null_mut();
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_get_capacity(
    hash_map: *const rcutils_hash_map_t,
    capacity: *mut usize,
) -> rcutils_ret_t {
    let this = &*validated!(hash_map);
    check_arg!(capacity, RCUTILS_RET_INVALID_ARGUMENT);
    *capacity = this.capacity;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_get_size(
    hash_map: *const rcutils_hash_map_t,
    size: *mut usize,
) -> rcutils_ret_t {
    let this = &*validated!(hash_map);
    check_arg!(size, RCUTILS_RET_INVALID_ARGUMENT);
    *size = this.size;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_set(
    hash_map: *mut rcutils_hash_map_t,
    key: *const c_void,
    value: *const c_void,
) -> rcutils_ret_t {
    let this = &mut *validated!(hash_map);
    check_arg!(key, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(value, RCUTILS_RET_INVALID_ARGUMENT);
    let hash = (this.hasher)(key);
    let link = this.find(hash, key);
    let mut node = *link;
    if node.is_null() {
        check_allocator!(&this.allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);
        node = this.allocator.alloc(this.node_size).cast();
        if node.is_null() {
            return RCUTILS_RET_BAD_ALLOC;
        }
        node.write(Node { hash, next: null_mut() });
        core::ptr::copy_nonoverlapping(key.cast::<u8>(), Impl::key(node).cast(), this.key_size);
        *link = node;
        this.size += 1;
    }
    core::ptr::copy(value.cast::<u8>(), this.value(node).cast(), this.data_size);

    let ret = this.grow_if_needed();
    if ret != RCUTILS_RET_OK {
        // 成長できなくても性能が落ちるだけで動き続けられる。
        log_named!(
            rcutils_hash_map_set,
            RCUTILS_LOG_SEVERITY_ERROR,
            core::ptr::null(),
            c"Failed to grow hash_map. Reason: %d",
            ret
        );
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_unset(
    hash_map: *mut rcutils_hash_map_t,
    key: *const c_void,
) -> rcutils_ret_t {
    let this = &mut *validated!(hash_map);
    check_arg!(key, RCUTILS_RET_INVALID_ARGUMENT);
    if this.size == 0 {
        return RCUTILS_RET_OK;
    }
    let link = this.find((this.hasher)(key), key);
    let node = *link;
    if !node.is_null() {
        *link = (*node).next;
        this.size -= 1;
        this.allocator.free(node.cast());
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_key_exists(
    hash_map: *const rcutils_hash_map_t,
    key: *const c_void,
) -> bool {
    if hash_map.is_null() || (*hash_map).r#impl.is_null() || key.is_null() {
        return false;
    }
    !(*(*hash_map).r#impl.cast::<Impl>()).lookup(key).is_null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_get(
    hash_map: *const rcutils_hash_map_t,
    key: *const c_void,
    data: *mut c_void,
) -> rcutils_ret_t {
    let this = &*validated!(hash_map);
    check_arg!(key, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(data, RCUTILS_RET_INVALID_ARGUMENT);
    let node = this.lookup(key);
    if node.is_null() {
        return RCUTILS_RET_NOT_FOUND;
    }
    core::ptr::copy(this.value(node).cast::<u8>(), data.cast(), this.data_size);
    RCUTILS_RET_OK
}

/// `previous_key` の次のエントリを返す。nullなら先頭から。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_hash_map_get_next_key_and_data(
    hash_map: *const rcutils_hash_map_t,
    previous_key: *const c_void,
    key: *mut c_void,
    data: *mut c_void,
) -> rcutils_ret_t {
    let this = &*validated!(hash_map);
    check_arg!(key, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(data, RCUTILS_RET_INVALID_ARGUMENT);
    let mut first_bucket = 0;
    if !previous_key.is_null() {
        let previous = this.lookup(previous_key);
        if previous.is_null() {
            return RCUTILS_RET_NOT_FOUND;
        }
        if !(*previous).next.is_null() {
            this.copy_out((*previous).next, key, data);
            return RCUTILS_RET_OK;
        }
        first_bucket = ((*previous).hash & (this.capacity - 1)) + 1;
    }
    for i in first_bucket..this.capacity {
        let node = *this.buckets.add(i);
        if !node.is_null() {
            this.copy_out(node, key, data);
            return RCUTILS_RET_OK;
        }
    }
    RCUTILS_RET_HASH_MAP_NO_MORE_ENTRIES
}

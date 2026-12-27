//! `rcutils/types/string_map.h`
//!
//! 反復順は格納位置の順で、挿入は一番若い空きに入る（upstreamと同じ）。
use core::ffi::c_char;
use core::ptr::{null, null_mut};
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, set_error_fmt};

use crate::strings::rcutils_strdup;

/// `key` がnullの要素は空き。
#[derive(Clone, Copy)]
struct Pair {
    key: *mut c_char,
    value: *mut c_char,
    key_len: usize,
}
const EMPTY: Pair = Pair { key: null_mut(), value: null_mut(), key_len: 0 };

struct Impl {
    pairs: *mut Pair,
    capacity: usize,
    size: usize,
    allocator: rcutils_allocator_t,
}

impl Impl {
    unsafe fn pairs(&self) -> &[Pair] {
        if self.capacity == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(self.pairs, self.capacity)
        }
    }

    unsafe fn index_of(&self, key: *const c_char, len: usize) -> Option<usize> {
        self.pairs().iter().position(|pair| {
            pair.key_len == len
                && !pair.key.is_null()
                && libc::memcmp(pair.key.cast(), key.cast(), len) == 0
        })
    }

    unsafe fn remove(&mut self, index: usize) {
        let pair = self.pairs.add(index).replace(EMPTY);
        self.allocator.free(pair.key.cast());
        self.allocator.free(pair.value.cast());
        self.size -= 1;
    }
}

macro_rules! validated {
    ($string_map:ident) => {{
        check_arg!($string_map, RCUTILS_RET_INVALID_ARGUMENT);
        let this = (*$string_map).r#impl.cast::<Impl>();
        check_null_msg!(this, c"invalid string map", RCUTILS_RET_STRING_MAP_INVALID);
        this
    }};
}

unsafe fn borrow<'a>(string_map: *const rcutils_string_map_t) -> Option<&'a Impl> {
    if string_map.is_null() { None } else { (*string_map).r#impl.cast::<Impl>().as_ref() }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_string_map() -> rcutils_string_map_t {
    rcutils_string_map_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_init(
    string_map: *mut rcutils_string_map_t,
    initial_capacity: usize,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(string_map, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*string_map).r#impl.is_null() {
        set_error!(c"string_map already initialized");
        return RCUTILS_RET_STRING_MAP_ALREADY_INIT;
    }
    check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let this = allocator.alloc(size_of::<Impl>()).cast::<Impl>();
    if this.is_null() {
        set_error!(c"failed to allocate memory for string map impl struct");
        return RCUTILS_RET_BAD_ALLOC;
    }
    this.write(Impl { pairs: null_mut(), capacity: 0, size: 0, allocator });
    (*string_map).r#impl = this.cast();
    let ret = rcutils_string_map_reserve(string_map, initial_capacity);
    if ret != RCUTILS_RET_OK {
        allocator.free(this.cast());
        (*string_map).r#impl = null_mut();
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_fini(
    string_map: *mut rcutils_string_map_t,
) -> rcutils_ret_t {
    check_arg!(string_map, RCUTILS_RET_INVALID_ARGUMENT);
    if (*string_map).r#impl.is_null() {
        return RCUTILS_RET_OK;
    }
    let mut ret = rcutils_string_map_clear(string_map);
    if ret == RCUTILS_RET_OK {
        ret = rcutils_string_map_reserve(string_map, 0);
    }
    if ret != RCUTILS_RET_OK {
        return ret;
    }
    let allocator = (*(*string_map).r#impl.cast::<Impl>()).allocator;
    allocator.free((*string_map).r#impl);
    (*string_map).r#impl = null_mut();
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_get_capacity(
    string_map: *const rcutils_string_map_t,
    capacity: *mut usize,
) -> rcutils_ret_t {
    let this = &*validated!(string_map);
    check_arg!(capacity, RCUTILS_RET_INVALID_ARGUMENT);
    *capacity = this.capacity;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_get_size(
    string_map: *const rcutils_string_map_t,
    size: *mut usize,
) -> rcutils_ret_t {
    let this = &*validated!(string_map);
    check_arg!(size, RCUTILS_RET_INVALID_ARGUMENT);
    *size = this.size;
    RCUTILS_RET_OK
}

/// 容量を `capacity` にする。入っている要素数より小さくはしない。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_reserve(
    string_map: *mut rcutils_string_map_t,
    capacity: usize,
) -> rcutils_ret_t {
    let this = &mut *validated!(string_map);
    check_allocator!(&this.allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);
    let capacity = capacity.max(this.size);
    if capacity == this.capacity {
        return RCUTILS_RET_OK;
    }
    if capacity < this.capacity && this.size > 0 {
        // 途中に空きがあると、縮めたときに後ろの要素が切り落とされる。前に詰めてから縮める。
        let mut kept = 0;
        for i in 0..this.capacity {
            let pair = this.pairs.add(i).replace(EMPTY);
            if !pair.key.is_null() {
                *this.pairs.add(kept) = pair;
                kept += 1;
            }
        }
    }
    if capacity == 0 {
        this.allocator.free(this.pairs.cast());
        this.pairs = null_mut();
        this.capacity = 0;
        return RCUTILS_RET_OK;
    }
    let Some(bytes) = capacity.checked_mul(size_of::<Pair>()) else {
        set_error!(c"requested capacity for string_map too large");
        return RCUTILS_RET_BAD_ALLOC;
    };
    let pairs = this.allocator.realloc(this.pairs.cast(), bytes).cast::<Pair>();
    if pairs.is_null() {
        set_error!(c"failed to allocate memory for string_map key-value pairs");
        return RCUTILS_RET_BAD_ALLOC;
    }
    for i in this.capacity..capacity {
        pairs.add(i).write(EMPTY);
    }
    this.pairs = pairs;
    this.capacity = capacity;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_clear(
    string_map: *mut rcutils_string_map_t,
) -> rcutils_ret_t {
    let this = &mut *validated!(string_map);
    for i in 0..this.capacity {
        if !(*this.pairs.add(i)).key.is_null() {
            this.remove(i);
        }
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_set(
    string_map: *mut rcutils_string_map_t,
    key: *const c_char,
    value: *const c_char,
) -> rcutils_ret_t {
    let ret = rcutils_string_map_set_no_resize(string_map, key, value);
    if ret != RCUTILS_RET_NOT_ENOUGH_SPACE {
        return ret;
    }
    let capacity = (*(*string_map).r#impl.cast::<Impl>()).capacity;
    let ret = rcutils_string_map_reserve(string_map, capacity.saturating_mul(2).max(1));
    if ret != RCUTILS_RET_OK {
        return ret;
    }
    rcutils_string_map_set_no_resize(string_map, key, value)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_set_no_resize(
    string_map: *mut rcutils_string_map_t,
    key: *const c_char,
    value: *const c_char,
) -> rcutils_ret_t {
    let this = &mut *validated!(string_map);
    check_arg!(key, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(value, RCUTILS_RET_INVALID_ARGUMENT);
    let allocator = this.allocator;
    check_allocator!(&allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);

    let key_len = libc::strlen(key);
    let existing = this.index_of(key, key_len);
    let free_slot = || this.pairs().iter().position(|pair| pair.key.is_null());
    let Some(index) = existing.or_else(free_slot) else {
        return RCUTILS_RET_NOT_ENOUGH_SPACE;
    };
    let slot = this.pairs.add(index);
    let mut new_key = null_mut();
    if existing.is_none() {
        new_key = rcutils_strdup(key, allocator);
        if new_key.is_null() {
            set_error!(c"failed to allocate memory for key");
            return RCUTILS_RET_BAD_ALLOC;
        }
    }
    let new_value = rcutils_strdup(value, allocator);
    if new_value.is_null() {
        set_error!(c"failed to allocate memory for value");
        allocator.free(new_key.cast());
        return RCUTILS_RET_BAD_ALLOC;
    }
    if existing.is_some() {
        // `value` が古い値そのものを指していてもよいように、複製してから解放する。
        allocator.free((*slot).value.cast());
        (*slot).value = new_value;
    } else {
        *slot = Pair { key: new_key, value: new_value, key_len };
        this.size += 1;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_unset(
    string_map: *mut rcutils_string_map_t,
    key: *const c_char,
) -> rcutils_ret_t {
    let this = &mut *validated!(string_map);
    check_arg!(key, RCUTILS_RET_INVALID_ARGUMENT);
    match this.index_of(key, libc::strlen(key)) {
        Some(index) => {
            this.remove(index);
            RCUTILS_RET_OK
        }
        None => {
            set_error_fmt!(c"key '%s' not found", key);
            RCUTILS_RET_STRING_KEY_NOT_FOUND
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_key_exists(
    string_map: *const rcutils_string_map_t,
    key: *const c_char,
) -> bool {
    !key.is_null() && rcutils_string_map_key_existsn(string_map, key, libc::strlen(key))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_key_existsn(
    string_map: *const rcutils_string_map_t,
    key: *const c_char,
    key_length: usize,
) -> bool {
    match borrow(string_map) {
        Some(this) if !key.is_null() => {
            this.index_of(key, libc::strnlen(key, key_length)).is_some()
        }
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_get(
    string_map: *const rcutils_string_map_t,
    key: *const c_char,
) -> *const c_char {
    if key.is_null() {
        return null();
    }
    rcutils_string_map_getn(string_map, key, libc::strlen(key))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_getn(
    string_map: *const rcutils_string_map_t,
    key: *const c_char,
    key_length: usize,
) -> *const c_char {
    match borrow(string_map) {
        Some(this) if !key.is_null() => this
            .index_of(key, libc::strnlen(key, key_length))
            .map_or(null(), |index| this.pairs()[index].value),
        _ => null(),
    }
}

/// `key` は前回この関数が返したポインタそのもの（文字列の一致では探さない）。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_get_next_key(
    string_map: *const rcutils_string_map_t,
    key: *const c_char,
) -> *const c_char {
    let Some(this) = borrow(string_map) else {
        return null();
    };
    let mut rest = this.pairs();
    if !key.is_null() {
        let Some(at) = rest.iter().position(|pair| core::ptr::eq(pair.key, key)) else {
            return null();
        };
        rest = &rest[at + 1..];
    }
    rest.iter().find(|pair| !pair.key.is_null()).map_or(null(), |pair| pair.key)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_map_copy(
    src_string_map: *const rcutils_string_map_t,
    dst_string_map: *mut rcutils_string_map_t,
) -> rcutils_ret_t {
    check_arg!(src_string_map, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(dst_string_map, RCUTILS_RET_INVALID_ARGUMENT);
    let src = (*src_string_map).r#impl.cast::<Impl>();
    check_null_msg!(src, c"source string map is invalid", RCUTILS_RET_STRING_MAP_INVALID);
    check_null_msg!(
        (*dst_string_map).r#impl,
        c"destination string map is invalid",
        RCUTILS_RET_STRING_MAP_INVALID
    );
    // 自分自身へのコピーでも壊れないよう、毎回添字で読み直す。
    for i in 0..(*src).capacity {
        let pair = *(*src).pairs.add(i);
        if pair.key.is_null() {
            continue;
        }
        let ret = rcutils_string_map_set(dst_string_map, pair.key, pair.value);
        if ret != RCUTILS_RET_OK {
            return ret;
        }
    }
    RCUTILS_RET_OK
}

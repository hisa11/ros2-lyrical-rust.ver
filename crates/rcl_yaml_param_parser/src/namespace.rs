//! `impl/namespace.h`：解析中のノード名とパラメータ名の前置き
use core::ffi::{CStr, c_char, c_uint};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;

pub type namespace_type_t = c_uint;
pub const NS_TYPE_NODE: namespace_type_t = 1;
pub const NS_TYPE_PARAM: namespace_type_t = 2;

#[repr(C)]
pub struct namespace_tracker_t {
    pub node_ns: *mut c_char,
    pub num_node_ns: u32,
    pub parameter_ns: *mut c_char,
    pub num_parameter_ns: u32,
}

impl namespace_tracker_t {
    pub const ZERO: Self =
        Self { node_ns: null_mut(), num_node_ns: 0, parameter_ns: null_mut(), num_parameter_ns: 0 };

    fn select(&mut self, which: namespace_type_t) -> Option<(&mut *mut c_char, &mut u32, u8)> {
        match which {
            NS_TYPE_NODE => Some((&mut self.node_ns, &mut self.num_node_ns, b'/')),
            NS_TYPE_PARAM => Some((&mut self.parameter_ns, &mut self.num_parameter_ns, b'.')),
            _ => None,
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn add_name_to_ns(
    ns_tracker: *mut namespace_tracker_t,
    name: *const c_char,
    namespace_type: namespace_type_t,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    let Some((ns, count, separator)) = (*ns_tracker).select(namespace_type) else {
        return RCUTILS_RET_ERROR;
    };
    if name.is_null() || *name == 0 {
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let name_len = libc::strlen(name);
    if *count == 0 {
        let new = allocator.dup_bytes(name, name_len);
        if new.is_null() {
            return RCUTILS_RET_BAD_ALLOC;
        }
        *ns = new;
    } else {
        let mut len = libc::strlen(*ns);
        let needs_separator = len == 0 || *(*ns).add(len - 1) as u8 != separator;
        let new = allocator
            .realloc((*ns).cast(), len + usize::from(needs_separator) + name_len + 1)
            .cast::<c_char>();
        if new.is_null() {
            return RCUTILS_RET_BAD_ALLOC;
        }
        *ns = new;
        if needs_separator {
            *new.add(len) = separator as c_char;
            len += 1;
        }
        core::ptr::copy_nonoverlapping(name, new.add(len), name_len);
        *new.add(len + name_len) = 0;
    }
    *count += 1;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rem_name_from_ns(
    ns_tracker: *mut namespace_tracker_t,
    namespace_type: namespace_type_t,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    let Some((ns, count, separator)) = (*ns_tracker).select(namespace_type) else {
        return RCUTILS_RET_ERROR;
    };
    match *count {
        0 => return RCUTILS_RET_OK,
        1 => {
            allocator.free((*ns).cast());
            *ns = null_mut();
        }
        _ => {
            let bytes = CStr::from_ptr(*ns).to_bytes();
            if let Some(last) = bytes.iter().rposition(|&byte| byte == separator) {
                *(*ns).add(last) = 0;
            }
        }
    }
    *count -= 1;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn replace_ns(
    ns_tracker: *mut namespace_tracker_t,
    new_ns: *mut c_char,
    new_ns_count: u32,
    namespace_type: namespace_type_t,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    let Some((ns, count, _)) = (*ns_tracker).select(namespace_type) else {
        return RCUTILS_RET_ERROR;
    };
    // `new_ns` が今の値を指していてもよいように、複製してから解放する。
    let new = rcutils_strdup(new_ns, allocator);
    allocator.free((*ns).cast());
    *ns = new;
    if new.is_null() {
        *count = 0;
        return RCUTILS_RET_BAD_ALLOC;
    }
    *count = new_ns_count;
    RCUTILS_RET_OK
}

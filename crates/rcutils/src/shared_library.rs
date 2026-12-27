//! `rcutils/shared_library.h`
use core::ffi::{CStr, c_char, c_int, c_uint, c_void};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{
    can_return_with, check_allocator, check_arg, set_error, set_error_fmt, write_stderr_fmt,
};

use crate::strings::{rcutils_snprintf, rcutils_strdup};

// 読み込むライブラリの静的変数の初期化と後始末が、C++ の例外を投げうる。
unsafe extern "C-unwind" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

/// `struct link_map` の公開部分（`<link.h>`）。`l_name` だけを読む。
#[repr(C)]
struct LinkMap {
    l_addr: usize,
    l_name: *const c_char,
    l_ld: *const c_void,
    l_next: *const LinkMap,
    l_prev: *const LinkMap,
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_shared_library() -> rcutils_shared_library_t {
    rcutils_shared_library_t::ZERO
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_load_shared_library(
    lib: *mut rcutils_shared_library_t,
    library_path: *const c_char,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    can_return_with!(RCUTILS_RET_INVALID_ARGUMENT);
    can_return_with!(RCUTILS_RET_BAD_ALLOC);
    can_return_with!(RCUTILS_RET_ERROR);
    check_arg!(lib, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(library_path, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*lib).lib_pointer.is_null() {
        set_error!(c"lib argument is not zero-initialized");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    (*lib).allocator = allocator;

    // パスの解決は動的リンカに任せ、得られたハンドルから実際のパスを引く。
    let handle = dlopen(library_path, libc::RTLD_LAZY);
    if handle.is_null() {
        set_error_fmt!(c"dlopen error: %s", libc::dlerror());
        return RCUTILS_RET_ERROR;
    }
    let mut map: *const LinkMap = core::ptr::null();
    let ret = if libc::dlinfo(handle, libc::RTLD_DI_LINKMAP, (&raw mut map).cast()) != 0 {
        set_error_fmt!(c"dlinfo error: %s", libc::dlerror());
        RCUTILS_RET_ERROR
    } else {
        (*lib).library_path = rcutils_strdup((*map).l_name, allocator);
        if !(*lib).library_path.is_null() {
            (*lib).lib_pointer = handle;
            return RCUTILS_RET_OK;
        }
        set_error!(c"unable to allocate memory");
        RCUTILS_RET_BAD_ALLOC
    };
    if dlclose(handle) != 0 {
        write_stderr_fmt!(c"dlclose error: %s\n", libc::dlerror());
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_get_symbol(
    lib: *const rcutils_shared_library_t,
    symbol_name: *const c_char,
) -> *mut c_void {
    if lib.is_null() || (*lib).lib_pointer.is_null() || symbol_name.is_null() {
        set_error!(c"invalid inputs arguments");
        return null_mut();
    }
    let symbol = libc::dlsym((*lib).lib_pointer, symbol_name);
    let error = libc::dlerror();
    if !error.is_null() {
        set_error_fmt!(c"Error getting the symbol '%s'. Error '%s'", symbol_name, error);
        return null_mut();
    }
    if symbol.is_null() {
        set_error_fmt!(
            c"symbol '%s' does not exist in the library '%s'",
            symbol_name,
            (*lib).library_path
        );
    }
    symbol
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_has_symbol(
    lib: *const rcutils_shared_library_t,
    symbol_name: *const c_char,
) -> bool {
    if lib.is_null() || (*lib).lib_pointer.is_null() || symbol_name.is_null() {
        return false;
    }
    libc::dlerror();
    let symbol = libc::dlsym((*lib).lib_pointer, symbol_name);
    libc::dlerror().is_null() && !symbol.is_null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_unload_shared_library(
    lib: *mut rcutils_shared_library_t,
) -> rcutils_ret_t {
    check_arg!(lib, RCUTILS_RET_INVALID_ARGUMENT);
    if (*lib).lib_pointer.is_null() {
        set_error!(c"lib->lib_pointer argument is null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if (*lib).library_path.is_null() {
        set_error!(c"lib->library_path argument is null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let allocator = (*lib).allocator;
    check_allocator!(&allocator, RCUTILS_RET_INVALID_ARGUMENT);
    let mut ret = RCUTILS_RET_OK;
    if dlclose((*lib).lib_pointer) != 0 {
        set_error_fmt!(c"dlclose error: %s", libc::dlerror());
        ret = RCUTILS_RET_ERROR;
    }
    allocator.free((*lib).library_path.cast());
    *lib = rcutils_shared_library_t::ZERO;
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_get_platform_library_name(
    library_name: *const c_char,
    library_name_platform: *mut c_char,
    buffer_size: c_uint,
    debug: bool,
) -> rcutils_ret_t {
    check_arg!(library_name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(library_name_platform, RCUTILS_RET_INVALID_ARGUMENT);
    let format: &CStr = if debug { c"lib%sd.so" } else { c"lib%s.so" };
    let required = libc::strlen(library_name) + if debug { 8 } else { 7 };
    let written: c_int = if buffer_size as usize >= required {
        rcutils_snprintf(library_name_platform, required, format.as_ptr(), library_name)
    } else {
        0
    };
    if written <= 0 {
        set_error_fmt!(c"failed to format library name: '%s'\n", library_name);
        return RCUTILS_RET_ERROR;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_is_shared_library_loaded(
    lib: *mut rcutils_shared_library_t,
) -> bool {
    !lib.is_null() && !(*lib).lib_pointer.is_null()
}

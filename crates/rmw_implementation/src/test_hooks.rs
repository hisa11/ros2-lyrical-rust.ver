//! upstreamの `test_functions` が直接呼ぶC++の内部関数。
//!
//! 公式の `.so` でもテスト用のビルドでだけ公開されるので、配布版には入れない。
//! 引数と戻り値の渡し方は x86_64 の Itanium C++ ABI に合わせる。
use core::ffi::{CStr, c_char, c_void};
use core::ptr::null_mut;

use ros2_abi::rcutils::{rcutils_error_is_set, rcutils_shared_library_t};
use ros2_abi::set_error;

use crate::interface;
use crate::library::{load_library, lookup_symbol};

/// `std::shared_ptr`。管理ブロックがnullなら、デストラクタは何もしない。
#[repr(C)]
pub struct SharedPtr {
    pointer: *mut rcutils_shared_library_t,
    control_block: *mut c_void,
}

/// `std::shared_ptr<rcpputils::SharedLibrary> load_library()`
/// 自明でない型の戻り値は、呼び出し側が渡す領域に書く。
#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn _Z12load_libraryv(result: *mut SharedPtr) -> *mut SharedPtr {
    // テストの中だけなので、読み込んだものは解放しない。
    let pointer = match load_library() {
        Ok(library) => Box::into_raw(Box::new(library)),
        Err(_) => null_mut(),
    };
    result.write(SharedPtr { pointer, control_block: null_mut() });
    result
}

/// `void * lookup_symbol(std::shared_ptr<rcpputils::SharedLibrary>, const std::string &)`
/// `std::string` の先頭は、NUL終端した文字列へのポインタ。
#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn _Z13lookup_symbolSt10shared_ptrIN9rcpputils13SharedLibraryEERKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEE(
    library: *const SharedPtr,
    symbol_name: *const *const c_char,
) -> *mut c_void {
    let library = (*library).pointer;
    if library.is_null() {
        if !rcutils_error_is_set() {
            set_error!(c"no shared library to lookup");
        }
        return null_mut();
    }
    lookup_symbol(&*library, CStr::from_ptr(*symbol_name))
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn prefetch_symbols() {
    interface::prefetch_symbols();
}

/// `void unload_library()`
#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn _Z14unload_libraryv() {
    interface::unload_library();
}

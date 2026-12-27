//! `rcl/rmw_implementation_identifier_check.h`
use core::ffi::CStr;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{set_error, set_error_fmt};

use crate::util::OwnedString;

/// 環境変数の複製。無いか空なら中身は null。次の `getenv` で書き換わりうるので複製しておく。
///
/// `$name` は上流のマクロの展開結果に合わせ、引用符ごとエラー文に入れる。
macro_rules! read_variable {
    ($name:literal, $allocator:expr) => {{
        let mut value = core::ptr::null();
        let failure = rcutils_get_env(concat!($name, "\0").as_ptr().cast(), &mut value);
        if !failure.is_null() {
            set_error_fmt!(
                c"Error getting env var '\"%s\"': %s\n",
                concat!($name, "\0").as_ptr(),
                failure
            );
            return RCL_RET_ERROR;
        }
        let mut copy = OwnedString::empty($allocator);
        if !value.is_null() && *value != 0 {
            copy.value = rcutils_strdup(value, $allocator);
            if copy.value.is_null() {
                set_error!(c"allocation failed");
                return RCL_RET_BAD_ALLOC;
            }
        }
        copy
    }};
}

/// `RMW_IMPLEMENTATION` か `RCL_ASSERT_RMW_ID_MATCHES` があるとき、読み込まれたRMWと一致するか調べる。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_rmw_implementation_identifier_check() -> rcl_ret_t {
    let allocator = rcutils_get_default_allocator();
    let requested = read_variable!("RMW_IMPLEMENTATION", allocator);
    let asserted = read_variable!("RCL_ASSERT_RMW_ID_MATCHES", allocator);

    if let (Some(requested), Some(asserted)) = (requested.get(), asserted.get())
        && requested != asserted
    {
        set_error_fmt!(
            c"Values of RMW_IMPLEMENTATION ('%s') and RCL_ASSERT_RMW_ID_MATCHES ('%s') environment variables do not match, exiting with %d.",
            requested.as_ptr(),
            asserted.as_ptr(),
            RCL_RET_ERROR,
        );
        return RCL_RET_ERROR;
    }
    let Some(expected) = requested.get().or(asserted.get()) else {
        return RCL_RET_OK;
    };

    let actual = rmw_get_implementation_identifier();
    let error = rcutils_get_error_string();
    rcutils_reset_error();
    if actual.is_null() {
        set_error_fmt!(
            c"Error getting RMW implementation identifier / RMW implementation not installed (expected identifier of '%s'), with error message '%s', exiting with %d.",
            expected.as_ptr(),
            error.str.as_ptr(),
            RCL_RET_ERROR,
        );
        return RCL_RET_ERROR;
    }
    if CStr::from_ptr(actual) != expected {
        set_error_fmt!(
            c"Expected RMW implementation identifier of '%s' but instead found '%s', exiting with %d.",
            expected.as_ptr(),
            actual,
            RCL_RET_MISMATCHED_RMW_ID,
        );
        return RCL_RET_MISMATCHED_RMW_ID;
    }
    RCL_RET_OK
}

/// `librcl.so` が読み込まれた時点で調べ、違っていればプロセスを終える。
extern "C" fn check_on_load() {
    // SAFETY: 依存ライブラリの初期化は、動的リンカがこの関数より先に済ませている。
    unsafe {
        let ret = rcl_rmw_implementation_identifier_check();
        if ret != RCL_RET_OK {
            let message = rcutils_get_error_string();
            log!(initialize, RCUTILS_LOG_SEVERITY_ERROR, c"%s\n", message.str.as_ptr());
            libc::exit(ret);
        }
    }
}

#[used]
#[unsafe(link_section = ".init_array")]
static CHECK_ON_LOAD: extern "C" fn() = check_on_load;

//! `rcutils/env.h`
use core::ffi::{c_char, c_int};
use core::ptr::null;
use ros2_abi::{can_return_with, check_null_msg, set_error_fmt};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_set_env(
    env_name: *const c_char,
    env_value: *const c_char,
) -> bool {
    rcutils_set_env_overwrite(env_name, env_value, true)
}

/// `env_value` がnullなら変数を消す。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_set_env_overwrite(
    env_name: *const c_char,
    env_value: *const c_char,
    overwrite: bool,
) -> bool {
    can_return_with!(false);
    check_null_msg!(env_name, c"env_name is null", false);
    if !overwrite && !libc::getenv(env_name).is_null() {
        return true;
    }
    let failed = if env_value.is_null() {
        libc::unsetenv(env_name)
    } else {
        libc::setenv(env_name, env_value, c_int::from(overwrite))
    };
    if failed != 0 {
        set_error_fmt!(
            c"setting environment variable failed: %d",
            *libc::__errno_location()
        );
        return false;
    }
    true
}

/// 成功時はnull、失敗時はエラー文を返す。未設定の変数は空文字列になる。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_get_env(
    env_name: *const c_char,
    env_value: *mut *const c_char,
) -> *const c_char {
    can_return_with!(c"some string error".as_ptr());
    if env_name.is_null() {
        return c"argument env_name is null".as_ptr();
    }
    if env_value.is_null() {
        return c"argument env_value is null".as_ptr();
    }
    let value = libc::getenv(env_name);
    *env_value = if value.is_null() { c"".as_ptr() } else { value };
    null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_get_home_dir() -> *const c_char {
    let mut home = null();
    if rcutils_get_env(c"HOME".as_ptr(), &raw mut home).is_null() && *home != 0 {
        return home;
    }
    null()
}

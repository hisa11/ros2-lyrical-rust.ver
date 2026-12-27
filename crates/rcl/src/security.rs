//! セキュリティ設定を環境変数から読む（`rcl/security.h`）
use core::ffi::{CStr, c_char};
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, set_error_fmt};

use crate::util::yes_no;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_security_options_from_environment(
    name: *const c_char,
    allocator: *const rcl_allocator_t,
    security_options: *mut rmw_security_options_t,
) -> rcl_ret_t {
    let mut use_security = false;
    let ret = rcl_security_enabled(&raw mut use_security);
    if ret != RCL_RET_OK {
        return ret;
    }
    debug!(rcl_get_security_options_from_environment, c"Using security: %s", yes_no(use_security));
    if !use_security {
        (*security_options).enforce_security = RMW_SECURITY_ENFORCEMENT_PERMISSIVE;
        return RCL_RET_OK;
    }

    let ret = rcl_get_enforcement_policy(&raw mut (*security_options).enforce_security);
    if ret != RCL_RET_OK {
        return ret;
    }
    let secure_root = rcl_get_secure_root(name, allocator);
    if !secure_root.is_null() {
        log!(
            rcl_get_security_options_from_environment,
            RCUTILS_LOG_SEVERITY_INFO,
            c"Found security directory: %s",
            secure_root
        );
        (*security_options).security_root_path = secure_root;
    } else if (*security_options).enforce_security == RMW_SECURITY_ENFORCEMENT_ENFORCE {
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

/// 環境変数が `expected` と一致するか。取得に失敗したら `None`（エラーは設定済み）。
unsafe fn env_equals(name: &CStr, expected: &CStr) -> Option<bool> {
    let mut value = core::ptr::null();
    let error = rcutils_get_env(name.as_ptr(), &raw mut value);
    if !error.is_null() {
        // 上流はマクロの展開結果を文字列化しているので、引用符が二重に付く。
        set_error_fmt!(c"Error getting env var '\"%s\"': %s\n", name.as_ptr(), error);
        return None;
    }
    Some(CStr::from_ptr(value) == expected)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_security_enabled(use_security: *mut bool) -> rcl_ret_t {
    check_arg!(use_security, RCL_RET_INVALID_ARGUMENT);
    let Some(enabled) = env_equals(ROS_SECURITY_ENABLE_VAR_NAME, c"true") else {
        return RCL_RET_ERROR;
    };
    *use_security = enabled;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_enforcement_policy(
    policy: *mut rmw_security_enforcement_policy_t,
) -> rcl_ret_t {
    check_arg!(policy, RCL_RET_INVALID_ARGUMENT);
    let Some(enforce) = env_equals(ROS_SECURITY_STRATEGY_VAR_NAME, c"Enforce") else {
        return RCL_RET_ERROR;
    };
    *policy = if enforce {
        RMW_SECURITY_ENFORCEMENT_ENFORCE
    } else {
        RMW_SECURITY_ENFORCEMENT_PERMISSIVE
    };
    RCL_RET_OK
}

/// `<keystore>/enclaves/<name>`。名前の先頭の1文字（`/`）は落とす。
unsafe fn exact_match_lookup(
    name: *const c_char,
    keystore: *const c_char,
    allocator: &rcl_allocator_t,
) -> *mut c_char {
    let name = CStr::from_ptr(name).to_bytes_with_nul();
    // 空の名前だと、上流は終端の次から読む。ルートのエンクレーブを渡してしまわないよう、見つからない扱いにする。
    let [_, relative @ ..] = name else {
        return null_mut();
    };
    if relative.is_empty() {
        return null_mut();
    }
    let enclaves = rcutils_join_path(keystore, c"enclaves".as_ptr(), *allocator);
    if name == b"/\0" {
        return enclaves;
    }
    let relative = rcutils_to_native_path(relative.as_ptr().cast(), *allocator);
    let secure_root = rcutils_join_path(enclaves, relative, *allocator);
    allocator.free(relative.cast());
    allocator.free(enclaves.cast());
    secure_root
}

/// 環境変数の複製。未設定か空ならnull。
unsafe fn duplicate_env(name: &CStr, allocator: &rcl_allocator_t) -> Result<*mut c_char, ()> {
    let mut value = core::ptr::null();
    let mut error = rcutils_get_env(name.as_ptr(), &raw mut value);
    if error.is_null() {
        if *value == 0 {
            return Ok(null_mut());
        }
        let copy = rcutils_strdup(value, *allocator);
        if !copy.is_null() {
            return Ok(copy);
        }
        error = c"string duplication failed".as_ptr();
    }
    set_error_fmt!(c"failed to get %s: %s", name.as_ptr(), error);
    Err(())
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_secure_root(
    name: *const c_char,
    allocator: *const rcl_allocator_t,
) -> *mut c_char {
    check_arg!(name, null_mut());
    check_allocator!(allocator, c"allocator is invalid", null_mut());
    let allocator = *allocator;

    let Ok(keystore) = duplicate_env(ROS_SECURITY_KEYSTORE_VAR_NAME, &allocator) else {
        return null_mut();
    };
    if keystore.is_null() {
        return null_mut();
    }
    let Ok(enclave_override) = duplicate_env(ROS_SECURITY_ENCLAVE_OVERRIDE, &allocator) else {
        allocator.free(keystore.cast());
        return null_mut();
    };

    let enclave = if enclave_override.is_null() { name } else { enclave_override };
    let mut secure_root = exact_match_lookup(enclave, keystore, &allocator);
    if secure_root.is_null() {
        set_error_fmt!(
            c"SECURITY ERROR: unable to find a folder matching the name '%s' in '%s'. ",
            name,
            keystore
        );
    } else if !rcutils_is_directory(secure_root) {
        set_error_fmt!(c"SECURITY ERROR: directory '%s' does not exist.", secure_root);
        allocator.free(secure_root.cast());
        secure_root = null_mut();
    }
    allocator.free(enclave_override.cast());
    allocator.free(keystore.cast());
    secure_root
}

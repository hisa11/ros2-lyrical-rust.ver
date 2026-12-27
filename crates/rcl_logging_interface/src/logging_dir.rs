use core::ffi::{CStr, c_char};
use core::ptr::null;
use ros2_abi::interfaces::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_null_msg, set_error};

/// 失敗したときのエラー文。
type Failure = &'static CStr;

/// ログの置き場所。`ROS_LOG_DIR`、`ROS_HOME/log`、`~/.ros/log` の順に、空でない最初のものを使う。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_get_logging_directory(
    allocator: rcutils_allocator_t,
    directory: *mut *mut c_char,
) -> rcl_logging_ret_t {
    check_null_msg!(
        directory,
        c"directory argument must not be null",
        RCL_LOGGING_RET_INVALID_ARGUMENT
    );
    check_allocator!(&allocator, RCL_LOGGING_RET_INVALID_ARGUMENT);
    if !(*directory).is_null() {
        set_error!(c"directory argument must point to null");
        return RCL_LOGGING_RET_INVALID_ARGUMENT;
    }
    match logging_directory(allocator) {
        Ok(path) => {
            *directory = path;
            RCL_LOGGING_RET_OK
        }
        Err(failure) => {
            set_error!(failure);
            RCL_LOGGING_RET_ERROR
        }
    }
}

unsafe fn logging_directory(allocator: rcutils_allocator_t) -> Result<*mut c_char, Failure> {
    let log_dir = env(c"ROS_LOG_DIR")?;
    let path = if *log_dir != 0 {
        created(rcutils_strdup(log_dir, allocator), c"rcutils_strdup failed")?
    } else {
        let ros_home = env(c"ROS_HOME")?;
        let home = if *ros_home != 0 {
            created(rcutils_strdup(ros_home, allocator), c"rcutils_strdup failed")?
        } else {
            let home = rcutils_join_path(c"~".as_ptr(), c".ros".as_ptr(), allocator);
            created(home, c"rcutils_join_path failed")?
        };
        let path = rcutils_join_path(home, c"log".as_ptr(), allocator);
        allocator.free(home.cast());
        created(path, c"rcutils_join_path failed")?
    };

    let expanded = rcutils_expand_user(path, allocator);
    allocator.free(path.cast());
    let expanded = created(expanded, c"rcutils_expand_user failed")?;

    let native = rcutils_to_native_path(expanded, allocator);
    allocator.free(expanded.cast());
    created(native, c"rcutils_to_native_path failed")
}

/// 設定されていない変数は空文字列になる。
unsafe fn env(name: &CStr) -> Result<*const c_char, Failure> {
    let mut value = null();
    if rcutils_get_env(name.as_ptr(), &mut value).is_null() {
        Ok(value)
    } else {
        Err(c"rcutils_get_env failed")
    }
}

fn created(string: *mut c_char, failure: Failure) -> Result<*mut c_char, Failure> {
    if string.is_null() { Err(failure) } else { Ok(string) }
}

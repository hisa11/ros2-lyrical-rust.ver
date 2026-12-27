//! `rcutils/time.h`
use core::ffi::{CStr, c_char};
use ros2_abi::rcutils::*;
use ros2_abi::{check_arg, set_error, set_error_fmt};

use crate::util::{Digits, copy_truncated};

const NANOS_PER_SEC: u64 = 1_000_000_000;

unsafe fn now(
    clock: libc::clockid_t,
    now: *mut rcutils_time_point_value_t,
    failure: &CStr,
) -> rcutils_ret_t {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    if libc::clock_gettime(clock, &raw mut ts) < 0 {
        set_error_fmt!(failure, *libc::__errno_location());
        return RCUTILS_RET_ERROR;
    }
    if ts.tv_sec < 0 || (ts.tv_nsec < 0 && ts.tv_sec == 0) {
        set_error!(c"unexpected negative time");
        return RCUTILS_RET_ERROR;
    }
    *now = ts.tv_sec * NANOS_PER_SEC as i64 + ts.tv_nsec;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_system_time_now(
    now: *mut rcutils_time_point_value_t,
) -> rcutils_ret_t {
    check_arg!(now, RCUTILS_RET_INVALID_ARGUMENT);
    self::now(libc::CLOCK_REALTIME, now, c"Failed to get system time: %d")
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_steady_time_now(
    now: *mut rcutils_time_point_value_t,
) -> rcutils_ret_t {
    check_arg!(now, RCUTILS_RET_INVALID_ARGUMENT);
    self::now(libc::CLOCK_MONOTONIC, now, c"Failed to get steady time: %d")
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_raw_steady_time_now(
    now: *mut rcutils_time_point_value_t,
) -> rcutils_ret_t {
    check_arg!(now, RCUTILS_RET_INVALID_ARGUMENT);
    self::now(libc::CLOCK_MONOTONIC_RAW, now, c"Failed to get raw steady time: %d")
}

pub type TimeText = Digits<32>;

/// `"%.19" PRId64`
pub fn nanoseconds_text(time_point: i64) -> TimeText {
    let mut out = TimeText::new();
    if time_point < 0 {
        out.push(b'-');
    }
    out.push_u64(time_point.unsigned_abs(), 19);
    out
}

/// `"%s%.10" PRId64 ".%.9" PRId64`
pub fn seconds_text(time_point: i64) -> TimeText {
    let abs = time_point.unsigned_abs();
    let mut out = TimeText::new();
    if time_point < 0 {
        out.push(b'-');
    }
    out.push_u64(abs / NANOS_PER_SEC, 10);
    out.push(b'.');
    out.push_u64(abs % NANOS_PER_SEC, 9);
    out
}

/// `"%Y-%m-%d %H:%M:%S.mmm"`（ローカル時刻）。i64ナノ秒で表せる年は4桁に収まる。
pub fn date_text(time_point: i64) -> Option<TimeText> {
    let abs = time_point.unsigned_abs();
    let seconds = (abs / NANOS_PER_SEC) as libc::time_t;
    // SAFETY: `tm` は全ビット0が有効値で、localtime_r は渡した領域にだけ書く。
    let tm = unsafe {
        let mut tm: libc::tm = core::mem::zeroed();
        if libc::localtime_r(&raw const seconds, &raw mut tm).is_null() {
            return None;
        }
        tm
    };
    let mut out = TimeText::new();
    out.push_u64((tm.tm_year + 1900) as u64, 4);
    for (separator, value) in [
        (b'-', tm.tm_mon + 1),
        (b'-', tm.tm_mday),
        (b' ', tm.tm_hour),
        (b':', tm.tm_min),
        (b':', tm.tm_sec),
    ] {
        out.push(separator);
        out.push_u64(value as u64, 2);
    }
    out.push(b'.');
    out.push_u64(abs % NANOS_PER_SEC / 1_000_000, 3);
    Some(out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_time_point_value_as_nanoseconds_string(
    time_point: *const rcutils_time_point_value_t,
    str: *mut c_char,
    str_size: usize,
) -> rcutils_ret_t {
    check_arg!(time_point, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(str, RCUTILS_RET_INVALID_ARGUMENT);
    if str_size != 0 {
        copy_truncated(str, str_size, nanoseconds_text(*time_point).as_bytes());
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_time_point_value_as_date_string(
    time_point: *const rcutils_time_point_value_t,
    str: *mut c_char,
    str_size: usize,
) -> rcutils_ret_t {
    check_arg!(time_point, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(str, RCUTILS_RET_INVALID_ARGUMENT);
    if str_size == 0 {
        return RCUTILS_RET_OK;
    }
    let Some(text) = date_text(*time_point) else {
        set_error!(c"failed to get localtime");
        return RCUTILS_RET_ERROR;
    };
    if str_size < 32 {
        set_error!(c"failed to format time point into string as iso8601_date");
        return RCUTILS_RET_ERROR;
    }
    copy_truncated(str, str_size, text.as_bytes());
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_time_point_value_as_seconds_string(
    time_point: *const rcutils_time_point_value_t,
    str: *mut c_char,
    str_size: usize,
) -> rcutils_ret_t {
    check_arg!(time_point, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(str, RCUTILS_RET_INVALID_ARGUMENT);
    if str_size != 0 {
        copy_truncated(str, str_size, seconds_text(*time_point).as_bytes());
    }
    RCUTILS_RET_OK
}

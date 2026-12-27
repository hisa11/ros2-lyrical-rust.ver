//! `rmw/time.h`
use ros2_abi::rmw::*;

const NSEC_PER_SEC: u64 = 1_000_000_000;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_time_equal(left: rmw_time_t, right: rmw_time_t) -> bool {
    rmw_time_total_nsec(left) == rmw_time_total_nsec(right)
}

/// ナノ秒で表せない長さは `INT64_MAX` に丸める。
#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_time_total_nsec(time: rmw_time_t) -> rmw_duration_t {
    time.sec
        .checked_mul(NSEC_PER_SEC)
        .and_then(|nsec| nsec.checked_add(time.nsec))
        .and_then(|nsec| i64::try_from(nsec).ok())
        .unwrap_or(i64::MAX)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_time_from_nsec(nanoseconds: rmw_duration_t) -> rmw_time_t {
    match u64::try_from(nanoseconds) {
        Ok(nsec) => rmw_time_t { sec: nsec / NSEC_PER_SEC, nsec: nsec % NSEC_PER_SEC },
        Err(_) => RMW_DURATION_INFINITE,
    }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_time_normalize(time: rmw_time_t) -> rmw_time_t {
    rmw_time_from_nsec(rmw_time_total_nsec(time))
}

//! `rcl/time.h`
use core::ffi::c_void;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{can_return_with, check_allocator, check_arg, check_null_msg, set_error};

/// `RCL_ROS_TIME` の時計が `rcl_clock_t::data` に持つもの。
/// 時刻を書くスレッド（`/clock` の購読）と読むスレッドは別なので、どちらもアトミックにする。
struct RosClock {
    current_time: AtomicI64,
    active: AtomicBool,
}

unsafe extern "C-unwind" fn steady_now(
    _data: *mut c_void,
    now: *mut rcl_time_point_value_t,
) -> rcl_ret_t {
    rcutils_steady_time_now(now)
}

unsafe extern "C-unwind" fn system_now(
    _data: *mut c_void,
    now: *mut rcl_time_point_value_t,
) -> rcl_ret_t {
    rcutils_system_time_now(now)
}

unsafe extern "C-unwind" fn ros_now(
    data: *mut c_void,
    now: *mut rcl_time_point_value_t,
) -> rcl_ret_t {
    let storage = &*data.cast::<RosClock>();
    if !storage.active.load(Ordering::SeqCst) {
        return rcutils_system_time_now(now);
    }
    *now = storage.current_time.load(Ordering::SeqCst);
    RCL_RET_OK
}

fn blank_clock(allocator: rcl_allocator_t) -> rcl_clock_t {
    rcl_clock_t {
        r#type: RCL_CLOCK_UNINITIALIZED,
        jump_callbacks: null_mut(),
        num_jump_callbacks: 0,
        get_now: None,
        data: null_mut(),
        allocator,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_time_started(clock: *mut rcl_clock_t) -> bool {
    let mut now = 0;
    rcl_clock_get_now(clock, &mut now) == RCL_RET_OK && now > 0
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_valid(clock: *mut rcl_clock_t) -> bool {
    !clock.is_null() && (*clock).r#type != RCL_CLOCK_UNINITIALIZED && (*clock).get_now.is_some()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_init(
    clock_type: rcl_clock_type_t,
    clock: *mut rcl_clock_t,
    allocator: *mut rcl_allocator_t,
) -> rcl_ret_t {
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    match clock_type {
        RCL_CLOCK_UNINITIALIZED => {
            check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
            clock.write(blank_clock(*allocator));
            RCL_RET_OK
        }
        RCL_ROS_TIME => rcl_ros_clock_init(clock, allocator),
        RCL_SYSTEM_TIME => rcl_system_clock_init(clock, allocator),
        RCL_STEADY_TIME => rcl_steady_clock_init(clock, allocator),
        _ => RCL_RET_INVALID_ARGUMENT,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&(*clock).allocator, c"clock has invalid allocator", RCL_RET_ERROR);
    match (*clock).r#type {
        RCL_ROS_TIME => rcl_ros_clock_fini(clock),
        RCL_SYSTEM_TIME => rcl_system_clock_fini(clock),
        RCL_STEADY_TIME => rcl_steady_clock_fini(clock),
        _ => RCL_RET_INVALID_ARGUMENT,
    }
}

unsafe fn free_jump_callbacks(clock: *mut rcl_clock_t) {
    if (*clock).num_jump_callbacks > 0 {
        (*clock).num_jump_callbacks = 0;
        (*clock).allocator.free((*clock).jump_callbacks.cast());
        (*clock).jump_callbacks = null_mut();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_ros_clock_init(
    clock: *mut rcl_clock_t,
    allocator: *mut rcl_allocator_t,
) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    clock.write(blank_clock(*allocator));
    let storage: *mut RosClock = (*allocator).alloc(size_of::<RosClock>()).cast();
    check_null_msg!(storage, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    // 0 は「まだ設定されていない」を表す。
    storage.write(RosClock { current_time: AtomicI64::new(0), active: AtomicBool::new(false) });
    (*clock).data = storage.cast();
    (*clock).get_now = Some(ros_now);
    (*clock).r#type = RCL_ROS_TIME;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_ros_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    if (*clock).r#type != RCL_ROS_TIME {
        set_error!(c"clock not of type RCL_ROS_TIME");
        return RCL_RET_ERROR;
    }
    free_jump_callbacks(clock);
    (*clock).allocator.free((*clock).data);
    (*clock).data = null_mut();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_steady_clock_init(
    clock: *mut rcl_clock_t,
    allocator: *mut rcl_allocator_t,
) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    clock.write(rcl_clock_t {
        get_now: Some(steady_now),
        r#type: RCL_STEADY_TIME,
        ..blank_clock(*allocator)
    });
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_steady_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    if (*clock).r#type != RCL_STEADY_TIME {
        set_error!(c"clock not of type RCL_STEADY_TIME");
        return RCL_RET_ERROR;
    }
    free_jump_callbacks(clock);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_system_clock_init(
    clock: *mut rcl_clock_t,
    allocator: *mut rcl_allocator_t,
) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    clock.write(rcl_clock_t {
        get_now: Some(system_now),
        r#type: RCL_SYSTEM_TIME,
        ..blank_clock(*allocator)
    });
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_system_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    if (*clock).r#type != RCL_SYSTEM_TIME {
        set_error!(c"clock not of type RCL_SYSTEM_TIME");
        return RCL_RET_ERROR;
    }
    free_jump_callbacks(clock);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_difference_times(
    start: *const rcl_time_point_t,
    finish: *const rcl_time_point_t,
    delta: *mut rcl_duration_t,
) -> rcl_ret_t {
    check_arg!(start, RCL_RET_INVALID_ARGUMENT);
    check_arg!(finish, RCL_RET_INVALID_ARGUMENT);
    check_arg!(delta, RCL_RET_INVALID_ARGUMENT);
    if (*start).clock_type != (*finish).clock_type {
        set_error!(c"Cannot difference between time points with clocks types.");
        return RCL_RET_ERROR;
    }
    (*delta).nanoseconds = (*finish).nanoseconds.wrapping_sub((*start).nanoseconds);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_get_now(
    clock: *mut rcl_clock_t,
    time_point_value: *mut rcl_time_point_value_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ERROR);
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(time_point_value, RCL_RET_INVALID_ARGUMENT);
    match (*clock).get_now {
        Some(get_now) if (*clock).r#type != RCL_CLOCK_UNINITIALIZED => {
            get_now((*clock).data, time_point_value)
        }
        _ => {
            set_error!(c"Clock is not initialized or does not have get_now registered.");
            RCL_RET_ERROR
        }
    }
}

unsafe fn call_jump_callbacks(clock: *mut rcl_clock_t, jump: &rcl_time_jump_t, before_jump: bool) {
    let is_clock_change =
        matches!(jump.clock_change, RCL_ROS_TIME_ACTIVATED | RCL_ROS_TIME_DEACTIVATED);
    let delta = jump.delta.nanoseconds;
    // コールバックが登録・解除をしても配列の外を読まないように、毎回読み直す。
    let mut index = 0;
    while index < (*clock).num_jump_callbacks {
        let info = *(*clock).jump_callbacks.add(index);
        let backward = info.threshold.min_backward.nanoseconds;
        let forward = info.threshold.min_forward.nanoseconds;
        if (is_clock_change && info.threshold.on_clock_change)
            || (backward < 0 && delta <= backward)
            || (forward > 0 && delta >= forward)
        {
            if let Some(callback) = info.callback {
                callback(jump, before_jump, info.user_data);
            }
        }
        index += 1;
    }
}

/// `clock` が `RCL_ROS_TIME` であることを確かめ、内部の状態を取り出す。
macro_rules! ros_clock {
    ($clock:ident, $wrong_type:expr) => {{
        check_arg!($clock, RCL_RET_INVALID_ARGUMENT);
        if (*$clock).r#type != RCL_ROS_TIME {
            set_error!($wrong_type);
            return RCL_RET_ERROR;
        }
        let storage = (*$clock).data.cast::<RosClock>();
        check_null_msg!(
            storage,
            c"Clock storage is not initialized, cannot enable override.",
            RCL_RET_ERROR
        );
        &*storage
    }};
}

unsafe fn switch_override(clock: *mut rcl_clock_t, storage: &RosClock, active: bool) {
    if storage.active.load(Ordering::SeqCst) == active {
        return;
    }
    let jump = rcl_time_jump_t {
        clock_change: if active { RCL_ROS_TIME_ACTIVATED } else { RCL_ROS_TIME_DEACTIVATED },
        delta: rcl_duration_t { nanoseconds: 0 },
    };
    call_jump_callbacks(clock, &jump, true);
    storage.active.store(active, Ordering::SeqCst);
    call_jump_callbacks(clock, &jump, false);
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_enable_ros_time_override(clock: *mut rcl_clock_t) -> rcl_ret_t {
    let storage = ros_clock!(clock, c"Clock is not of type RCL_ROS_TIME, cannot enable override.");
    switch_override(clock, storage, true);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_disable_ros_time_override(
    clock: *mut rcl_clock_t,
) -> rcl_ret_t {
    let storage = ros_clock!(clock, c"Clock is not of type RCL_ROS_TIME, cannot disable override.");
    switch_override(clock, storage, false);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_is_enabled_ros_time_override(
    clock: *mut rcl_clock_t,
    is_enabled: *mut bool,
) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_enabled, RCL_RET_INVALID_ARGUMENT);
    let storage =
        ros_clock!(clock, c"Clock is not of type RCL_ROS_TIME, cannot query override state.");
    *is_enabled = storage.active.load(Ordering::SeqCst);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_set_ros_time_override(
    clock: *mut rcl_clock_t,
    time_value: rcl_time_point_value_t,
) -> rcl_ret_t {
    let storage =
        ros_clock!(clock, c"Clock is not of type RCL_ROS_TIME, cannot set time override.");
    if !storage.active.load(Ordering::SeqCst) {
        storage.current_time.store(time_value, Ordering::SeqCst);
        return RCL_RET_OK;
    }
    let current_time = storage.current_time.load(Ordering::SeqCst);
    let jump = rcl_time_jump_t {
        clock_change: RCL_ROS_TIME_NO_CHANGE,
        delta: rcl_duration_t { nanoseconds: time_value.wrapping_sub(current_time) },
    };
    call_jump_callbacks(clock, &jump, true);
    storage.current_time.store(time_value, Ordering::SeqCst);
    call_jump_callbacks(clock, &jump, false);
    RCL_RET_OK
}

unsafe fn find_jump_callback(
    clock: *const rcl_clock_t,
    callback: rcl_jump_callback_t,
    user_data: *mut c_void,
) -> Option<usize> {
    let address = |callback: rcl_jump_callback_t| callback.map_or(0, |f| f as usize);
    (0..(*clock).num_jump_callbacks).find(|&index| {
        let info = &*(*clock).jump_callbacks.add(index);
        address(info.callback) == address(callback) && info.user_data == user_data
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_add_jump_callback(
    clock: *mut rcl_clock_t,
    threshold: rcl_jump_threshold_t,
    callback: rcl_jump_callback_t,
    user_data: *mut c_void,
) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*clock).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if callback.is_none() {
        set_error!(c"callback argument is null");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if threshold.min_forward.nanoseconds < 0 {
        set_error!(c"forward jump threshold must be positive or zero");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if threshold.min_backward.nanoseconds > 0 {
        set_error!(c"backward jump threshold must be negative or zero");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if find_jump_callback(clock, callback, user_data).is_some() {
        set_error!(c"callback/user_data are already added to this clock");
        return RCL_RET_ERROR;
    }
    let count = (*clock).num_jump_callbacks;
    let bytes = size_of::<rcl_jump_callback_info_t>() * (count + 1);
    let callbacks: *mut rcl_jump_callback_info_t =
        allocator.realloc((*clock).jump_callbacks.cast(), bytes).cast();
    check_null_msg!(callbacks, c"Failed to realloc jump callbacks", RCL_RET_BAD_ALLOC);
    callbacks.add(count).write(rcl_jump_callback_info_t { callback, threshold, user_data });
    (*clock).jump_callbacks = callbacks;
    (*clock).num_jump_callbacks = count + 1;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_clock_remove_jump_callback(
    clock: *mut rcl_clock_t,
    callback: rcl_jump_callback_t,
    user_data: *mut c_void,
) -> rcl_ret_t {
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*clock).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if callback.is_none() {
        set_error!(c"callback argument is null");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let Some(index) = find_jump_callback(clock, callback, user_data) else {
        set_error!(c"jump callback was not found");
        return RCL_RET_ERROR;
    };
    let count = (*clock).num_jump_callbacks - 1;
    let callbacks = (*clock).jump_callbacks;
    core::ptr::copy(callbacks.add(index + 1), callbacks.add(index), count - index);
    (*clock).num_jump_callbacks = count;
    if count == 0 {
        allocator.free(callbacks.cast());
        (*clock).jump_callbacks = null_mut();
        return RCL_RET_OK;
    }
    let bytes = size_of::<rcl_jump_callback_info_t>() * count;
    let callbacks: *mut rcl_jump_callback_info_t =
        allocator.realloc(callbacks.cast(), bytes).cast();
    check_null_msg!(callbacks, c"Failed to shrink jump callbacks", RCL_RET_BAD_ALLOC);
    (*clock).jump_callbacks = callbacks;
    RCL_RET_OK
}

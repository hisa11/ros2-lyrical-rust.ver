//! `rcl/timer.h`
use core::ffi::c_void;
use core::mem::transmute;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::SeqCst};
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::{can_return_with, check_allocator, check_arg, check_null_msg, set_error};

use crate::util::expect_error_is_set;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_timer() -> rcl_timer_t {
    rcl_timer_t { r#impl: null_mut() }
}

fn callback_to_usize(callback: rcl_timer_callback_t) -> usize {
    callback.map_or(0, |callback| callback as usize)
}

/// # Safety
/// `address` は `callback_to_usize` が返した値であること。
unsafe fn callback_from_usize(address: usize) -> rcl_timer_callback_t {
    transmute::<usize, rcl_timer_callback_t>(address)
}

/// 今の時刻。失敗したらエラー文があることを確かめて、そのまま返す値を `Err` に入れる。
unsafe fn now(implementation: *const rcl_timer_impl_t) -> Result<i64, rcl_ret_t> {
    let mut now = 0;
    match rcl_clock_get_now((*implementation).clock, &mut now) {
        RCL_RET_OK => Ok(now),
        ret => {
            expect_error_is_set(ret);
            Err(ret)
        }
    }
}

unsafe fn notify_schedule_change(implementation: &rcl_timer_impl_t) {
    if let Some(callback) = implementation.on_schedule_change_callback {
        callback(implementation.on_schedule_change_user_data, 1);
    }
}

unsafe extern "C-unwind" fn time_jump(
    time_jump: *const rcl_time_jump_t,
    before_jump: bool,
    user_data: *mut c_void,
) {
    let timer = &*user_data.cast::<rcl_timer_impl_t>();
    let source_changes =
        matches!((*time_jump).clock_change, RCL_ROS_TIME_ACTIVATED | RCL_ROS_TIME_DEACTIVATED);
    if before_jump && !source_changes {
        return;
    }
    let mut now = 0;
    if rcl_clock_get_now(timer.clock, &mut now) != RCL_RET_OK {
        log!(
            _rcl_timer_time_jump,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to get current time in jump callback"
        );
        return;
    }
    if before_jump {
        // 時刻の出所が変わる。残り時間を覚えておき、新しい時刻でも残りの分だけ待たせる。
        // 時計が未設定（0）なら引き継ぐものが無い。
        if now != 0 {
            timer.time_credit.store(timer.next_call_time.load(SeqCst).wrapping_sub(now), SeqCst);
        }
        return;
    }
    let last_call_time = timer.last_call_time.load(SeqCst);
    let next_call_time = timer.next_call_time.load(SeqCst);
    let period = timer.period.load(SeqCst);
    if source_changes {
        if now == 0 {
            return;
        }
        let credit = timer.time_credit.swap(0, SeqCst);
        if credit != 0 {
            let start = now.wrapping_sub(credit);
            timer.next_call_time.store(start.saturating_add(period), SeqCst);
            timer.last_call_time.store(start, SeqCst);
            notify_schedule_change(timer);
        }
    } else if next_call_time <= now {
        // 前に飛んで、もう呼ぶ時刻になった。
        if rcl_trigger_guard_condition((&raw const timer.guard_condition).cast_mut()) != RCL_RET_OK
        {
            log!(
                _rcl_timer_time_jump,
                RCUTILS_LOG_SEVERITY_ERROR,
                c"Failed to get trigger guard condition in jump callback"
            );
        }
    } else if now < last_call_time {
        // 1周期より前に戻った。ここから1周期後に呼ぶ。
        timer.next_call_time.store(now.saturating_add(period), SeqCst);
        timer.last_call_time.store(now, SeqCst);
        notify_schedule_change(timer);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_init2(
    timer: *mut rcl_timer_t,
    clock: *mut rcl_clock_t,
    context: *mut rcl_context_t,
    period: i64,
    callback: rcl_timer_callback_t,
    allocator: rcl_allocator_t,
    autostart: bool,
) -> rcl_ret_t {
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT);
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    if period < 0 {
        set_error!(c"timer period must be non-negative");
        return RCL_RET_INVALID_ARGUMENT;
    }
    debug!(rcl_timer_init2, c"Initializing timer with period: %luns", period);
    if !(*timer).r#impl.is_null() {
        set_error!(c"timer already initialized, or memory was uninitialized");
        return RCL_RET_ALREADY_INIT;
    }
    let mut now = 0;
    let ret = rcl_clock_get_now(clock, &mut now);
    if ret != RCL_RET_OK {
        expect_error_is_set(ret);
        return ret;
    }
    let mut guard_condition = rcl_get_zero_initialized_guard_condition();
    let options = rcl_guard_condition_get_default_options();
    let ret = rcl_guard_condition_init(&mut guard_condition, context, options);
    if ret != RCL_RET_OK {
        return ret;
    }
    let implementation: *mut rcl_timer_impl_t =
        allocator.alloc(size_of::<rcl_timer_impl_t>()).cast();
    if implementation.is_null() {
        if rcl_guard_condition_fini(&mut guard_condition) != RCL_RET_OK {
            log!(
                rcl_timer_init2,
                RCUTILS_LOG_SEVERITY_ERROR,
                c"Failed to fini guard condition after bad alloc"
            );
        }
        set_error!(c"allocating memory failed");
        return RCL_RET_BAD_ALLOC;
    }
    implementation.write(rcl_timer_impl_t {
        clock,
        context,
        guard_condition,
        callback: AtomicUsize::new(callback_to_usize(callback)),
        callback_data: AtomicUsize::new(0),
        period: AtomicI64::new(period),
        last_call_time: AtomicI64::new(now),
        next_call_time: AtomicI64::new(now.saturating_add(period)),
        time_credit: AtomicI64::new(0),
        canceled: AtomicBool::new(!autostart),
        allocator,
        reset_callback_data: rcl_timer_on_reset_callback_data_t {
            on_reset_callback: None,
            user_data: null(),
            reset_counter: 0,
        },
        on_schedule_change_callback: None,
        on_schedule_change_user_data: null(),
        in_use_by_waitset: false,
        wait_mark: WaitMark::default(),
    });
    if (*clock).r#type == RCL_ROS_TIME {
        let threshold = rcl_jump_threshold_t {
            on_clock_change: true,
            min_forward: rcl_duration_t { nanoseconds: 1 },
            min_backward: rcl_duration_t { nanoseconds: -1 },
        };
        let ret =
            rcl_clock_add_jump_callback(clock, threshold, Some(time_jump), implementation.cast());
        if ret != RCL_RET_OK {
            if rcl_guard_condition_fini(&raw mut (*implementation).guard_condition) != RCL_RET_OK {
                log!(
                    rcl_timer_init2,
                    RCUTILS_LOG_SEVERITY_ERROR,
                    c"Failed to fini guard condition after failing to add jump callback"
                );
            }
            allocator.free(implementation.cast());
            return ret;
        }
    }
    (*timer).r#impl = implementation;
    ros_trace_rcl_timer_init(timer.cast(), period);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_fini(timer: *mut rcl_timer_t) -> rcl_ret_t {
    if timer.is_null() || (*timer).r#impl.is_null() {
        return RCL_RET_OK;
    }
    let result = rcl_timer_cancel(timer);
    let implementation = (*timer).r#impl;
    let allocator = (*implementation).allocator;
    let clock = (*implementation).clock;
    // 時刻が飛んだときのコールバックは guard condition を使うので、先に外す。
    if (*clock).r#type == RCL_ROS_TIME
        && rcl_clock_remove_jump_callback(clock, Some(time_jump), implementation.cast())
            != RCL_RET_OK
    {
        log!(rcl_timer_fini, RCUTILS_LOG_SEVERITY_ERROR, c"Failed to remove timer jump callback");
    }
    if rcl_guard_condition_fini(&raw mut (*implementation).guard_condition) != RCL_RET_OK {
        set_error!(c"Failure to fini guard condition");
    }
    allocator.free(implementation.cast());
    (*timer).r#impl = null_mut();
    result
}

/// `RCL_CHECK_ARGUMENT_FOR_NULL(timer, ...)` と `(timer->impl, RCL_RET_TIMER_INVALID)`
macro_rules! implementation {
    ($timer:ident) => {{
        check_arg!($timer, RCL_RET_INVALID_ARGUMENT);
        let implementation = (*$timer).r#impl;
        check_null_msg!(implementation, c"timer->impl argument is null", RCL_RET_TIMER_INVALID);
        implementation
    }};
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_clock(
    timer: *const rcl_timer_t,
    clock: *mut *mut rcl_clock_t,
) -> rcl_ret_t {
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT);
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    *clock = (*implementation!(timer)).clock;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_call(timer: *mut rcl_timer_t) -> rcl_ret_t {
    let mut info = rcl_timer_call_info_t { expected_call_time: 0, actual_call_time: 0 };
    rcl_timer_call_with_info(timer, &mut info)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_call_with_info(
    timer: *mut rcl_timer_t,
    call_info: *mut rcl_timer_call_info_t,
) -> rcl_ret_t {
    debug!(rcl_timer_call_with_info, c"Calling timer");
    let implementation = implementation!(timer);
    check_arg!(call_info, RCL_RET_INVALID_ARGUMENT);
    if (*implementation).canceled.load(SeqCst) {
        set_error!(c"timer is canceled");
        return RCL_RET_TIMER_CANCELED;
    }
    let now = match now(implementation) {
        Ok(now) => now,
        Err(ret) => return ret,
    };
    if now < 0 {
        set_error!(c"clock now returned negative time point value");
        return RCL_RET_ERROR;
    }
    let previous = (*implementation).last_call_time.swap(now, SeqCst);
    let callback = callback_from_usize((*implementation).callback.load(SeqCst));
    let expected = (*implementation).next_call_time.load(SeqCst);
    *call_info = rcl_timer_call_info_t { expected_call_time: expected, actual_call_time: now };

    // 次の時刻は `now` ではなく予定時刻から数える。呼び出しの遅れが周期に積もらないようにするため。
    let period = (*implementation).period.load(SeqCst);
    let mut next = expected.saturating_add(period);
    if next <= now {
        next = if period == 0 {
            now
        } else {
            // 1周期以上遅れたので、`now` を過ぎるまで周期の整数倍だけ進める。
            let periods = 1 + now.wrapping_sub(next).checked_div(period).unwrap_or(0);
            next.saturating_add(periods.saturating_mul(period))
        };
    }
    (*implementation).next_call_time.store(next, SeqCst);

    if let Some(callback) = callback {
        let callback_data = (*implementation).callback_data.load(SeqCst);
        callback(timer, now.wrapping_sub(previous), callback_data);
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_is_ready(
    timer: *const rcl_timer_t,
    is_ready: *mut bool,
) -> rcl_ret_t {
    implementation!(timer);
    check_arg!(is_ready, RCL_RET_INVALID_ARGUMENT);
    let mut remaining = 0;
    match rcl_timer_get_time_until_next_call(timer, &mut remaining) {
        RCL_RET_OK => *is_ready = remaining <= 0,
        RCL_RET_TIMER_CANCELED => *is_ready = false,
        ret => {
            expect_error_is_set(ret);
            return ret;
        }
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_next_call_time(
    timer: *const rcl_timer_t,
    next_call_time: *mut i64,
) -> rcl_ret_t {
    let implementation = implementation!(timer);
    check_arg!(next_call_time, RCL_RET_INVALID_ARGUMENT);
    if (*implementation).canceled.load(SeqCst) {
        return RCL_RET_TIMER_CANCELED;
    }
    *next_call_time = (*implementation).next_call_time.load(SeqCst);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_time_until_next_call(
    timer: *const rcl_timer_t,
    time_until_next_call: *mut i64,
) -> rcl_ret_t {
    let implementation = implementation!(timer);
    check_arg!(time_until_next_call, RCL_RET_INVALID_ARGUMENT);
    if (*implementation).canceled.load(SeqCst) {
        return RCL_RET_TIMER_CANCELED;
    }
    match now(implementation) {
        Ok(now) => {
            let next = (*implementation).next_call_time.load(SeqCst);
            *time_until_next_call = next.saturating_sub(now);
            RCL_RET_OK
        }
        Err(ret) => ret,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_time_since_last_call(
    timer: *const rcl_timer_t,
    time_since_last_call: *mut rcl_time_point_value_t,
) -> rcl_ret_t {
    let implementation = implementation!(timer);
    check_arg!(time_since_last_call, RCL_RET_INVALID_ARGUMENT);
    match now(implementation) {
        Ok(now) => {
            let last = (*implementation).last_call_time.load(SeqCst);
            *time_since_last_call = now.wrapping_sub(last);
            RCL_RET_OK
        }
        Err(ret) => ret,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_period(
    timer: *const rcl_timer_t,
    period: *mut i64,
) -> rcl_ret_t {
    let implementation = implementation!(timer);
    check_arg!(period, RCL_RET_INVALID_ARGUMENT);
    *period = (*implementation).period.load(SeqCst);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_exchange_period(
    timer: *const rcl_timer_t,
    new_period: i64,
    old_period: *mut i64,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    let implementation = implementation!(timer);
    check_arg!(old_period, RCL_RET_INVALID_ARGUMENT);
    *old_period = (*implementation).period.swap(new_period, SeqCst);
    debug!(
        rcl_timer_exchange_period,
        c"Updated timer period from '%luns' to '%luns'", *old_period, new_period
    );
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_callback(
    timer: *const rcl_timer_t,
) -> rcl_timer_callback_t {
    check_arg!(timer, None);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", None);
    callback_from_usize((*implementation).callback.load(SeqCst))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_callback_data(timer: *const rcl_timer_t) -> usize {
    check_arg!(timer, 0);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", 0);
    (*implementation).callback_data.load(SeqCst)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_exchange_callback(
    timer: *mut rcl_timer_t,
    new_callback: rcl_timer_callback_t,
) -> rcl_timer_callback_t {
    debug!(rcl_timer_exchange_callback, c"Updating timer callback");
    check_arg!(timer, None);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", None);
    let new_callback = callback_to_usize(new_callback);
    callback_from_usize((*implementation).callback.swap(new_callback, SeqCst))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_exchange_callback_data(
    timer: *mut rcl_timer_t,
    data: usize,
) -> usize {
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT as usize);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", RCL_RET_TIMER_INVALID as usize);
    (*implementation).callback_data.swap(data, SeqCst)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_cancel(timer: *mut rcl_timer_t) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_TIMER_INVALID);
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", RCL_RET_TIMER_INVALID);
    (*implementation).canceled.store(true, SeqCst);
    debug!(rcl_timer_cancel, c"Timer canceled");
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_is_canceled(
    timer: *const rcl_timer_t,
    is_canceled: *mut bool,
) -> rcl_ret_t {
    let implementation = implementation!(timer);
    check_arg!(is_canceled, RCL_RET_INVALID_ARGUMENT);
    *is_canceled = (*implementation).canceled.load(SeqCst);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_reset(timer: *mut rcl_timer_t) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", RCL_RET_TIMER_INVALID);
    let now = match now(implementation) {
        Ok(now) => now,
        Err(ret) => return ret,
    };
    let period = (*implementation).period.load(SeqCst);
    (*implementation).next_call_time.store(now.saturating_add(period), SeqCst);
    (*implementation).canceled.store(false, SeqCst);
    let ret = rcl_trigger_guard_condition(&raw mut (*implementation).guard_condition);

    let reset = &raw mut (*implementation).reset_callback_data;
    match (*reset).on_reset_callback {
        Some(callback) => callback((*reset).user_data, 1),
        None => (*reset).reset_counter += 1,
    }
    if ret != RCL_RET_OK {
        log!(
            rcl_timer_reset,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to trigger timer guard condition"
        );
    }
    debug!(rcl_timer_reset, c"Timer successfully reset");
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_allocator(
    timer: *const rcl_timer_t,
) -> *const rcl_allocator_t {
    check_arg!(timer, null());
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", null());
    &raw const (*implementation).allocator
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_get_guard_condition(
    timer: *const rcl_timer_t,
) -> *mut rcl_guard_condition_t {
    if timer.is_null() || (*timer).r#impl.is_null() {
        return null_mut();
    }
    let guard_condition = &raw mut (*(*timer).r#impl).guard_condition;
    if (*guard_condition).r#impl.is_null() { null_mut() } else { guard_condition }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_set_on_reset_callback(
    timer: *const rcl_timer_t,
    on_reset_callback: rcl_event_callback_t,
    user_data: *const c_void,
) -> rcl_ret_t {
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", RCL_RET_TIMER_INVALID);
    let reset = &raw mut (*implementation).reset_callback_data;
    (*reset).on_reset_callback = on_reset_callback;
    match on_reset_callback {
        Some(callback) => {
            (*reset).user_data = user_data;
            if (*reset).reset_counter != 0 {
                callback(user_data, (*reset).reset_counter);
                (*reset).reset_counter = 0;
            }
        }
        None => (*reset).user_data = null(),
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_timer_set_on_schedule_change_callback(
    timer: *const rcl_timer_t,
    on_schedule_change_callback: rcl_event_callback_t,
    user_data: *const c_void,
) -> rcl_ret_t {
    check_arg!(timer, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*timer).r#impl;
    check_null_msg!(implementation, c"timer is invalid", RCL_RET_TIMER_INVALID);
    // 時計が別のスレッドで飛ぶと呼ばれうる。呼べる間は、対になる `user_data` が入っている順に書く。
    if on_schedule_change_callback.is_some() {
        (*implementation).on_schedule_change_user_data = user_data;
        (*implementation).on_schedule_change_callback = on_schedule_change_callback;
    } else {
        (*implementation).on_schedule_change_callback = None;
        (*implementation).on_schedule_change_user_data = null();
    }
    RCL_RET_OK
}

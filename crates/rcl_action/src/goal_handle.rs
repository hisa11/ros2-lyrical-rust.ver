//! `rcl_action/goal_handle.h`
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcl_action::*;
use ros2_abi::{
    can_return_with, check_allocator, check_arg, check_null_msg, set_error, set_error_fmt,
};

use crate::types::{Description, goal_event_descriptions, goal_state_descriptions};

hidden!(rcl_action_goal_handle_set_goal_terminal_timestamp);

/// `rcl_action_goal_handle_impl_t` の中身。上流でも `goal_handle.c` の外からは見えない。
struct Goal {
    info: rcl_action_goal_info_t,
    state: rcl_action_goal_state_t,
    /// 終わるまでは `INVAILD_GOAL_TERMINAL_TIMESTAMP`
    terminal_timestamp: rcl_time_point_value_t,
    allocator: rcl_allocator_t,
}

unsafe fn goal(goal_handle: *const rcl_action_goal_handle_t) -> *mut Goal {
    (*goal_handle).r#impl.cast()
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_goal_handle() -> rcl_action_goal_handle_t {
    rcl_action_goal_handle_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_init(
    goal_handle: *mut rcl_action_goal_handle_t,
    goal_info: *const rcl_action_goal_info_t,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ALREADY_INIT);
    can_return_with!(RCL_RET_BAD_ALLOC);
    check_arg!(goal_handle, RCL_RET_INVALID_ARGUMENT);
    check_arg!(goal_info, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if !(*goal_handle).r#impl.is_null() {
        set_error!(c"goal_handle already initialized, or memory was unintialized");
        return RCL_RET_ALREADY_INIT;
    }
    let goal: *mut Goal = allocator.alloc(size_of::<Goal>()).cast();
    if goal.is_null() {
        set_error!(c"goal_handle memory allocation failed");
        return RCL_RET_BAD_ALLOC;
    }
    goal.write(Goal {
        info: *goal_info,
        state: GOAL_STATE_ACCEPTED,
        terminal_timestamp: INVAILD_GOAL_TERMINAL_TIMESTAMP,
        allocator,
    });
    (*goal_handle).r#impl = goal.cast();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_fini(
    goal_handle: *mut rcl_action_goal_handle_t,
) -> rcl_ret_t {
    check_arg!(goal_handle, RCL_RET_ACTION_GOAL_HANDLE_INVALID);
    let goal = goal(goal_handle);
    if !goal.is_null() {
        let allocator = (*goal).allocator;
        allocator.free(goal.cast());
        // 上流は残すので、2回呼ぶと二重解放になる。
        (*goal_handle).r#impl = null_mut();
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_update_goal_state(
    goal_handle: *mut rcl_action_goal_handle_t,
    goal_event: rcl_action_goal_event_t,
) -> rcl_ret_t {
    if !rcl_action_goal_handle_is_valid(goal_handle) {
        return RCL_RET_ACTION_GOAL_HANDLE_INVALID;
    }
    let state = &raw mut (*goal(goal_handle)).state;
    let new_state = rcl_action_transition_goal_state(*state, goal_event);
    if new_state == GOAL_STATE_UNKNOWN {
        let describe = |names: &[Description], at: usize| {
            names.get(at).map_or(c"UNKNOWN".as_ptr(), Description::as_ptr)
        };
        set_error_fmt!(
            c"goal_handle attempted invalid transition from state %s with event %s",
            describe(&goal_state_descriptions, *state as usize),
            describe(&goal_event_descriptions, goal_event as usize),
        );
        return RCL_RET_ACTION_GOAL_EVENT_INVALID;
    }
    *state = new_state;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_get_info(
    goal_handle: *const rcl_action_goal_handle_t,
    goal_info: *mut rcl_action_goal_info_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_ACTION_GOAL_HANDLE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_action_goal_handle_is_valid(goal_handle) {
        return RCL_RET_ACTION_GOAL_HANDLE_INVALID;
    }
    check_arg!(goal_info, RCL_RET_INVALID_ARGUMENT);
    *goal_info = (*goal(goal_handle)).info;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_get_status(
    goal_handle: *const rcl_action_goal_handle_t,
    status: *mut rcl_action_goal_state_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_ACTION_GOAL_HANDLE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_action_goal_handle_is_valid(goal_handle) {
        return RCL_RET_ACTION_GOAL_HANDLE_INVALID;
    }
    check_arg!(status, RCL_RET_INVALID_ARGUMENT);
    *status = (*goal(goal_handle)).state;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_is_active(
    goal_handle: *const rcl_action_goal_handle_t,
) -> bool {
    rcl_action_goal_handle_is_valid(goal_handle)
        && matches!(
            (*goal(goal_handle)).state,
            GOAL_STATE_ACCEPTED | GOAL_STATE_EXECUTING | GOAL_STATE_CANCELING
        )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_is_cancelable(
    goal_handle: *const rcl_action_goal_handle_t,
) -> bool {
    accepts(goal_handle, GOAL_EVENT_CANCEL_GOAL)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_is_abortable(
    goal_handle: *const rcl_action_goal_handle_t,
) -> bool {
    accepts(goal_handle, GOAL_EVENT_ABORT)
}

unsafe fn accepts(
    goal_handle: *const rcl_action_goal_handle_t,
    event: rcl_action_goal_event_t,
) -> bool {
    rcl_action_goal_handle_is_valid(goal_handle)
        && rcl_action_transition_goal_state((*goal(goal_handle)).state, event) != GOAL_STATE_UNKNOWN
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_is_valid(
    goal_handle: *const rcl_action_goal_handle_t,
) -> bool {
    check_null_msg!(goal_handle, c"goal handle pointer is invalid", false);
    check_null_msg!((*goal_handle).r#impl, c"goal handle implementation is invalid", false);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_get_goal_terminal_timestamp(
    goal_handle: *const rcl_action_goal_handle_t,
    timestamp: *mut rcl_time_point_value_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_ACTION_GOAL_HANDLE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_action_goal_handle_is_valid(goal_handle) {
        return RCL_RET_ACTION_GOAL_HANDLE_INVALID;
    }
    check_arg!(timestamp, RCL_RET_INVALID_ARGUMENT);
    let terminal_timestamp = (*goal(goal_handle)).terminal_timestamp;
    if terminal_timestamp == INVAILD_GOAL_TERMINAL_TIMESTAMP {
        return RCL_RET_ACTION_NOT_TERMINATED_YET;
    }
    *timestamp = terminal_timestamp;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_handle_set_goal_terminal_timestamp(
    goal_handle: *const rcl_action_goal_handle_t,
    timestamp: rcl_time_point_value_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_ACTION_GOAL_HANDLE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_action_goal_handle_is_valid(goal_handle) {
        return RCL_RET_ACTION_GOAL_HANDLE_INVALID;
    }
    if timestamp <= INVAILD_GOAL_TERMINAL_TIMESTAMP {
        set_error!(c"Timestamp argument is invaild !");
        return RCL_RET_INVALID_ARGUMENT;
    }
    (*goal(goal_handle)).terminal_timestamp = timestamp;
    RCL_RET_OK
}

//! `rcl_action/types.h`
use core::ffi::{CStr, c_char};
use ros2_abi::rcl::*;
use ros2_abi::rcl_action::*;
use ros2_abi::rosidl::*;
use ros2_abi::{can_return_with, check_allocator, check_arg, set_error};

hidden!(goal_state_descriptions, goal_event_descriptions);

#[repr(transparent)]
pub struct Description(*const c_char);
// SAFETY: 書き換えられない文字列リテラルしか指さない。
unsafe impl Sync for Description {}

impl Description {
    pub fn as_ptr(&self) -> *const c_char {
        self.0
    }
}

const fn descriptions<const N: usize>(names: [&'static CStr; N]) -> [Description; N] {
    let mut table = [const { Description(c"".as_ptr()) }; N];
    let mut index = 0;
    while index < N {
        table[index] = Description(names[index].as_ptr());
        index += 1;
    }
    table
}

#[unsafe(no_mangle)]
pub static goal_state_descriptions: [Description; GOAL_STATE_NUM_STATES] = descriptions([
    c"UNKNOWN",
    c"ACCEPTED",
    c"EXECUTING",
    c"CANCELING",
    c"SUCCEEDED",
    c"CANCELED",
    c"ABORTED",
]);
#[unsafe(no_mangle)]
pub static goal_event_descriptions: [Description; GOAL_EVENT_NUM_EVENTS as usize + 1] =
    descriptions([c"EXECUTE", c"CANCEL_GOAL", c"SUCCEED", c"ABORT", c"CANCELED", c"NUM_EVENTS"]);

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_goal_info() -> rcl_action_goal_info_t {
    rcl_action_goal_info_t::ZERO
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_goal_status_array()
-> rcl_action_goal_status_array_t {
    rcl_action_goal_status_array_t {
        msg: action_msgs__msg__GoalStatusArray { status_list: rosidl_message_sequence::EMPTY },
        allocator: rcl_allocator_t::ZERO,
    }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_cancel_request()
-> rcl_action_cancel_request_t {
    rcl_action_cancel_request_t { goal_info: rcl_action_goal_info_t::ZERO }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_cancel_response()
-> rcl_action_cancel_response_t {
    rcl_action_cancel_response_t {
        msg: action_msgs__srv__CancelGoal_Response {
            return_code: 0,
            goals_canceling: rosidl_message_sequence::EMPTY,
        },
        allocator: rcl_allocator_t::ZERO,
    }
}

/// `list` に0で埋めた `size` 個の領域を付ける。
///
/// 上流に合わせて `capacity` は変えない。
unsafe fn allocate<T>(
    list: *mut rosidl_message_sequence<T>,
    size: usize,
    allocator: &rcl_allocator_t,
) -> rcl_ret_t {
    (*list).data = allocator.zalloc(size, size_of::<T>()).cast();
    if (*list).data.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    (*list).size = size;
    RCL_RET_OK
}

unsafe fn release<T>(list: *mut rosidl_message_sequence<T>, allocator: &rcl_allocator_t) {
    if !(*list).data.is_null() {
        allocator.free((*list).data.cast());
        (*list).data = core::ptr::null_mut();
        (*list).size = 0;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_status_array_init(
    status_array: *mut rcl_action_goal_status_array_t,
    num_status: usize,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(status_array, RCL_RET_INVALID_ARGUMENT);
    if num_status == 0 {
        set_error!(c"num_status must be greater than zero");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let list = &raw mut (*status_array).msg.status_list;
    if (*list).size > 0 {
        set_error!(c"status_array already inititalized");
        return RCL_RET_ALREADY_INIT;
    }
    let ret = allocate(list, num_status, &allocator);
    if ret == RCL_RET_OK {
        (*status_array).allocator = allocator;
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_goal_status_array_fini(
    status_array: *mut rcl_action_goal_status_array_t,
) -> rcl_ret_t {
    check_arg!(status_array, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*status_array).allocator;
    release(&raw mut (*status_array).msg.status_list, &allocator);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_cancel_response_init(
    cancel_response: *mut rcl_action_cancel_response_t,
    num_goals_canceling: usize,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ALREADY_INIT);
    can_return_with!(RCL_RET_BAD_ALLOC);
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(cancel_response, RCL_RET_INVALID_ARGUMENT);
    if num_goals_canceling == 0 {
        set_error!(c"num_goals_canceling must be greater than zero");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let message = &raw mut (*cancel_response).msg;
    if (*message).return_code != 0 || (*message).goals_canceling.size > 0 {
        set_error!(c"cancel_response already inititalized");
        return RCL_RET_ALREADY_INIT;
    }
    let ret = allocate(&raw mut (*message).goals_canceling, num_goals_canceling, &allocator);
    if ret == RCL_RET_OK {
        (*cancel_response).allocator = allocator;
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_cancel_response_fini(
    cancel_response: *mut rcl_action_cancel_response_t,
) -> rcl_ret_t {
    check_arg!(cancel_response, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*cancel_response).allocator;
    release(&raw mut (*cancel_response).msg.goals_canceling, &allocator);
    RCL_RET_OK
}

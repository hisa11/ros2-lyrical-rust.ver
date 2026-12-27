//! `rcl_lifecycle/rcl_lifecycle.h`
use core::ffi::{c_char, c_int, c_uint};
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_lifecycle::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{
    can_return_with, check_allocator, check_null_msg, set_error, set_error_fmt, write_stderr,
};

use crate::com_interface::*;
use crate::default_state_machine::rcl_lifecycle_init_default_state_machine;
use crate::transition_map::{
    rcl_lifecycle_get_zero_initialized_transition_map, rcl_lifecycle_transition_map_fini,
    rcl_lifecycle_transition_map_is_initialized,
};

/// 今のエラー文を `$fmt` の `%s` に入れて、エラーを設定し直す。
macro_rules! wrap_error {
    ($fmt:expr) => {{
        let cause = rcutils_get_error_string();
        rcutils_reset_error();
        set_error_fmt!($fmt, cause.str.as_ptr());
    }};
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_lifecycle_get_zero_initialized_state() -> rcl_lifecycle_state_t {
    rcl_lifecycle_state_t {
        label: null(),
        id: 0,
        valid_transitions: null_mut(),
        valid_transition_size: 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_state_init(
    state: *mut rcl_lifecycle_state_t,
    id: u8,
    label: *const c_char,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    check_allocator!(
        allocator,
        c"can't initialize state, no allocator given\n",
        RCL_RET_INVALID_ARGUMENT
    );
    check_null_msg!(state, c"state pointer is null\n", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(label, c"State label is null\n", RCL_RET_INVALID_ARGUMENT);
    (*state).id = id;
    (*state).label = rcutils_strndup(label, libc::strlen(label), *allocator);
    check_null_msg!(
        (*state).label,
        c"failed to duplicate label for rcl_lifecycle_state_t\n",
        RCL_RET_ERROR
    );
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_state_fini(
    state: *mut rcl_lifecycle_state_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_allocator!(
        allocator,
        c"can't free state, no allocator given\n",
        RCL_RET_INVALID_ARGUMENT
    );
    if !state.is_null() && !(*state).label.is_null() {
        (*allocator).free((*state).label.cast_mut().cast());
        (*state).label = null();
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_lifecycle_get_zero_initialized_transition()
-> rcl_lifecycle_transition_t {
    rcl_lifecycle_transition_t { label: null(), id: 0, start: null_mut(), goal: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_transition_init(
    transition: *mut rcl_lifecycle_transition_t,
    id: c_uint,
    label: *const c_char,
    start: *mut rcl_lifecycle_state_t,
    goal: *mut rcl_lifecycle_state_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    check_allocator!(
        allocator,
        c"can't initialize transition, no allocator given\n",
        RCL_RET_INVALID_ARGUMENT
    );
    check_null_msg!(transition, c"transition pointer is null\n", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(label, c"label pointer is null\n", RCL_RET_INVALID_ARGUMENT);
    (*transition).start = start;
    (*transition).goal = goal;
    (*transition).id = id;
    (*transition).label = rcutils_strndup(label, libc::strlen(label), *allocator);
    check_null_msg!(
        (*transition).label,
        c"failed to duplicate label for rcl_lifecycle_transition_t\n",
        RCL_RET_ERROR
    );
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_transition_fini(
    transition: *mut rcl_lifecycle_transition_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    check_allocator!(
        allocator,
        c"can't finalize transition, no allocator given\n",
        RCL_RET_INVALID_ARGUMENT
    );
    if transition.is_null() {
        return RCL_RET_OK;
    }
    let start = (*transition).start;
    // 自分自身へ戻る遷移では同じ状態を指す。解放は1回だけにする。
    let goal = if (*transition).goal == start { null_mut() } else { (*transition).goal };
    let mut result = RCL_RET_OK;
    for state in [start, goal] {
        if rcl_lifecycle_state_fini(state, allocator) != RCL_RET_OK {
            result = RCL_RET_ERROR;
        }
        (*allocator).free(state.cast());
    }
    (*transition).start = null_mut();
    (*transition).goal = null_mut();
    (*allocator).free((*transition).label.cast_mut().cast());
    (*transition).label = null();
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_get_default_state_machine_options()
-> rcl_lifecycle_state_machine_options_t {
    rcl_lifecycle_state_machine_options_t {
        initialize_default_states: true,
        enable_com_interface: true,
        allocator: rcutils_get_default_allocator(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_get_zero_initialized_state_machine()
-> rcl_lifecycle_state_machine_t {
    rcl_lifecycle_state_machine_t {
        current_state: null(),
        transition_map: rcl_lifecycle_get_zero_initialized_transition_map(),
        com_interface: rcl_lifecycle_get_zero_initialized_com_interface(),
        options: rcl_lifecycle_get_default_state_machine_options(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_state_machine_init(
    state_machine: *mut rcl_lifecycle_state_machine_t,
    node_handle: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    ts_pub_notify: *const rosidl_message_type_support_t,
    ts_srv_change_state: *const rosidl_service_type_support_t,
    ts_srv_get_state: *const rosidl_service_type_support_t,
    ts_srv_get_available_states: *const rosidl_service_type_support_t,
    ts_srv_get_available_transitions: *const rosidl_service_type_support_t,
    ts_srv_get_transition_graph: *const rosidl_service_type_support_t,
    state_machine_options: *const rcl_lifecycle_state_machine_options_t,
) -> rcl_ret_t {
    check_null_msg!(state_machine, c"State machine is null\n", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(node_handle, c"Node handle is null\n", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(clock, c"Clock is null\n", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(
        state_machine_options,
        c"State machine options are null\n",
        RCL_RET_INVALID_ARGUMENT
    );
    check_allocator!(
        &raw const (*state_machine_options).allocator,
        c"can't initialize state machine, no allocator given\n",
        RCL_RET_INVALID_ARGUMENT
    );
    (*state_machine).options = *state_machine_options;

    let com_interface = &raw mut (*state_machine).com_interface;
    let ret = if (*state_machine).options.enable_com_interface {
        rcl_lifecycle_com_interface_init(
            com_interface,
            node_handle,
            clock,
            ts_pub_notify,
            ts_srv_change_state,
            ts_srv_get_state,
            ts_srv_get_available_states,
            ts_srv_get_available_transitions,
            ts_srv_get_transition_graph,
        )
    } else {
        // サービスは出さないが、遷移の通知は出す。
        rcl_lifecycle_com_interface_publisher_init(com_interface, node_handle, clock, ts_pub_notify)
    };
    if ret != RCL_RET_OK {
        return RCL_RET_ERROR;
    }

    if (*state_machine).options.initialize_default_states {
        let allocator = &raw const (*state_machine).options.allocator;
        if rcl_lifecycle_init_default_state_machine(state_machine, allocator) != RCL_RET_OK {
            if rcl_lifecycle_state_machine_fini(state_machine, node_handle) != RCL_RET_OK {
                write_stderr!(
                    c"Freeing state machine failed while handling a previous error. Leaking memory!\n"
                );
            }
            return RCL_RET_ERROR;
        }
    }

    ros_trace_rcl_lifecycle_state_machine_init(node_handle.cast(), state_machine.cast());
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_state_machine_fini(
    state_machine: *mut rcl_lifecycle_state_machine_t,
    node_handle: *mut rcl_node_t,
) -> rcl_ret_t {
    check_null_msg!(state_machine, c"State machine is null\n", RCL_RET_INVALID_ARGUMENT);
    let mut result = RCL_RET_OK;
    let com_interface = &raw mut (*state_machine).com_interface;
    if rcl_lifecycle_com_interface_fini(com_interface, node_handle) != RCL_RET_OK {
        wrap_error!(c"could not free lifecycle com interface. Leaking memory!\n%s");
        result = RCL_RET_ERROR;
    }
    let allocator = &raw const (*state_machine).options.allocator;
    let map = &raw mut (*state_machine).transition_map;
    if rcl_lifecycle_transition_map_fini(map, allocator) == RCL_RET_OK {
        // 解放した表を指したまま残さない。
        (*state_machine).current_state = null();
    } else {
        wrap_error!(c"could not free lifecycle transition map. Leaking memory!\n%s");
        result = RCL_RET_ERROR;
    }
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_state_machine_is_initialized(
    state_machine: *const rcl_lifecycle_state_machine_t,
) -> rcl_ret_t {
    check_null_msg!(state_machine, c"State machine is null\n", RCL_RET_INVALID_ARGUMENT);
    if (*state_machine).options.enable_com_interface {
        check_null_msg!(
            (*state_machine).com_interface.srv_get_state.r#impl,
            c"get_state service is null\n",
            RCL_RET_INVALID_ARGUMENT
        );
        check_null_msg!(
            (*state_machine).com_interface.srv_change_state.r#impl,
            c"change_state service is null\n",
            RCL_RET_INVALID_ARGUMENT
        );
    }
    let map = &raw const (*state_machine).transition_map;
    if rcl_lifecycle_transition_map_is_initialized(map) != RCL_RET_OK {
        set_error!(c"transition map is null");
        return RCL_RET_INVALID_ARGUMENT;
    }
    RCL_RET_OK
}

/// `state` から出る遷移のうち、最初に `matches` を満たすもの。無ければ null。
unsafe fn find_transition(
    state: *const rcl_lifecycle_state_t,
    matches: impl Fn(*const rcl_lifecycle_transition_t) -> bool,
) -> *const rcl_lifecycle_transition_t {
    for i in 0..(*state).valid_transition_size as usize {
        let transition = (*state).valid_transitions.add(i);
        if matches(transition) {
            return transition;
        }
    }
    null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_get_transition_by_id(
    state: *const rcl_lifecycle_state_t,
    id: u8,
) -> *const rcl_lifecycle_transition_t {
    check_null_msg!(state, c"state pointer is null", null());
    let transition = find_transition(state, |transition| (*transition).id == c_uint::from(id));
    if transition.is_null() {
        log!(
            rcl_lifecycle_get_transition_by_id,
            RCUTILS_LOG_SEVERITY_WARN,
            c"No transition matching %d found for current state %s",
            c_int::from(id),
            (*state).label
        );
    }
    transition
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_get_transition_by_label(
    state: *const rcl_lifecycle_state_t,
    label: *const c_char,
) -> *const rcl_lifecycle_transition_t {
    check_null_msg!(state, c"state pointer is null", null());
    let transition = find_transition(state, |transition| {
        let candidate = (*transition).label;
        !candidate.is_null() && !label.is_null() && libc::strcmp(candidate, label) == 0
    });
    if transition.is_null() {
        log!(
            rcl_lifecycle_get_transition_by_label,
            RCUTILS_LOG_SEVERITY_WARN,
            c"No transition matching %s found for current state %s",
            label,
            (*state).label
        );
    }
    transition
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_get_transition_label_by_id(
    transition_map: *const rcl_lifecycle_transition_map_t,
    transition_id: u8,
) -> *const c_char {
    check_null_msg!(transition_map, c"transition_map pointer is null\n", null());
    let id = c_uint::from(transition_id);
    for i in 0..(*transition_map).transitions_size as usize {
        let transition = (*transition_map).transitions.add(i);
        if (*transition).id == id {
            return (*transition).label;
        }
    }
    set_error_fmt!(c"transition with id %u not found\n", id);
    null()
}

unsafe fn trigger_transition(
    state_machine: *mut rcl_lifecycle_state_machine_t,
    transition: *const rcl_lifecycle_transition_t,
    publish_notification: bool,
) -> rcl_ret_t {
    check_null_msg!(transition, c"Transition is not registered.", RCL_RET_INVALID_ARGUMENT);
    let (start, goal) = ((*transition).start, (*transition).goal);
    check_null_msg!(goal, c"No valid goal is set.", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(start, c"No valid start is set.", RCL_RET_INVALID_ARGUMENT);
    // 通知に失敗しても状態は進んだままになる。
    (*state_machine).current_state = goal;

    if publish_notification {
        let com_interface = &raw mut (*state_machine).com_interface;
        let ret = rcl_lifecycle_com_interface_publish_notification(com_interface, transition);
        if ret != RCL_RET_OK {
            wrap_error!(c"Could not publish transition: %s");
            return RCL_RET_ERROR;
        }
    }
    ros_trace_rcl_lifecycle_transition(state_machine.cast(), (*start).label, (*goal).label);
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_trigger_transition_by_id(
    state_machine: *mut rcl_lifecycle_state_machine_t,
    id: u8,
    publish_notification: bool,
) -> rcl_ret_t {
    check_null_msg!(state_machine, c"state machine pointer is null.", RCL_RET_INVALID_ARGUMENT);
    let transition = rcl_lifecycle_get_transition_by_id((*state_machine).current_state, id);
    trigger_transition(state_machine, transition, publish_notification)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_trigger_transition_by_label(
    state_machine: *mut rcl_lifecycle_state_machine_t,
    label: *const c_char,
    publish_notification: bool,
) -> rcl_ret_t {
    check_null_msg!(state_machine, c"state machine pointer is null.", RCL_RET_INVALID_ARGUMENT);
    let transition = rcl_lifecycle_get_transition_by_label((*state_machine).current_state, label);
    trigger_transition(state_machine, transition, publish_notification)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_print_state_machine(
    state_machine: *const rcl_lifecycle_state_machine_t,
) {
    check_null_msg!(state_machine, c"State machine is null\n", ());
    let map = &raw const (*state_machine).transition_map;
    for i in 0..(*map).states_size as usize {
        let state = (*map).states.add(i);
        log!(
            rcl_print_state_machine,
            RCUTILS_LOG_SEVERITY_INFO,
            c"Primary State: %s(%u)\n# of valid transitions: %u",
            (*state).label,
            c_uint::from((*state).id),
            (*state).valid_transition_size
        );
        for j in 0..(*state).valid_transition_size as usize {
            log!(
                rcl_print_state_machine,
                RCUTILS_LOG_SEVERITY_INFO,
                c"\tNode %s: Transition: %s",
                (*state).label,
                (*(*state).valid_transitions.add(j)).label
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_print_transition_map(
    transition_map: *const rcl_lifecycle_transition_map_t,
) {
    check_null_msg!(transition_map, c"transition map is null.", ());
    log!(
        rcl_print_transition_map,
        RCUTILS_LOG_SEVERITY_INFO,
        c"Transition Map contains %u transitions: ",
        (*transition_map).transitions_size
    );
    let label = |state: *const rcl_lifecycle_state_t| {
        if state.is_null() { c"NULL".as_ptr() } else { (*state).label }
    };
    for i in 0..(*transition_map).transitions_size as usize {
        let transition = (*transition_map).transitions.add(i);
        log!(
            rcl_print_transition_map,
            RCUTILS_LOG_SEVERITY_INFO,
            c"\tTransition: %s (ID: %u) -> Start State: %s -> Goal State: %s",
            (*transition).label,
            (*transition).id,
            label((*transition).start),
            label((*transition).goal)
        );
    }
}

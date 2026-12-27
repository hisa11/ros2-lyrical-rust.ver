//! `rcl_lifecycle/default_state_machine.h`
use core::ffi::{CStr, c_char, c_uint};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering};
use ros2_abi::rcl::*;
use ros2_abi::rcl_lifecycle::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_null_msg, set_error, set_error_fmt};

use crate::transition_map::{
    rcl_lifecycle_get_state, rcl_lifecycle_register_state, rcl_lifecycle_register_transition,
    rcl_lifecycle_transition_map_fini,
};

/// 公開されている `const char *` の大域変数。上流では利用者が書き換えられるので、読み取り専用の
/// 領域に置かれず、値も決め打ちされない型にする。
type Label = AtomicPtr<c_char>;

const fn label(text: &'static CStr) -> Label {
    AtomicPtr::new(text.as_ptr().cast_mut())
}

#[unsafe(no_mangle)]
pub static rcl_lifecycle_configure_label: Label = label(c"configure");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_cleanup_label: Label = label(c"cleanup");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_activate_label: Label = label(c"activate");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_deactivate_label: Label = label(c"deactivate");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_shutdown_label: Label = label(c"shutdown");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_transition_success_label: Label = label(c"transition_success");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_transition_failure_label: Label = label(c"transition_failure");
#[unsafe(no_mangle)]
pub static rcl_lifecycle_transition_error_label: Label = label(c"transition_error");

/// 並び順がそのまま `transition_map.states` の並びになる。
static STATES: [(&CStr, u8); 11] = [
    (c"unknown", lifecycle_msgs__msg__State__PRIMARY_STATE_UNKNOWN),
    (c"unconfigured", UNCONFIGURED),
    (c"inactive", INACTIVE),
    (c"active", ACTIVE),
    (c"finalized", FINALIZED),
    (c"configuring", CONFIGURING),
    (c"cleaningup", CLEANINGUP),
    (c"shuttingdown", SHUTTINGDOWN),
    (c"activating", ACTIVATING),
    (c"deactivating", DEACTIVATING),
    (c"errorprocessing", ERRORPROCESSING),
];

const UNCONFIGURED: u8 = lifecycle_msgs__msg__State__PRIMARY_STATE_UNCONFIGURED;
const INACTIVE: u8 = lifecycle_msgs__msg__State__PRIMARY_STATE_INACTIVE;
const ACTIVE: u8 = lifecycle_msgs__msg__State__PRIMARY_STATE_ACTIVE;
const FINALIZED: u8 = lifecycle_msgs__msg__State__PRIMARY_STATE_FINALIZED;
const CONFIGURING: u8 = lifecycle_msgs__msg__State__TRANSITION_STATE_CONFIGURING;
const CLEANINGUP: u8 = lifecycle_msgs__msg__State__TRANSITION_STATE_CLEANINGUP;
const SHUTTINGDOWN: u8 = lifecycle_msgs__msg__State__TRANSITION_STATE_SHUTTINGDOWN;
const ACTIVATING: u8 = lifecycle_msgs__msg__State__TRANSITION_STATE_ACTIVATING;
const DEACTIVATING: u8 = lifecycle_msgs__msg__State__TRANSITION_STATE_DEACTIVATING;
const ERRORPROCESSING: u8 = lifecycle_msgs__msg__State__TRANSITION_STATE_ERRORPROCESSING;

/// 遷移の番号、名前、出発点、行き先。並び順がそのまま `transition_map.transitions` と
/// `states[i].valid_transitions` の並びになる。
#[rustfmt::skip]
static TRANSITIONS: [(u8, &Label, u8, u8); 25] = {
    use rcl_lifecycle_transition_error_label as ERROR;
    use rcl_lifecycle_transition_failure_label as FAILURE;
    use rcl_lifecycle_transition_success_label as SUCCESS;
    [
        (lifecycle_msgs__msg__Transition__TRANSITION_CONFIGURE, &rcl_lifecycle_configure_label, UNCONFIGURED, CONFIGURING),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_CONFIGURE_SUCCESS, &SUCCESS, CONFIGURING, INACTIVE),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_CONFIGURE_FAILURE, &FAILURE, CONFIGURING, UNCONFIGURED),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_CONFIGURE_ERROR, &ERROR, CONFIGURING, ERRORPROCESSING),

        (lifecycle_msgs__msg__Transition__TRANSITION_CLEANUP, &rcl_lifecycle_cleanup_label, INACTIVE, CLEANINGUP),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_CLEANUP_SUCCESS, &SUCCESS, CLEANINGUP, UNCONFIGURED),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_CLEANUP_FAILURE, &FAILURE, CLEANINGUP, INACTIVE),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_CLEANUP_ERROR, &ERROR, CLEANINGUP, ERRORPROCESSING),

        (lifecycle_msgs__msg__Transition__TRANSITION_ACTIVATE, &rcl_lifecycle_activate_label, INACTIVE, ACTIVATING),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_ACTIVATE_SUCCESS, &SUCCESS, ACTIVATING, ACTIVE),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_ACTIVATE_FAILURE, &FAILURE, ACTIVATING, INACTIVE),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_ACTIVATE_ERROR, &ERROR, ACTIVATING, ERRORPROCESSING),

        (lifecycle_msgs__msg__Transition__TRANSITION_DEACTIVATE, &rcl_lifecycle_deactivate_label, ACTIVE, DEACTIVATING),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_DEACTIVATE_SUCCESS, &SUCCESS, DEACTIVATING, INACTIVE),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_DEACTIVATE_FAILURE, &FAILURE, DEACTIVATING, ACTIVE),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_DEACTIVATE_ERROR, &ERROR, DEACTIVATING, ERRORPROCESSING),

        (lifecycle_msgs__msg__Transition__TRANSITION_UNCONFIGURED_SHUTDOWN, &rcl_lifecycle_shutdown_label, UNCONFIGURED, SHUTTINGDOWN),
        (lifecycle_msgs__msg__Transition__TRANSITION_INACTIVE_SHUTDOWN, &rcl_lifecycle_shutdown_label, INACTIVE, SHUTTINGDOWN),
        (lifecycle_msgs__msg__Transition__TRANSITION_ACTIVE_SHUTDOWN, &rcl_lifecycle_shutdown_label, ACTIVE, SHUTTINGDOWN),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_SHUTDOWN_SUCCESS, &SUCCESS, SHUTTINGDOWN, FINALIZED),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_SHUTDOWN_FAILURE, &FAILURE, SHUTTINGDOWN, FINALIZED),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_SHUTDOWN_ERROR, &ERROR, SHUTTINGDOWN, ERRORPROCESSING),

        (lifecycle_msgs__msg__Transition__TRANSITION_ON_ERROR_SUCCESS, &SUCCESS, ERRORPROCESSING, UNCONFIGURED),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_ERROR_FAILURE, &FAILURE, ERRORPROCESSING, FINALIZED),
        (lifecycle_msgs__msg__Transition__TRANSITION_ON_ERROR_ERROR, &ERROR, ERRORPROCESSING, FINALIZED),
    ]
};

unsafe fn register_defaults(
    map: *mut rcl_lifecycle_transition_map_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    for (label, id) in STATES {
        let state = rcl_lifecycle_state_t {
            label: label.as_ptr(),
            id,
            valid_transitions: null_mut(),
            valid_transition_size: 0,
        };
        let ret = rcl_lifecycle_register_state(map, state, allocator);
        if ret != RCL_RET_OK {
            return ret;
        }
    }
    // `start` / `goal` は表の中の状態を指す。状態を全部登録し終えて、もう動かなくなってから取り出す。
    for (id, label, start, goal) in &TRANSITIONS {
        let transition = rcl_lifecycle_transition_t {
            label: label.load(Ordering::Relaxed),
            id: c_uint::from(*id),
            start: rcl_lifecycle_get_state(map, c_uint::from(*start)),
            goal: rcl_lifecycle_get_state(map, c_uint::from(*goal)),
        };
        let ret = rcl_lifecycle_register_transition(map, transition, allocator);
        if ret != RCL_RET_OK {
            return ret;
        }
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_lifecycle_init_default_state_machine(
    state_machine: *mut rcl_lifecycle_state_machine_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    check_null_msg!(state_machine, c"State machine is null\n", RCL_RET_ERROR);
    let map = &raw mut (*state_machine).transition_map;
    if register_defaults(map, allocator) == RCL_RET_OK {
        (*state_machine).current_state = rcl_lifecycle_get_state(map, c_uint::from(UNCONFIGURED));
        return RCL_RET_OK;
    }

    // 後始末も失敗するとエラー文が上書きされるので、そのときは両方をつなげて残す。
    let cause = take_error();
    if rcl_lifecycle_transition_map_fini(map, allocator) == RCL_RET_OK {
        // 呼ぶ前から使われていた状態機械なら、解放した表を指している。
        (*state_machine).current_state = null_mut();
    } else {
        let fini_error = take_error();
        set_error_fmt!(
            c"Freeing transition map failed while handling a previous error. Leaking memory!\nOriginal error:\n\t%s\nError encountered in rcl_lifecycle_transition_map_fini():\n\t%s\n",
            text(&cause, c"Failed to duplicate error while init state machine !"),
            text(&fini_error, c"Failed to duplicate error while fini transition map !"),
        );
    }
    if !rcutils_error_is_set() {
        let unspecified = c"Unspecified error in rcl_lifecycle_init_default_state_machine() !";
        set_error!(CStr::from_ptr(text(&cause, unspecified)));
    }
    RCL_RET_ERROR
}

/// 今のエラー文を取り出して、エラー状態を消す。
unsafe fn take_error() -> Option<rcutils_error_string_t> {
    if !rcutils_error_is_set() {
        return None;
    }
    let message = rcutils_get_error_string();
    rcutils_reset_error();
    Some(message)
}

fn text(message: &Option<rcutils_error_string_t>, missing: &'static CStr) -> *const c_char {
    message.as_ref().map_or(missing.as_ptr(), |message| message.str.as_ptr())
}

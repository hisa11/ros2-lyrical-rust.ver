//! `rcl_action/names.h`
use core::ffi::c_char;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, set_error};

/// 上流の `rcutils_format_string` は2048バイトで黙って切る。切れると違う端点の名前が同じになるので、
/// 上限を付けない。
const NO_LIMIT: usize = usize::MAX;

macro_rules! endpoint_name {
    ($function:ident, $output:ident, $what:literal, $format:literal) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_name: *const c_char,
            allocator: rcl_allocator_t,
            $output: *mut *mut c_char,
        ) -> rcl_ret_t {
            check_allocator!(&allocator, c"allocator is invalid", RCL_RET_INVALID_ARGUMENT);
            check_arg!(action_name, RCL_RET_INVALID_ARGUMENT);
            if *action_name == 0 {
                set_error!(c"invalid empty action name");
                return RCL_RET_ACTION_NAME_INVALID;
            }
            check_arg!($output, RCL_RET_INVALID_ARGUMENT);
            if !(*$output).is_null() {
                set_error!(message!("writing action ", $what, " may leak memory"));
                return RCL_RET_INVALID_ARGUMENT;
            }
            *$output =
                rcutils_format_string_limit(allocator, NO_LIMIT, $format.as_ptr(), action_name);
            if (*$output).is_null() {
                set_error!(message!("failed to allocate memory for action ", $what));
                return RCL_RET_BAD_ALLOC;
            }
            RCL_RET_OK
        }
    };
}

endpoint_name!(
    rcl_action_get_goal_service_name,
    goal_service_name,
    "goal service name",
    c"%s/_action/send_goal"
);
endpoint_name!(
    rcl_action_get_cancel_service_name,
    cancel_service_name,
    "cancel service name",
    c"%s/_action/cancel_goal"
);
endpoint_name!(
    rcl_action_get_result_service_name,
    result_service_name,
    "result service name",
    c"%s/_action/get_result"
);
endpoint_name!(
    rcl_action_get_feedback_topic_name,
    feedback_topic_name,
    "feedback topic name",
    c"%s/_action/feedback"
);
endpoint_name!(
    rcl_action_get_status_topic_name,
    status_topic_name,
    "status topic name",
    c"%s/_action/status"
);

//! `rcl_action/goal_state_machine.h`
use ros2_abi::rcl_action::*;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_transition_goal_state(
    state: rcl_action_goal_state_t,
    event: rcl_action_goal_event_t,
) -> rcl_action_goal_state_t {
    match (event, state) {
        (GOAL_EVENT_EXECUTE, GOAL_STATE_ACCEPTED) => GOAL_STATE_EXECUTING,
        (GOAL_EVENT_CANCEL_GOAL, GOAL_STATE_ACCEPTED | GOAL_STATE_EXECUTING) => {
            GOAL_STATE_CANCELING
        }
        (GOAL_EVENT_SUCCEED, GOAL_STATE_EXECUTING | GOAL_STATE_CANCELING) => GOAL_STATE_SUCCEEDED,
        (GOAL_EVENT_ABORT, GOAL_STATE_EXECUTING | GOAL_STATE_CANCELING) => GOAL_STATE_ABORTED,
        (GOAL_EVENT_CANCELED, GOAL_STATE_CANCELING) => GOAL_STATE_CANCELED,
        _ => GOAL_STATE_UNKNOWN,
    }
}

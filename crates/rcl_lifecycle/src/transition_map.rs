//! `rcl_lifecycle/transition_map.h`
use core::ffi::c_uint;
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcl_lifecycle::*;
use ros2_abi::{can_return_with, check_allocator, check_null_msg, set_error_fmt};

#[unsafe(no_mangle)]
pub extern "C" fn rcl_lifecycle_get_zero_initialized_transition_map()
-> rcl_lifecycle_transition_map_t {
    rcl_lifecycle_transition_map_t {
        states: null_mut(),
        states_size: 0,
        transitions: null_mut(),
        transitions_size: 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_lifecycle_transition_map_is_initialized(
    transition_map: *const rcl_lifecycle_transition_map_t,
) -> rcl_ret_t {
    check_null_msg!(
        transition_map,
        c"transition_map pointer is null\n",
        RCL_RET_INVALID_ARGUMENT
    );
    if (*transition_map).states.is_null() && (*transition_map).transitions.is_null() {
        RCL_RET_ERROR
    } else {
        RCL_RET_OK
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_lifecycle_transition_map_fini(
    transition_map: *mut rcl_lifecycle_transition_map_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(
        transition_map,
        c"transition_map pointer is null\n",
        RCL_RET_INVALID_ARGUMENT
    );
    check_allocator!(
        allocator,
        c"can't free transition map, no allocator given\n",
        RCL_RET_INVALID_ARGUMENT
    );
    let map = *transition_map;
    for i in 0..map.states_size as usize {
        let state = map.states.add(i);
        if !(*state).valid_transitions.is_null() {
            (*allocator).free((*state).valid_transitions.cast());
            (*state).valid_transitions = null_mut();
        }
    }
    (*allocator).free(map.states.cast());
    (*allocator).free(map.transitions.cast());
    *transition_map = rcl_lifecycle_get_zero_initialized_transition_map();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_lifecycle_register_state(
    transition_map: *mut rcl_lifecycle_transition_map_t,
    state: rcl_lifecycle_state_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_LIFECYCLE_STATE_REGISTERED);
    can_return_with!(RCL_RET_BAD_ALLOC);
    check_null_msg!(
        transition_map,
        c"transition_map pointer is null\n",
        RCL_RET_INVALID_ARGUMENT
    );
    let id = c_uint::from(state.id);
    if !rcl_lifecycle_get_state(transition_map, id).is_null() {
        set_error_fmt!(c"state %u is already registered\n", id);
        return RCL_RET_LIFECYCLE_STATE_REGISTERED;
    }
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);

    let count = (*transition_map).states_size as usize;
    let old_states = (*transition_map).states;
    let old_address = old_states.addr();
    let states: *mut rcl_lifecycle_state_t = (*allocator)
        .realloc(old_states.cast(), (count + 1) * size_of::<rcl_lifecycle_state_t>())
        .cast();
    check_null_msg!(states, c"failed to reallocate memory for new states", RCL_RET_BAD_ALLOC);
    (*transition_map).states = states;
    if states.addr() != old_address {
        repoint_transitions(&*transition_map, old_address);
    }
    states.add(count).write(state);
    (*transition_map).states_size += 1;
    RCL_RET_OK
}

/// `states` の領域が動いたあとで、登録済みの遷移の `start` / `goal` を新しい領域に向け直す。
/// 登録した人が `states` の外を指させたものには触らない。
unsafe fn repoint_transitions(map: &rcl_lifecycle_transition_map_t, old_address: usize) {
    let length = map.states_size as usize * size_of::<rcl_lifecycle_state_t>();
    let moved = |state: *mut rcl_lifecycle_state_t| {
        let offset = state.addr().wrapping_sub(old_address);
        if offset < length { map.states.byte_add(offset) } else { state }
    };
    let repoint = |transitions: *mut rcl_lifecycle_transition_t, count: c_uint| {
        if transitions.is_null() {
            return;
        }
        for i in 0..count as usize {
            let transition = transitions.add(i);
            (*transition).start = moved((*transition).start);
            (*transition).goal = moved((*transition).goal);
        }
    };
    repoint(map.transitions, map.transitions_size);
    for i in 0..map.states_size as usize {
        let state = map.states.add(i);
        repoint((*state).valid_transitions, (*state).valid_transition_size);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_lifecycle_register_transition(
    transition_map: *mut rcl_lifecycle_transition_map_t,
    transition: rcl_lifecycle_transition_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_BAD_ALLOC);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_LIFECYCLE_STATE_NOT_REGISTERED);
    check_null_msg!(
        transition_map,
        c"transition_map pointer is null\n",
        RCL_RET_INVALID_ARGUMENT
    );
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(transition.start, c"start state is null", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(transition.goal, c"goal state is null", RCL_RET_INVALID_ARGUMENT);

    let start_id = c_uint::from((*transition.start).id);
    let state = rcl_lifecycle_get_state(transition_map, start_id);
    if state.is_null() {
        set_error_fmt!(c"state %u is not registered\n", start_id);
        return RCL_RET_LIFECYCLE_STATE_NOT_REGISTERED;
    }
    let goal_id = c_uint::from((*transition.goal).id);
    if rcl_lifecycle_get_state(transition_map, goal_id).is_null() {
        set_error_fmt!(c"state %u is not registered\n", goal_id);
        return RCL_RET_LIFECYCLE_STATE_NOT_REGISTERED;
    }

    // 2つの配列の両方に場所が取れてから個数を増やす。片方にだけ載った遷移を残さない。
    let map = transition_map;
    let transitions = grow(&*allocator, (*map).transitions, (*map).transitions_size);
    check_null_msg!(
        transitions,
        c"failed to reallocate memory for new transitions",
        RCL_RET_BAD_ALLOC
    );
    (*map).transitions = transitions;
    // `transitions` は次の登録で動くので、状態の側には指すだけでなく写しを持たせる。
    let valid_transitions =
        grow(&*allocator, (*state).valid_transitions, (*state).valid_transition_size);
    check_null_msg!(
        valid_transitions,
        c"failed to reallocate memory for new transitions on state",
        RCL_RET_BAD_ALLOC
    );
    (*state).valid_transitions = valid_transitions;

    transitions.add((*map).transitions_size as usize).write(transition);
    (*map).transitions_size += 1;
    valid_transitions.add((*state).valid_transition_size as usize).write(transition);
    (*state).valid_transition_size += 1;
    RCL_RET_OK
}

/// 遷移1つぶん伸ばす。失敗したら null で、元の領域はそのまま。
unsafe fn grow(
    allocator: &rcl_allocator_t,
    transitions: *mut rcl_lifecycle_transition_t,
    count: c_uint,
) -> *mut rcl_lifecycle_transition_t {
    let size = (count as usize + 1) * size_of::<rcl_lifecycle_transition_t>();
    allocator.realloc(transitions.cast(), size).cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_lifecycle_get_state(
    transition_map: *mut rcl_lifecycle_transition_map_t,
    state_id: c_uint,
) -> *mut rcl_lifecycle_state_t {
    check_null_msg!(transition_map, c"transition_map pointer is null\n", null_mut());
    for i in 0..(*transition_map).states_size as usize {
        let state = (*transition_map).states.add(i);
        if c_uint::from((*state).id) == state_id {
            return state;
        }
    }
    null_mut()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_lifecycle_get_transitions(
    transition_map: *mut rcl_lifecycle_transition_map_t,
    transition_id: c_uint,
) -> *mut rcl_lifecycle_transition_t {
    check_null_msg!(transition_map, c"transition_map pointer is null\n", null_mut());
    for i in 0..(*transition_map).transitions_size as usize {
        let transition = (*transition_map).transitions.add(i);
        if (*transition).id == transition_id {
            return transition;
        }
    }
    null_mut()
}

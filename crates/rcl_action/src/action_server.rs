//! `rcl_action/action_server.h` と `rcl_action/wait.h` のサーバ側
use core::ffi::{c_char, c_void};
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_action::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

use crate::util::{Buffer, create_endpoint, register_type, resolve_failure};

const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_server() -> rcl_action_server_t {
    rcl_action_server_t { r#impl: null_mut() }
}

/// 期限切れの確認の時刻に鳴るタイマーのコールバック。確認そのものは利用者に任せて、知らせるだけ。
unsafe extern "C-unwind" fn notify_expiration(
    timer: *mut rcl_timer_t,
    _last_call: i64,
    callback_data: usize,
) {
    if rcl_timer_cancel(timer) != RCL_RET_OK {
        log!(_enqueue_check_expired_goals, RCUTILS_LOG_SEVERITY_ERROR, c"cancel of timer failed");
    }
    let expire_callback = callback_data as *const rcl_event_callback_with_data_t;
    if !expire_callback.is_null()
        && let Some(callback) = (*expire_callback).callback
    {
        callback((*expire_callback).user_data, 1);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_init(
    action_server: *mut rcl_action_server_t,
    node: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    type_support: *const rosidl_action_type_support_t,
    action_name: *const c_char,
    options: *const rcl_action_server_options_t,
) -> rcl_ret_t {
    check_arg!(action_server, RCL_RET_INVALID_ARGUMENT);
    if !rcl_clock_valid(clock) {
        set_error!(c"invalid clock");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*options).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);

    let mut expire_timer = rcl_get_zero_initialized_timer();
    // 終わったゴールができるまで鳴らさない。
    let autostart = false;
    try_ret!(rcl_timer_init2(
        &mut expire_timer,
        clock,
        (*node).context,
        (*options).result_timeout.nanoseconds,
        None,
        allocator,
        autostart,
    ));
    let ret = rcl_action_server_init2(
        action_server,
        node,
        &expire_timer,
        type_support,
        action_name,
        options,
    );
    if ret == RCL_RET_OK {
        (*(*action_server).r#impl).owns_expire_timer = true;
    } else if rcl_timer_fini(&mut expire_timer) != RCL_RET_OK {
        return RCL_RET_ERROR;
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_init2(
    action_server: *mut rcl_action_server_t,
    node: *mut rcl_node_t,
    expire_timer: *const rcl_timer_t,
    type_support: *const rosidl_action_type_support_t,
    action_name: *const c_char,
    options: *const rcl_action_server_options_t,
) -> rcl_ret_t {
    check_arg!(action_server, RCL_RET_INVALID_ARGUMENT);
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    check_arg!(action_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*options).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    debug!(
        rcl_action_server_init2,
        c"Initializing action server for action name '%s'", action_name
    );
    if !(*action_server).r#impl.is_null() {
        set_error!(c"action server already initialized, or memory was unintialized");
        return RCL_RET_ALREADY_INIT;
    }
    check_arg!(expire_timer, RCL_RET_INVALID_ARGUMENT);

    let server: *mut rcl_action_server_impl_t =
        allocator.alloc(size_of::<rcl_action_server_impl_t>()).cast();
    check_null_msg!(server, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    server.write(rcl_action_server_impl_t {
        goal_service: rcl_get_zero_initialized_service(),
        cancel_service: rcl_get_zero_initialized_service(),
        result_service: rcl_get_zero_initialized_service(),
        feedback_publisher: rcl_get_zero_initialized_publisher(),
        status_publisher: rcl_get_zero_initialized_publisher(),
        expire_timer: *expire_timer,
        goal_expire_callback: rcl_get_zero_initialized_event_callback_with_data(),
        remapped_action_name: null_mut(),
        owns_expire_timer: false,
        options: *options,
        goal_handles: null_mut(),
        num_goal_handles: 0,
        clock: null_mut(),
        wait_set_goal_service_index: 0,
        wait_set_cancel_service_index: 0,
        wait_set_result_service_index: 0,
        wait_set_expire_timer_index: 0,
        type_hash: rosidl_type_hash_t::ZERO,
    });
    (*action_server).r#impl = server;

    let ret = initialize(server, node, type_support, action_name);
    if ret != RCL_RET_OK {
        // 途中までしか初期化していないので、ここの失敗は返さない。
        rcl_action_server_fini(action_server, node);
    }
    ret
}

unsafe fn initialize(
    server: *mut rcl_action_server_impl_t,
    node: *mut rcl_node_t,
    type_support: *const rosidl_action_type_support_t,
    action_name: *const c_char,
) -> rcl_ret_t {
    let options = &(*server).options;
    let allocator = options.allocator;
    let resolved = &raw mut (*server).remapped_action_name;
    let ret = rcl_node_resolve_name(node, action_name, allocator, false, false, resolved);
    if ret != RCL_RET_OK {
        return resolve_failure(ret);
    }
    let action_name = *resolved;
    debug!(rcl_action_server_init2, c"Remapped and expanded action name '%s'", action_name);

    let expire_timer = &raw mut (*server).expire_timer;
    try_ret!(rcl_timer_clock(expire_timer, &raw mut (*server).clock));

    macro_rules! init_endpoint {
        ($init:ident($endpoint:ident, $type_support:ident, $options:expr), $name:ident, $what:literal) => {
            try_ret!(create_endpoint(
                action_name,
                &allocator,
                $name,
                message!("failed to get ", $what, " name"),
                |name| {
                    let endpoint = &raw mut (*server).$endpoint;
                    $init(endpoint, node, (*type_support).$type_support, name, &$options)
                },
            ))
        };
    }
    let service = |qos| rcl_service_options_t { qos, allocator };
    let publisher = |qos| rcl_publisher_options_t {
        qos,
        allocator,
        rmw_publisher_options: rmw_publisher_options_t::default(),
        disable_loaned_message: false,
    };
    init_endpoint!(
        rcl_service_init(
            goal_service,
            goal_service_type_support,
            service(options.goal_service_qos)
        ),
        rcl_action_get_goal_service_name,
        "goal service"
    );
    init_endpoint!(
        rcl_service_init(
            cancel_service,
            cancel_service_type_support,
            service(options.cancel_service_qos)
        ),
        rcl_action_get_cancel_service_name,
        "cancel service"
    );
    init_endpoint!(
        rcl_service_init(
            result_service,
            result_service_type_support,
            service(options.result_service_qos)
        ),
        rcl_action_get_result_service_name,
        "result service"
    );
    init_endpoint!(
        rcl_publisher_init(
            feedback_publisher,
            feedback_message_type_support,
            publisher(options.feedback_topic_qos)
        ),
        rcl_action_get_feedback_topic_name,
        "feedback topic"
    );
    init_endpoint!(
        rcl_publisher_init(
            status_publisher,
            status_message_type_support,
            publisher(options.status_topic_qos)
        ),
        rcl_action_get_status_topic_name,
        "status topic"
    );

    let mut old_period = 0;
    let period = options.result_timeout.nanoseconds;
    try_ret!(rcl_timer_exchange_period(expire_timer, period, &mut old_period));
    try_ret!(rcl_timer_cancel(expire_timer));
    rcl_timer_exchange_callback(expire_timer, Some(notify_expiration));

    if register_type(node, type_support, &raw mut (*server).type_hash) != RCL_RET_OK {
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_fini(
    action_server: *mut rcl_action_server_t,
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    check_arg!(action_server, RCL_RET_ACTION_SERVER_INVALID);
    if !rcl_node_is_valid_except_context(node) {
        return RCL_RET_NODE_INVALID;
    }
    let server = (*action_server).r#impl;
    if server.is_null() {
        return RCL_RET_OK;
    }
    let mut ret = RCL_RET_OK;
    let mut note = |result| {
        if result != RCL_RET_OK {
            ret = RCL_RET_ERROR;
        }
    };
    note(rcl_service_fini(&raw mut (*server).goal_service, node));
    note(rcl_service_fini(&raw mut (*server).cancel_service, node));
    note(rcl_service_fini(&raw mut (*server).result_service, node));
    note(rcl_publisher_fini(&raw mut (*server).feedback_publisher, node));
    note(rcl_publisher_fini(&raw mut (*server).status_publisher, node));

    let expire_timer = &raw mut (*server).expire_timer;
    // 利用者のタイマーでも、このあと鳴らないように止める。
    note(rcl_timer_cancel(expire_timer));
    if (*server).owns_expire_timer {
        note(rcl_timer_fini(expire_timer));
    } else if !(*expire_timer).r#impl.is_null()
        && rcl_timer_get_callback_data(expire_timer)
            == (&raw const (*server).goal_expire_callback) as usize
    {
        // 上流は残すので、利用者がタイマーを再開すると解放済みの領域を読む。
        rcl_timer_exchange_callback_data(expire_timer, 0);
    }

    let allocator = (*server).options.allocator;
    if !(*server).remapped_action_name.is_null() {
        allocator.free((*server).remapped_action_name.cast());
    }
    // ハンドルの中身は利用者が `rcl_action_goal_handle_fini` で解放する。
    for index in 0..(*server).num_goal_handles {
        allocator.free((*(*server).goal_handles.add(index)).cast());
    }
    allocator.free((*server).goal_handles.cast());
    if (*server).type_hash.version != ROSIDL_TYPE_HASH_VERSION_UNSET {
        note(rcl_node_type_cache_unregister_type(node, &raw const (*server).type_hash));
    }
    allocator.free(server.cast());
    (*action_server).r#impl = null_mut();
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_get_default_options()
-> rcl_action_server_options_t {
    rcl_action_server_options_t {
        goal_service_qos: rmw_qos_profile_services_default,
        cancel_service_qos: rmw_qos_profile_services_default,
        result_service_qos: rmw_qos_profile_services_default,
        feedback_topic_qos: rmw_qos_profile_default,
        status_topic_qos: rcl_action_qos_profile_status_default,
        allocator: ros2_abi::rcutils::rcutils_get_default_allocator(),
        result_timeout: rcl_duration_t { nanoseconds: 10 * NANOSECONDS_PER_SECOND },
    }
}

macro_rules! take_request {
    ($function:ident, $service:ident, $request:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_server: *const rcl_action_server_t,
            request_header: *mut rmw_request_id_t,
            $request: *mut c_void,
        ) -> rcl_ret_t {
            if !rcl_action_server_is_valid(action_server) {
                return RCL_RET_ACTION_SERVER_INVALID;
            }
            check_arg!(request_header, RCL_RET_INVALID_ARGUMENT);
            check_arg!($request, RCL_RET_INVALID_ARGUMENT);
            let service = &raw const (*(*action_server).r#impl).$service;
            match rcl_take_request(service, request_header, $request) {
                RCL_RET_SERVICE_TAKE_FAILED => RCL_RET_ACTION_SERVER_TAKE_FAILED,
                ret @ (RCL_RET_OK | RCL_RET_BAD_ALLOC) => ret,
                _ => RCL_RET_ERROR,
            }
        }
    };
}

macro_rules! send_response {
    ($function:ident, $service:ident, $response:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_server: *const rcl_action_server_t,
            response_header: *mut rmw_request_id_t,
            $response: *mut c_void,
        ) -> rcl_ret_t {
            if !rcl_action_server_is_valid(action_server) {
                return RCL_RET_ACTION_SERVER_INVALID;
            }
            check_arg!(response_header, RCL_RET_INVALID_ARGUMENT);
            check_arg!($response, RCL_RET_INVALID_ARGUMENT);
            let service = &raw const (*(*action_server).r#impl).$service;
            match rcl_send_response(service, response_header, $response) {
                ret @ (RCL_RET_OK | RCL_RET_TIMEOUT) => ret,
                _ => RCL_RET_ERROR,
            }
        }
    };
}

take_request!(rcl_action_take_goal_request, goal_service, ros_goal_request);
take_request!(rcl_action_take_cancel_request, cancel_service, ros_cancel_request);
take_request!(rcl_action_take_result_request, result_service, ros_result_request);
send_response!(rcl_action_send_goal_response, goal_service, ros_goal_response);
send_response!(rcl_action_send_cancel_response, cancel_service, ros_cancel_response);
send_response!(rcl_action_send_result_response, result_service, ros_result_response);

macro_rules! publish {
    ($function:ident, $publisher:ident, $message:ident: $type:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_server: *const rcl_action_server_t,
            $message: $type,
        ) -> rcl_ret_t {
            if !rcl_action_server_is_valid(action_server) {
                return RCL_RET_ACTION_SERVER_INVALID;
            }
            check_arg!($message, RCL_RET_INVALID_ARGUMENT);
            let publisher = &raw const (*(*action_server).r#impl).$publisher;
            match rcl_publish(publisher, $message, null_mut()) {
                RCL_RET_OK => RCL_RET_OK,
                _ => RCL_RET_ERROR,
            }
        }
    };
}

publish!(rcl_action_publish_feedback, feedback_publisher, ros_feedback: *mut c_void);
publish!(rcl_action_publish_status, status_publisher, status_message: *const c_void);

fn stamp_to_nanoseconds(goal_info: &rcl_action_goal_info_t) -> i64 {
    i64::from(goal_info.stamp.sec) * NANOSECONDS_PER_SECOND + i64::from(goal_info.stamp.nanosec)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_accept_new_goal(
    action_server: *mut rcl_action_server_t,
    goal_info: *const rcl_action_goal_info_t,
) -> *mut rcl_action_goal_handle_t {
    if !rcl_action_server_is_valid(action_server) {
        return null_mut();
    }
    check_arg!(goal_info, null_mut());
    if rcl_action_server_goal_exists(action_server, goal_info) {
        set_error!(c"goal ID already exists");
        return null_mut();
    }

    let server = (*action_server).r#impl;
    let allocator = (*server).options.allocator;
    let count = (*server).num_goal_handles;
    let goal_handles: *mut *mut rcl_action_goal_handle_t = allocator
        .realloc(
            (*server).goal_handles.cast(),
            (count + 1) * size_of::<*mut rcl_action_goal_handle_t>(),
        )
        .cast();
    check_null_msg!(goal_handles, c"memory allocation failed for goal handle pointer", null_mut());
    // 上流は最後まで成功してから入れるので、途中で失敗すると解放済みの古い配列を指したままになる。
    (*server).goal_handles = goal_handles;

    let goal_handle: *mut rcl_action_goal_handle_t =
        allocator.alloc(size_of::<rcl_action_goal_handle_t>()).cast();
    check_null_msg!(goal_handle, c"memory allocation failed for new goal handle", null_mut());
    if !start_goal(goal_handle, &*goal_info, (*server).clock, allocator) {
        allocator.free(goal_handle.cast());
        return null_mut();
    }
    *goal_handles.add(count) = goal_handle;
    (*server).num_goal_handles = count + 1;
    goal_handle
}

/// `goal_info` の時刻を今に直して `goal_handle` を初期化する。
unsafe fn start_goal(
    goal_handle: *mut rcl_action_goal_handle_t,
    goal_info: &rcl_action_goal_info_t,
    clock: *mut rcl_clock_t,
    allocator: rcl_allocator_t,
) -> bool {
    let mut now = 0;
    if rcl_clock_get_now(clock, &mut now) != RCL_RET_OK {
        return false;
    }
    let mut goal_info = *goal_info;
    goal_info.stamp.sec = (now / NANOSECONDS_PER_SECOND) as i32;
    goal_info.stamp.nanosec = (now % NANOSECONDS_PER_SECOND) as u32;
    goal_handle.write(rcl_action_get_zero_initialized_goal_handle());
    if rcl_action_goal_handle_init(goal_handle, &goal_info, allocator) != RCL_RET_OK {
        set_error!(c"failed to initialize goal handle");
        return false;
    }
    true
}

/// 次に期限が切れるゴールに合わせてタイマーを掛け直す。終わったゴールが無ければ止める。
unsafe fn reschedule_expiration(server: *mut rcl_action_server_impl_t) -> rcl_ret_t {
    let timeout = (*server).options.result_timeout.nanoseconds;
    let expire_timer = &raw mut (*server).expire_timer;
    let mut now = 0;
    if rcl_clock_get_now((*server).clock, &mut now) != RCL_RET_OK {
        return RCL_RET_ERROR;
    }
    let mut any_terminated = false;
    let mut period = timeout;
    for index in 0..(*server).num_goal_handles {
        let goal_handle = *(*server).goal_handles.add(index);
        if rcl_action_goal_handle_is_active(goal_handle) {
            continue;
        }
        any_terminated = true;
        let mut terminated_at = 0;
        match rcl_action_goal_handle_get_goal_terminal_timestamp(goal_handle, &mut terminated_at) {
            // 時刻が戻ると経過は負になる。上流は長い `timeout` との差が桁あふれして、鳴り続ける。
            RCL_RET_OK => {
                period = period.min(timeout.saturating_sub(now.saturating_sub(terminated_at)));
            }
            RCL_RET_ACTION_NOT_TERMINATED_YET => {}
            _ => return RCL_RET_ERROR,
        }
    }
    if !any_terminated {
        return rcl_timer_cancel(expire_timer);
    }
    // 次に鳴る時刻は reset が周期から決めるので、周期を先に変える。
    let mut old_period = 0;
    try_ret!(rcl_timer_exchange_period(expire_timer, period.max(0), &mut old_period));
    rcl_timer_reset(expire_timer)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_get_goal_status_array(
    action_server: *const rcl_action_server_t,
    status_message: *mut rcl_action_goal_status_array_t,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    check_arg!(status_message, RCL_RET_INVALID_ARGUMENT);
    let server = (*action_server).r#impl;
    let count = (*server).num_goal_handles;
    let list = &raw mut (*status_message).msg.status_list;
    if count == 0 {
        (*list).size = 0;
        return RCL_RET_OK;
    }
    match rcl_action_goal_status_array_init(status_message, count, (*server).options.allocator) {
        RCL_RET_OK => {}
        RCL_RET_BAD_ALLOC => return RCL_RET_BAD_ALLOC,
        _ => return RCL_RET_ERROR,
    }
    for index in 0..count {
        let goal_handle = *(*server).goal_handles.add(index);
        let status = (*list).data.add(index);
        if rcl_action_goal_handle_get_info(goal_handle, &raw mut (*status).goal_info) != RCL_RET_OK
            || rcl_action_goal_handle_get_status(goal_handle, &raw mut (*status).status)
                != RCL_RET_OK
        {
            rcl_action_goal_status_array_fini(status_message);
            return RCL_RET_ERROR;
        }
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_expire_goals(
    action_server: *const rcl_action_server_t,
    expired_goals: *mut rcl_action_goal_info_t,
    expired_goals_capacity: usize,
    num_expired: *mut usize,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    let given = [!expired_goals.is_null(), !num_expired.is_null(), expired_goals_capacity > 0];
    let output_expired = given == [true; 3];
    if !output_expired && given != [false; 3] {
        set_error!(c"expired_goals, expired_goals_capacity, and num_expired inconsistent");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let server = (*action_server).r#impl;
    let mut now = 0;
    if rcl_clock_get_now((*server).clock, &mut now) != RCL_RET_OK {
        return RCL_RET_ERROR;
    }

    let allocator = (*server).options.allocator;
    let timeout = (*server).options.result_timeout.nanoseconds;
    let goal_handles = (*server).goal_handles;
    let count = (*server).num_goal_handles;
    let mut ret = RCL_RET_OK;
    let mut expired = 0;
    // 残すゴールを前に詰めていく。
    let mut kept = 0;
    for index in 0..count {
        if output_expired && expired == expired_goals_capacity {
            core::ptr::copy(goal_handles.add(index), goal_handles.add(kept), count - index);
            kept += count - index;
            break;
        }
        let goal_handle = *goal_handles.add(index);
        let output = if output_expired { expired_goals.add(expired) } else { null_mut() };
        match is_expired(goal_handle, output, now, timeout) {
            Ok(true) => {
                allocator.free(goal_handle.cast());
                expired += 1;
                continue;
            }
            Ok(false) => {}
            Err(()) => ret = RCL_RET_ERROR,
        }
        *goal_handles.add(kept) = goal_handle;
        kept += 1;
    }

    if expired > 0 {
        // 下の縮小に失敗しても、解放したハンドルが残らないように先に減らす。
        (*server).num_goal_handles = kept;
        if kept == 0 {
            allocator.free(goal_handles.cast());
            (*server).goal_handles = null_mut();
        } else {
            let size = kept * size_of::<*mut rcl_action_goal_handle_t>();
            let shrunk = allocator.realloc(goal_handles.cast(), size);
            if shrunk.is_null() {
                set_error!(c"failed to shrink size of goal handle array");
                ret = RCL_RET_ERROR;
            } else {
                (*server).goal_handles = shrunk.cast();
            }
        }
    }
    let reschedule_ret = reschedule_expiration(server);
    if reschedule_ret != RCL_RET_OK {
        ret = reschedule_ret;
    }
    if !num_expired.is_null() {
        *num_expired = expired;
    }
    ret
}

/// `goal_handle` が終わってから `timeout` 以上たったか。`output` があれば、終わったゴールの情報を入れる。
unsafe fn is_expired(
    goal_handle: *const rcl_action_goal_handle_t,
    output: *mut rcl_action_goal_info_t,
    now: i64,
    timeout: i64,
) -> Result<bool, ()> {
    if rcl_action_goal_handle_is_active(goal_handle) {
        return Ok(false);
    }
    if !output.is_null() && rcl_action_goal_handle_get_info(goal_handle, output) != RCL_RET_OK {
        return Err(());
    }
    let mut terminated_at = 0;
    match rcl_action_goal_handle_get_goal_terminal_timestamp(goal_handle, &mut terminated_at) {
        RCL_RET_OK => Ok(now.saturating_sub(terminated_at) >= timeout),
        RCL_RET_ACTION_NOT_TERMINATED_YET => Ok(false),
        _ => Err(()),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_notify_goal_done(
    action_server: *const rcl_action_server_t,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    let server = (*action_server).r#impl;
    let mut now = 0;
    if rcl_clock_get_now((*server).clock, &mut now) != RCL_RET_OK {
        return RCL_RET_ERROR;
    }
    for index in 0..(*server).num_goal_handles {
        let goal_handle = *(*server).goal_handles.add(index);
        if rcl_action_goal_handle_is_active(goal_handle) {
            continue;
        }
        let mut terminated_at = 0;
        match rcl_action_goal_handle_get_goal_terminal_timestamp(goal_handle, &mut terminated_at) {
            RCL_RET_OK => {}
            RCL_RET_ACTION_NOT_TERMINATED_YET
                if rcl_action_goal_handle_set_goal_terminal_timestamp(goal_handle, now)
                    == RCL_RET_OK => {}
            _ => return RCL_RET_ERROR,
        }
    }
    reschedule_expiration(server)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_process_cancel_request(
    action_server: *const rcl_action_server_t,
    cancel_request: *const rcl_action_cancel_request_t,
    cancel_response: *mut rcl_action_cancel_response_t,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    check_arg!(cancel_request, RCL_RET_INVALID_ARGUMENT);
    check_arg!(cancel_response, RCL_RET_INVALID_ARGUMENT);
    let server = (*action_server).r#impl;
    let allocator = (*server).options.allocator;
    let count = (*server).num_goal_handles;
    let Some(to_cancel) = Buffer::<*mut rcl_action_goal_handle_t>::new(&allocator, count) else {
        set_error!(c"allocation failed for temporary goal handle array");
        return RCL_RET_BAD_ALLOC;
    };
    let mut num_to_cancel = 0;

    let request = &(*cancel_request).goal_info;
    let any_goal = request.goal_id.uuid == [0; UUID_SIZE];
    let stamp = stamp_to_nanoseconds(request);
    // IDだけなら、その1つ。どちらも空なら全部。時刻があれば、それ以前の全部とIDが一致するもの。
    let only_goal = !any_goal && stamp == 0;
    let until = if any_goal && stamp == 0 { i64::MAX } else { stamp };

    let message = &raw mut (*cancel_response).msg;
    (*message).return_code = if only_goal {
        action_msgs__srv__CancelGoal_Response__ERROR_UNKNOWN_GOAL_ID
    } else {
        action_msgs__srv__CancelGoal_Response__ERROR_NONE
    };
    let mut ret = RCL_RET_OK;
    for index in 0..count {
        let goal_handle = *(*server).goal_handles.add(index);
        let mut goal_info = rcl_action_goal_info_t::ZERO;
        if rcl_action_goal_handle_get_info(goal_handle, &mut goal_info) != RCL_RET_OK {
            ret = RCL_RET_ERROR;
            continue;
        }
        let matches_id = goal_info.goal_id == request.goal_id;
        if only_goal && !matches_id {
            continue;
        }
        let cancelable = rcl_action_goal_handle_is_cancelable(goal_handle);
        if cancelable && (matches_id || stamp_to_nanoseconds(&goal_info) <= until) {
            *to_cancel.pointer.add(num_to_cancel) = goal_handle;
            num_to_cancel += 1;
        }
        if only_goal {
            (*message).return_code = if cancelable {
                action_msgs__srv__CancelGoal_Response__ERROR_NONE
            } else {
                action_msgs__srv__CancelGoal_Response__ERROR_GOAL_TERMINATED
            };
            break;
        }
    }

    if num_to_cancel == 0 {
        (*message).goals_canceling.data = null_mut();
        (*message).goals_canceling.size = 0;
        return ret;
    }
    match rcl_action_cancel_response_init(cancel_response, num_to_cancel, allocator) {
        RCL_RET_OK => {}
        RCL_RET_BAD_ALLOC => return RCL_RET_BAD_ALLOC,
        _ => return RCL_RET_ERROR,
    }
    for index in 0..num_to_cancel {
        let goal_info = (*message).goals_canceling.data.add(index);
        if rcl_action_goal_handle_get_info(*to_cancel.pointer.add(index), goal_info) != RCL_RET_OK {
            ret = RCL_RET_ERROR;
        }
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_get_action_name(
    action_server: *const rcl_action_server_t,
) -> *const c_char {
    if !rcl_action_server_is_valid(action_server) {
        return null();
    }
    (*(*action_server).r#impl).remapped_action_name
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_get_options(
    action_server: *const rcl_action_server_t,
) -> *const rcl_action_server_options_t {
    if !rcl_action_server_is_valid(action_server) {
        return null();
    }
    &raw const (*(*action_server).r#impl).options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_get_goal_handles(
    action_server: *const rcl_action_server_t,
    goal_handles: *mut *mut *mut rcl_action_goal_handle_t,
    num_goals: *mut usize,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    check_arg!(goal_handles, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_goals, RCL_RET_INVALID_ARGUMENT);
    let server = (*action_server).r#impl;
    *goal_handles = (*server).goal_handles;
    *num_goals = (*server).num_goal_handles;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_goal_exists(
    action_server: *const rcl_action_server_t,
    goal_info: *const rcl_action_goal_info_t,
) -> bool {
    if !rcl_action_server_is_valid(action_server) {
        return false;
    }
    check_arg!(goal_info, false);
    let server = (*action_server).r#impl;
    let mut existing = rcl_action_goal_info_t::ZERO;
    for index in 0..(*server).num_goal_handles {
        let goal_handle = *(*server).goal_handles.add(index);
        if rcl_action_goal_handle_get_info(goal_handle, &mut existing) != RCL_RET_OK {
            return false;
        }
        if existing.goal_id == (*goal_info).goal_id {
            return true;
        }
    }
    false
}

macro_rules! server_is_valid {
    ($function:ident, $publisher_is_valid:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_server: *const rcl_action_server_t,
        ) -> bool {
            check_null_msg!(action_server, c"action server pointer is invalid", false);
            let server = (*action_server).r#impl;
            check_null_msg!(server, c"action server implementation is invalid", false);
            check_entity!(rcl_service_is_valid, (*server).goal_service, c"goal service is invalid");
            check_entity!(
                rcl_service_is_valid,
                (*server).cancel_service,
                c"cancel service is invalid"
            );
            check_entity!(
                rcl_service_is_valid,
                (*server).result_service,
                c"result service is invalid"
            );
            check_entity!(
                $publisher_is_valid,
                (*server).feedback_publisher,
                c"feedback publisher is invalid"
            );
            check_entity!(
                $publisher_is_valid,
                (*server).status_publisher,
                c"status publisher is invalid"
            );
            true
        }
    };
}

server_is_valid!(rcl_action_server_is_valid, rcl_publisher_is_valid);
server_is_valid!(rcl_action_server_is_valid_except_context, rcl_publisher_is_valid_except_context);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_wait_set_add_action_server(
    wait_set: *mut rcl_wait_set_t,
    action_server: *const rcl_action_server_t,
    service_index: *mut usize,
) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_WAIT_SET_INVALID);
    if !rcl_action_server_is_valid_except_context(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    let server = (*action_server).r#impl;
    macro_rules! add {
        ($add:ident, $entity:ident, $index:ident) => {
            try_ret!($add(wait_set, &raw const (*server).$entity, &raw mut (*server).$index))
        };
    }
    add!(rcl_wait_set_add_service, goal_service, wait_set_goal_service_index);
    add!(rcl_wait_set_add_service, cancel_service, wait_set_cancel_service_index);
    add!(rcl_wait_set_add_service, result_service, wait_set_result_service_index);
    add!(rcl_wait_set_add_timer, expire_timer, wait_set_expire_timer_index);
    if !service_index.is_null() {
        *service_index = (*server).wait_set_goal_service_index;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_wait_set_get_num_entities(
    action_server: *const rcl_action_server_t,
    num_subscriptions: *mut usize,
    num_guard_conditions: *mut usize,
    num_timers: *mut usize,
    num_clients: *mut usize,
    num_services: *mut usize,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid_except_context(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    check_arg!(num_subscriptions, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_guard_conditions, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_timers, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_clients, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_services, RCL_RET_INVALID_ARGUMENT);
    *num_subscriptions = 0;
    *num_guard_conditions = 0;
    *num_timers = 1;
    *num_clients = 0;
    *num_services = 3;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_wait_set_get_entities_ready(
    wait_set: *const rcl_wait_set_t,
    action_server: *const rcl_action_server_t,
    is_goal_request_ready: *mut bool,
    is_cancel_request_ready: *mut bool,
    is_result_request_ready: *mut bool,
    is_goal_expired: *mut bool,
) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_WAIT_SET_INVALID);
    if !rcl_action_server_is_valid_except_context(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    check_arg!(is_goal_request_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_cancel_request_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_result_request_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_goal_expired, RCL_RET_INVALID_ARGUMENT);

    let server = (*action_server).r#impl;
    let wait_set = &*wait_set;
    // 上流は範囲を確かめない。この wait set に入れていないサーバでは配列の外を読む。
    let is_ready = |service: *const rcl_service_t, index: usize| {
        index < wait_set.size_of_services && *wait_set.services.add(index) == service
    };
    *is_goal_request_ready =
        is_ready(&raw const (*server).goal_service, (*server).wait_set_goal_service_index);
    *is_cancel_request_ready =
        is_ready(&raw const (*server).cancel_service, (*server).wait_set_cancel_service_index);
    *is_result_request_ready =
        is_ready(&raw const (*server).result_service, (*server).wait_set_result_service_index);
    let timer_index = (*server).wait_set_expire_timer_index;
    *is_goal_expired = timer_index < wait_set.size_of_timers
        && *wait_set.timers.add(timer_index) == &raw const (*server).expire_timer;
    RCL_RET_OK
}

macro_rules! set_service_callback {
    ($function:ident, $service:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_server: *const rcl_action_server_t,
            callback: rcl_event_callback_t,
            user_data: *const c_void,
        ) -> rcl_ret_t {
            if !rcl_action_server_is_valid_except_context(action_server) {
                return RCL_RET_ACTION_SERVER_INVALID;
            }
            let service = &raw const (*(*action_server).r#impl).$service;
            rcl_service_set_on_new_request_callback(service, callback, user_data)
        }
    };
}

set_service_callback!(rcl_action_server_set_goal_service_callback, goal_service);
set_service_callback!(rcl_action_server_set_cancel_service_callback, cancel_service);
set_service_callback!(rcl_action_server_set_result_service_callback, result_service);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_configure_action_introspection(
    action_server: *mut rcl_action_server_t,
    node: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    type_support: *const rosidl_action_type_support_t,
    publisher_options: rcl_publisher_options_t,
    introspection_state: rcl_service_introspection_state_t,
) -> rcl_ret_t {
    if !rcl_action_server_is_valid_except_context(action_server) {
        return RCL_RET_ACTION_SERVER_INVALID;
    }
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    let server = (*action_server).r#impl;
    for (service, service_type) in [
        (&raw mut (*server).goal_service, (*type_support).goal_service_type_support),
        (&raw mut (*server).cancel_service, (*type_support).cancel_service_type_support),
        (&raw mut (*server).result_service, (*type_support).result_service_type_support),
    ] {
        if rcl_service_configure_service_introspection(
            service,
            node,
            clock,
            service_type,
            publisher_options,
            introspection_state,
        ) != RCL_RET_OK
        {
            return RCL_RET_ERROR;
        }
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_set_expired_event_callback(
    action_server: *const rcl_action_server_t,
    callback: rcl_event_callback_t,
    user_data: *const c_void,
) -> rcl_ret_t {
    check_arg!(action_server, RCL_RET_INVALID_ARGUMENT);
    let server = (*action_server).r#impl;
    check_null_msg!(
        server,
        c"action server implementation is invalid",
        RCL_RET_ACTION_SERVER_INVALID
    );
    let expire_callback = &raw mut (*server).goal_expire_callback;
    expire_callback.write(rcl_event_callback_with_data_t { callback, user_data });
    rcl_timer_exchange_callback_data(&raw mut (*server).expire_timer, expire_callback as usize);
    RCL_RET_OK
}

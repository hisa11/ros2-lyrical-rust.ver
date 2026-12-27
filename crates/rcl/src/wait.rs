//! `rcl/wait.h`
use core::ffi::{CStr, c_void};
use core::ptr::{null, null_mut};
use core::slice::from_raw_parts_mut;
use core::sync::atomic::{AtomicU32, Ordering};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, set_error_fmt};

use crate::util::expect_error_is_set;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_wait_set() -> rcl_wait_set_t {
    // SAFETY: 全メンバーが整数か生ポインタなので、全ビット0が有効な値になる。
    unsafe { core::mem::zeroed() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_is_valid(wait_set: *const rcl_wait_set_t) -> bool {
    !wait_set.is_null() && !(*wait_set).r#impl.is_null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_init(
    wait_set: *mut rcl_wait_set_t,
    number_of_subscriptions: usize,
    number_of_guard_conditions: usize,
    number_of_timers: usize,
    number_of_clients: usize,
    number_of_services: usize,
    number_of_events: usize,
    context: *mut rcl_context_t,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    debug!(rcl_wait_set_init,
        c"Initializing wait set with '%zu' subscriptions, '%zu' guard conditions, '%zu' timers, '%zu' clients, '%zu' services",
        number_of_subscriptions,
        number_of_guard_conditions,
        number_of_timers,
        number_of_clients,
        number_of_services
    );
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(wait_set, RCL_RET_INVALID_ARGUMENT);
    if rcl_wait_set_is_valid(wait_set) {
        set_error!(c"wait_set already initialized, or memory was uninitialized.");
        return RCL_RET_ALREADY_INIT;
    }
    check_arg!(context, RCL_RET_INVALID_ARGUMENT);
    if !rcl_context_is_valid(context) {
        set_error!(
            c"the given context is not valid, either rcl_init() was not called or rcl_shutdown() was called."
        );
        return RCL_RET_NOT_INIT;
    }
    let implementation: *mut rcl_wait_set_impl_t =
        allocator.zalloc(1, size_of::<rcl_wait_set_impl_t>()).cast();
    (*wait_set).r#impl = implementation;
    check_null_msg!(implementation, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    (*implementation).context = context;
    (*implementation).allocator = allocator;

    // 1つのサブスクリプションはメッセージとイベントの2つを待つことがある。
    let conditions = number_of_subscriptions
        .saturating_mul(2)
        .saturating_add(number_of_guard_conditions)
        .saturating_add(number_of_clients)
        .saturating_add(number_of_services)
        .saturating_add(number_of_events);
    let rmw_context = &raw mut (*(*context).r#impl).rmw_context;
    let rmw_wait_set = rmw_create_wait_set(rmw_context, conditions);
    (*implementation).rmw_wait_set = rmw_wait_set;
    let mut result = RCL_RET_BAD_ALLOC;
    if !rmw_wait_set.is_null() {
        result = rcl_wait_set_resize(
            wait_set,
            number_of_subscriptions,
            number_of_guard_conditions,
            number_of_timers,
            number_of_clients,
            number_of_services,
            number_of_events,
        );
        if result == RCL_RET_OK {
            return RCL_RET_OK;
        }
        if rmw_destroy_wait_set(rmw_wait_set) != RMW_RET_OK {
            result = RCL_RET_WAIT_SET_INVALID;
        }
    }
    // 途中まで確保できた配列を解放する。大きさ0への変更は失敗しない。
    rcl_wait_set_resize(wait_set, 0, 0, 0, 0, 0, 0);
    allocator.free(implementation.cast());
    (*wait_set).r#impl = null_mut();
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_fini(wait_set: *mut rcl_wait_set_t) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_INVALID_ARGUMENT);
    if !rcl_wait_set_is_valid(wait_set) {
        return RCL_RET_OK;
    }
    let implementation = (*wait_set).r#impl;
    let allocator = (*implementation).allocator;
    let mut result = RCL_RET_OK;
    if rmw_destroy_wait_set((*implementation).rmw_wait_set) != RMW_RET_OK {
        forward_error!();
        result = RCL_RET_WAIT_SET_INVALID;
    }
    let resized = rcl_wait_set_resize(wait_set, 0, 0, 0, 0, 0, 0);
    if result == RCL_RET_OK {
        result = resized;
    }
    allocator.free(implementation.cast());
    (*wait_set).r#impl = null_mut();
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_get_allocator(
    wait_set: *const rcl_wait_set_t,
    allocator: *mut rcl_allocator_t,
) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_INVALID_ARGUMENT);
    if !rcl_wait_set_is_valid(wait_set) {
        set_error!(c"wait set is invalid");
        return RCL_RET_WAIT_SET_INVALID;
    }
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    *allocator = (*(*wait_set).r#impl).allocator;
    RCL_RET_OK
}

/// `rcl_wait_set_add_*` の共通部分。引数を調べて `wait_set` に足し、入れた位置を返す。
macro_rules! add {
    ($wait_set:ident, $entity:ident, $index:ident, $full:expr,
     $entities:ident, $size:ident, $count:ident) => {{
        check_arg!($wait_set, RCL_RET_INVALID_ARGUMENT);
        let implementation = (*$wait_set).r#impl;
        check_null_msg!(implementation, c"wait set is invalid", RCL_RET_WAIT_SET_INVALID);
        check_arg!($entity, RCL_RET_INVALID_ARGUMENT);
        let current = (*implementation).$count;
        if current >= (*$wait_set).$size {
            set_error!($full);
            return RCL_RET_WAIT_SET_FULL;
        }
        (*implementation).$count = current + 1;
        *(*$wait_set).$entities.add(current) = $entity;
        if !$index.is_null() {
            *$index = current;
        }
        current
    }};
}

/// rmw に渡す配列の `$current` 番目に、`$handle` の `data` を入れる。
macro_rules! add_rmw {
    ($slots:expr, $current:expr, $handle:expr) => {{
        let handle = $handle;
        if handle.is_null() {
            forward_error!();
            return RCL_RET_ERROR;
        }
        *$slots.add($current) = (*handle).data;
    }};
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_add_subscription(
    wait_set: *mut rcl_wait_set_t,
    subscription: *const rcl_subscription_t,
    index: *mut usize,
) -> rcl_ret_t {
    let current = add!(
        wait_set,
        subscription,
        index,
        c"subscriptions set is full",
        subscriptions,
        size_of_subscriptions,
        subscription_index
    );
    let rmw = &raw mut (*(*wait_set).r#impl).rmw_subscriptions;
    add_rmw!((*rmw).subscribers, current, rcl_subscription_get_rmw_handle(subscription));
    (*rmw).subscriber_count += 1;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_add_guard_condition(
    wait_set: *mut rcl_wait_set_t,
    guard_condition: *const rcl_guard_condition_t,
    index: *mut usize,
) -> rcl_ret_t {
    let current = add!(
        wait_set,
        guard_condition,
        index,
        c"guard_conditions set is full",
        guard_conditions,
        size_of_guard_conditions,
        guard_condition_index
    );
    let rmw = &raw mut (*(*wait_set).r#impl).rmw_guard_conditions;
    let handle = rcl_guard_condition_get_rmw_handle(guard_condition);
    add_rmw!((*rmw).guard_conditions, current, handle);
    (*rmw).guard_condition_count += 1;
    RCL_RET_OK
}

/// タイマーが持つ guard condition は、rmw の配列の後ろ（`size_of_guard_conditions` 以降）に置く。
/// `rcl_wait` が前に詰めて `guard_condition_count` に数える。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_add_timer(
    wait_set: *mut rcl_wait_set_t,
    timer: *const rcl_timer_t,
    index: *mut usize,
) -> rcl_ret_t {
    let current =
        add!(wait_set, timer, index, c"timers set is full", timers, size_of_timers, timer_index);
    let guard_condition = rcl_timer_get_guard_condition(timer);
    if !guard_condition.is_null() {
        let rmw = &raw mut (*(*wait_set).r#impl).rmw_guard_conditions;
        let slot = (*wait_set).size_of_guard_conditions + current;
        let handle = rcl_guard_condition_get_rmw_handle(guard_condition);
        add_rmw!((*rmw).guard_conditions, slot, handle);
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_add_client(
    wait_set: *mut rcl_wait_set_t,
    client: *const rcl_client_t,
    index: *mut usize,
) -> rcl_ret_t {
    let current = add!(
        wait_set,
        client,
        index,
        c"clients set is full",
        clients,
        size_of_clients,
        client_index
    );
    let rmw = &raw mut (*(*wait_set).r#impl).rmw_clients;
    add_rmw!((*rmw).clients, current, rcl_client_get_rmw_handle(client));
    (*rmw).client_count += 1;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_add_service(
    wait_set: *mut rcl_wait_set_t,
    service: *const rcl_service_t,
    index: *mut usize,
) -> rcl_ret_t {
    let current = add!(
        wait_set,
        service,
        index,
        c"services set is full",
        services,
        size_of_services,
        service_index
    );
    let rmw = &raw mut (*(*wait_set).r#impl).rmw_services;
    add_rmw!((*rmw).services, current, rcl_service_get_rmw_handle(service));
    (*rmw).service_count += 1;
    RCL_RET_OK
}

/// イベントだけは `data` ではなく `rmw_event_t` そのものを渡す。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_add_event(
    wait_set: *mut rcl_wait_set_t,
    event: *const rcl_event_t,
    index: *mut usize,
) -> rcl_ret_t {
    let current =
        add!(wait_set, event, index, c"events set is full", events, size_of_events, event_index);
    let rmw = &raw mut (*(*wait_set).r#impl).rmw_events;
    let handle = rcl_event_get_rmw_handle(event);
    if handle.is_null() {
        forward_error!();
        return RCL_RET_ERROR;
    }
    *(*rmw).events.add(current) = handle.cast();
    (*rmw).event_count += 1;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_clear(wait_set: *mut rcl_wait_set_t) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*wait_set).r#impl;
    check_null_msg!(implementation, c"wait_set->impl argument is null", RCL_RET_WAIT_SET_INVALID);
    macro_rules! clear {
        ($entities:ident, $size:ident, $index:ident) => {
            if !(*wait_set).$entities.is_null() {
                (*wait_set).$entities.write_bytes(0, (*wait_set).$size);
                (*implementation).$index = 0;
            }
        };
        ($rmw:ident.$slots:ident, $count:ident, $size:expr) => {
            if !(*implementation).$rmw.$slots.is_null() {
                (*implementation).$rmw.$slots.write_bytes(0, $size);
                (*implementation).$rmw.$count = 0;
            }
        };
    }
    clear!(subscriptions, size_of_subscriptions, subscription_index);
    clear!(guard_conditions, size_of_guard_conditions, guard_condition_index);
    clear!(clients, size_of_clients, client_index);
    clear!(services, size_of_services, service_index);
    clear!(events, size_of_events, event_index);
    clear!(timers, size_of_timers, timer_index);
    clear!(rmw_subscriptions.subscribers, subscriber_count, (*wait_set).size_of_subscriptions);
    clear!(
        rmw_guard_conditions.guard_conditions,
        guard_condition_count,
        (*wait_set).size_of_guard_conditions + (*wait_set).size_of_timers
    );
    clear!(rmw_clients.clients, client_count, (*wait_set).size_of_clients);
    clear!(rmw_services.services, service_count, (*wait_set).size_of_services);
    clear!(rmw_events.events, event_count, (*wait_set).size_of_events);
    RCL_RET_OK
}

/// ポインタの配列を `size` 個に変えて0で埋める。`size` が0なら解放する。
/// 確保に失敗したら、元の配列も解放して `*slots` を null にし、false を返す。
unsafe fn resize<T>(allocator: &rcl_allocator_t, slots: *mut *mut *mut T, size: usize) -> bool {
    let current = *slots;
    if size == 0 {
        if !current.is_null() {
            allocator.free(current.cast());
            *slots = null_mut();
        }
        return true;
    }
    let bytes = size.saturating_mul(size_of::<*mut T>());
    let resized: *mut *mut T = allocator.realloc(current.cast(), bytes).cast();
    *slots = resized;
    if resized.is_null() {
        allocator.free(current.cast());
        set_error!(c"allocating memory failed");
        return false;
    }
    resized.write_bytes(0, size);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait_set_resize(
    wait_set: *mut rcl_wait_set_t,
    subscriptions_size: usize,
    guard_conditions_size: usize,
    timers_size: usize,
    clients_size: usize,
    services_size: usize,
    events_size: usize,
) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*wait_set).r#impl;
    check_null_msg!(implementation, c"wait_set->impl argument is null", RCL_RET_WAIT_SET_INVALID);
    let allocator = (*implementation).allocator;

    // rcl 側と rmw 側で同じ長さの配列を2本持つ種類。
    macro_rules! resize_pair {
        ($entities:ident, $size:ident, $index:ident, $rmw:ident.$slots:ident, $count:ident, $new:expr) => {{
            (*wait_set).$size = 0;
            (*implementation).$index = 0;
            (*implementation).$rmw.$count = 0;
            let entities = (&raw mut (*wait_set).$entities).cast::<*mut *mut c_void>();
            if !resize(&allocator, entities, $new) {
                return RCL_RET_BAD_ALLOC;
            }
            if !resize(&allocator, &raw mut (*implementation).$rmw.$slots, $new) {
                allocator.free((*entities).cast());
                *entities = null_mut();
                return RCL_RET_BAD_ALLOC;
            }
            (*wait_set).$size = $new;
        }};
    }
    resize_pair!(
        subscriptions,
        size_of_subscriptions,
        subscription_index,
        rmw_subscriptions.subscribers,
        subscriber_count,
        subscriptions_size
    );

    // rmw 側の guard condition は、タイマーが持つ分を足した長さ。
    (*wait_set).size_of_guard_conditions = 0;
    (*wait_set).size_of_timers = 0;
    (*implementation).guard_condition_index = 0;
    (*implementation).timer_index = 0;
    (*implementation).rmw_guard_conditions.guard_condition_count = 0;
    let guard_conditions = (&raw mut (*wait_set).guard_conditions).cast::<*mut *mut c_void>();
    let timers = (&raw mut (*wait_set).timers).cast::<*mut *mut c_void>();
    if !resize(&allocator, guard_conditions, guard_conditions_size) {
        return RCL_RET_BAD_ALLOC;
    }
    if !resize(
        &allocator,
        &raw mut (*implementation).rmw_guard_conditions.guard_conditions,
        guard_conditions_size.saturating_add(timers_size),
    ) {
        for entities in [guard_conditions, timers] {
            allocator.free((*entities).cast());
            *entities = null_mut();
        }
        return RCL_RET_BAD_ALLOC;
    }
    (*wait_set).size_of_guard_conditions = guard_conditions_size;
    if !resize(&allocator, timers, timers_size) {
        return RCL_RET_BAD_ALLOC;
    }
    (*wait_set).size_of_timers = timers_size;

    resize_pair!(
        clients,
        size_of_clients,
        client_index,
        rmw_clients.clients,
        client_count,
        clients_size
    );
    resize_pair!(
        services,
        size_of_services,
        service_index,
        rmw_services.services,
        service_count,
        services_size
    );
    resize_pair!(events, size_of_events, event_index, rmw_events.events, event_count, events_size);
    RCL_RET_OK
}

/// 長さ0（null のことがある）でも使えるスライス。
unsafe fn slice<'a, T>(data: *mut T, length: usize) -> &'a mut [T] {
    if length == 0 { &mut [] } else { from_raw_parts_mut(data, length) }
}

/// 同じエンティティが2回入っていないか、`impl` で比べる（外側の構造体は利用者が写せる）。
/// `mark` は今回の番号を書き、既に書かれていたら true を返す。
unsafe fn has_duplicate<T, I>(
    entities: &[*const T],
    implementation: impl Fn(*const T) -> *mut I,
    mark: impl Fn(*mut I) -> bool,
) -> bool {
    let implementations =
        || entities.iter().filter(|entity| !entity.is_null()).map(|&entity| implementation(entity));
    implementations().enumerate().any(|(index, current)| {
        // 番号は一巡しうるので、当たったときだけ実際に探して確かめる。
        mark(current) && implementations().take(index).any(|earlier| earlier == current)
    })
}

/// rmw が null にした（準備ができていない）ものを rcl 側でも null にする。
unsafe fn clear_unready<T>(entities: *mut *const T, slots: *mut *mut c_void, size: usize) {
    for (entity, slot) in slice(entities, size).iter_mut().zip(slice(slots, size)) {
        *entity = if slot.is_null() { null() } else { *entity };
    }
}

/// 何 ns 待つか。`None` は期限なし。`timers` のうち止められているものは null にする。
unsafe fn wait_duration(
    timers: &mut [*const rcl_timer_t],
    timeout: i64,
) -> Result<Option<i64>, rcl_ret_t> {
    if timeout == 0 {
        return Ok(Some(0));
    }
    // 時計の種類ごとに、最も早い予定時刻とその時計。
    let mut earliest = [(i64::MAX, null_mut::<rcl_clock_t>()); RCL_STEADY_TIME as usize + 1];
    for slot in timers.iter_mut().filter(|timer| !timer.is_null()) {
        let timer = *slot;
        let mut clock = null_mut();
        let ret = rcl_timer_clock(timer, &mut clock);
        if ret != RCL_RET_OK {
            expect_error_is_set(ret);
            return Err(RCL_RET_ERROR);
        }
        if (*clock).r#type == RCL_ROS_TIME {
            let mut overridden = false;
            let ret = rcl_is_enabled_ros_time_override(clock, &mut overridden);
            if ret != RCL_RET_OK {
                expect_error_is_set(ret);
                return Err(RCL_RET_ERROR);
            }
            if overridden {
                let mut ready = false;
                let ret = rcl_timer_is_ready(timer, &mut ready);
                if ret != RCL_RET_OK {
                    expect_error_is_set(ret);
                    return Err(RCL_RET_ERROR);
                }
                if ready {
                    return Ok(Some(0));
                }
                // 上書きされた時刻では待ち時間を計算できない。時刻が進めばタイマーの
                // guard condition が起こしてくれる。
                continue;
            }
        }
        let mut next_call_time = i64::MAX;
        match rcl_timer_get_next_call_time(timer, &mut next_call_time) {
            RCL_RET_OK => {}
            RCL_RET_TIMER_CANCELED => {
                *slot = null();
                continue;
            }
            ret => {
                expect_error_is_set(ret);
                return Err(ret);
            }
        }
        let Some(entry) = earliest.get_mut((*clock).r#type as usize) else {
            set_error!(c"timer has a clock of an unknown type");
            return Err(RCL_RET_ERROR);
        };
        if next_call_time < entry.0 {
            *entry = (next_call_time, clock);
        }
    }

    let mut duration = (timeout > 0).then_some(timeout);
    for (next_call_time, clock) in earliest {
        if clock.is_null() {
            continue;
        }
        let mut now = 0;
        let ret = rcl_clock_get_now(clock, &mut now);
        if ret != RCL_RET_OK {
            expect_error_is_set(ret);
            return Err(ret);
        }
        let remaining = next_call_time.saturating_sub(now).max(0);
        duration = Some(duration.map_or(remaining, |duration| duration.min(remaining)));
    }
    Ok(duration)
}

/// 呼ぶ時刻になっていないタイマーを null にする。残ったものがあれば true。
/// 同じ時計のタイマーが続くあいだは、時刻を1回だけ取る。
unsafe fn keep_ready_timers(timers: &mut [*const rcl_timer_t]) -> Result<bool, rcl_ret_t> {
    let mut clock = null_mut();
    let mut now = 0;
    let mut any = false;
    for slot in timers.iter_mut().filter(|timer| !timer.is_null()) {
        let timer = &*(**slot).r#impl;
        if !timer.canceled.load(Ordering::SeqCst) {
            if timer.clock != clock {
                let ret = rcl_clock_get_now(timer.clock, &mut now);
                if ret != RCL_RET_OK {
                    expect_error_is_set(ret);
                    return Err(ret);
                }
                clock = timer.clock;
            }
            if timer.next_call_time.load(Ordering::SeqCst) <= now {
                any = true;
                continue;
            }
        }
        *slot = null();
    }
    Ok(any)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_wait(wait_set: *mut rcl_wait_set_t, timeout: i64) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_INVALID_ARGUMENT);
    if !rcl_wait_set_is_valid(wait_set) {
        set_error!(c"wait set is invalid");
        return RCL_RET_WAIT_SET_INVALID;
    }
    let set = &*wait_set;
    if set.size_of_subscriptions == 0
        && set.size_of_guard_conditions == 0
        && set.size_of_timers == 0
        && set.size_of_clients == 0
        && set.size_of_services == 0
        && set.size_of_events == 0
    {
        set_error!(c"wait set is empty");
        return RCL_RET_WAIT_SET_EMPTY;
    }

    static WAITS: AtomicU32 = AtomicU32::new(1);
    let wait = WAITS.fetch_add(1, Ordering::Relaxed);
    macro_rules! check_duplicate {
        ($entities:ident, $size:ident, $message:expr) => {
            if has_duplicate(
                slice(set.$entities, set.$size),
                |entity| (*entity).r#impl,
                |implementation| (*implementation).wait_mark.mark(wait),
            ) {
                const MESSAGE: &CStr = $message;
                set_error!(MESSAGE);
                return RCL_RET_WAIT_SET_INVALID;
            }
        };
    }
    check_duplicate!(
        clients,
        size_of_clients,
        c"Entitiy of type client added multiple times to waitset."
    );
    check_duplicate!(
        guard_conditions,
        size_of_guard_conditions,
        c"Entitiy of type guard_condition added multiple times to waitset."
    );
    check_duplicate!(
        services,
        size_of_services,
        c"Entitiy of type service added multiple times to waitset."
    );
    check_duplicate!(
        subscriptions,
        size_of_subscriptions,
        c"Entitiy of type subscription added multiple times to waitset."
    );
    check_duplicate!(
        timers,
        size_of_timers,
        c"Entitiy of type timer added multiple times to waitset."
    );

    let implementation = set.r#impl;
    let timers = slice(set.timers, (*implementation).timer_index);

    // タイマーの guard condition を、追加済みのものの直後に詰める。
    let rmw_guard_conditions = &raw mut (*implementation).rmw_guard_conditions;
    let capacity = set.size_of_guard_conditions + set.size_of_timers;
    let slots = slice((*rmw_guard_conditions).guard_conditions, capacity);
    for (index, _) in timers.iter().enumerate().filter(|(_, timer)| !timer.is_null()) {
        let slot = slots.get(set.size_of_guard_conditions + index).copied().unwrap_or(null_mut());
        // rcl_wait_set_clear を挟まずに繰り返し待つと、個数が容量に達することがある。
        let count = (*rmw_guard_conditions).guard_condition_count;
        if !slot.is_null()
            && let Some(free) = slots.get_mut(count)
        {
            *free = slot;
            (*rmw_guard_conditions).guard_condition_count = count + 1;
        }
    }

    let duration = match wait_duration(timers, timeout) {
        Ok(duration) => duration,
        Err(ret) => return ret,
    };
    let duration = duration.map(|duration| rmw_time_t {
        sec: (duration / 1_000_000_000) as u64,
        nsec: (duration % 1_000_000_000) as u64,
    });
    let wait_ret = rmw_wait(
        &raw mut (*implementation).rmw_subscriptions,
        rmw_guard_conditions,
        &raw mut (*implementation).rmw_services,
        &raw mut (*implementation).rmw_clients,
        &raw mut (*implementation).rmw_events,
        (*implementation).rmw_wait_set,
        duration.as_ref().map_or(null(), |duration| duration),
    );

    let any_timer_is_ready = match keep_ready_timers(timers) {
        Ok(any) => any,
        Err(ret) => return ret,
    };
    if wait_ret != RMW_RET_OK && wait_ret != RMW_RET_TIMEOUT {
        let message = rcutils_get_error_string();
        set_error_fmt!(c"Error from rmw_wait(): %d %s", wait_ret, message.str.as_ptr());
        return RCL_RET_ERROR;
    }

    let rmw = &*implementation;
    clear_unready(set.subscriptions, rmw.rmw_subscriptions.subscribers, set.size_of_subscriptions);
    clear_unready(
        set.guard_conditions,
        rmw.rmw_guard_conditions.guard_conditions,
        set.size_of_guard_conditions,
    );
    clear_unready(set.clients, rmw.rmw_clients.clients, set.size_of_clients);
    clear_unready(set.services, rmw.rmw_services.services, set.size_of_services);
    clear_unready(set.events, rmw.rmw_events.events, set.size_of_events);

    if wait_ret == RMW_RET_TIMEOUT && !any_timer_is_ready {
        return RCL_RET_TIMEOUT;
    }
    RCL_RET_OK
}

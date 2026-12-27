//! `rcl/logging_rosout.h`
//!
//! ロガー名からノードのパブリッシャを引く表を持ち、ログを `/rosout` へ流す。
//!
//! 上流は表を無防備なグローバル変数に置き、呼び出し側（rclcpp / rclpy）が全体を1つの mutex で囲むことを
//! 前提にしている。ここでは囲まれていなくても壊れないよう、表をロックの中に置く。
//!
//! パブリッシャを作る・使う・破棄する間はロックを離す。どれもログを出し、同じハンドラに戻りうるため。
//! 代わりに `State::in_use` か `State::finalizing` に書いておき、破棄する側は使い終わるのを待つ。
//!
//! どの列も、伸ばすのは失敗を返せる所だけ。動いている最中にメモリが足りなくなっても、止まらずに続ける。
use core::ffi::{CStr, VaList, c_char, c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr::{null, null_mut};
use std::collections::TryReserveError;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use ros2_abi::interfaces::*;
use ros2_abi::libc::{pthread_self, pthread_t};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_arg, check_null_msg, log_named, set_error, set_error_fmt};

use crate::util::{LineStorage, OwnedString, line_buffer, report_failure};

/// ロガー名の表の値。子ロガーは親と同じ値を持つ。キーの文字列は、ノードか `Sublogger` のもの。
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    node: *mut rcl_node_t,
    publisher: rcl_publisher_t,
}

/// 子ロガーの表の値。`name` は両方の表のキーを兼ねる。
#[repr(C)]
#[derive(Clone, Copy)]
struct Sublogger {
    name: *mut c_char,
    count: u64,
}

struct State {
    initialized: bool,
    loggers: rcutils_hash_map_t,
    subloggers: rcutils_hash_map_t,
    allocator: rcl_allocator_t,
    /// 表から外れたが、まだ破棄していないパブリッシャ。同じロガー名の別のノードが先に終わると残る。
    /// 持ち主のノードが終わるときに破棄する。
    orphans: Vec<Entry>,
    /// ログを出している最中のパブリッシャ（`impl`）。複数のスレッドが使っていれば、その数だけ入る。
    in_use: Vec<Use>,
    /// パブリッシャを破棄している最中のノード。
    finalizing: Vec<Use>,
    /// 登録してから、破棄し終わるまでのパブリッシャの数。
    /// `orphans` と `finalizing` にはこの数を超えて入らないので、登録のときに場所を取っておけば、
    /// 失敗を返せない破棄の途中で確保せずに済む。
    publishers: usize,
}

/// 同時にログを出すスレッドの数。超えたら伸ばす。
const EXPECTED_LOGGING_THREADS: usize = 16;

#[derive(Clone, Copy, PartialEq)]
struct Use {
    target: usize,
    thread: pthread_t,
}

impl Use {
    fn by_this_thread(target: usize) -> Self {
        // SAFETY: 前提は無い。
        Self { target, thread: unsafe { pthread_self() } }
    }
}
// SAFETY: 指す先は、ロックの中か、`in_use` か `finalizing` に書いてある間だけ触る。
unsafe impl Send for State {}

static STATE: Mutex<State> = Mutex::new(State {
    initialized: false,
    loggers: rcutils_hash_map_t { r#impl: null_mut() },
    subloggers: rcutils_hash_map_t { r#impl: null_mut() },
    allocator: rcutils_allocator_t::ZERO,
    orphans: Vec::new(),
    in_use: Vec::new(),
    finalizing: Vec::new(),
    publishers: 0,
});
/// `in_use` か `finalizing` が減った。
static RELEASED: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `fork` の間だけ持つロック。中身は、ロックを持っているスレッドだけが触る。
static FORKING: crate::util::HeldWhileForking<MutexGuard<'static, State>> =
    crate::util::HeldWhileForking::new();

/// `fork` を呼んだスレッドで、順に `before_fork`、親と子で `after_fork` を呼ぶ。
pub fn before_fork() {
    // SAFETY: 渡すのは、このロックそのもの。
    unsafe { FORKING.hold(lock()) }
}

pub unsafe fn after_fork(in_child: bool) {
    let Some(mut state) = FORKING.take() else { return };
    if in_child {
        // ほかのスレッドは子にいないので、使い終わることがない。
        let this_thread = pthread_self();
        state.in_use.retain(|used| used.thread == this_thread);
        state.finalizing.retain(|used| used.thread == this_thread);
    }
}

/// `target` を使っている他のスレッドが無くなるまで待つ。その間はロックを離す。
///
/// 自分が使っている分は待たない。`/rosout` へ送る途中でここへ来た場合で、待っても終わらない。
fn wait_unused(mut state: MutexGuard<'static, State>, target: usize) -> MutexGuard<'static, State> {
    let own = Use::by_this_thread(target);
    let others = |used: &Use| used.target == target && *used != own;
    while state.in_use.iter().chain(&state.finalizing).any(others) {
        state = RELEASED.wait(state).unwrap_or_else(PoisonError::into_inner);
    }
    state
}

/// 値の型は、表を作ったときの大きさと一致していること。
unsafe fn get<T>(map: &rcutils_hash_map_t, name: *const c_char) -> Result<T, rcutils_ret_t> {
    let mut value = MaybeUninit::<T>::uninit();
    let ret = rcutils_hash_map_get(map, (&raw const name).cast(), value.as_mut_ptr().cast());
    if ret == RCUTILS_RET_OK { Ok(value.assume_init()) } else { Err(ret) }
}

unsafe fn set<T>(map: &mut rcutils_hash_map_t, name: *const c_char, value: &T) -> rcutils_ret_t {
    rcutils_hash_map_set(map, (&raw const name).cast(), (&raw const *value).cast())
}

unsafe fn unset(map: &mut rcutils_hash_map_t, name: *const c_char) -> rcutils_ret_t {
    rcutils_hash_map_unset(map, (&raw const name).cast())
}

unsafe fn contains(map: &rcutils_hash_map_t, name: *const c_char) -> bool {
    rcutils_hash_map_key_exists(map, (&raw const name).cast())
}

/// `previous` の次の項目。null なら最初の項目。
unsafe fn next<T>(
    map: &rcutils_hash_map_t,
    previous: *const c_char,
) -> Result<(*const c_char, T), rcutils_ret_t> {
    let mut name: *const c_char = null();
    let mut value = MaybeUninit::<T>::uninit();
    let previous_key: *const c_void =
        if previous.is_null() { null() } else { (&raw const previous).cast() };
    let ret = rcutils_hash_map_get_next_key_and_data(
        map,
        previous_key,
        (&raw mut name).cast(),
        value.as_mut_ptr().cast(),
    );
    if ret == RCUTILS_RET_OK { Ok((name, value.assume_init())) } else { Err(ret) }
}

unsafe fn init_map(
    map: &mut rcutils_hash_map_t,
    value_size: usize,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    *map = rcutils_get_zero_initialized_hash_map();
    rcl_convert_rcutils_ret_to_rcl_ret(rcutils_hash_map_init(
        map,
        2,
        size_of::<*const c_char>(),
        value_size,
        Some(rcutils_hash_map_string_hash_func),
        Some(rcutils_hash_map_string_cmp_func),
        allocator,
    ))
}

/// 場所を取ってある列に加える。確保しないので、失敗しない。
fn push_reserved<T>(list: &mut Vec<T>, value: T) {
    debug_assert!(list.len() < list.capacity());
    if list.len() < list.capacity() {
        list.push(value);
    }
}

/// 当てはまるものを1つ取り出す。順番は変わる。
fn take_one<T>(list: &mut Vec<T>, matches: impl FnMut(&T) -> bool) -> Option<T> {
    let position = list.iter().position(matches)?;
    let last = list.pop()?;
    Some(match list.get_mut(position) {
        Some(found) => core::mem::replace(found, last),
        None => last,
    })
}

/// `uses` から、このスレッドの分を1つ外す。
fn release(uses: &mut Vec<Use>, target: usize) {
    let own = Use::by_this_thread(target);
    take_one(uses, |used| *used == own);
    RELEASED.notify_all();
}

impl State {
    /// パブリッシャを1つ登録する前に、破棄するときに要る場所を取っておく。
    fn reserve_for_publisher(&mut self) -> Result<(), TryReserveError> {
        let wanted = self.publishers + 1;
        self.orphans.try_reserve(wanted.saturating_sub(self.orphans.len()))?;
        self.finalizing.try_reserve(wanted.saturating_sub(self.finalizing.len()))
    }

    unsafe fn drop_sublogger(&mut self, name: *const c_char) -> rcutils_ret_t {
        match get::<Sublogger>(&self.subloggers, name) {
            // キーの文字列が消えるので、表から外してから解放する。
            Ok(sublogger) => {
                let ret = unset(&mut self.subloggers, name);
                self.allocator.free(sublogger.name.cast());
                ret
            }
            Err(_) => RCUTILS_RET_OK,
        }
    }

    /// ノードのロガーと、その子ロガーをすべて外す。
    unsafe fn remove_entries(&mut self, node: *mut rcl_node_t) {
        let mut previous = null();
        while let Ok((name, entry)) = next::<Entry>(&self.loggers, previous) {
            if entry.node != node {
                previous = name;
                continue;
            }
            if unset(&mut self.loggers, name) != RCUTILS_RET_OK {
                return;
            }
            // ノード自身のロガー名は子ロガーの表に無いので、何も起きない。
            self.drop_sublogger(name);
            previous = null();
        }
    }

    /// 空になった表を片付ける。
    unsafe fn close(&mut self) -> rcutils_ret_t {
        let ret = rcutils_hash_map_fini(&mut self.loggers);
        if ret != RCUTILS_RET_OK {
            return ret;
        }
        while let Ok((name, _)) = next::<Sublogger>(&self.subloggers, null()) {
            let ret = self.drop_sublogger(name);
            if ret != RCUTILS_RET_OK {
                return ret;
            }
        }
        let ret = rcutils_hash_map_fini(&mut self.subloggers);
        if ret == RCUTILS_RET_OK {
            self.initialized = false;
        }
        ret
    }
}

/// 生きている間は、ノードが破棄されない。RMW の例外が通り抜けても外れる。
struct Finalizing {
    node: usize,
}

impl Finalizing {
    fn start(state: &mut State, node: *mut rcl_node_t) -> Self {
        let node = node as usize;
        // 場所は `reserve_for_publisher` で取ってある。
        push_reserved(&mut state.finalizing, Use::by_this_thread(node));
        Self { node }
    }
}

impl Drop for Finalizing {
    fn drop(&mut self) {
        let mut state = lock();
        release(&mut state.finalizing, self.node);
        state.publishers = state.publishers.saturating_sub(1);
    }
}

/// 表から外したパブリッシャを破棄する。その間はロックを離す。
unsafe fn finalize(
    mut state: MutexGuard<'static, State>,
    mut entry: Entry,
) -> (MutexGuard<'static, State>, rcl_ret_t) {
    // 待っている間にも、表に無いのを見た別のスレッドがノードを解放しうるので、先に書く。
    let finalizing = Finalizing::start(&mut state, entry.node);
    drop(wait_unused(state, entry.publisher.r#impl as usize));
    let ret = rcl_publisher_fini(&mut entry.publisher, entry.node);
    drop(finalizing);
    (lock(), ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_init(
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    let mut state = lock();
    if state.initialized {
        return RCL_RET_OK;
    }
    if state.in_use.try_reserve(EXPECTED_LOGGING_THREADS).is_err() {
        set_error!(c"Failed to allocate memory for the rosout publishers.");
        return RCL_RET_BAD_ALLOC;
    }
    let ret = init_map(&mut state.loggers, size_of::<Entry>(), allocator);
    if ret != RCL_RET_OK {
        return ret;
    }
    let ret = init_map(&mut state.subloggers, size_of::<Sublogger>(), allocator);
    if ret != RCL_RET_OK {
        if rcutils_hash_map_fini(&mut state.loggers) != RCUTILS_RET_OK {
            report_failure(c"Failed to finalize the hash map for logger: ");
        }
        return ret;
    }
    state.allocator = *allocator;
    state.initialized = true;
    RCL_RET_OK
}

/// パブリッシャの破棄に失敗しても、上流と同じく成功を返す（エラー状態には残る）。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_fini() -> rcl_ret_t {
    let mut state = lock();
    // 1つ片付けるたびにロックを離すので、その間に増えた分も含めて無くなるまで繰り返す。
    // 別のスレッドの同じ呼び出しが先に終わることもある。
    while state.initialized {
        let entry = match state.orphans.pop() {
            // 表からは外れている。持ち主が登録し直していれば、そちらは別のパブリッシャ。
            Some(orphan) => orphan,
            None => match next::<Entry>(&state.loggers, null()) {
                Ok((_, entry)) => {
                    state.remove_entries(entry.node);
                    entry
                }
                Err(RCUTILS_RET_HASH_MAP_NO_MORE_ENTRIES) => {
                    return rcl_convert_rcutils_ret_to_rcl_ret(state.close());
                }
                Err(ret) => return rcl_convert_rcutils_ret_to_rcl_ret(ret),
            },
        };
        (state, _) = finalize(state, entry);
    }
    RCL_RET_OK
}

unsafe fn warn_already_registered(node: *const rcl_node_t, logger_name: *const c_char) {
    let mut node_name = rcl_node_get_name(node);
    if node_name.is_null() {
        node_name = c"unknown node".as_ptr();
    }
    log_named!(rcl_logging_rosout_init_publisher_for_node,
        RCUTILS_LOG_SEVERITY_WARN,
        c"rcl.logging_rosout".as_ptr(),
        c"Publisher already registered for node name: '%s'. If this is due to multiple nodes with the same name then all logs for the logger named '%s' will go out over the existing publisher. As soon as any node with that name is destructed it will unregister the publisher, preventing any further logs for that name from being published on the rosout topic.",
        node_name,
        logger_name,
    );
}

/// パブリッシャを表に加える途中。加え終わらなければ、表から外して数を戻す。
///
/// `rcutils_hash_map_set` は項目を入れてから表を伸ばすので、伸ばす途中の例外が通り抜けると項目が残る。
/// 呼び出し側には失敗に見えてノードを捨てるので、残した項目は解放済みのノードを指す。
struct AddingPublisher {
    state: MutexGuard<'static, State>,
    logger_name: *const c_char,
    finished: bool,
}

impl AddingPublisher {
    fn start(mut state: MutexGuard<'static, State>, logger_name: *const c_char) -> Self {
        state.publishers += 1;
        Self { state, logger_name, finished: false }
    }
}

impl Drop for AddingPublisher {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        // SAFETY: 名前はノードのもので、登録が終わるまで生きている。表に無い名前を外しても何も起きない。
        unsafe {
            if unset(&mut self.state.loggers, self.logger_name) != RCUTILS_RET_OK {
                report_failure(c"failed to unset hashmap: ");
            }
        }
        self.state.publishers -= 1;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_init_publisher_for_node(
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    if !lock().initialized {
        return RCL_RET_OK;
    }
    check_arg!(node, RCL_RET_NODE_INVALID);
    let logger_name = rcl_node_get_logger_name(node);
    if logger_name.is_null() {
        return RCL_RET_ERROR;
    }
    let registered = {
        let state = lock();
        if !state.initialized {
            return RCL_RET_OK;
        }
        contains(&state.loggers, logger_name)
    };
    if registered {
        warn_already_registered(node, logger_name);
        return RCL_RET_OK;
    }

    let type_support =
        rosidl_typesupport_c__get_message_type_support_handle__rcl_interfaces__msg__Log();
    let node_options = rcl_node_get_options(node);
    check_null_msg!(node_options, c"Node options was null.", RCL_RET_ERROR);
    let mut options = rcl_publisher_get_default_options();
    options.qos = (*node_options).rosout_qos;
    options.allocator = (*node_options).allocator;
    let mut entry = Entry { node, publisher: rcl_get_zero_initialized_publisher() };
    let ret =
        rcl_publisher_init(&mut entry.publisher, node, type_support, c"/rosout".as_ptr(), &options);
    if ret != RCL_RET_OK {
        return ret;
    }

    let mut state = lock();
    // 作っている間に状況が変わっていたら、このパブリッシャは使わない。
    let finished = !state.initialized;
    let overtaken = !finished && contains(&state.loggers, logger_name);
    let ret = if finished || overtaken {
        drop(state);
        RCUTILS_RET_OK
    } else if state.reserve_for_publisher().is_err() {
        drop(state);
        RCUTILS_RET_BAD_ALLOC
    } else {
        let mut adding = AddingPublisher::start(state, logger_name);
        let ret = set(&mut adding.state.loggers, logger_name, &entry);
        adding.finished = ret == RCUTILS_RET_OK;
        ret
    };
    if ret != RCUTILS_RET_OK {
        set_error!(c"Failed to add publisher to map.");
    }
    if finished || overtaken || ret != RCUTILS_RET_OK {
        // 追加の失敗のほうを返すので、破棄の結果は見ない。
        rcl_publisher_fini(&mut entry.publisher, node);
    }
    if overtaken {
        warn_already_registered(node, logger_name);
    }
    rcl_convert_rcutils_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_fini_publisher_for_node(
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    // 別のスレッドの `rcl_logging_rosout_fini` が、このノードのパブリッシャを破棄しているかもしれない。
    // 戻った後に呼び出し側がノードを解放するので、`RCL_RET_OK` を返す前に必ず終わるまで待つ。
    // `initialized` が先に false になることもある（さらに別のスレッドが全体を終えた場合）。
    if !wait_unused(lock(), node as usize).initialized {
        return RCL_RET_OK;
    }
    check_arg!(node, RCL_RET_NODE_INVALID);
    let logger_name = rcl_node_get_logger_name(node);
    if logger_name.is_null() {
        return RCL_RET_ERROR;
    }

    let mut state = wait_unused(lock(), node as usize);
    if !state.initialized {
        return RCL_RET_OK;
    }
    if let Ok(entry) = get::<Entry>(&state.loggers, logger_name) {
        // 同じロガー名の別のノードが登録したものでも外す（警告のとおり、その名前のログはここで止まる）。
        // 破棄は持ち主が終わるときに行う。
        state.remove_entries(entry.node);
        // 場所は登録のときに取ってある。
        push_reserved(&mut state.orphans, entry);
    }
    let mut result = RCL_RET_OK;
    loop {
        // 1つ破棄するたびにロックを離すので、その間に残りを別のスレッドが破棄し始めることがある。
        state = wait_unused(state, node as usize);
        let Some(orphan) = take_one(&mut state.orphans, |orphan| orphan.node == node) else {
            break;
        };
        let ret;
        (state, ret) = finalize(state, orphan);
        if result == RCL_RET_OK {
            result = ret;
        }
    }
    result
}

/// 生きている間は、パブリッシャが破棄されない。
struct InUse {
    entry: Entry,
    allocator: rcl_allocator_t,
}

impl InUse {
    unsafe fn start(logger_name: *const c_char) -> Option<Self> {
        // 名前の無いログは、ロックを持ったまま呼んだ `rcutils_hash_map_set` からも来る。
        // 名前の無いノードは無いので、表を見ずに戻ればよい。
        if logger_name.is_null() || *logger_name == 0 {
            return None;
        }
        let mut state = lock();
        if !state.initialized {
            return None;
        }
        let entry: Entry = get(&state.loggers, logger_name).ok()?;
        // 書く場所が取れないほどメモリが無ければ、このログは `/rosout` に出さない。
        state.in_use.try_reserve(1).ok()?;
        push_reserved(&mut state.in_use, Use::by_this_thread(entry.publisher.r#impl as usize));
        Some(Self { entry, allocator: state.allocator })
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        release(&mut lock().in_use, self.entry.publisher.r#impl as usize);
    }
}

/// `text` を借りるだけの文字列。null は空文字列とする。
unsafe fn borrow(text: *const c_char) -> rosidl_runtime_c__String {
    let text = if text.is_null() { c"" } else { CStr::from_ptr(text) };
    let size = text.count_bytes();
    rosidl_runtime_c__String { data: text.as_ptr().cast_mut(), size, capacity: size + 1 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_output_handler(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    format: *const c_char,
    args: *mut VaList<'_>,
) {
    const NANOSECONDS: i64 = 1_000_000_000;
    let Some(logger) = InUse::start(name) else {
        return;
    };
    let mut storage = LineStorage::uninit();
    let mut text = line_buffer(&mut storage, logger.allocator);
    if rcutils_char_array_vsprintf(&mut text, format, (*args).clone()) != RCUTILS_RET_OK {
        report_failure(c"Failed to format log string: ");
    } else {
        let location = location.as_ref();
        let message = rcl_interfaces__msg__Log {
            stamp: builtin_interfaces__msg__Time {
                sec: (timestamp / NANOSECONDS) as i32,
                nanosec: (timestamp % NANOSECONDS) as u32,
            },
            level: severity as u8,
            name: borrow(name),
            msg: borrow(text.buffer),
            file: borrow(location.map_or(null(), |location| location.file_name)),
            function: borrow(location.map_or(null(), |location| location.function_name)),
            line: location.map_or(0, |location| location.line_number as u32),
        };
        let ret = rcl_publish(&logger.entry.publisher, (&raw const message).cast(), null_mut());
        if ret != RCL_RET_OK {
            report_failure(c"Failed to publish log message to rosout: ");
        }
    }
    if rcutils_char_array_fini(&mut text) != RCUTILS_RET_OK {
        report_failure(c"failed to fini char_array: ");
    }
}

/// `<logger_name>.<sublogger_name>`
unsafe fn full_sublogger_name(
    logger_name: *const c_char,
    sublogger_name: *const c_char,
    allocator: rcl_allocator_t,
) -> Result<OwnedString, rcl_ret_t> {
    if *logger_name == 0 || *sublogger_name == 0 {
        set_error!(c"logger name or sub-logger name can't be empty.");
        return Err(RCL_RET_INVALID_ARGUMENT);
    }
    let value = rcutils_format_string_limit(
        allocator,
        2048,
        c"%s%s%s".as_ptr(),
        logger_name,
        c".".as_ptr(),
        sublogger_name,
    );
    check_null_msg!(value, c"Failed to allocate a full sublogger name.", Err(RCL_RET_BAD_ALLOC));
    Ok(OwnedString { value, allocator })
}

/// 子ロガーを加える途中。加え終わらなければ、表から外してから名前を解放する。
///
/// 表は名前の番地だけを持つ。アロケータやログの出力から例外が通り抜けても、解放した名前を表に残さない。
struct AddingSublogger {
    state: MutexGuard<'static, State>,
    name: *mut c_char,
    finished: bool,
}

impl Drop for AddingSublogger {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        // SAFETY: `name` はまだ解放していない。表に無い名前を外しても何も起きない。
        unsafe {
            if unset(&mut self.state.loggers, self.name) != RCUTILS_RET_OK
                || unset(&mut self.state.subloggers, self.name) != RCUTILS_RET_OK
            {
                report_failure(c"failed to unset hashmap: ");
            }
            self.state.allocator.free(self.name.cast());
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_add_sublogger(
    logger_name: *const c_char,
    sublogger_name: *const c_char,
) -> rcl_ret_t {
    let mut state = lock();
    if !state.initialized {
        return RCL_RET_OK;
    }
    check_arg!(logger_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(sublogger_name, RCL_RET_INVALID_ARGUMENT);
    let entry: Entry = match get(&state.loggers, logger_name) {
        Ok(entry) => entry,
        Err(ret) => {
            if ret == RCUTILS_RET_NOT_FOUND {
                set_error_fmt!(c"Failed to get logger entry for '%s'.", logger_name);
            }
            return rcl_convert_rcutils_ret_to_rcl_ret(ret);
        }
    };
    let mut full_name = match full_sublogger_name(logger_name, sublogger_name, state.allocator) {
        Ok(full_name) => full_name,
        Err(ret) => return ret,
    };
    let name = full_name.value;

    if contains(&state.loggers, name) {
        let ret = match get::<Sublogger>(&state.subloggers, name) {
            Ok(mut sublogger) => {
                sublogger.count += 1;
                set(&mut state.subloggers, name, &sublogger)
            }
            // 子ロガーではなく、たまたま同じロガー名になるノードがある。
            Err(ret) => {
                set_error_fmt!(c"Failed to get item from sublogger map for '%s'.", name);
                ret
            }
        };
        return rcl_convert_rcutils_ret_to_rcl_ret(ret);
    }

    full_name.value = null_mut();
    let mut adding = AddingSublogger { state, name, finished: false };
    let ret = set(&mut adding.state.loggers, name, &entry);
    if ret != RCUTILS_RET_OK {
        set_error_fmt!(c"Failed to add publisher to map for logger '%s'.", name);
        return rcl_convert_rcutils_ret_to_rcl_ret(ret);
    }
    let ret = set(&mut adding.state.subloggers, name, &Sublogger { name, count: 1 });
    if ret != RCUTILS_RET_OK {
        return rcl_convert_rcutils_ret_to_rcl_ret(ret);
    }
    // 名前の持ち主は表に移った。
    adding.finished = true;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_logging_rosout_remove_sublogger(
    logger_name: *const c_char,
    sublogger_name: *const c_char,
) -> rcl_ret_t {
    let mut state = lock();
    if !state.initialized {
        return RCL_RET_OK;
    }
    check_arg!(logger_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(sublogger_name, RCL_RET_INVALID_ARGUMENT);
    let full_name = match full_sublogger_name(logger_name, sublogger_name, state.allocator) {
        Ok(full_name) => full_name,
        Err(ret) => return ret,
    };
    let name = full_name.value;
    if !contains(&state.loggers, name) {
        set_error_fmt!(c"Logger for '%s' not found.", name);
        return RCL_RET_NOT_FOUND;
    }
    let mut sublogger: Sublogger = match get(&state.subloggers, name) {
        Ok(sublogger) => sublogger,
        Err(ret) => {
            set_error_fmt!(c"Failed to get item from sublogger map for '%s'.", name);
            return rcl_convert_rcutils_ret_to_rcl_ret(ret);
        }
    };
    sublogger.count -= 1;
    let ret = if sublogger.count > 0 {
        set(&mut state.subloggers, name, &sublogger)
    } else {
        match unset(&mut state.loggers, name) {
            RCUTILS_RET_OK => state.drop_sublogger(name),
            ret => ret,
        }
    };
    rcl_convert_rcutils_ret_to_rcl_ret(ret)
}

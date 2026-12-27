//! `rcl/logging_rosout.h`
//!
//! ロガー名からノードのパブリッシャを引く表を持ち、ログを `/rosout` へ流す。
//!
//! 上流は表を無防備なグローバル変数に置き、呼び出し側（rclcpp / rclpy）が全体を1つの mutex で囲むことを
//! 前提にしている。ここでは囲まれていなくても壊れないよう、表をロックの中に置く。ただし rcl の
//! パブリッシャを作る・使う・破棄する間はロックを離す。どれもログを出し、同じハンドラに戻りうるため。
//! 使用中のパブリッシャを破棄しないための待ち合わせは [`Users`] で行う。
use core::ffi::{CStr, VaList, c_char, c_int, c_void};
use core::mem::MaybeUninit;
use core::ops::{Deref, DerefMut};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_arg, check_null_msg, log_named, set_error, set_error_fmt};

use crate::util::{LineStorage, OwnedString, Users, current_thread, line_buffer, report_failure};

/// ロガー名の表の値。子ロガーは親と同じ値を持つ。キーの文字列は、ノードか `Sublogger` のもの。
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    node: *mut rcl_node_t,
    publisher: rcl_publisher_t,
    /// `State::users` と `State::retiring` での呼び名。アドレスは破棄の直後に再利用されうるので使わない。
    id: usize,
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
    /// 表から外れたが、持ち主のノードがまだ生きているパブリッシャ。同じ名前の別のノードが
    /// 終わったときにできる。持ち主が終わるときに片付ける。
    orphans: Vec<Entry>,
    users: Users,
    /// 破棄の途中のパブリッシャと、その持ち主のノード。新しく使い始めない。
    retiring: Vec<(usize, usize)>,
}
// SAFETY: 指す先はロックの中か、`users` と `retiring` で守られた範囲でだけ触る。
unsafe impl Send for State {}

static STATE: Mutex<State> = Mutex::new(State {
    initialized: false,
    loggers: rcutils_hash_map_t { r#impl: null_mut() },
    subloggers: rcutils_hash_map_t { r#impl: null_mut() },
    allocator: rcutils_allocator_t::ZERO,
    orphans: Vec::new(),
    users: Users::new(),
    retiring: Vec::new(),
});
/// `users` か `retiring` が減った。
static CHANGED: Condvar = Condvar::new();
/// 次の `Entry::id`。
static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
/// ロックを持っているスレッド。表の拡張に失敗した `rcutils_hash_map_set` はログを出すので、
/// そこから戻ってきたハンドラが自分のロックを待って固まるのを避ける。
static HOLDER: AtomicU64 = AtomicU64::new(0);

struct Holding;

impl Holding {
    fn new() -> Self {
        HOLDER.store(current_thread(), Ordering::Relaxed);
        Self
    }
}

impl Drop for Holding {
    fn drop(&mut self) {
        HOLDER.store(0, Ordering::Relaxed);
    }
}

/// 目印を消してからロックを離すよう、この順に並べる。
struct Locked {
    holding: Holding,
    guard: MutexGuard<'static, State>,
}

fn lock() -> Locked {
    let guard = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    Locked { holding: Holding::new(), guard }
}

impl Locked {
    /// `CHANGED` を待つ。その間はロックを離す。
    fn wait(self) -> Self {
        let Self { holding, guard } = self;
        drop(holding);
        let guard = CHANGED.wait(guard).unwrap_or_else(PoisonError::into_inner);
        Self { holding: Holding::new(), guard }
    }
}

impl Deref for Locked {
    type Target = State;
    fn deref(&self) -> &State {
        &self.guard
    }
}

impl DerefMut for Locked {
    fn deref_mut(&mut self) -> &mut State {
        &mut self.guard
    }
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

impl State {
    fn is_retiring(&self, id: usize) -> bool {
        self.retiring.iter().any(|(retiring, _)| *retiring == id)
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
            CHANGED.notify_all();
        }
        ret
    }
}

/// 他のスレッドが使い終わるのを待ってパブリッシャを破棄する。その間はロックを離す。
/// 2つ目の戻り値は `rcl_publisher_fini` の結果、3つ目は実際に破棄されたかどうか。
unsafe fn finalize(mut state: Locked, entry: Entry) -> (Locked, rcl_ret_t, bool) {
    state.retiring.push((entry.id, entry.node as usize));
    while state.users.used_elsewhere(entry.id) {
        state = state.wait();
    }
    drop(state);
    let mut publisher = entry.publisher;
    let ret = rcl_publisher_fini(&mut publisher, entry.node);
    let mut state = lock();
    state.retiring.retain(|(retiring, _)| *retiring != entry.id);
    CHANGED.notify_all();
    (state, ret, ret == RCL_RET_OK || publisher.r#impl.is_null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_rosout_init(allocator: *const rcl_allocator_t) -> rcl_ret_t {
    check_arg!(allocator, RCL_RET_INVALID_ARGUMENT);
    let mut state = lock();
    if state.initialized {
        return RCL_RET_OK;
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
pub unsafe extern "C" fn rcl_logging_rosout_fini() -> rcl_ret_t {
    let mut state = lock();
    // 1つ片付けるたびにロックを離すので、その間に増えた分も含めて無くなるまで繰り返す。
    // 別のスレッドの同じ呼び出しが先に終わることもある。
    while state.initialized {
        if let Some(orphan) = state.orphans.pop() {
            (state, _, _) = finalize(state, orphan);
            continue;
        }
        let entry = match next::<Entry>(&state.loggers, null()) {
            Ok((_, entry)) => entry,
            Err(RCUTILS_RET_HASH_MAP_NO_MORE_ENTRIES) => {
                return rcl_convert_rcutils_ret_to_rcl_ret(state.close());
            }
            Err(ret) => return rcl_convert_rcutils_ret_to_rcl_ret(ret),
        };
        if state.is_retiring(entry.id) {
            state = state.wait();
            continue;
        }
        (state, _, _) = finalize(state, entry);
        if state.initialized {
            state.remove_entries(entry.node);
        }
    }
    RCL_RET_OK
}

unsafe fn warn_already_registered(node: *const rcl_node_t, logger_name: *const c_char) {
    let mut node_name = rcl_node_get_name(node);
    if node_name.is_null() {
        node_name = c"unknown node".as_ptr();
    }
    log_named!(
        RCUTILS_LOG_SEVERITY_WARN,
        c"rcl.logging_rosout".as_ptr(),
        c"Publisher already registered for node name: '%s'. If this is due to multiple nodes with the same name then all logs for the logger named '%s' will go out over the existing publisher. As soon as any node with that name is destructed it will unregister the publisher, preventing any further logs for that name from being published on the rosout topic.",
        node_name,
        logger_name,
    );
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_rosout_init_publisher_for_node(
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
    let mut entry = Entry {
        node,
        publisher: rcl_get_zero_initialized_publisher(),
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
    };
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
        RCUTILS_RET_OK
    } else {
        set(&mut state.loggers, logger_name, &entry)
    };
    drop(state);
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
pub unsafe extern "C" fn rcl_logging_rosout_fini_publisher_for_node(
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

    let mut state = lock();
    // 別のスレッドの `rcl_logging_rosout_fini` が、このノードのパブリッシャを破棄しているかもしれない。
    // 戻った後に呼び出し側がノードを解放するので、終わるまで待つ。
    while state.retiring.iter().any(|(_, owner)| *owner == node as usize) {
        state = state.wait();
    }
    if !state.initialized {
        return RCL_RET_OK;
    }
    let mut result = RCL_RET_OK;
    match get::<Entry>(&state.loggers, logger_name) {
        Ok(entry) if entry.node == node => {
            let finalized;
            (state, result, finalized) = finalize(state, entry);
            // 破棄されていなければ表に残し、もう一度呼べるようにする。
            if state.initialized && finalized {
                state.remove_entries(node);
            }
        }
        // 同じロガー名の別のノードが登録したもの。警告のとおり、その名前のログはここで止まる。
        Ok(entry) => {
            state.remove_entries(entry.node);
            // 破棄の途中なら、破棄しているスレッドに任せる。
            if !state.is_retiring(entry.id) {
                state.orphans.push(entry);
            }
        }
        Err(_) => {}
    }
    while let Some(position) = state.orphans.iter().position(|orphan| orphan.node == node) {
        let orphan = state.orphans.swap_remove(position);
        let ret;
        (state, ret, _) = finalize(state, orphan);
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
        if logger_name.is_null() || HOLDER.load(Ordering::Relaxed) == current_thread() {
            return None;
        }
        let mut state = lock();
        if !state.initialized {
            return None;
        }
        let entry: Entry = get(&state.loggers, logger_name).ok()?;
        if state.is_retiring(entry.id) {
            return None;
        }
        state.users.enter(entry.id);
        Some(Self { entry, allocator: state.allocator })
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        lock().users.leave(self.entry.id);
        CHANGED.notify_all();
    }
}

/// `text` を借りるだけの文字列。null は空文字列とする。
unsafe fn borrow(text: *const c_char) -> rosidl_runtime_c__String {
    let text = if text.is_null() { c"" } else { CStr::from_ptr(text) };
    let size = text.count_bytes();
    rosidl_runtime_c__String { data: text.as_ptr().cast_mut(), size, capacity: size + 1 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_rosout_output_handler(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    format: *const c_char,
    args: *mut VaList<'_>,
) {
    const NANOSECONDS: i64 = 1_000_000_000;
    let Some(logger) = InUse::start(name) else { return };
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_rosout_add_sublogger(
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

    let ret = set(&mut state.loggers, name, &entry);
    if ret != RCUTILS_RET_OK {
        set_error_fmt!(c"Failed to add publisher to map for logger '%s'.", name);
        return rcl_convert_rcutils_ret_to_rcl_ret(ret);
    }
    let ret = set(&mut state.subloggers, name, &Sublogger { name, count: 1 });
    if ret != RCUTILS_RET_OK {
        if unset(&mut state.loggers, name) != RCUTILS_RET_OK {
            report_failure(c"failed to unset hashmap: ");
        }
        return rcl_convert_rcutils_ret_to_rcl_ret(ret);
    }
    // 名前の持ち主は表に移った。
    full_name.value = null_mut();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_rosout_remove_sublogger(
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

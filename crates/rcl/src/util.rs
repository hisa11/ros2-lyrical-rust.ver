//! 通信エンドポイント（publisher / subscription / client / service）で共通の処理。
use core::ffi::CStr;
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_null_msg, set_error, set_error_fmt, write_stderr};

/// `RCL_EXPECT_ERROR_IS_SET`
pub unsafe fn expect_error_is_set(ret: rcl_ret_t) {
    if !rcutils_error_is_set() {
        set_error_fmt!(c"Expected error message, but none set: %d", ret);
    }
}

/// 後始末の途中で起きたエラーを標準エラーに出す（戻り値は最初の失敗のものを返すため）。
pub unsafe fn print_error() {
    let message = rcutils_get_error_string();
    write_stderr_ptr(message.str.as_ptr());
}

pub unsafe fn print_error_line() {
    print_error();
    write_stderr!(c"\n");
}

/// 型の情報を取り出す3つの関数。message と service のtypesupportで名前も形も同じ。
macro_rules! type_info {
    ($type_support:expr) => {{
        let type_support = $type_support;
        $crate::util::TypeInfo {
            hash: (*type_support)
                .get_type_hash_func
                .map_or(core::ptr::null(), |get| get(type_support)),
            description: (*type_support)
                .get_type_description_func
                .map_or(core::ptr::null(), |get| get(type_support)),
            sources: (*type_support)
                .get_type_description_sources_func
                .map_or(core::ptr::null(), |get| get(type_support)),
        }
    }};
}
pub(crate) use type_info;

pub struct TypeInfo {
    pub hash: *const rosidl_type_hash_t,
    pub description: *const rosidl_runtime_c__type_description__TypeDescription,
    pub sources: *const rosidl_runtime_c__type_description__TypeSource__Sequence,
}

impl TypeInfo {
    /// ノードの型一覧に登録し、ハッシュを返す。失敗したら `failure` をエラー文にする。
    pub unsafe fn register(
        &self,
        node: *const rcl_node_t,
        failure: &CStr,
    ) -> Option<rosidl_type_hash_t> {
        if rcl_node_type_cache_register_type(node, self.hash, self.description, self.sources)
            != RCL_RET_OK
        {
            rcutils_reset_error();
            set_error!(failure);
            return None;
        }
        Some(*self.hash)
    }
}

/// 名前解決の失敗を、エンドポイントの初期化が返してよい値に直す。
pub fn resolve_failure(ret: rcl_ret_t, invalid_name: rcl_ret_t) -> rcl_ret_t {
    match ret {
        RCL_RET_UNKNOWN_SUBSTITUTION => invalid_name,
        RCL_RET_BAD_ALLOC => RCL_RET_BAD_ALLOC,
        _ if ret == invalid_name => invalid_name,
        _ => RCL_RET_ERROR,
    }
}

/// サービスの観測用パブリッシャを止める。`slot` は client / service の `service_event_publisher`。
pub unsafe fn stop_introspection(
    slot: *mut *mut rcl_service_event_publisher_t,
    node: *mut rcl_node_t,
    allocator: &rcl_allocator_t,
) -> rcl_ret_t {
    if (*slot).is_null() {
        return RCL_RET_OK;
    }
    let ret = rcl_service_event_publisher_fini(*slot, node);
    allocator.free((*slot).cast());
    *slot = null_mut();
    ret
}

pub struct Introspection {
    pub node: *mut rcl_node_t,
    pub clock: *mut rcl_clock_t,
    pub type_support: *const rosidl_service_type_support_t,
    pub publisher_options: rcl_publisher_options_t,
    pub state: rcl_service_introspection_state_t,
}

impl Introspection {
    pub unsafe fn apply(
        self,
        slot: *mut *mut rcl_service_event_publisher_t,
        service_name: *const core::ffi::c_char,
        allocator: &rcl_allocator_t,
    ) -> rcl_ret_t {
        if self.state == RCL_SERVICE_INTROSPECTION_OFF {
            return stop_introspection(slot, self.node, allocator);
        }
        if (*slot).is_null() {
            let publisher: *mut rcl_service_event_publisher_t =
                allocator.alloc(size_of::<rcl_service_event_publisher_t>()).cast();
            check_null_msg!(publisher, c"allocating memory failed", RCL_RET_BAD_ALLOC);
            publisher.write(rcl_get_zero_initialized_service_event_publisher());
            let ret = rcl_service_event_publisher_init(
                publisher,
                self.node,
                self.clock,
                self.publisher_options,
                service_name,
                self.type_support,
            );
            if ret != RCL_RET_OK {
                allocator.free(publisher.cast());
                return ret;
            }
            *slot = publisher;
        }
        rcl_service_event_publisher_change_state(*slot, self.state)
    }
}

/// 受け取り側の引数が null のとき、代わりに書き込む先を渡す。
pub fn or_placeholder<T>(pointer: *mut T, placeholder: &mut T) -> *mut T {
    if pointer.is_null() { placeholder } else { pointer }
}

pub fn yes_no(value: bool) -> *const core::ffi::c_char {
    if value { c"true".as_ptr() } else { c"false".as_ptr() }
}


/// `RCUTILS_LOGGING_AUTOINIT_WITH_ALLOCATOR`
pub unsafe fn autoinit_logging(allocator: rcl_allocator_t) {
    use core::sync::atomic::Ordering;
    if !g_rcutils_logging_initialized.load(Ordering::Acquire)
        && rcutils_logging_initialize_with_allocator(allocator) != RCUTILS_RET_OK
    {
        write_stderr!(c"[rcutils|util.rs] error initializing logging: ");
        print_error_line();
        rcutils_reset_error();
    }
}

/// 抜けるときに解放する、allocator で確保した文字列。中身は null のこともある。
pub struct OwnedString {
    pub value: *mut core::ffi::c_char,
    pub allocator: rcl_allocator_t,
}

impl OwnedString {
    pub fn empty(allocator: rcl_allocator_t) -> Self {
        Self { value: null_mut(), allocator }
    }

    pub unsafe fn get(&self) -> Option<&CStr> {
        (!self.value.is_null()).then(|| CStr::from_ptr(self.value))
    }
}

impl Drop for OwnedString {
    fn drop(&mut self) {
        // SAFETY: `value` は null か、同じ allocator で確保したもの。
        unsafe { self.allocator.free(self.value.cast()) }
    }
}

/// ノードの型一覧を守るロック。
///
/// 一覧から取り出した型記述は、最後の登録が消えると解放される。`~/get_type_description` の応答を
/// 作る間に別のスレッドが端点を破棄しても困らないよう、取り出しから複製までをまとめて守る。
/// その間に一覧の関数を呼ぶので、再入できる mutex にする。
pub struct TypeCacheGuard(());

struct RecursiveMutex(core::cell::UnsafeCell<ros2_abi::libc::pthread_mutex_t>);
// SAFETY: pthread の関数を通してしか触らない。
unsafe impl Sync for RecursiveMutex {}

static TYPE_CACHE: RecursiveMutex = RecursiveMutex(core::cell::UnsafeCell::new(
    ros2_abi::libc::PTHREAD_RECURSIVE_MUTEX_INITIALIZER_NP,
));

pub fn lock_type_cache() -> TypeCacheGuard {
    // SAFETY: 静的に初期化済みで、破棄しない。
    unsafe { ros2_abi::libc::pthread_mutex_lock(TYPE_CACHE.0.get()) };
    TypeCacheGuard(())
}

impl Drop for TypeCacheGuard {
    fn drop(&mut self) {
        // SAFETY: このスレッドが `lock_type_cache` で取ったもの。
        unsafe { ros2_abi::libc::pthread_mutex_unlock(TYPE_CACHE.0.get()) };
    }
}

/// 使用中の対象と、使っているスレッドの一覧。ロックの中に置く。
///
/// ログの出力先は、ロックを持ったまま呼ぶと固まりうる（パブリッシュの中からログが出て、同じ
/// ハンドラに戻ってくる）。そこで使う前にここへ書いてロックを離し、片付ける側は、他のスレッドの分が
/// 消えるのを待つ。自分のスレッドの分は、待っても消えないので数えない。
pub struct Users(Vec<(usize, ros2_abi::libc::pthread_t)>);

pub fn current_thread() -> ros2_abi::libc::pthread_t {
    // SAFETY: 引数も前提も無い。
    unsafe { ros2_abi::libc::pthread_self() }
}

impl Users {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn enter(&mut self, target: usize) {
        self.0.push((target, current_thread()));
    }

    pub fn leave(&mut self, target: usize) {
        let user = (target, current_thread());
        if let Some(position) = self.0.iter().position(|entry| *entry == user) {
            self.0.swap_remove(position);
        }
    }

    pub fn used_elsewhere(&self, target: usize) -> bool {
        self.0.iter().any(|(used, thread)| *used == target && *thread != current_thread())
    }
}

/// ログ1件の整形に使うスタック上の領域。
pub type LineStorage = core::mem::MaybeUninit<[core::ffi::c_char; 1024]>;

/// `storage` を使い、足りなくなったら `allocator` で確保する空の文字列。
pub unsafe fn line_buffer(
    storage: &mut LineStorage,
    allocator: rcl_allocator_t,
) -> rcutils_char_array_t {
    let buffer: *mut core::ffi::c_char = storage.as_mut_ptr().cast();
    *buffer = 0;
    rcutils_char_array_t {
        buffer,
        owns_buffer: false,
        buffer_length: 0,
        buffer_capacity: size_of::<LineStorage>(),
        allocator,
    }
}

/// ログの出力中の失敗はログに出せないので、標準エラーに書いてエラー状態を消す。
pub unsafe fn report_failure(what: &CStr) {
    write_stderr!(what);
    print_error();
    rcutils_reset_error();
    write_stderr!(c"\n");
}

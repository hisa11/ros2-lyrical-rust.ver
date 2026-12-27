//! `rcutils/*.h`
//!
//! c-headers: rcutils/allocator.h rcutils/error_handling.h rcutils/logging.h
//! c-headers: rcutils/filesystem.h rcutils/process.h rcutils/shared_library.h rcutils/sha256.h rcutils/types.h
use core::ffi::{VaList, c_char, c_int, c_uint, c_void};

pub type rcutils_ret_t = c_int;
pub const RCUTILS_RET_OK: rcutils_ret_t = 0;
pub const RCUTILS_RET_WARN: rcutils_ret_t = 1;
pub const RCUTILS_RET_ERROR: rcutils_ret_t = 2;
pub const RCUTILS_RET_BAD_ALLOC: rcutils_ret_t = 10;
pub const RCUTILS_RET_INVALID_ARGUMENT: rcutils_ret_t = 11;
pub const RCUTILS_RET_NOT_ENOUGH_SPACE: rcutils_ret_t = 12;
pub const RCUTILS_RET_NOT_INITIALIZED: rcutils_ret_t = 13;
pub const RCUTILS_RET_NOT_FOUND: rcutils_ret_t = 14;
pub const RCUTILS_RET_STRING_MAP_ALREADY_INIT: rcutils_ret_t = 30;
pub const RCUTILS_RET_STRING_MAP_INVALID: rcutils_ret_t = 31;
pub const RCUTILS_RET_STRING_KEY_NOT_FOUND: rcutils_ret_t = 32;
pub const RCUTILS_RET_LOGGING_SEVERITY_MAP_INVALID: rcutils_ret_t = 40;
pub const RCUTILS_RET_LOGGING_SEVERITY_STRING_INVALID: rcutils_ret_t = 41;
pub const RCUTILS_RET_HASH_MAP_NO_MORE_ENTRIES: rcutils_ret_t = 50;

pub const RCUTILS_ERROR_MESSAGE_MAX_LENGTH: usize = 1024;
pub const RCUTILS_ERROR_STATE_MESSAGE_MAX_LENGTH: usize = 768;
pub const RCUTILS_ERROR_STATE_LINE_NUMBER_STR_MAX_LENGTH: usize = 20;
pub const RCUTILS_ERROR_FORMATTING_CHARACTERS: usize = 6;
pub const RCUTILS_ERROR_STATE_FILE_MAX_LENGTH: usize = RCUTILS_ERROR_MESSAGE_MAX_LENGTH
    - RCUTILS_ERROR_STATE_MESSAGE_MAX_LENGTH
    - RCUTILS_ERROR_STATE_LINE_NUMBER_STR_MAX_LENGTH
    - RCUTILS_ERROR_FORMATTING_CHARACTERS
    - 1;

pub const RCUTILS_LOG_SEVERITY_UNSET: c_int = 0;
pub const RCUTILS_LOG_SEVERITY_DEBUG: c_int = 10;
pub const RCUTILS_LOG_SEVERITY_INFO: c_int = 20;
pub const RCUTILS_LOG_SEVERITY_WARN: c_int = 30;
pub const RCUTILS_LOG_SEVERITY_ERROR: c_int = 40;
pub const RCUTILS_LOG_SEVERITY_FATAL: c_int = 50;

pub type rcutils_time_point_value_t = i64;
pub type rcutils_duration_value_t = i64;

pub type AllocateFn = unsafe extern "C-unwind" fn(size: usize, state: *mut c_void) -> *mut c_void;
pub type DeallocateFn = unsafe extern "C-unwind" fn(pointer: *mut c_void, state: *mut c_void);
pub type ReallocateFn = unsafe extern "C-unwind" fn(
    pointer: *mut c_void,
    size: usize,
    state: *mut c_void,
) -> *mut c_void;
pub type ZeroAllocateFn =
    unsafe extern "C-unwind" fn(count: usize, size: usize, state: *mut c_void) -> *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_allocator_t {
    pub allocate: Option<AllocateFn>,
    pub deallocate: Option<DeallocateFn>,
    pub reallocate: Option<ReallocateFn>,
    pub zero_allocate: Option<ZeroAllocateFn>,
    pub state: *mut c_void,
}

impl rcutils_allocator_t {
    pub const ZERO: Self = Self {
        allocate: None,
        deallocate: None,
        reallocate: None,
        zero_allocate: None,
        state: core::ptr::null_mut(),
    };

    /// 検証前のallocatorで呼ばれても未定義動作にせず、確保失敗として扱う。
    #[inline]
    pub unsafe fn alloc(&self, size: usize) -> *mut c_void {
        match self.allocate {
            Some(f) => f(size, self.state),
            None => core::ptr::null_mut(),
        }
    }
    #[inline]
    pub unsafe fn free(&self, pointer: *mut c_void) {
        if let Some(f) = self.deallocate {
            f(pointer, self.state)
        }
    }
    #[inline]
    pub unsafe fn realloc(&self, pointer: *mut c_void, size: usize) -> *mut c_void {
        match self.reallocate {
            Some(f) => f(pointer, size, self.state),
            None => core::ptr::null_mut(),
        }
    }
    #[inline]
    pub unsafe fn zalloc(&self, count: usize, size: usize) -> *mut c_void {
        match self.zero_allocate {
            Some(f) => f(count, size, self.state),
            None => core::ptr::null_mut(),
        }
    }
    /// `bytes` をNUL終端つきで複製する。失敗時はnull。
    #[inline]
    pub unsafe fn dup_bytes(&self, bytes: *const c_char, len: usize) -> *mut c_char {
        let Some(size) = len.checked_add(1) else {
            return core::ptr::null_mut();
        };
        let out = self.alloc(size).cast::<c_char>();
        if !out.is_null() {
            core::ptr::copy_nonoverlapping(bytes, out, len);
            *out.add(len) = 0;
        }
        out
    }
}

/// `rcutils_allocator_is_valid` と同じ判定。毎回 `.so` をまたがないようここで行う。
#[inline]
pub unsafe fn allocator_is_valid(allocator: *const rcutils_allocator_t) -> bool {
    !allocator.is_null()
        && (*allocator).allocate.is_some()
        && (*allocator).deallocate.is_some()
        && (*allocator).zero_allocate.is_some()
        && (*allocator).reallocate.is_some()
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_error_string_t {
    pub str: [c_char; RCUTILS_ERROR_MESSAGE_MAX_LENGTH],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_error_state_t {
    pub message: [c_char; RCUTILS_ERROR_STATE_MESSAGE_MAX_LENGTH],
    pub file: [c_char; RCUTILS_ERROR_STATE_FILE_MAX_LENGTH],
    pub line_number: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_string_array_t {
    pub size: usize,
    pub data: *mut *mut c_char,
    pub allocator: rcutils_allocator_t,
}

impl rcutils_string_array_t {
    pub const ZERO: Self =
        Self { size: 0, data: core::ptr::null_mut(), allocator: rcutils_allocator_t::ZERO };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_char_array_t {
    pub buffer: *mut c_char,
    pub owns_buffer: bool,
    pub buffer_length: usize,
    pub buffer_capacity: usize,
    pub allocator: rcutils_allocator_t,
}

impl rcutils_char_array_t {
    pub const ZERO: Self = Self {
        buffer: core::ptr::null_mut(),
        owns_buffer: false,
        buffer_length: 0,
        buffer_capacity: 0,
        allocator: rcutils_allocator_t::ZERO,
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_uint8_array_t {
    pub buffer: *mut u8,
    pub buffer_length: usize,
    pub buffer_capacity: usize,
    pub allocator: rcutils_allocator_t,
}

impl rcutils_uint8_array_t {
    pub const ZERO: Self = Self {
        buffer: core::ptr::null_mut(),
        buffer_length: 0,
        buffer_capacity: 0,
        allocator: rcutils_allocator_t::ZERO,
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_array_list_t {
    pub r#impl: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_hash_map_t {
    pub r#impl: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_string_map_t {
    pub r#impl: *mut c_void,
}

pub type rcutils_hash_map_key_hasher_t =
    Option<unsafe extern "C-unwind" fn(key: *const c_void) -> usize>;
pub type rcutils_hash_map_key_cmp_t =
    Option<unsafe extern "C-unwind" fn(val1: *const c_void, val2: *const c_void) -> c_int>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_log_location_t {
    pub function_name: *const c_char,
    pub file_name: *const c_char,
    pub line_number: usize,
}

/// 静的に置く位置情報。指す先は `'static` な文字列リテラルだけ。
#[repr(transparent)]
pub struct StaticLogLocation(pub rcutils_log_location_t);
// SAFETY: 書き換えられない文字列リテラルへのポインタしか持たない（`log_named!` だけが作る）。
unsafe impl Sync for StaticLogLocation {}

pub type rcutils_logging_output_handler_t = Option<
    unsafe extern "C-unwind" fn(
        location: *const rcutils_log_location_t,
        severity: c_int,
        name: *const c_char,
        timestamp: rcutils_time_point_value_t,
        format: *const c_char,
        args: *mut VaList<'_>,
    ),
>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_shared_library_t {
    pub lib_pointer: *mut c_void,
    pub library_path: *mut c_char,
    pub allocator: rcutils_allocator_t,
}

impl rcutils_shared_library_t {
    pub const ZERO: Self = Self {
        lib_pointer: core::ptr::null_mut(),
        library_path: core::ptr::null_mut(),
        allocator: rcutils_allocator_t::ZERO,
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_process_t {
    pub pid: c_int,
    pub allocator: rcutils_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_dir_iter_t {
    pub entry_name: *const c_char,
    pub allocator: rcutils_allocator_t,
    pub state: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcutils_sha256_ctx_t {
    pub data: [u8; 64],
    pub datalen: usize,
    pub bitlen: u64,
    pub state: [u32; 8],
}

pub const RCUTILS_SHA256_BLOCK_SIZE: usize = 32;

unsafe extern "C-unwind" {
    static stderr: *mut libc::FILE;
}

/// `RCUTILS_SAFE_FWRITE_TO_STDERR` の実体。upstreamと同じく4096バイトで打ち切る。
#[cold]
pub unsafe fn write_stderr_ptr(msg: *const c_char) {
    libc::fwrite(msg.cast(), 1, libc::strnlen(msg, 4096), stderr);
}

unsafe extern "C-unwind" {
    pub fn rcutils_get_default_allocator() -> rcutils_allocator_t;
    pub fn rcutils_get_zero_initialized_allocator() -> rcutils_allocator_t;

    pub fn rcutils_set_error_state(msg: *const c_char, file: *const c_char, line_number: usize);
    pub fn rcutils_error_is_set() -> bool;
    pub fn rcutils_get_error_state() -> *const rcutils_error_state_t;
    pub fn rcutils_get_error_string() -> rcutils_error_string_t;
    pub fn rcutils_reset_error();

    pub fn _rcutils_fault_injection_maybe_fail() -> i64;

    pub fn rcutils_snprintf(
        buffer: *mut c_char,
        buffer_size: usize,
        format: *const c_char,
        ...
    ) -> c_int;
    pub fn rcutils_format_string_limit(
        allocator: rcutils_allocator_t,
        limit: usize,
        format_string: *const c_char,
        ...
    ) -> *mut c_char;

    pub fn rcutils_strdup(str: *const c_char, allocator: rcutils_allocator_t) -> *mut c_char;
    pub fn rcutils_strndup(
        str: *const c_char,
        max_length: usize,
        allocator: rcutils_allocator_t,
    ) -> *mut c_char;
    pub fn rcutils_decode_base64(
        base64_str: *const c_char,
        output: *mut rcutils_uint8_array_t,
        allocator: *const rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_get_env(env_name: *const c_char, env_value: *mut *const c_char)
    -> *const c_char;

    pub fn rcutils_get_zero_initialized_string_array() -> rcutils_string_array_t;
    pub fn rcutils_string_array_init(
        string_array: *mut rcutils_string_array_t,
        size: usize,
        allocator: *const rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_string_array_fini(string_array: *mut rcutils_string_array_t) -> rcutils_ret_t;

    pub fn rcutils_get_zero_initialized_string_map() -> rcutils_string_map_t;
    pub fn rcutils_string_map_init(
        string_map: *mut rcutils_string_map_t,
        initial_capacity: usize,
        allocator: rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_string_map_fini(string_map: *mut rcutils_string_map_t) -> rcutils_ret_t;
    pub fn rcutils_string_map_get(
        string_map: *const rcutils_string_map_t,
        key: *const c_char,
    ) -> *const c_char;
    pub fn rcutils_string_map_getn(
        string_map: *const rcutils_string_map_t,
        key: *const c_char,
        key_length: usize,
    ) -> *const c_char;
    pub fn rcutils_string_map_set(
        string_map: *mut rcutils_string_map_t,
        key: *const c_char,
        value: *const c_char,
    ) -> rcutils_ret_t;

    pub fn rcutils_system_time_now(now: *mut rcutils_time_point_value_t) -> rcutils_ret_t;
    pub fn rcutils_steady_time_now(now: *mut rcutils_time_point_value_t) -> rcutils_ret_t;

    pub fn rcutils_load_shared_library(
        lib: *mut rcutils_shared_library_t,
        library_path: *const c_char,
        allocator: rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_get_symbol(
        lib: *const rcutils_shared_library_t,
        symbol_name: *const c_char,
    ) -> *mut c_void;
    pub fn rcutils_has_symbol(
        lib: *const rcutils_shared_library_t,
        symbol_name: *const c_char,
    ) -> bool;
    pub fn rcutils_unload_shared_library(lib: *mut rcutils_shared_library_t) -> rcutils_ret_t;
    pub fn rcutils_get_platform_library_name(
        library_name: *const c_char,
        library_name_platform: *mut c_char,
        buffer_size: c_uint,
        debug: bool,
    ) -> rcutils_ret_t;

    pub fn rcutils_log(
        location: *const rcutils_log_location_t,
        severity: c_int,
        name: *const c_char,
        format: *const c_char,
        ...
    );
    pub fn rcutils_logging_logger_is_enabled_for(name: *const c_char, severity: c_int) -> bool;
}

// 文字列・パス・ログレベル（librcl が使う）
unsafe extern "C-unwind" {
    pub fn rcutils_repl_str(
        str: *const c_char,
        from: *const c_char,
        to: *const c_char,
        allocator: *const rcutils_allocator_t,
    ) -> *mut c_char;
    pub fn rcutils_is_directory(abs_path: *const c_char) -> bool;
    pub fn rcutils_join_path(
        left_hand_path: *const c_char,
        right_hand_path: *const c_char,
        allocator: rcutils_allocator_t,
    ) -> *mut c_char;
    pub fn rcutils_to_native_path(
        path: *const c_char,
        allocator: rcutils_allocator_t,
    ) -> *mut c_char;
    pub fn rcutils_expand_user(path: *const c_char, allocator: rcutils_allocator_t) -> *mut c_char;
    pub fn rcutils_logging_severity_level_from_string(
        severity_string: *const c_char,
        allocator: rcutils_allocator_t,
        severity: *mut c_int,
    ) -> rcutils_ret_t;
}

// ハッシュ表・可変長文字列・SHA-256・ログの設定（librcl が使う）
unsafe extern "C-unwind" {
    pub static g_rcutils_logging_initialized: core::sync::atomic::AtomicBool;

    pub fn rcutils_split(
        str: *const c_char,
        delimiter: c_char,
        allocator: rcutils_allocator_t,
        string_array: *mut rcutils_string_array_t,
    ) -> rcutils_ret_t;

    pub fn rcutils_get_zero_initialized_hash_map() -> rcutils_hash_map_t;
    pub fn rcutils_hash_map_string_hash_func(key_str: *const c_void) -> usize;
    pub fn rcutils_hash_map_string_cmp_func(val1: *const c_void, val2: *const c_void) -> c_int;
    pub fn rcutils_hash_map_init(
        hash_map: *mut rcutils_hash_map_t,
        initial_capacity: usize,
        key_size: usize,
        data_size: usize,
        key_hashing_func: rcutils_hash_map_key_hasher_t,
        key_cmp_func: rcutils_hash_map_key_cmp_t,
        allocator: *const rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_hash_map_fini(hash_map: *mut rcutils_hash_map_t) -> rcutils_ret_t;
    pub fn rcutils_hash_map_set(
        hash_map: *mut rcutils_hash_map_t,
        key: *const c_void,
        value: *const c_void,
    ) -> rcutils_ret_t;
    pub fn rcutils_hash_map_unset(
        hash_map: *mut rcutils_hash_map_t,
        key: *const c_void,
    ) -> rcutils_ret_t;
    pub fn rcutils_hash_map_key_exists(
        hash_map: *const rcutils_hash_map_t,
        key: *const c_void,
    ) -> bool;
    pub fn rcutils_hash_map_get(
        hash_map: *const rcutils_hash_map_t,
        key: *const c_void,
        data: *mut c_void,
    ) -> rcutils_ret_t;
    pub fn rcutils_hash_map_get_next_key_and_data(
        hash_map: *const rcutils_hash_map_t,
        previous_key: *const c_void,
        key: *mut c_void,
        data: *mut c_void,
    ) -> rcutils_ret_t;

    pub fn rcutils_get_zero_initialized_char_array() -> rcutils_char_array_t;
    pub fn rcutils_char_array_init(
        char_array: *mut rcutils_char_array_t,
        buffer_capacity: usize,
        allocator: *const rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_char_array_fini(char_array: *mut rcutils_char_array_t) -> rcutils_ret_t;
    pub fn rcutils_char_array_vsprintf(
        char_array: *mut rcutils_char_array_t,
        format: *const c_char,
        args: VaList<'_>,
    ) -> rcutils_ret_t;
    pub fn rcutils_char_array_strncat(
        char_array: *mut rcutils_char_array_t,
        src: *const c_char,
        n: usize,
    ) -> rcutils_ret_t;

    pub fn rcutils_sha256_init(ctx: *mut rcutils_sha256_ctx_t);
    pub fn rcutils_sha256_update(ctx: *mut rcutils_sha256_ctx_t, data: *const u8, data_len: usize);
    pub fn rcutils_sha256_final(ctx: *mut rcutils_sha256_ctx_t, output_hash: *mut u8);

    pub fn rcutils_logging_initialize_with_allocator(
        allocator: rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_logging_set_output_handler(function: rcutils_logging_output_handler_t);
    pub fn rcutils_logging_set_default_logger_level(level: c_int);
    pub fn rcutils_logging_set_logger_level(name: *const c_char, level: c_int) -> rcutils_ret_t;
    pub fn rcutils_logging_format_message(
        location: *const rcutils_log_location_t,
        severity: c_int,
        name: *const c_char,
        timestamp: rcutils_time_point_value_t,
        msg: *const c_char,
        logging_output: *mut rcutils_char_array_t,
    ) -> rcutils_ret_t;
    pub fn rcutils_logging_console_output_handler(
        location: *const rcutils_log_location_t,
        severity: c_int,
        name: *const c_char,
        timestamp: rcutils_time_point_value_t,
        format: *const c_char,
        args: *mut VaList<'_>,
    );
}

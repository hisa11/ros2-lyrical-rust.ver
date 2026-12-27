//! `rcutils/logging.h`
//!
//! ログ1件ごとに通る `rcutils_logging_logger_is_enabled_for` を速く、かつスレッド安全にする。
//!
//! - 全ロガーの実効レベルの最小と最大を1つのatomicに持つ（[`Gate`]）。大半の呼び出しは
//!   これだけで決まり、名前を読まない。
//! - 決まらないときだけ読み取りロックを取り、名前を1回なめる間に全ての祖先を調べる。
//! - ユーザのコード（アロケータ、出力ハンドラ）はロックの外で呼ぶ。
use core::ffi::{CStr, VaList, c_char, c_int, c_void};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

use ros2_abi::rcutils::*;
use ros2_abi::{
    check_allocator, check_arg, set_error, set_error_fmt, write_stderr, write_stderr_fmt,
};

use crate::char_array::{append, rcutils_char_array_fini, rcutils_char_array_vsprintf};
use crate::env::rcutils_get_env;
use crate::error::{rcutils_get_error_string, rcutils_reset_error};
use crate::hash_map::{DJB2_INIT, djb2_step};
use crate::strings::{rcutils_strdup, rcutils_strerror};
use crate::time::{TimeText, date_text, nanoseconds_text, rcutils_system_time_now, seconds_text};
use crate::util::{Digits, bytes};

const DEFAULT_LEVEL: c_int = RCUTILS_LOG_SEVERITY_INFO;
const MAX_FORMAT_LEN: usize = 2048;
const DEFAULT_FORMAT: &[u8] = b"[{severity}] [{time}] [{name}]: {message}";

// ---- 公開データシンボル ----

const SEVERITY_COUNT: usize = RCUTILS_LOG_SEVERITY_FATAL as usize + 1;

#[repr(transparent)]
pub struct SeverityNames([*const c_char; SEVERITY_COUNT]);
// SAFETY: 書き換えられない文字列リテラルへのポインタだけを持つ。
unsafe impl Sync for SeverityNames {}

/// レベルの値で引く名前の表。定義の無い値はnull。
#[unsafe(no_mangle)]
pub static g_rcutils_log_severity_names: SeverityNames = {
    let mut names = [null(); SEVERITY_COUNT];
    names[RCUTILS_LOG_SEVERITY_UNSET as usize] = c"UNSET".as_ptr();
    names[RCUTILS_LOG_SEVERITY_DEBUG as usize] = c"DEBUG".as_ptr();
    names[RCUTILS_LOG_SEVERITY_INFO as usize] = c"INFO".as_ptr();
    names[RCUTILS_LOG_SEVERITY_WARN as usize] = c"WARN".as_ptr();
    names[RCUTILS_LOG_SEVERITY_ERROR as usize] = c"ERROR".as_ptr();
    names[RCUTILS_LOG_SEVERITY_FATAL as usize] = c"FATAL".as_ptr();
    SeverityNames(names)
};

/// ヘッダのマクロが直接読むフラグ。Cからは `bool` に見える。
#[unsafe(no_mangle)]
pub static g_rcutils_logging_initialized: AtomicBool = AtomicBool::new(false);

const SEVERITIES: [(c_int, &CStr); 6] = [
    (RCUTILS_LOG_SEVERITY_UNSET, c"UNSET"),
    (RCUTILS_LOG_SEVERITY_DEBUG, c"DEBUG"),
    (RCUTILS_LOG_SEVERITY_INFO, c"INFO"),
    (RCUTILS_LOG_SEVERITY_WARN, c"WARN"),
    (RCUTILS_LOG_SEVERITY_ERROR, c"ERROR"),
    (RCUTILS_LOG_SEVERITY_FATAL, c"FATAL"),
];

fn severity_name(severity: c_int) -> Option<&'static CStr> {
    SEVERITIES.iter().find(|(value, _)| *value == severity).map(|(_, name)| *name)
}

// ---- ロガーごとのレベル ----

#[derive(Clone, Copy)]
struct Entry {
    /// nullなら空き。
    name: *mut c_char,
    len: usize,
    hash: usize,
    level: c_int,
}
const VACANT: Entry = Entry { name: null_mut(), len: 0, hash: 0, level: 0 };

/// 開番地法の表。要素の削除は [`Levels::release`] でまとめて行うときだけ。
struct Levels {
    entries: *mut Entry,
    /// 0か2の冪。
    capacity: usize,
    size: usize,
}

const INITIAL_LEVELS: usize = 8;

impl Levels {
    const EMPTY: Self = Self { entries: null_mut(), capacity: 0, size: 0 };

    fn entries(&self) -> &[Entry] {
        if self.capacity == 0 {
            return &[];
        }
        // SAFETY: `entries` は `capacity` 個の初期化済み要素を指す。
        unsafe { core::slice::from_raw_parts(self.entries, self.capacity) }
    }

    /// 一致する要素、または入れるべき空きの位置。表が空ならNone。
    fn position(&self, hash: usize, name: &[u8]) -> Option<usize> {
        let entries = self.entries();
        let mask = entries.len().checked_sub(1)?;
        let mut at = hash & mask;
        loop {
            let entry = entries.get(at)?;
            if entry.name.is_null()
                || (entry.hash == hash && entry.len == name.len()) && {
                    // SAFETY: 空きでない要素の `name` は `len` バイトの複製を指す。
                    unsafe {
                        core::slice::from_raw_parts(entry.name.cast::<u8>(), entry.len) == name
                    }
                }
            {
                return Some(at);
            }
            // 負荷率を3/4未満に保つので、必ず空きに当たる。
            at = (at + 1) & mask;
        }
    }

    fn get(&self, hash: usize, name: &[u8]) -> Option<c_int> {
        let entry = self.entries().get(self.position(hash, name)?)?;
        (!entry.name.is_null()).then_some(entry.level)
    }

    /// 自分から祖先へたどって最初に見つかる、UNSETでないレベル。
    fn effective(&self, name: &[u8]) -> Option<c_int> {
        if self.size == 0 {
            return None;
        }
        // 先頭からなめる間に、'.' の手前までの名前（＝祖先）のハッシュが順に得られる。
        // 後で見つかるものほど自分に近いので、上書きしていけばよい。
        let mut found = None;
        let mut hash = DJB2_INIT;
        let mut consider = |hash, prefix| {
            if let Some(level) = self.get(hash, prefix)
                && level != RCUTILS_LOG_SEVERITY_UNSET
            {
                found = Some(level);
            }
        };
        for (i, &byte) in name.iter().enumerate() {
            if byte == b'.' {
                consider(hash, name.get(..i).unwrap_or(name));
            }
            hash = djb2_step(hash, byte);
        }
        consider(hash, name);
        found
    }

    unsafe fn allocate(allocator: &rcutils_allocator_t, capacity: usize) -> *mut Entry {
        let entries = allocator.alloc(capacity * size_of::<Entry>()).cast::<Entry>();
        if !entries.is_null() {
            for i in 0..capacity {
                entries.add(i).write(VACANT);
            }
        }
        entries
    }

    fn is_full(&self) -> bool {
        self.size + 1 > self.capacity / 4 * 3
    }

    /// `entries`（空の表）へ引っ越し、不要になった古い領域を返す。
    unsafe fn rehash_into(&mut self, entries: *mut Entry, capacity: usize) -> *mut Entry {
        let old = core::mem::replace(self, Self { entries, capacity, size: 0 });
        for entry in old.entries().iter().filter(|entry| !entry.name.is_null()) {
            self.insert(*entry);
        }
        old.entries
    }

    unsafe fn insert(&mut self, entry: Entry) {
        let name = core::slice::from_raw_parts(entry.name.cast::<u8>(), entry.len);
        if let Some(at) = self.position(entry.hash, name) {
            *self.entries.add(at) = entry;
            self.size += 1;
        }
    }

    unsafe fn release(self, allocator: &rcutils_allocator_t) {
        for entry in self.entries().iter().filter(|entry| !entry.name.is_null()) {
            allocator.free(entry.name.cast());
        }
        allocator.free(self.entries.cast());
    }
}

// ---- 出力書式 ----

#[derive(Clone, Copy)]
enum Part {
    Literal { start: usize, end: usize },
    Severity,
    Name,
    Message,
    FunctionName,
    ShortFileName,
    FileName,
    Time,
    DateTime,
    Nanoseconds,
    LineNumber,
}

const TOKENS: [(&[u8], Part); 10] = [
    (b"severity", Part::Severity),
    (b"name", Part::Name),
    (b"message", Part::Message),
    (b"function_name", Part::FunctionName),
    (b"short_file_name", Part::ShortFileName),
    (b"file_name", Part::FileName),
    (b"time", Part::Time),
    (b"date_time_with_ms", Part::DateTime),
    (b"time_as_nanoseconds", Part::Nanoseconds),
    (b"line_number", Part::LineNumber),
];

/// 解析済みの出力書式。
struct Format {
    text: Vec<u8>,
    parts: Vec<Part>,
}

/// `\x1b`, `\a`, `\b`, `\n`, `\r`, `\t` を1文字に戻す。それ以外の `\` はそのまま残す。
fn decode_escapes(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((&byte, tail)) = rest.split_first() {
        let decoded = match (byte, tail) {
            (b'\\', [b'x', b'1', b'b', after @ ..]) => Some((0x1b, after)),
            (b'\\', [b'a', after @ ..]) => Some((0x07, after)),
            (b'\\', [b'b', after @ ..]) => Some((0x08, after)),
            (b'\\', [b'n', after @ ..]) => Some((b'\n', after)),
            (b'\\', [b'r', after @ ..]) => Some((b'\r', after)),
            (b'\\', [b't', after @ ..]) => Some((b'\t', after)),
            // 未知のエスケープは続く1文字ごと写す。`\\n` の後ろの `\n` を解釈しないため。
            (b'\\', [next, after @ ..]) => {
                out.push(b'\\');
                Some((*next, after))
            }
            _ => None,
        };
        let (byte, tail) = decoded.unwrap_or((byte, tail));
        out.push(byte);
        rest = tail;
    }
    out
}

impl Format {
    fn parse(raw: &[u8]) -> Self {
        let text = decode_escapes(&raw[..raw.len().min(MAX_FORMAT_LEN - 1)]);
        let mut parts = Vec::new();
        let mut literal = 0;
        let mut at = 0;
        while let Some(open) = text[at..].iter().position(|&c| c == b'{') {
            let open = at + open;
            let Some(close) = text[open..].iter().position(|&c| c == b'}') else {
                break;
            };
            let close = open + close;
            let token = text.get(open + 1..close).unwrap_or_default();
            if let Some((_, part)) = TOKENS.iter().find(|(name, _)| *name == token) {
                if literal < open {
                    parts.push(Part::Literal { start: literal, end: open });
                }
                parts.push(*part);
                at = close + 1;
                literal = at;
            } else {
                // トークンではなかった。'{' は地の文で、次の文字から探し直す。
                at = open + 1;
            }
        }
        if literal < text.len() {
            parts.push(Part::Literal { start: literal, end: text.len() });
        }
        Self { text, parts }
    }
}

// ---- 共有状態 ----

#[derive(Clone, Copy, PartialEq)]
enum Colorize {
    Never,
    Always,
    IfTerminal,
}

struct State {
    allocator: rcutils_allocator_t,
    levels: Levels,
    /// falseの間は `levels` を使わない（初期化に失敗した、または終了済み）。
    levels_valid: bool,
    format: Option<Arc<Format>>,
    stream: *mut libc::FILE,
    colorize: Colorize,
}
// SAFETY: 中のポインタは、このロックの下で管理する確保済み領域と、libcが排他するFILE。
unsafe impl Send for State {}
unsafe impl Sync for State {}

static STATE: RwLock<State> = RwLock::new(State {
    allocator: rcutils_allocator_t::ZERO,
    levels: Levels::EMPTY,
    levels_valid: false,
    format: None,
    stream: null_mut(),
    colorize: Colorize::IfTerminal,
});

/// 初期化と終了を直列にする。`STATE` より先に取る。
static LIFECYCLE: Mutex<()> = Mutex::new(());

static DEFAULT_LOGGER_LEVEL: AtomicI32 = AtomicI32::new(0);
static OUTPUT_HANDLER: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static GATE: Gate = Gate(AtomicU64::new(Gate::pack(c_int::MIN, c_int::MAX)));

// panicはabortなのでロックが汚染されることはない。
fn read_state() -> RwLockReadGuard<'static, State> {
    if let Ok(state) = STATE.try_read() {
        return state;
    }
    // 待つと `errno` が変わる。ログのマクロは有効かどうかを調べたあとで引数を評価するので、
    // 戻しておかないと `strerror(errno)` の文面が変わる。
    // SAFETY: このスレッドの `errno`。
    let errno = unsafe { &mut *libc::__errno_location() };
    let saved = *errno;
    let state = STATE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    *errno = saved;
    state
}
fn write_state() -> RwLockWriteGuard<'static, State> {
    STATE.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}
fn lock_lifecycle() -> MutexGuard<'static, ()> {
    LIFECYCLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `fork` の間だけ、呼んだスレッドが両方のロックを持つ。
mod fork {
    use super::*;
    use core::cell::UnsafeCell;

    type Locks = (RwLockWriteGuard<'static, State>, MutexGuard<'static, ()>);
    struct Held(UnsafeCell<Option<Locks>>);
    // SAFETY: 中身は、両方のロックを持っているスレッドだけが触る。
    unsafe impl Sync for Held {}
    static HELD: Held = Held(UnsafeCell::new(None));

    unsafe extern "C" fn prepare() {
        let lifecycle = lock_lifecycle();
        let state = write_state();
        *HELD.0.get() = Some((state, lifecycle));
    }

    unsafe extern "C" fn release() {
        // 取り出してから放す。放したあとの `HELD` は、次に `fork` するスレッドのもの。
        let locks = (*HELD.0.get()).take();
        drop(locks);
    }

    ros2_abi::at_fork!(prepare, release, release);
}

/// 設定されている全レベル（既定値を含む）の最小と最大。
///
/// 最小より下のログは必ず無効、最大以上のログは必ず有効。
/// 名前を見ないと決められない状態では全範囲に広げておく。
struct Gate(AtomicU64);

impl Gate {
    const fn pack(min: c_int, max: c_int) -> u64 {
        (min as u32 as u64) << 32 | max as u32 as u64
    }

    #[inline]
    fn decide(&self, severity: c_int) -> Option<bool> {
        let packed = self.0.load(Ordering::Relaxed);
        let (min, max) = ((packed >> 32) as u32 as c_int, packed as u32 as c_int);
        if severity < min {
            Some(false)
        } else if severity >= max {
            Some(true)
        } else {
            None
        }
    }

    /// `state` の書き込みロックを持ったまま呼ぶ。
    fn refresh(&self, state: &State) {
        let default = DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed);
        // -1 はエラーを表す値と重なるので、必ず遅い経路で扱う。
        let (min, max) = if !state.levels_valid || default == -1 {
            (c_int::MIN, c_int::MAX)
        } else {
            state
                .levels
                .entries()
                .iter()
                .filter(|entry| !entry.name.is_null() && entry.level != RCUTILS_LOG_SEVERITY_UNSET)
                .fold((default, default), |(min, max), entry| {
                    (min.min(entry.level), max.max(entry.level))
                })
        };
        self.0.store(Self::pack(min, max), Ordering::Relaxed);
    }
}

// ---- 初期化と終了 ----

/// `RCUTILS_LOGGING_AUTOINIT`
#[inline]
fn autoinit() {
    if !g_rcutils_logging_initialized.load(Ordering::Acquire) {
        autoinit_slow();
    }
}

#[cold]
fn autoinit_slow() {
    // SAFETY: 既定アロケータは常に有効。エラー文字列は終端されている。
    unsafe {
        if rcutils_logging_initialize() != RCUTILS_RET_OK {
            write_stderr!(c"[rcutils|logging] error initializing logging: ");
            report_error();
        }
    }
}

/// 直近のエラーをstderrに出して消す。
#[cold]
unsafe fn report_error() {
    write_stderr_ptr(rcutils_get_error_string().str.as_ptr());
    rcutils_reset_error();
    write_stderr!(c"\n");
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_initialize() -> rcutils_ret_t {
    rcutils_logging_initialize_with_allocator(crate::allocator::DEFAULT)
}

/// 最初に渡された有効なアロケータだけが使われる。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_allocator_initialize(
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_allocator!(allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let mut state = write_state();
    if !allocator_is_valid(&state.allocator) {
        state.allocator = *allocator;
    }
    RCUTILS_RET_OK
}

/// 0か1を取る環境変数。空なら `Ok(None)`、読めない値はエラーを設定して `Err`。
unsafe fn env_flag(name: &CStr, zero: &CStr, one: &CStr) -> Result<Option<bool>, ()> {
    let mut value = null();
    let failure = rcutils_get_env(name.as_ptr(), &raw mut value);
    if !failure.is_null() {
        set_error_fmt!(c"Error getting environment variable %s: %s", name.as_ptr(), failure);
        return Err(());
    }
    match bytes(value) {
        b"" => Ok(None),
        b"0" => Ok(Some(false)),
        b"1" => Ok(Some(true)),
        _ => {
            set_error_fmt!(
                c"Warning: unexpected value [%s] specified for %s. Valid values are 0 (%s) or 1 (%s).",
                value,
                name.as_ptr(),
                zero.as_ptr(),
                one.as_ptr()
            );
            Err(())
        }
    }
}

unsafe fn default_level_from_env(allocator: rcutils_allocator_t) -> c_int {
    let mut value = null();
    let failure = rcutils_get_env(c"RCUTILS_DEFAULT_LOGGER_DEFAULT_LEVEL".as_ptr(), &raw mut value);
    if !failure.is_null() {
        set_error_fmt!(
            c"Error getting environment variable RCUTILS_DEFAULT_LOGGER_DEFAULT_LEVEL: %s",
            failure
        );
        return DEFAULT_LEVEL;
    }
    if *value == 0 {
        return DEFAULT_LEVEL;
    }
    let mut level = DEFAULT_LEVEL;
    if rcutils_logging_severity_level_from_string(value, allocator, &raw mut level)
        != RCUTILS_RET_OK
    {
        set_error_fmt!(
            c"Invalid severity level '%s' in RCUTILS_DEFAULT_LOGGER_DEFAULT_LEVEL. Using default.",
            value
        );
        return DEFAULT_LEVEL;
    }
    level
}

unsafe fn stream_from_env() -> Result<*mut libc::FILE, rcutils_ret_t> {
    unsafe extern "C" {
        static stdout: *mut libc::FILE;
        static stderr: *mut libc::FILE;
    }
    let mut legacy = null();
    let failure =
        rcutils_get_env(c"RCUTILS_CONSOLE_STDOUT_LINE_BUFFERED".as_ptr(), &raw mut legacy);
    if !failure.is_null() {
        set_error_fmt!(
            c"Error getting environment variable RCUTILS_CONSOLE_STDOUT_LINE_BUFFERED: %s",
            failure
        );
        return Err(RCUTILS_RET_ERROR);
    }
    if *legacy != 0 {
        write_stderr!(
            c"RCUTILS_CONSOLE_STDOUT_LINE_BUFFERED is now ignored. Please set RCUTILS_LOGGING_USE_STDOUT and RCUTILS_LOGGING_BUFFERED_STREAM to control the stream and the buffering of log messages.\n"
        );
    }
    let use_stdout = env_flag(c"RCUTILS_LOGGING_USE_STDOUT", c"use stderr", c"use stdout")
        .map_err(|()| RCUTILS_RET_INVALID_ARGUMENT)?;
    let stream = if use_stdout == Some(true) { stdout } else { stderr };

    let buffered = env_flag(c"RCUTILS_LOGGING_BUFFERED_STREAM", c"not buffered", c"buffered")
        .map_err(|()| RCUTILS_RET_INVALID_ARGUMENT)?;
    if let Some(buffered) = buffered {
        let mode = if buffered { libc::_IOLBF } else { libc::_IONBF };
        if libc::setvbuf(stream, null_mut(), mode, 0) != 0 {
            let mut reason = [0 as c_char; 1024];
            rcutils_strerror(reason.as_mut_ptr(), reason.len());
            set_error_fmt!(c"Error setting stream buffering mode: %s", reason.as_ptr());
            return Err(RCUTILS_RET_ERROR);
        }
    }
    Ok(stream)
}

unsafe fn format_from_env() -> Format {
    let mut value = null();
    let failure = rcutils_get_env(c"RCUTILS_CONSOLE_OUTPUT_FORMAT".as_ptr(), &raw mut value);
    if !failure.is_null() {
        set_error_fmt!(
            c"Failed to get output format from env. variable [%s]. Using default output format.",
            failure
        );
        return Format::parse(DEFAULT_FORMAT);
    }
    match bytes(value) {
        b"" => Format::parse(DEFAULT_FORMAT),
        custom => Format::parse(custom),
    }
}

/// 初期化で決める設定。
struct Settings {
    stream: *mut libc::FILE,
    colorize: Colorize,
    format: Arc<Format>,
    /// `INITIAL_LEVELS` 個ぶんの空の表
    entries: *mut Entry,
}

impl Settings {
    unsafe fn from_env(allocator: &rcutils_allocator_t) -> Result<Self, rcutils_ret_t> {
        let stream = stream_from_env()?;
        let colorize =
            match env_flag(c"RCUTILS_COLORIZED_OUTPUT", c"force color", c"force no color") {
                Ok(None) => Colorize::IfTerminal,
                Ok(Some(false)) => Colorize::Never,
                Ok(Some(true)) => Colorize::Always,
                Err(()) => return Err(RCUTILS_RET_INVALID_ARGUMENT),
            };
        let format = Arc::new(format_from_env());
        let entries = Levels::allocate(allocator, INITIAL_LEVELS);
        if entries.is_null() {
            set_error!(
                c"Failed to initialize map for logger severities [error not set]. Severities will not be configurable."
            );
            return Err(RCUTILS_RET_ERROR);
        }
        Ok(Self { stream, colorize, format, entries })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_initialize_with_allocator(
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    if g_rcutils_logging_initialized.load(Ordering::Acquire) {
        return RCUTILS_RET_OK;
    }
    let allocator = {
        let _lifecycle = lock_lifecycle();
        if g_rcutils_logging_initialized.load(Ordering::Acquire) {
            // 待っている間に他のスレッドが初期化を終えた。
            return RCUTILS_RET_OK;
        }
        check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
        OUTPUT_HANDLER
            .store(rcutils_logging_console_output_handler as *mut c_void, Ordering::Release);
        let preset = read_state().allocator;
        if allocator_is_valid(&preset) { preset } else { allocator }
    };

    // アロケータがログを出すと、ここへ再び入ってくる。ロックを離して準備し、採用するときに取り直す。
    let default_level = default_level_from_env(allocator);
    let settings = Settings::from_env(&allocator);

    let lifecycle = lock_lifecycle();
    if g_rcutils_logging_initialized.load(Ordering::Acquire) {
        // 準備している間に、他のスレッドか、アロケータの出したログが初期化を終えた。
        drop(lifecycle);
        if let Ok(settings) = settings {
            allocator.free(settings.entries.cast());
        }
        return RCUTILS_RET_OK;
    }
    DEFAULT_LOGGER_LEVEL.store(default_level, Ordering::Relaxed);
    let settings = match settings {
        Ok(settings) => settings,
        Err(ret) => return ret,
    };
    let old = {
        let mut state = write_state();
        state.allocator = allocator;
        state.format = Some(settings.format);
        state.stream = settings.stream;
        state.colorize = settings.colorize;
        state.levels_valid = true;
        let levels = Levels { entries: settings.entries, capacity: INITIAL_LEVELS, size: 0 };
        let old = core::mem::replace(&mut state.levels, levels);
        GATE.refresh(&state);
        old
    };
    g_rcutils_logging_initialized.store(true, Ordering::Release);
    drop(lifecycle);
    // 終了処理を経ずにフラグだけ倒されて再初期化された場合の残り。
    old.release(&allocator);
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_shutdown() -> rcutils_ret_t {
    let lifecycle = lock_lifecycle();
    if !g_rcutils_logging_initialized.load(Ordering::Acquire) {
        return RCUTILS_RET_OK;
    }
    let (levels, allocator) = {
        let mut state = write_state();
        state.levels_valid = false;
        state.format = None;
        let levels = core::mem::replace(&mut state.levels, Levels::EMPTY);
        let allocator = core::mem::replace(&mut state.allocator, rcutils_allocator_t::ZERO);
        GATE.refresh(&state);
        g_rcutils_logging_initialized.store(false, Ordering::Release);
        (levels, allocator)
    };
    drop(lifecycle);
    levels.release(&allocator);
    RCUTILS_RET_OK
}

// ---- 設定の読み書き ----

/// 大文字小文字を区別しない。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_severity_level_from_string(
    severity_string: *const c_char,
    allocator: rcutils_allocator_t,
    severity: *mut c_int,
) -> rcutils_ret_t {
    check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(severity_string, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(severity, RCUTILS_RET_INVALID_ARGUMENT);
    let upper = rcutils_strdup(severity_string, allocator);
    if upper.is_null() {
        set_error!(c"failed to allocate memory for uppercase string");
        return RCUTILS_RET_BAD_ALLOC;
    }
    let found =
        SEVERITIES.iter().find(|(_, name)| bytes(upper).eq_ignore_ascii_case(name.to_bytes()));
    allocator.free(upper.cast());
    match found {
        Some((value, _)) => {
            *severity = *value;
            RCUTILS_RET_OK
        }
        None => RCUTILS_RET_LOGGING_SEVERITY_STRING_INVALID,
    }
}

fn output_handler() -> rcutils_logging_output_handler_t {
    let handler = OUTPUT_HANDLER.load(Ordering::Acquire);
    // SAFETY: 格納するのは `set_output_handler` と初期化だけで、どちらもこの型の値を入れる。
    // nullは `None` と同じ表現。
    unsafe { core::mem::transmute::<*mut c_void, rcutils_logging_output_handler_t>(handler) }
}

#[unsafe(no_mangle)]
pub extern "C" fn rcutils_logging_get_output_handler() -> rcutils_logging_output_handler_t {
    autoinit();
    output_handler()
}

/// nullを渡すと出力しなくなる。
#[unsafe(no_mangle)]
pub extern "C" fn rcutils_logging_set_output_handler(function: rcutils_logging_output_handler_t) {
    autoinit();
    let handler = function.map_or(null_mut(), |handler| handler as *mut c_void);
    OUTPUT_HANDLER.store(handler, Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "C" fn rcutils_logging_get_default_logger_level() -> c_int {
    autoinit();
    DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed)
}

/// UNSETを渡すと既定値（INFO）に戻る。
#[unsafe(no_mangle)]
pub extern "C" fn rcutils_logging_set_default_logger_level(level: c_int) {
    autoinit();
    let level = if level == RCUTILS_LOG_SEVERITY_UNSET { DEFAULT_LEVEL } else { level };
    let state = write_state();
    DEFAULT_LOGGER_LEVEL.store(level, Ordering::Relaxed);
    GATE.refresh(&state);
}

/// 祖先をたどらず、その名前に設定された値だけを返す。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_get_logger_level(name: *const c_char) -> c_int {
    if name.is_null() {
        autoinit();
        return -1;
    }
    rcutils_logging_get_logger_leveln(name, libc::strlen(name))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_get_logger_leveln(
    name: *const c_char,
    name_length: usize,
) -> c_int {
    autoinit();
    if name.is_null() {
        return -1;
    }
    if name_length == 0 {
        return DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed);
    }
    let name = core::slice::from_raw_parts(name.cast(), libc::strnlen(name, name_length));
    let hash = name.iter().fold(DJB2_INIT, |hash, &byte| djb2_step(hash, byte));
    let state = read_state();
    if !state.levels_valid {
        return RCUTILS_LOG_SEVERITY_UNSET;
    }
    state.levels.get(hash, name).unwrap_or(RCUTILS_LOG_SEVERITY_UNSET)
}

/// 自分に設定が無ければ、'.' で区切った祖先、既定値の順に探す。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_get_logger_effective_level(name: *const c_char) -> c_int {
    autoinit();
    if name.is_null() {
        return -1;
    }
    let level = {
        let state = read_state();
        state.levels_valid.then(|| state.levels.effective(bytes(name)))
    };
    match level {
        Some(level) => level.unwrap_or_else(|| DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed)),
        None => {
            set_error_fmt!(
                c"Error getting severity level for logger named '%s': logging is not initialized",
                name
            );
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_set_logger_level(
    name: *const c_char,
    level: c_int,
) -> rcutils_ret_t {
    autoinit();
    if name.is_null() {
        set_error!(c"Invalid logger name");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if !read_state().levels_valid {
        set_error!(c"Logger severity level map is invalid");
        return RCUTILS_RET_LOGGING_SEVERITY_MAP_INVALID;
    }
    if !(0..SEVERITY_COUNT as c_int).contains(&level) {
        set_error!(c"Invalid severity level specified for logger");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if severity_name(level).is_none() {
        set_error!(c"Unable to determine severity_string for severity");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    store_level(name, level)
}

/// 表を書き換える。確保と解放はロックの外で行い、戻ってきたら状況を確かめ直す。
unsafe fn store_level(name: *const c_char, level: c_int) -> rcutils_ret_t {
    let key = bytes(name);
    let hash = key.iter().fold(DJB2_INIT, |hash, &byte| djb2_step(hash, byte));
    let mut copy: *mut c_char = null_mut();
    let mut spare: (*mut Entry, usize) = (null_mut(), 0);
    let mut allocator;
    let ret = loop {
        let mut state = write_state();
        allocator = state.allocator;
        let existing = state.levels.position(hash, key).filter(|&at| {
            state.levels.entries().get(at).is_some_and(|entry| !entry.name.is_null())
        });
        if !state.levels_valid {
            break RCUTILS_RET_LOGGING_SEVERITY_MAP_INVALID;
        } else if let Some(at) = existing {
            (*state.levels.entries.add(at)).level = level;
        } else if copy.is_null() {
            drop(state);
            copy = rcutils_strdup(name, allocator);
            if copy.is_null() {
                break RCUTILS_RET_ERROR;
            }
            continue;
        } else {
            if state.levels.is_full() {
                let wanted = state.levels.capacity * 2;
                if spare.1 != wanted {
                    drop(state);
                    allocator.free(spare.0.cast());
                    spare = (Levels::allocate(&allocator, wanted), wanted);
                    if spare.0.is_null() {
                        break RCUTILS_RET_ERROR;
                    }
                    continue;
                }
                spare = (state.levels.rehash_into(spare.0, spare.1), 0);
            }
            state.levels.insert(Entry { name: copy, len: key.len(), hash, level });
            copy = null_mut();
        }
        if key.is_empty() {
            // 空の名前はルート。既定値も一緒に変える。
            DEFAULT_LOGGER_LEVEL.store(level, Ordering::Relaxed);
        }
        GATE.refresh(&state);
        break RCUTILS_RET_OK;
    };
    allocator.free(copy.cast());
    allocator.free(spare.0.cast());
    if ret != RCUTILS_RET_OK {
        set_error_fmt!(
            c"Error setting severity level for logger named '%s': failed to store the level",
            name
        );
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_logger_is_enabled_for(
    name: *const c_char,
    severity: c_int,
) -> bool {
    autoinit();
    match GATE.decide(severity) {
        Some(enabled) => enabled,
        None => is_enabled_slow(name, severity),
    }
}

#[inline(never)]
unsafe fn is_enabled_slow(name: *const c_char, severity: c_int) -> bool {
    if name.is_null() {
        return severity >= DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed);
    }
    let level = rcutils_logging_get_logger_effective_level(name);
    if level == -1 {
        write_stderr_fmt!(
            c"Error determining if logger '%s' is enabled for severity '%d'\n",
            name,
            severity
        );
        return false;
    }
    severity >= level
}

// ---- 出力 ----

unsafe fn log(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    format: *const c_char,
    args: &mut VaList<'_>,
) {
    let mut now = 0;
    if rcutils_system_time_now(&raw mut now) != RCUTILS_RET_OK {
        write_stderr!(c"Failed to get timestamp while doing a console logging.\n");
        return;
    }
    if let Some(handler) = output_handler() {
        let name = if name.is_null() { c"".as_ptr() } else { name };
        handler(location, severity, name, now, format, args);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_log(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    format: *const c_char,
    mut args: ...
) {
    if rcutils_logging_logger_is_enabled_for(name, severity) {
        log(location, severity, name, format, &mut args);
    }
}

/// レベルの判定をせずに出力する。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_log_internal(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    format: *const c_char,
    mut args: ...
) {
    log(location, severity, name, format, &mut args);
}

struct Record<'a> {
    location: Option<&'a rcutils_log_location_t>,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    message: &'a [u8],
}

impl Record<'_> {
    unsafe fn write(&self, format: &Format, output: *mut rcutils_char_array_t) -> rcutils_ret_t {
        let optional = |text: *const c_char| if text.is_null() { &[][..] } else { bytes(text) };
        for part in &format.parts {
            let scratch: TimeText;
            let text = match *part {
                Part::Literal { start, end } => format.text.get(start..end).unwrap_or_default(),
                Part::Message => self.message,
                Part::Name => optional(self.name),
                Part::Severity => match severity_name(self.severity) {
                    Some(name) => name.to_bytes(),
                    None => {
                        write_stderr_fmt!(c"unknown severity level: %d\n", self.severity);
                        return RCUTILS_RET_ERROR;
                    }
                },
                Part::FunctionName => {
                    self.location.map_or(&[][..], |location| optional(location.function_name))
                }
                Part::FileName => {
                    self.location.map_or(&[][..], |location| optional(location.file_name))
                }
                Part::ShortFileName => {
                    let path =
                        self.location.map_or(&[][..], |location| optional(location.file_name));
                    path.rsplit(|&c| c == b'/').next().unwrap_or_default()
                }
                Part::Time => {
                    scratch = seconds_text(self.timestamp);
                    scratch.as_bytes()
                }
                Part::Nanoseconds => {
                    scratch = nanoseconds_text(self.timestamp);
                    scratch.as_bytes()
                }
                Part::DateTime => {
                    let Some(date) = date_text(self.timestamp) else {
                        set_error!(c"failed to get localtime");
                        report_error();
                        return RCUTILS_RET_ERROR;
                    };
                    scratch = date;
                    scratch.as_bytes()
                }
                Part::LineNumber => match self.location {
                    Some(location) => {
                        let mut digits = Digits::new();
                        digits.push_u64(location.line_number as u64, 1);
                        scratch = digits;
                        // 10桁以上は切り捨てる（upstreamと同じ）。
                        let text = scratch.as_bytes();
                        &text[..text.len().min(9)]
                    }
                    None => &[],
                },
            };
            if append(output, text) != RCUTILS_RET_OK {
                report_error();
                return RCUTILS_RET_ERROR;
            }
        }
        RCUTILS_RET_OK
    }
}

/// `logging_output` の末尾に、設定された書式で1件分を追記する。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_format_message(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    msg: *const c_char,
    logging_output: *mut rcutils_char_array_t,
) -> rcutils_ret_t {
    let Some(format) = read_state().format.clone() else {
        return RCUTILS_RET_OK;
    };
    let message = if msg.is_null() { &[][..] } else { bytes(msg) };
    Record { location: location.as_ref(), severity, name, timestamp, message }
        .write(&format, logging_output)
}

const INLINE_BUFFER: usize = 1024;

/// スタック上の領域から始まり、足りなくなったらログ用アロケータへ移る文字列。
fn stack_backed(
    buffer: &mut [c_char; INLINE_BUFFER],
    allocator: rcutils_allocator_t,
) -> rcutils_char_array_t {
    buffer[0] = 0;
    rcutils_char_array_t {
        buffer: buffer.as_mut_ptr(),
        owns_buffer: false,
        buffer_length: 0,
        buffer_capacity: INLINE_BUFFER,
        allocator,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcutils_logging_console_output_handler(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    format: *const c_char,
    args: *mut VaList<'_>,
) {
    if !g_rcutils_logging_initialized.load(Ordering::Acquire) {
        write_stderr!(
            c"logging system isn't initialized: call to rcutils_logging_console_output_handler failed.\n"
        );
        return;
    }
    let color: &[u8] = match severity {
        RCUTILS_LOG_SEVERITY_DEBUG => b"\x1b[32m",
        RCUTILS_LOG_SEVERITY_INFO => b"\x1b[0m",
        RCUTILS_LOG_SEVERITY_WARN => b"\x1b[33m",
        RCUTILS_LOG_SEVERITY_ERROR | RCUTILS_LOG_SEVERITY_FATAL => b"\x1b[31m",
        _ => {
            write_stderr_fmt!(c"unknown severity level: %d\n", severity);
            return;
        }
    };
    let (allocator, stream, colorize, layout) = {
        let state = read_state();
        let Some(layout) = state.format.clone() else {
            // 別スレッドがちょうど終了処理をした。
            return;
        };
        (state.allocator, state.stream, state.colorize, layout)
    };
    let colorized = match colorize {
        Colorize::Always => true,
        Colorize::Never => false,
        Colorize::IfTerminal => libc::isatty(libc::fileno(stream)) != 0,
    };

    let mut message_buffer = [0; INLINE_BUFFER];
    let mut message = stack_backed(&mut message_buffer, allocator);
    let mut output_buffer = [0; INLINE_BUFFER];
    let mut output = stack_backed(&mut output_buffer, allocator);

    let mut compose = || {
        if colorized {
            check_step(append(&raw mut output, color), c"rcutils_char_array_strncat")?;
        }
        check_step(
            rcutils_char_array_vsprintf(&raw mut message, format, (*args).clone()),
            c"rcutils_char_array_vsprintf",
        )?;
        // `%c` に0を渡すと途中に終端が入る。上流と同じく、そこまでを出す。
        let text = bytes(message.buffer);
        let record =
            Record { location: location.as_ref(), severity, name, timestamp, message: text };
        check_step(record.write(&layout, &raw mut output), c"rcutils_logging_format_message")?;
        let end: &[u8] = if colorized { b"\x1b[0m\n" } else { b"\n" };
        check_step(append(&raw mut output, end), c"rcutils_char_array_strncat")
    };
    if compose().is_some() {
        // 改行まで含めて1回で渡す。非バッファのstderrでも1回の write(2) になり、行が混ざらない。
        libc::fwrite(output.buffer.cast(), 1, output.buffer_length - 1, stream);
    }
    for array in [&raw mut message, &raw mut output] {
        if rcutils_char_array_fini(array) != RCUTILS_RET_OK {
            write_stderr!(c"Failed to fini array.\n");
        }
    }
}

unsafe fn check_step(ret: rcutils_ret_t, step: &CStr) -> Option<()> {
    if ret == RCUTILS_RET_OK {
        return Some(());
    }
    write_stderr_fmt!(c"Error: %s failed with: %d\n", step.as_ptr(), ret);
    None
}

//! `rcutils/logging.h`
//!
//! ログ1件ごとに通る `rcutils_logging_logger_is_enabled_for` を速く、かつスレッド安全にする。
//!
//! - 全ロガーの実効レベルの最小と最大を1つのatomicに持つ（[`Gate`]）。大半の呼び出しは
//!   これだけで決まり、名前を読まない。
//! - 決まらないときだけ表を引き、名前を1回なめる間に全ての祖先を調べる。
//! - 読む側はロックを取らず、書く側を待たない（[`Reading`]）。実時間スレッドが、レベルを変えている
//!   優先度の低いスレッドを待つことはない。
//! - ユーザのコード（アロケータ、出力ハンドラ）はロックの外で呼ぶ。
use core::ffi::{CStr, VaList, c_char, c_int, c_void};
use core::ptr::{NonNull, null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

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

/// 表の1項目。`name` を最後に書いて公開し、そのあと変わるのは `level` だけ。
struct Entry {
    /// nullなら空き。
    name: AtomicPtr<c_char>,
    len: AtomicUsize,
    hash: AtomicUsize,
    level: AtomicI32,
}

impl Entry {
    /// 空きなら `None`。
    fn name(&self) -> Option<&[u8]> {
        let name = self.name.load(Ordering::Acquire);
        // SAFETY: `name` は `len` バイトの複製を指し、表を解放するまで残る。`len` は先に書いてある。
        (!name.is_null()).then(|| unsafe {
            core::slice::from_raw_parts(name.cast::<u8>(), self.len.load(Ordering::Relaxed))
        })
    }

    fn set(&self, name: *mut c_char, len: usize, hash: usize, level: c_int) {
        self.len.store(len, Ordering::Relaxed);
        self.hash.store(hash, Ordering::Relaxed);
        self.level.store(level, Ordering::Relaxed);
        self.name.store(name, Ordering::Release);
    }
}

/// `capacity` 個の [`Entry`] が後ろに続く。
struct Header {
    /// 2の冪。
    capacity: usize,
    size: AtomicUsize,
    /// 使わなくなった表の列の次。[`WRITER`] を持って触る。
    next_retired: AtomicPtr<Header>,
}

/// 開番地法の表。項目は増えるだけで、減るのは [`Levels::release`] で全部を消すとき。
#[derive(Clone, Copy)]
struct Levels(NonNull<Header>);

const INITIAL_LEVELS: usize = 8;

impl Levels {
    /// 空の表を作る。
    unsafe fn allocate(allocator: &rcutils_allocator_t, capacity: usize) -> Option<Self> {
        let bytes = size_of::<Header>() + capacity * size_of::<Entry>();
        let header = NonNull::new(allocator.alloc(bytes).cast::<Header>())?;
        header.write(Header {
            capacity,
            size: AtomicUsize::new(0),
            next_retired: AtomicPtr::new(null_mut()),
        });
        let entries = header.add(1).cast::<Entry>();
        for i in 0..capacity {
            entries.add(i).write(Entry {
                name: AtomicPtr::new(null_mut()),
                len: AtomicUsize::new(0),
                hash: AtomicUsize::new(0),
                level: AtomicI32::new(0),
            });
        }
        Some(Self(header))
    }

    fn header(&self) -> &Header {
        // SAFETY: 生きている表だけを `Levels` として持つ（読み手は `Reading`、書き手は `WRITER`）。
        unsafe { self.0.as_ref() }
    }

    fn entries(&self) -> &[Entry] {
        // SAFETY: `allocate` が、すぐ後ろに `capacity` 個を初期化してある。
        unsafe {
            core::slice::from_raw_parts(
                self.0.add(1).cast::<Entry>().as_ptr(),
                self.header().capacity,
            )
        }
    }

    /// 一致する項目、または入れるべき空き。
    fn find(&self, hash: usize, name: &[u8]) -> Option<&Entry> {
        let entries = self.entries();
        let mask = entries.len().checked_sub(1)?;
        let mut at = hash & mask;
        loop {
            let entry = entries.get(at)?;
            match entry.name() {
                None => return Some(entry),
                Some(used) if entry.hash.load(Ordering::Relaxed) == hash && used == name => {
                    return Some(entry);
                }
                // 負荷率を3/4未満に保つので、必ず空きに当たる。
                Some(_) => at = (at + 1) & mask,
            }
        }
    }

    fn get(&self, hash: usize, name: &[u8]) -> Option<c_int> {
        let entry = self.find(hash, name)?;
        entry.name().map(|_| entry.level.load(Ordering::Relaxed))
    }

    /// 自分から祖先へたどって最初に見つかる、UNSETでないレベル。
    fn effective(&self, name: &[u8]) -> Option<c_int> {
        if self.header().size.load(Ordering::Relaxed) == 0 {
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

    fn is_full(&self) -> bool {
        let header = self.header();
        header.size.load(Ordering::Relaxed) + 1 > header.capacity / 4 * 3
    }

    /// 無い名前を足す。[`WRITER`] を持つか、公開する前の表に対して呼ぶ。
    fn insert(&self, name: *mut c_char, len: usize, hash: usize, level: c_int) {
        // SAFETY: 呼び出し側が、`len` バイトの名前を渡す。
        let key = unsafe { core::slice::from_raw_parts(name.cast::<u8>(), len) };
        if let Some(entry) = self.find(hash, key) {
            entry.set(name, len, hash, level);
            self.header().size.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// 項目をすべて `other` から写す。名前の文字列は共有する。
    fn copy_from(&self, other: Self) {
        for entry in other.entries() {
            if let Some(name) = entry.name() {
                self.insert(
                    entry.name.load(Ordering::Relaxed),
                    name.len(),
                    entry.hash.load(Ordering::Relaxed),
                    entry.level.load(Ordering::Relaxed),
                );
            }
        }
    }

    /// 名前の文字列ごと解放する。
    unsafe fn release(self, allocator: &rcutils_allocator_t) {
        for entry in self.entries() {
            let name = entry.name.load(Ordering::Relaxed);
            if !name.is_null() {
                allocator.free(name.cast());
            }
        }
        allocator.free(self.0.as_ptr().cast());
    }
}

/// [`Writer::retired`] から切り離した列を解放する。名前は新しい表が使っているので残す。
unsafe fn release_retired(mut retired: *mut Header, allocator: &rcutils_allocator_t) {
    while let Some(header) = NonNull::new(retired) {
        retired = header.as_ref().next_retired.load(Ordering::Relaxed);
        allocator.free(header.as_ptr().cast());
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

/// 初期化で決まり、終了まで変わらない設定。
struct Config {
    allocator: rcutils_allocator_t,
    format: Format,
    stream: *mut libc::FILE,
    colorize: Colorize,
}
// SAFETY: allocator はどのスレッドから使ってもよいものを渡すのが呼び出し側との契約。FILE は libc が排他する。
unsafe impl Send for Config {}
// SAFETY: 同上。
unsafe impl Sync for Config {}

/// 使用中の表。初期化に失敗した、または終了済みの間は null。差し替えるのは `WRITER` を持つスレッド。
static LEVELS: AtomicPtr<Header> = AtomicPtr::new(null_mut());
/// `Arc::into_raw` したもの。初期化していない間は null。
static CONFIG: AtomicPtr<Config> = AtomicPtr::new(null_mut());

/// 書き換える側だけが触る状態。
struct Writer {
    allocator: rcutils_allocator_t,
    /// 初期化と終了のたびに進む。`allocator` が替わったかもしれないことを表す。
    generation: u64,
    /// 大きい表に引っ越したあと、読み手がまだ見ているかもしれない表の列。
    /// 引っ越すたびに倍になるので、合計しても使用中の表を超えない。
    retired: *mut Header,
}
// SAFETY: 指す先は、このロックの下で管理する確保済み領域。
unsafe impl Send for Writer {}

static WRITER: Mutex<Writer> =
    Mutex::new(Writer { allocator: rcutils_allocator_t::ZERO, generation: 0, retired: null_mut() });

impl Writer {
    fn levels(&self) -> Option<Levels> {
        NonNull::new(LEVELS.load(Ordering::Relaxed)).map(Levels)
    }

    /// `old` を `new` に差し替える。`new` には、もう全部の項目が入っていること。
    fn replace_levels(&mut self, old: Levels, new: Levels) {
        LEVELS.store(new.0.as_ptr(), Ordering::SeqCst);
        old.header().next_retired.store(self.retired, Ordering::Relaxed);
        self.retired = old.0.as_ptr();
    }

    /// 解放してよい古い表の列。読み手がいる間は次の機会に回す。
    fn take_retired(&mut self) -> *mut Header {
        if READERS.load(Ordering::SeqCst) != 0 {
            return null_mut();
        }
        core::mem::replace(&mut self.retired, null_mut())
    }
}

/// 初期化と終了を直列にする。`WRITER` より先に取る。
static LIFECYCLE: Mutex<()> = Mutex::new(());

static DEFAULT_LOGGER_LEVEL: AtomicI32 = AtomicI32::new(0);
static OUTPUT_HANDLER: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static GATE: Gate = Gate(AtomicU64::new(Gate::pack(c_int::MIN, c_int::MAX)));

/// [`Reading`] を持っているスレッドの数。
static READERS: AtomicUsize = AtomicUsize::new(0);

/// 持っている間は、そのあいだに読んだ表と設定が解放されない。読み手は何も待たない。
///
/// 数えてから番地を読む。書き手は番地を差し替えてから数を見る（どちらも `SeqCst`）。
/// 書き手が0を見たなら、あとから来る読み手は必ず新しい番地を読む。
/// 持ったままユーザのコードを呼ばないこと。渡された文字列を読むのも、持つ前に済ませる
/// （不正な番地なら、そこで SIGSEGV のハンドラが割り込む）。
struct Reading(());

impl Reading {
    fn start() -> Self {
        READERS.fetch_add(1, Ordering::SeqCst);
        Self(())
    }

    fn levels(&self) -> Option<Levels> {
        NonNull::new(LEVELS.load(Ordering::SeqCst)).map(Levels)
    }

    fn config(&self) -> Option<Arc<Config>> {
        let config = CONFIG.load(Ordering::SeqCst);
        // SAFETY: `CONFIG` が持つ参照は、読み手がいなくなるまで捨てられない。
        (!config.is_null()).then(|| unsafe {
            Arc::increment_strong_count(config);
            Arc::from_raw(config)
        })
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        if READERS.fetch_sub(1, Ordering::Release) == 0 {
            // 読んでいる途中に割り込んだシグナルハンドラの中で `fork` した子だけがここを通る。
            // 数は `release_in_child` で0に戻してある。
            READERS.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// 差し替える前の表や設定を見ている読み手がいなくなるまで待つ。初期化と終了だけが使う。
///
/// 0.1秒ほど待っても残っていれば `false`。読み手が、割り込んだシグナルハンドラの中からここを呼んだ
/// 自分自身のことがあり、待ち続けても終わらない。
#[must_use]
fn wait_for_readers() -> bool {
    const SPINS: u32 = 1000;
    const SLEEPS: u32 = 1000;
    for tries in 0..SPINS + SLEEPS {
        if READERS.load(Ordering::SeqCst) == 0 {
            return true;
        }
        if tries < SPINS {
            core::hint::spin_loop();
        } else {
            // 優先度の低い読み手に順番を渡すため、譲るのではなく眠る。
            // SAFETY: 前提は無い。
            unsafe { libc::usleep(50) };
        }
    }
    false
}

fn lock_writer() -> MutexGuard<'static, Writer> {
    WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
fn lock_lifecycle() -> MutexGuard<'static, ()> {
    LIFECYCLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `fork` の間だけ、呼んだスレッドが両方のロックを持つ。
mod fork {
    use super::*;
    use core::cell::UnsafeCell;

    type Locks = (MutexGuard<'static, Writer>, MutexGuard<'static, ()>);
    struct Held(UnsafeCell<Option<Locks>>);
    // SAFETY: 中身は、両方のロックを持っているスレッドだけが触る。
    unsafe impl Sync for Held {}
    static HELD: Held = Held(UnsafeCell::new(None));

    unsafe extern "C" fn prepare() {
        let lifecycle = lock_lifecycle();
        let writer = lock_writer();
        *HELD.0.get() = Some((writer, lifecycle));
    }

    unsafe extern "C" fn release() {
        // 取り出してから放す。放したあとの `HELD` は、次に `fork` するスレッドのもの。
        let locks = (*HELD.0.get()).take();
        drop(locks);
    }

    unsafe extern "C" fn release_in_child() {
        // 読んでいる途中だった他のスレッドは、子にはいない。
        READERS.store(0, Ordering::Relaxed);
        release();
    }

    ros2_abi::at_fork!(prepare, release, release_in_child);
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

    /// `WRITER` を持ったまま呼ぶ。
    fn refresh(&self, writer: &Writer) {
        let default = DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed);
        // -1 はエラーを表す値と重なるので、必ず遅い経路で扱う。
        let (min, max) = match writer.levels() {
            Some(levels) if default != -1 => levels
                .entries()
                .iter()
                .filter(|entry| entry.name().is_some())
                .map(|entry| entry.level.load(Ordering::Relaxed))
                .filter(|&level| level != RCUTILS_LOG_SEVERITY_UNSET)
                .fold((default, default), |(min, max), level| (min.min(level), max.max(level))),
            _ => (c_int::MIN, c_int::MAX),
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
pub unsafe extern "C-unwind" fn rcutils_logging_initialize() -> rcutils_ret_t {
    rcutils_logging_initialize_with_allocator(crate::allocator::DEFAULT)
}

/// 最初に渡された有効なアロケータだけが使われる。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_allocator_initialize(
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_allocator!(allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let mut writer = lock_writer();
    if !allocator_is_valid(&writer.allocator) {
        writer.allocator = *allocator;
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
    unsafe extern "C-unwind" {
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
    config: Arc<Config>,
    /// 空の表
    levels: Levels,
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
        let config =
            Arc::new(Config { allocator: *allocator, format: format_from_env(), stream, colorize });
        let Some(levels) = Levels::allocate(allocator, INITIAL_LEVELS) else {
            set_error!(
                c"Failed to initialize map for logger severities [error not set]. Severities will not be configurable."
            );
            return Err(RCUTILS_RET_ERROR);
        };
        Ok(Self { config, levels })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_initialize_with_allocator(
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
        let preset = lock_writer().allocator;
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
            settings.levels.release(&allocator);
        }
        return RCUTILS_RET_OK;
    }
    DEFAULT_LOGGER_LEVEL.store(default_level, Ordering::Relaxed);
    let settings = match settings {
        Ok(settings) => settings,
        Err(ret) => return ret,
    };
    let old = {
        let mut writer = lock_writer();
        writer.allocator = allocator;
        let old = Published::replace(&mut writer, Some(settings));
        GATE.refresh(&writer);
        old
    };
    g_rcutils_logging_initialized.store(true, Ordering::Release);
    drop(lifecycle);
    // 終了処理を経ずにフラグだけ倒されて再初期化された場合の残り。
    old.release(&allocator);
    RCUTILS_RET_OK
}

/// 読み手に見えていた表と設定。
struct Published {
    config: *mut Config,
    levels: *mut Header,
    retired: *mut Header,
}

impl Published {
    /// 公開しているものを `settings` に差し替え、それまでのものを返す。
    fn replace(writer: &mut Writer, settings: Option<Settings>) -> Self {
        let (config, levels) = match settings {
            Some(settings) => {
                (Arc::into_raw(settings.config).cast_mut(), settings.levels.0.as_ptr())
            }
            None => (null_mut(), null_mut()),
        };
        writer.generation += 1;
        Self {
            config: CONFIG.swap(config, Ordering::SeqCst),
            levels: LEVELS.swap(levels, Ordering::SeqCst),
            retired: core::mem::replace(&mut writer.retired, null_mut()),
        }
    }

    /// 見ている読み手がいなくなるのを待って解放する。いなくならなければ、解放せずに残す。
    unsafe fn release(self, allocator: &rcutils_allocator_t) {
        if self.config.is_null() && self.levels.is_null() {
            return;
        }
        if !wait_for_readers() {
            return;
        }
        if !self.config.is_null() {
            drop(Arc::from_raw(self.config));
        }
        if let Some(levels) = NonNull::new(self.levels) {
            Levels(levels).release(allocator);
        }
        release_retired(self.retired, allocator);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_shutdown() -> rcutils_ret_t {
    let lifecycle = lock_lifecycle();
    if !g_rcutils_logging_initialized.load(Ordering::Acquire) {
        return RCUTILS_RET_OK;
    }
    let (old, allocator) = {
        let mut writer = lock_writer();
        let old = Published::replace(&mut writer, None);
        let allocator = core::mem::replace(&mut writer.allocator, rcutils_allocator_t::ZERO);
        GATE.refresh(&writer);
        g_rcutils_logging_initialized.store(false, Ordering::Release);
        (old, allocator)
    };
    drop(lifecycle);
    old.release(&allocator);
    RCUTILS_RET_OK
}

// ---- 設定の読み書き ----

/// 大文字小文字を区別しない。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_severity_level_from_string(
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
pub extern "C-unwind" fn rcutils_logging_get_output_handler() -> rcutils_logging_output_handler_t {
    autoinit();
    output_handler()
}

/// nullを渡すと出力しなくなる。
#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_logging_set_output_handler(
    function: rcutils_logging_output_handler_t,
) {
    autoinit();
    let handler = function.map_or(null_mut(), |handler| handler as *mut c_void);
    OUTPUT_HANDLER.store(handler, Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_logging_get_default_logger_level() -> c_int {
    autoinit();
    DEFAULT_LOGGER_LEVEL.load(Ordering::Relaxed)
}

/// UNSETを渡すと既定値（INFO）に戻る。
#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_logging_set_default_logger_level(level: c_int) {
    autoinit();
    let level = if level == RCUTILS_LOG_SEVERITY_UNSET { DEFAULT_LEVEL } else { level };
    let writer = lock_writer();
    DEFAULT_LOGGER_LEVEL.store(level, Ordering::Relaxed);
    GATE.refresh(&writer);
}

/// 祖先をたどらず、その名前に設定された値だけを返す。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_get_logger_level(name: *const c_char) -> c_int {
    if name.is_null() {
        autoinit();
        return -1;
    }
    rcutils_logging_get_logger_leveln(name, libc::strlen(name))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_get_logger_leveln(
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
    let reading = Reading::start();
    reading.levels().and_then(|levels| levels.get(hash, name)).unwrap_or(RCUTILS_LOG_SEVERITY_UNSET)
}

/// 自分に設定が無ければ、'.' で区切った祖先、既定値の順に探す。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_get_logger_effective_level(
    name: *const c_char,
) -> c_int {
    autoinit();
    if name.is_null() {
        return -1;
    }
    let key = bytes(name);
    let level = {
        let reading = Reading::start();
        reading.levels().map(|levels| levels.effective(key))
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
pub unsafe extern "C-unwind" fn rcutils_logging_set_logger_level(
    name: *const c_char,
    level: c_int,
) -> rcutils_ret_t {
    autoinit();
    if name.is_null() {
        set_error!(c"Invalid logger name");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    if Reading::start().levels().is_none() {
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
    let mut spare: Option<Levels> = None;
    let mut retired = null_mut();
    let mut allocator = rcutils_allocator_t::ZERO;
    let mut generation = None;
    let ret = loop {
        let mut writer = lock_writer();
        if generation != Some(writer.generation) {
            generation = Some(writer.generation);
            let previous = core::mem::replace(&mut allocator, writer.allocator);
            if !copy.is_null() || spare.is_some() {
                // 確保している間に終了と初期化が走った。前のアロケータで取ったものは使えない。
                drop(writer);
                previous.free(core::mem::replace(&mut copy, null_mut()).cast());
                if let Some(stale) = spare.take() {
                    stale.release(&previous);
                }
                continue;
            }
        }
        let Some(levels) = writer.levels() else {
            break RCUTILS_RET_LOGGING_SEVERITY_MAP_INVALID;
        };
        if let Some(entry) = levels.find(hash, key).filter(|entry| entry.name().is_some()) {
            entry.level.store(level, Ordering::Relaxed);
        } else if copy.is_null() {
            drop(writer);
            copy = rcutils_strdup(name, allocator);
            if copy.is_null() {
                break RCUTILS_RET_ERROR;
            }
            continue;
        } else if !levels.is_full() {
            levels.insert(core::mem::replace(&mut copy, null_mut()), key.len(), hash, level);
        } else {
            let wanted = levels.header().capacity * 2;
            let Some(larger) = spare.take_if(|spare| spare.header().capacity == wanted) else {
                drop(writer);
                if let Some(unsuitable) = spare.take() {
                    unsuitable.release(&allocator);
                }
                spare = Levels::allocate(&allocator, wanted);
                if spare.is_none() {
                    break RCUTILS_RET_ERROR;
                }
                continue;
            };
            larger.copy_from(levels);
            larger.insert(core::mem::replace(&mut copy, null_mut()), key.len(), hash, level);
            writer.replace_levels(levels, larger);
        }
        if key.is_empty() {
            // 空の名前はルート。既定値も一緒に変える。
            DEFAULT_LOGGER_LEVEL.store(level, Ordering::Relaxed);
        }
        GATE.refresh(&writer);
        retired = writer.take_retired();
        break RCUTILS_RET_OK;
    };
    release_retired(retired, &allocator);
    if !copy.is_null() {
        allocator.free(copy.cast());
    }
    if let Some(unused) = spare {
        unused.release(&allocator);
    }
    if ret != RCUTILS_RET_OK {
        set_error_fmt!(
            c"Error setting severity level for logger named '%s': failed to store the level",
            name
        );
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_logging_logger_is_enabled_for(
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
pub unsafe extern "C-unwind" fn rcutils_log(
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
pub unsafe extern "C-unwind" fn rcutils_log_internal(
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
pub unsafe extern "C-unwind" fn rcutils_logging_format_message(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    msg: *const c_char,
    logging_output: *mut rcutils_char_array_t,
) -> rcutils_ret_t {
    let Some(config) = Reading::start().config() else {
        return RCUTILS_RET_OK;
    };
    let message = if msg.is_null() { &[][..] } else { bytes(msg) };
    Record { location: location.as_ref(), severity, name, timestamp, message }
        .write(&config.format, logging_output)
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
pub unsafe extern "C-unwind" fn rcutils_logging_console_output_handler(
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
    let Some(config) = Reading::start().config() else {
        // 別スレッドがちょうど終了処理をした。
        return;
    };
    let (allocator, stream) = (config.allocator, config.stream);
    let colorized = match config.colorize {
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
        check_step(
            record.write(&config.format, &raw mut output),
            c"rcutils_logging_format_message",
        )?;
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

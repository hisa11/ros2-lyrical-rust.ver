//! 実体のRMWの選択・読み込みと、その中のシンボルの解決。
use core::ffi::{CStr, c_char, c_uint, c_void};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, Ordering};
use std::ffi::CString;

use ros2_abi::rcutils::*;
use ros2_abi::{set_error, set_error_fmt};

use crate::ament_index::resources_by_name;

/// 公式のdebがビルド時に選んでいる既定のRMW。
const DEFAULT_RMW: &CStr = c"rmw_fastrtps_cpp";

/// 読み込んだRMW。一度決まると、プロセスが終わるまで変わらない。
static LIBRARY: AtomicPtr<rcutils_shared_library_t> = AtomicPtr::new(null_mut());

pub enum LoadError {
    /// エラー文は設定済み。
    Reported,
    /// upstreamではC++の例外で抜ける失敗。中身は `what()`。
    Exception(CString),
}

/// `SharedLibrary` のメンバー関数は、エラー状態を消してから例外にする。
unsafe fn take_error() -> rcutils_error_string_t {
    let error = rcutils_get_error_string();
    rcutils_reset_error();
    error
}

unsafe fn attempt_to_load_one_rmw(name: &CStr) -> Option<rcutils_shared_library_t> {
    let mut file_name = [0 as c_char; 1024];
    let size = file_name.len() as c_uint;
    let ret = rcutils_get_platform_library_name(name.as_ptr(), file_name.as_mut_ptr(), size, false);
    if ret != RCUTILS_RET_OK {
        let cause = take_error();
        set_error_fmt!(
            c"failed to compute shared library name due to %s",
            cause.str.as_ptr()
        );
        return None;
    }
    let mut library = rcutils_shared_library_t::ZERO;
    let ret = rcutils_load_shared_library(
        &raw mut library,
        file_name.as_ptr(),
        rcutils_get_default_allocator(),
    );
    if ret != RCUTILS_RET_OK {
        let cause = take_error();
        set_error_fmt!(
            c"failed to load shared library '%s' due to %s",
            file_name.as_ptr(),
            if ret == RCUTILS_RET_BAD_ALLOC {
                c"std::bad_alloc".as_ptr()
            } else {
                cause.str.as_ptr()
            }
        );
        return None;
    }
    Some(library)
}

/// 1. `RMW_IMPLEMENTATION` があれば、それだけを試す。
/// 2. 無ければ既定のRMWを試す。
/// 3. それも駄目なら、ament indexに登録されたRMWを名前順に試す。
pub unsafe fn load_library() -> Result<rcutils_shared_library_t, LoadError> {
    let mut requested = null();
    let error = rcutils_get_env(c"RMW_IMPLEMENTATION".as_ptr(), &raw mut requested);
    if !error.is_null() {
        set_error_fmt!(c"failed to fetch RMW_IMPLEMENTATION from environment due to %s", error);
        return Err(LoadError::Reported);
    }
    if !requested.is_null() && *requested != 0 {
        // 読み込み中に環境変数が書き換えられても困らないよう、複製してから使う。
        let requested = CStr::from_ptr(requested).to_owned();
        return attempt_to_load_one_rmw(&requested).ok_or(LoadError::Reported);
    }
    if let Some(library) = attempt_to_load_one_rmw(DEFAULT_RMW) {
        return Ok(library);
    }
    rcutils_reset_error();
    for name in resources_by_name("rmw_typesupport").map_err(LoadError::Exception)? {
        // 自分自身も登録されている。
        if name.as_c_str() == c"rmw_implementation" {
            continue;
        }
        if let Some(library) = attempt_to_load_one_rmw(&name) {
            return Ok(library);
        }
        rcutils_reset_error();
    }
    set_error!(c"failed to load any RMW implementations");
    Err(LoadError::Reported)
}

/// upstreamの `~SharedLibrary`
unsafe fn unload(mut library: rcutils_shared_library_t) {
    if rcutils_unload_shared_library(&raw mut library) != RCUTILS_RET_OK {
        write_stderr_ptr(take_error().str.as_ptr());
        ros2_abi::write_stderr!(c"\n");
    }
}

/// 読み込み済みのRMWを返す。まだなら読み込む。失敗は覚えず、次の呼び出しでやり直す。
///
/// ロックは使わない。`dlopen` が走らせる初期化コードから `rmw_*` が呼ばれても止まらないようにするため。
unsafe fn get_library() -> Result<&'static rcutils_shared_library_t, LoadError> {
    let current = LIBRARY.load(Ordering::Acquire);
    if !current.is_null() {
        return Ok(&*current);
    }
    let loaded = Box::into_raw(Box::new(load_library()?));
    match LIBRARY.compare_exchange(null_mut(), loaded, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => Ok(&*loaded),
        Err(winner) => {
            // 同時に読み込んだ別のスレッドが先に登録した。dlopenの参照数を戻すだけで、本体は残る。
            unload(*Box::from_raw(loaded));
            Ok(&*winner)
        }
    }
}

pub unsafe fn lookup_symbol(library: &rcutils_shared_library_t, name: &CStr) -> *mut c_void {
    if !rcutils_has_symbol(library, name.as_ptr()) {
        set_error_fmt!(
            c"failed to resolve symbol '%s' in shared library '%s'",
            name.as_ptr(),
            library.library_path
        );
        return null_mut();
    }
    let symbol = rcutils_get_symbol(library, name.as_ptr());
    if symbol.is_null() {
        let cause = take_error();
        report_exception(name, cause.str.as_ptr());
    }
    symbol
}

unsafe fn report_exception(name: &CStr, what: *const c_char) {
    set_error_fmt!(c"failed to get symbol '%s' due to %s", name.as_ptr(), what);
}

/// 転送先の関数1つ。
pub struct Symbol {
    name: &'static CStr,
    address: AtomicPtr<c_void>,
}

impl Symbol {
    pub const fn new(name: &'static CStr) -> Self {
        Self { name, address: AtomicPtr::new(null_mut()) }
    }

    /// 転送先のアドレス。解決できなければ、エラー文を設定してnullを返す。
    ///
    /// 読み込みを行ったのが別のスレッドでも、RMWの初期化が済んだ状態が見えるようAcquireで読む。
    #[inline(always)]
    pub unsafe fn get(&self) -> *mut c_void {
        let address = self.address.load(Ordering::Acquire);
        if address.is_null() { self.resolve() } else { address }
    }

    #[cold]
    #[inline(never)]
    unsafe fn resolve(&self) -> *mut c_void {
        let address = match get_library() {
            Ok(library) => lookup_symbol(library, self.name),
            Err(LoadError::Reported) => null_mut(),
            Err(LoadError::Exception(what)) => {
                report_exception(self.name, what.as_ptr());
                null_mut()
            }
        };
        // 失敗は覚えない。同時に解決できた別のスレッドの結果を、nullで上書きしないためでもある。
        if !address.is_null() {
            self.address.store(address, Ordering::Release);
        }
        address
    }
}

/// 解決済みのシンボルを忘れて、RMWを手放す。他のスレッドが `rmw_*` を使っていないことが前提。
/// 公式の `.so` でも公開されておらず、呼ぶのはテストだけ。
#[cfg(all(feature = "fault-injection", target_arch = "x86_64"))]
pub unsafe fn unload_library(symbols: &[&[&Symbol]]) {
    for symbol in symbols.iter().copied().flatten() {
        symbol.address.store(null_mut(), Ordering::Release);
    }
    let library = LIBRARY.swap(null_mut(), Ordering::AcqRel);
    if !library.is_null() {
        unload(*Box::from_raw(library));
    }
}

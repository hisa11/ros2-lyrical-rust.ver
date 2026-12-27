//! `rcutils/testing/fault_injection.h`
//!
//! 配布版でもシンボルは公開する（他パッケージのテストビルドが参照する）。
//! rcutils 自身が失敗を注入するのは `fault-injection` を有効にしたときだけ。
use core::sync::atomic::{AtomicI64, Ordering};

const NEVER_FAIL: i64 = -1;
static COUNT: AtomicI64 = AtomicI64::new(NEVER_FAIL);

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_fault_injection_set_count(count: i64) {
    COUNT.store(count, Ordering::SeqCst);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_fault_injection_get_count() -> i64 {
    COUNT.load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_fault_injection_is_test_complete() -> bool {
    if cfg!(feature = "fault-injection") {
        rcutils_fault_injection_get_count() > NEVER_FAIL
    } else {
        true
    }
}

/// 残り回数を1減らし、減らす前の値を返す。0が返ったら呼び出し側が失敗させる。
#[unsafe(no_mangle)]
pub extern "C-unwind" fn _rcutils_fault_injection_maybe_fail() -> i64 {
    let mut count = COUNT.load(Ordering::SeqCst);
    while count > NEVER_FAIL {
        match COUNT.compare_exchange_weak(count, count - 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(current) => count = current,
        }
    }
    count
}

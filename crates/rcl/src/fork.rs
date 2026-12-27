//! `fork` した子で、他のスレッドが持っていたロックが残らないようにする（`ros2_abi::at_fork!`）。
//!
//! 複数のロックを重ねて取る箇所と同じ順（型の一覧、`/rosout`、外部ライブラリ、rcutils）で取る。
//! rcutils の分は `librcutils.so` が自分で登録し、こちらのあとに呼ばれる。
use crate::util::{HeldWhileForking, TypeCacheGuard, lock_type_cache};

static TYPE_CACHE: HeldWhileForking<TypeCacheGuard> = HeldWhileForking::new();

unsafe extern "C" fn prepare() {
    TYPE_CACHE.hold(lock_type_cache());
    #[cfg(port_logging_rosout)]
    crate::logging_rosout::before_fork();
    #[cfg(port_logging)]
    crate::logging::before_fork();
}

unsafe extern "C" fn parent() {
    #[cfg(port_logging)]
    crate::logging::after_fork();
    #[cfg(port_logging_rosout)]
    crate::logging_rosout::after_fork(false);
    drop(TYPE_CACHE.take());
}

unsafe extern "C" fn child() {
    #[cfg(port_logging)]
    crate::logging::after_fork();
    #[cfg(port_logging_rosout)]
    crate::logging_rosout::after_fork(true);
    if let Some(guard) = TYPE_CACHE.take() {
        guard.reset_in_child();
    }
}

ros2_abi::at_fork!(prepare, parent, child);

//! 文字列とメッセージに共通する、1要素の操作とシーケンスの操作。
//!
//! upstream はコード生成で型ごとに同じ関数を並べている。ここでは型ごとの違いを [`Element`] に閉じ込め、
//! シーケンス側は1つの実装を使う。
use core::ffi::{c_char, c_uint};
use core::ptr::null_mut;
use ros2_abi::rcutils::{rcutils_allocator_t, rcutils_get_default_allocator};
use ros2_abi::rosidl::rosidl_message_sequence as Sequence;

unsafe extern "C-unwind" {
    pub fn __assert_fail(
        assertion: *const c_char,
        file: *const c_char,
        line: c_uint,
        function: *const c_char,
    ) -> !;
}

/// Cの `assert`。配布版の upstream は `NDEBUG` なしなので、破れたら同じ書式で abort する。
macro_rules! c_assert {
    ($condition:expr, $text:literal) => {
        if !$condition {
            $crate::element::__assert_fail(
                concat!($text, "\0").as_ptr().cast(),
                concat!(file!(), "\0").as_ptr().cast(),
                line!(),
                concat!(module_path!(), "\0").as_ptr().cast(),
            );
        }
    };
}

/// シーケンスの要素になれる型。ポインタは全てnullでないことが前提。
///
/// 全ビット0の値は「何も確保していない」状態で、`fini` にも `copy` の宛先にも使える。
pub trait Element: Sized {
    /// シーケンスの初期化自体にも失敗を注入するか（upstream の文字列だけが行う）。
    const INJECTS_SEQUENCE_FAULT: bool = false;

    /// `this` は未初期化でよい。失敗したときは何も確保していない。
    unsafe fn init(this: *mut Self) -> bool;
    unsafe fn fini(this: *mut Self);
    unsafe fn are_equal(lhs: *const Self, rhs: *const Self) -> bool;
    /// 失敗しても `output` は `fini` できる状態のまま。
    unsafe fn copy(input: *const Self, output: *mut Self) -> bool;
}

pub unsafe fn default_allocator() -> rcutils_allocator_t {
    rcutils_get_default_allocator()
}

/// 全ビット0の値を1つ確保する。
pub unsafe fn allocate_zeroed<T: Element>() -> *mut T {
    default_allocator().zalloc(1, size_of::<T>()).cast()
}

pub unsafe fn create<T: Element>() -> *mut T {
    let this = allocate_zeroed::<T>();
    if !this.is_null() && !T::init(this) {
        default_allocator().free(this.cast());
        return null_mut();
    }
    this
}

pub unsafe fn destroy<T: Element>(this: *mut T) {
    if !this.is_null() {
        T::fini(this);
        default_allocator().free(this.cast());
    }
}

/// 初期化済みの `size` 要素を持つシーケンスにする。`sequence` は未初期化でよい。
pub unsafe fn sequence_init<T: Element>(sequence: *mut Sequence<T>, size: usize) -> bool {
    if T::INJECTS_SEQUENCE_FAULT {
        ros2_abi::can_return_with!(false);
    }
    let mut data = null_mut::<T>();
    if size > 0 {
        let allocator = default_allocator();
        // `size * size_of::<T>()` の溢れは calloc が失敗として返す。
        data = allocator.zalloc(size, size_of::<T>()).cast();
        if data.is_null() {
            return false;
        }
        for i in 0..size {
            if !T::init(data.add(i)) {
                for j in (0..i).rev() {
                    T::fini(data.add(j));
                }
                allocator.free(data.cast());
                return false;
            }
        }
    }
    sequence.write(Sequence { data, size, capacity: size });
    true
}

/// `S` は先頭が `Sequence<T>` と同じ並びの、公開されている構造体。
pub unsafe fn sequence_create<T: Element, S>(size: usize) -> *mut S {
    let allocator = default_allocator();
    let sequence = allocator.zalloc(1, size_of::<S>()).cast::<S>();
    if !sequence.is_null() && !sequence_init::<T>(sequence.cast(), size) {
        allocator.free(sequence.cast());
        return null_mut();
    }
    sequence
}

/// 容量を `capacity` 以上にする。増えた要素は全ビット0。失敗したら何も変えない。
pub unsafe fn sequence_reserve<T: Element>(sequence: *mut Sequence<T>, capacity: usize) -> bool {
    let old = (*sequence).capacity;
    if capacity <= old {
        return true;
    }
    let Some(bytes) = capacity.checked_mul(size_of::<T>()) else {
        return false;
    };
    let data = default_allocator().realloc((*sequence).data.cast(), bytes).cast::<T>();
    if data.is_null() {
        return false;
    }
    data.add(old).write_bytes(0, capacity - old);
    (*sequence).data = data;
    (*sequence).capacity = capacity;
    true
}

pub enum AppendError {
    Allocate,
    /// 何番目の複製に失敗したか。
    Copy(usize),
}

/// `sources` が指す要素の複製を末尾に足す。
///
/// 複製を作り終えてから `sequence` に触るので、失敗したら何も変わらず、`sources` が `sequence` 自身の
/// 要素を指していてもよい。
pub unsafe fn sequence_append<T: Element>(
    sequence: *mut Sequence<T>,
    sources: impl ExactSizeIterator<Item = *const T>,
) -> Result<(), AppendError> {
    let count = sources.len();
    let mut tail = Sequence::<T>::EMPTY;
    let mut result = Ok(());
    if !sequence_reserve(&raw mut tail, count) {
        return Err(AppendError::Allocate);
    }
    for (i, source) in sources.enumerate() {
        if !T::copy(source, tail.data.add(i)) {
            result = Err(AppendError::Copy(i));
            break;
        }
    }
    if result.is_ok() {
        let size = (*sequence).size;
        if sequence_reserve(sequence, size.saturating_add(count)) {
            // 空きとして残っていた要素は `tail` 側に移り、まとめて解放される。
            core::ptr::swap_nonoverlapping((*sequence).data.add(size), tail.data, count);
            (*sequence).size = size + count;
        } else {
            result = Err(AppendError::Allocate);
        }
    }
    Element::fini(&raw mut tail);
    result
}

impl<T: Element> Element for Sequence<T> {
    unsafe fn init(this: *mut Self) -> bool {
        this.write(Self::EMPTY);
        true
    }

    unsafe fn fini(this: *mut Self) {
        let Self { data, size, capacity } = *this;
        if data.is_null() {
            c_assert!(size == 0, "0 == sequence->size");
            c_assert!(capacity == 0, "0 == sequence->capacity");
            return;
        }
        c_assert!(capacity > 0, "sequence->capacity > 0");
        for i in 0..capacity {
            T::fini(data.add(i));
        }
        default_allocator().free(data.cast());
        this.write(Self::EMPTY);
    }

    unsafe fn are_equal(lhs: *const Self, rhs: *const Self) -> bool {
        (*lhs).size == (*rhs).size
            && (0..(*lhs).size).all(|i| T::are_equal((*lhs).data.add(i), (*rhs).data.add(i)))
    }

    unsafe fn copy(input: *const Self, output: *mut Self) -> bool {
        let size = (*input).size;
        if !sequence_reserve(output, size) {
            return false;
        }
        for i in 0..size {
            if !T::copy((*input).data.add(i), (*output).data.add(i)) {
                // 複製し終えた要素だけを見せる。残りは空きとして `fini` が解放する。
                (*output).size = i;
                return false;
            }
        }
        (*output).size = size;
        true
    }
}

/// 整数のフィールド。
macro_rules! scalar_element {
    ($($type:ty),*) => {$(
        impl Element for $type {
            unsafe fn init(this: *mut Self) -> bool {
                *this = 0;
                true
            }
            unsafe fn fini(_: *mut Self) {}
            unsafe fn are_equal(lhs: *const Self, rhs: *const Self) -> bool {
                *lhs == *rhs
            }
            unsafe fn copy(input: *const Self, output: *mut Self) -> bool {
                *output = *input;
                true
            }
        }
    )*};
}
scalar_element!(u8, u64);

/// `<接頭辞>__init` から `<接頭辞>__Sequence__destroy` までを公開する。nullはここで弾く。
///
/// 文字列のシーケンスは後ろに余分なメンバーを持つが、使われないので共通部分だけを扱う。
macro_rules! export_element {
    ($prefix:expr, $type:ty, $sequence:ty) => {
        const _: () = {
            use $crate::element::{self, Element};
            type Common = ros2_abi::rosidl::rosidl_message_sequence<$type>;

    export_element!(@common $prefix, "__", $type, $type);
    export_element!(@common $prefix, "__Sequence__", $sequence, Common);

            #[unsafe(export_name = concat!($prefix, "__init"))]
            unsafe extern "C-unwind" fn init(this: *mut $type) -> bool {
                !this.is_null() && Element::init(this)
            }
            #[unsafe(export_name = concat!($prefix, "__Sequence__init"))]
            unsafe extern "C-unwind" fn sequence_init(
                sequence: *mut $sequence,
                size: usize,
            ) -> bool {
                !sequence.is_null() && element::sequence_init::<$type>(sequence.cast(), size)
            }
            #[unsafe(export_name = concat!($prefix, "__Sequence__create"))]
            unsafe extern "C-unwind" fn sequence_create(size: usize) -> *mut $sequence {
                element::sequence_create::<$type, $sequence>(size)
            }
            #[unsafe(export_name = concat!($prefix, "__Sequence__destroy"))]
            unsafe extern "C-unwind" fn sequence_destroy(sequence: *mut $sequence) {
                element::destroy(sequence.cast::<Common>())
            }
        };
    };
    (@common $prefix:expr, $infix:literal, $type:ty, $common:ty) => {
        const _: () = {
            #[unsafe(export_name = concat!($prefix, $infix, "fini"))]
            unsafe extern "C-unwind" fn fini(this: *mut $type) {
                if !this.is_null() {
                    Element::fini(this.cast::<$common>())
                }
            }
            #[unsafe(export_name = concat!($prefix, $infix, "are_equal"))]
            unsafe extern "C-unwind" fn are_equal(lhs: *const $type, rhs: *const $type) -> bool {
                !lhs.is_null()
                    && !rhs.is_null()
                    && Element::are_equal(lhs.cast::<$common>(), rhs.cast())
            }
            #[unsafe(export_name = concat!($prefix, $infix, "copy"))]
            unsafe extern "C-unwind" fn copy(input: *const $type, output: *mut $type) -> bool {
                !input.is_null()
                    && !output.is_null()
                    && Element::copy(input.cast::<$common>(), output.cast())
            }
        };
    };
}

/// フィールドを並べるだけで、メッセージ1つ分の [`Element`] と公開関数を作る。
macro_rules! message {
    ($prefix:literal, $type:ty { $($field:ident),+ $(,)? }) => {
        impl $crate::element::Element for $type {
            unsafe fn init(this: *mut Self) -> bool {
                // 先に全体を0にすると、途中で失敗しても全フィールドを `fini` に渡せる。
                this.write_bytes(0, 1);
                let ok = $($crate::element::Element::init(&raw mut (*this).$field))&&+;
                if !ok {
                    Self::fini(this);
                }
                ok
            }
            unsafe fn fini(this: *mut Self) {
                $($crate::element::Element::fini(&raw mut (*this).$field);)+
            }
            unsafe fn are_equal(lhs: *const Self, rhs: *const Self) -> bool {
                $($crate::element::Element::are_equal(
                    &raw const (*lhs).$field, &raw const (*rhs).$field))&&+
            }
            unsafe fn copy(input: *const Self, output: *mut Self) -> bool {
                $($crate::element::Element::copy(
                    &raw const (*input).$field, &raw mut (*output).$field))&&+
            }
        }
        export_element!($prefix, $type, ros2_abi::rosidl::rosidl_message_sequence<$type>);
        const _: () = {
            #[unsafe(export_name = concat!($prefix, "__create"))]
            unsafe extern "C-unwind" fn create() -> *mut $type {
                $crate::element::create()
            }
            #[unsafe(export_name = concat!($prefix, "__destroy"))]
            unsafe extern "C-unwind" fn destroy(this: *mut $type) {
                $crate::element::destroy(this)
            }
        };
    };
}

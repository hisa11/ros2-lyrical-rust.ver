//! `primitives_sequence_functions.h`
//!
//! `is_rosidl_buffer` が立っていると `data` は要素の配列ではなく、C++の `rosidl::Buffer` を指す。
//! 中身に触れるC APIは無いので、要素として読み書きしてはならない。
use core::ffi::c_void;
use core::ptr::null_mut;
use ros2_abi::rosidl::rosidl_sequence as Sequence;

use crate::element::default_allocator;

unsafe extern "C-unwind" {
    fn rosidl_buffer_uint8_destroy(buffer_ptr: *mut c_void);
}

const fn empty<T>() -> Sequence<T> {
    Sequence {
        data: null_mut(),
        size: 0,
        capacity: 0,
        is_rosidl_buffer: false,
        owns_rosidl_buffer: false,
    }
}

unsafe fn init<T>(sequence: *mut Sequence<T>, size: usize) -> bool {
    if sequence.is_null() {
        return false;
    }
    let mut data = null_mut();
    if size > 0 {
        let Some(bytes) = size.checked_mul(size_of::<T>()) else {
            return false;
        };
        data = default_allocator().alloc(bytes).cast::<T>();
        if data.is_null() {
            return false;
        }
    }
    sequence.write(Sequence { data, size, capacity: size, ..empty() });
    true
}

unsafe fn fini<T>(sequence: *mut Sequence<T>) {
    if sequence.is_null() {
        return;
    }
    let Sequence { data, size, capacity, is_rosidl_buffer, owns_rosidl_buffer } = sequence.read();
    if is_rosidl_buffer {
        if owns_rosidl_buffer {
            rosidl_buffer_uint8_destroy(data.cast());
        }
    } else if data.is_null() {
        c_assert!(size == 0, "0 == sequence->size");
        c_assert!(capacity == 0, "0 == sequence->capacity");
        return;
    } else {
        c_assert!(capacity > 0, "sequence->capacity > 0");
        default_allocator().free(data.cast());
    }
    sequence.write(empty());
}

unsafe fn are_equal<T: PartialEq>(lhs: *const Sequence<T>, rhs: *const Sequence<T>) -> bool {
    if lhs.is_null() || rhs.is_null() || (*lhs).size != (*rhs).size {
        return false;
    }
    if (*lhs).is_rosidl_buffer || (*rhs).is_rosidl_buffer {
        // 中身は比べられないので、同じバッファを指すときだけ等しいとする。
        return (*lhs).is_rosidl_buffer == (*rhs).is_rosidl_buffer && (*lhs).data == (*rhs).data;
    }
    let size = (*lhs).size;
    size == 0
        || core::slice::from_raw_parts((*lhs).data, size)
            == core::slice::from_raw_parts((*rhs).data, size)
}

unsafe fn copy<T>(input: *const Sequence<T>, output: *mut Sequence<T>) -> bool {
    if input.is_null() || output.is_null() {
        return false;
    }
    if (*input).is_rosidl_buffer {
        // バッファを複製する手段が無い。フラグだけ写すと、別の領域をバッファとして解放させてしまう。
        return false;
    }
    let size = (*input).size;
    let Some(bytes) = size.checked_mul(size_of::<T>()) else {
        return false;
    };
    if (*output).is_rosidl_buffer {
        fini(output);
    }
    if (*output).capacity < size {
        let data = default_allocator().realloc((*output).data.cast(), bytes).cast::<T>();
        if data.is_null() {
            return false;
        }
        (*output).data = data;
        (*output).capacity = size;
    }
    if size > 0 {
        core::ptr::copy((*input).data, (*output).data, size);
    }
    (*output).size = size;
    (*output).owns_rosidl_buffer = false;
    true
}

macro_rules! primitive_sequences {
    ($($name:ident: $type:ty),* $(,)?) => {$(
        const _: () = {
            #[unsafe(export_name = concat!("rosidl_runtime_c__", stringify!($name), "__Sequence__init"))]
            unsafe extern "C-unwind" fn sequence_init(sequence: *mut Sequence<$type>, size: usize) -> bool {
                init(sequence, size)
            }
            #[unsafe(export_name = concat!("rosidl_runtime_c__", stringify!($name), "__Sequence__fini"))]
            unsafe extern "C-unwind" fn sequence_fini(sequence: *mut Sequence<$type>) {
                fini(sequence)
            }
            #[unsafe(export_name = concat!("rosidl_runtime_c__", stringify!($name), "__Sequence__are_equal"))]
            unsafe extern "C-unwind" fn sequence_are_equal(
                lhs: *const Sequence<$type>,
                rhs: *const Sequence<$type>,
            ) -> bool {
                are_equal(lhs, rhs)
            }
            #[unsafe(export_name = concat!("rosidl_runtime_c__", stringify!($name), "__Sequence__copy"))]
            unsafe extern "C-unwind" fn sequence_copy(
                input: *const Sequence<$type>,
                output: *mut Sequence<$type>,
            ) -> bool {
                copy(input, output)
            }
        };
    )*};
}
primitive_sequences! {
    float: f32,
    double: f64,
    long_double: LongDouble,
    char: i8,
    wchar: u16,
    // Cが0/1以外を書いていても未定義動作にならないよう、boolとしては読まない。
    boolean: u8,
    octet: u8,
    uint8: u8,
    int8: i8,
    uint16: u16,
    int16: i16,
    uint32: u32,
    int32: i32,
    uint64: u64,
    int64: i64,
    // 旧API名
    bool: u8,
    byte: u8,
    float32: f32,
    float64: f64,
}

/// Cの `long double`。Rustに対応する型が無いので、ビット列から比較だけを実装する。
#[repr(C, align(16))]
struct LongDouble([u8; 16]);

impl PartialEq for LongDouble {
    /// `==` と同じく、NaNは自分自身とも等しくなく、+0と-0は等しい。
    fn eq(&self, other: &Self) -> bool {
        match (self.key(), other.key()) {
            (Some(lhs), Some(rhs)) => lhs == rhs,
            _ => false,
        }
    }
}

impl LongDouble {
    /// 等しい値どうしで等しくなるビット列。NaNはNone。
    #[cfg(target_arch = "x86_64")]
    fn key(&self) -> Option<u128> {
        // 80ビット拡張精度。上位48ビットは詰め物で、何が入っているか分からない。
        let bits = u128::from_le_bytes(self.0) & ((1 << 80) - 1);
        let mantissa = bits as u64;
        let exponent = (bits >> 64) as u16 & 0x7fff;
        let integer_bit = mantissa >> 63 == 1;
        match exponent {
            0 if mantissa == 0 => Some(0),
            // 整数ビットの立った非正規化数は、指数1の正規化数と同じ値。
            0 if integer_bit => Some(bits | 1 << 64),
            0 => Some(bits),
            // 整数ビットの無い値はCPUが無効とみなし、NaNと同じく何とも等しくない。
            _ if !integer_bit => None,
            0x7fff if mantissa << 1 != 0 => None,
            _ => Some(bits),
        }
    }

    /// x86_64以外の対応環境（aarch64）では IEEE 754 binary128。
    #[cfg(not(target_arch = "x86_64"))]
    fn key(&self) -> Option<u128> {
        let bits = u128::from_ne_bytes(self.0);
        let magnitude = bits & (u128::MAX >> 1);
        match magnitude {
            0 => Some(0),
            _ if magnitude > 0x7fff << 112 => None,
            _ => Some(bits),
        }
    }
}

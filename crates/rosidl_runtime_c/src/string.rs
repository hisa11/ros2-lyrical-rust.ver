//! `string_functions.h` `u16string_functions.h`
use core::ffi::{CStr, c_char};
use ros2_abi::rosidl::{
    rosidl_runtime_c__String, rosidl_runtime_c__String__Sequence, rosidl_runtime_c__U16String,
    rosidl_runtime_c__U16String__Sequence, rosidl_string as Str,
};
use ros2_abi::{can_return_with, write_stderr};

use crate::element::{Element, default_allocator};

/// upstream と同じく、つじつまの合わない文字列を渡されたらプロセスを終える。
#[cold]
unsafe fn die(message: &CStr) -> ! {
    write_stderr!(message);
    libc::exit(-1)
}

impl<C> Element for Str<C> {
    const INJECTS_SEQUENCE_FAULT: bool = true;

    unsafe fn init(this: *mut Self) -> bool {
        can_return_with!(false);
        this.write(Self::EMPTY);
        resize(this, 0)
    }

    unsafe fn fini(this: *mut Self) {
        let Self { data, size, capacity } = *this;
        if !data.is_null() {
            if capacity == 0 {
                die(c"Unexpected condition: string capacity was zero for allocated data! Exiting.\n");
            }
            default_allocator().free(data.cast());
            this.write(Self::EMPTY);
        } else if size != 0 {
            die(c"Unexpected condition: string size was non-zero for deallocated data! Exiting.\n");
        } else if capacity != 0 {
            die(c"Unexpected behavior: string capacity was non-zero for deallocated data! Exiting.\n");
        }
    }

    unsafe fn are_equal(lhs: *const Self, rhs: *const Self) -> bool {
        (*lhs).size == (*rhs).size
            && libc::memcmp((*lhs).data.cast(), (*rhs).data.cast(), (*lhs).size * size_of::<C>())
                == 0
    }

    unsafe fn copy(input: *const Self, output: *mut Self) -> bool {
        assignn(output, (*input).data, (*input).size)
    }
}

/// `n` 文字と終端が入る領域にし、`fill` で中身を書いてから終端する。失敗したら何も変えない。
unsafe fn reallocate<C>(this: *mut Str<C>, n: usize, fill: impl FnOnce(*mut C)) -> bool {
    let Some(capacity) = n.checked_add(1) else {
        return false;
    };
    let Some(bytes) = capacity.checked_mul(size_of::<C>()) else {
        return false;
    };
    let mut data = (*this).data;
    // 大きさが変わらないなら realloc しても同じ領域が返るだけなので省く。
    if data.is_null() || (*this).capacity != capacity {
        data = default_allocator().realloc(data.cast(), bytes).cast();
        if data.is_null() {
            return false;
        }
    }
    fill(data);
    data.add(n).write_bytes(0, 1);
    this.write(Str { data, size: n, capacity });
    true
}

unsafe fn resize<C>(this: *mut Str<C>, n: usize) -> bool {
    !this.is_null() && reallocate(this, n, |_| {})
}

pub unsafe fn assignn<C>(this: *mut Str<C>, value: *const C, n: usize) -> bool {
    if this.is_null() || value.is_null() {
        return false;
    }
    reallocate(this, n, |data| {
        // `value` は境界に揃っているとは限らない（`assignn_from_char`）ので、バイト単位で写す。
        core::ptr::copy(value.cast::<u8>(), data.cast::<u8>(), n * size_of::<C>());
    })
}

export_element!(
    "rosidl_runtime_c__String",
    rosidl_runtime_c__String,
    rosidl_runtime_c__String__Sequence
);
export_element!(
    "rosidl_runtime_c__U16String",
    rosidl_runtime_c__U16String,
    rosidl_runtime_c__U16String__Sequence
);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__String__assignn(
    str: *mut rosidl_runtime_c__String,
    value: *const c_char,
    n: usize,
) -> bool {
    assignn(str, value, n)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__String__assign(
    str: *mut rosidl_runtime_c__String,
    value: *const c_char,
) -> bool {
    !value.is_null() && assignn(str, value, libc::strlen(value))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__String__resize(
    str: *mut rosidl_runtime_c__String,
    n: usize,
) -> bool {
    resize(str, n)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__U16String__assignn(
    str: *mut rosidl_runtime_c__U16String,
    value: *const u16,
    n: usize,
) -> bool {
    assignn(str, value, n)
}

/// `n` はバイト数。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__U16String__assignn_from_char(
    str: *mut rosidl_runtime_c__U16String,
    value: *const c_char,
    n: usize,
) -> bool {
    n % 2 == 0 && assignn(str, value.cast(), n / 2)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__U16String__assign(
    str: *mut rosidl_runtime_c__U16String,
    value: *const u16,
) -> bool {
    assignn(str, value, rosidl_runtime_c__U16String__len(value))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__U16String__len(value: *const u16) -> usize {
    let mut len = 0;
    while !value.is_null() && *value.add(len) != 0 {
        len += 1;
    }
    len
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c__U16String__resize(
    str: *mut rosidl_runtime_c__U16String,
    n: usize,
) -> bool {
    resize(str, n)
}

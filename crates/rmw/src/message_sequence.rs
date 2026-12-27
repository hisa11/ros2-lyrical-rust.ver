//! `rmw/message_sequence.h`
use core::ffi::c_void;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg};

use crate::util::alloc_array;

macro_rules! sequence_functions {
    ($($init:ident, $fini:ident: $ty:ty, $element:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $init(
            sequence: *mut $ty,
            size: usize,
            allocator: *mut rcutils_allocator_t,
        ) -> rmw_ret_t {
            check_arg!(sequence, RMW_RET_INVALID_ARGUMENT);
            check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
            let mut data: *mut $element = null_mut();
            if size > 0 {
                data = alloc_array(&*allocator, size);
                if data.is_null() {
                    return RMW_RET_BAD_ALLOC;
                }
            }
            // allocatorは値ではなくポインタで覚える（構造体の定義がそうなっている）。
            *sequence = <$ty>::ZERO;
            (*sequence).data = data;
            (*sequence).capacity = size;
            (*sequence).allocator = allocator;
            RMW_RET_OK
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $fini(sequence: *mut $ty) -> rmw_ret_t {
            check_arg!(sequence, RMW_RET_INVALID_ARGUMENT);
            if !(*sequence).data.is_null() {
                check_allocator!((*sequence).allocator, RMW_RET_INVALID_ARGUMENT);
                let allocator = *(*sequence).allocator;
                allocator.free((*sequence).data.cast());
            }
            *sequence = <$ty>::ZERO;
            RMW_RET_OK
        }
    )*};
}

sequence_functions! {
    rmw_message_sequence_init, rmw_message_sequence_fini: rmw_message_sequence_t, *mut c_void;
    rmw_message_info_sequence_init, rmw_message_info_sequence_fini:
    rmw_message_info_sequence_t, rmw_message_info_t;
}

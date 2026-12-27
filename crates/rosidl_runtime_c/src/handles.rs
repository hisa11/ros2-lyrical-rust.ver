//! `message_type_support_struct.h` `service_type_support_struct.h` `sequence_bound.h`
use core::ffi::c_char;
use core::ptr::null;
use ros2_abi::rosidl::*;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rosidl_get_zero_initialized_message_type_support_handle()
-> rosidl_message_type_support_t {
    rosidl_message_type_support_t {
        typesupport_identifier: null(),
        data: null(),
        func: None,
        get_type_hash_func: None,
        get_type_description_func: None,
        get_type_description_sources_func: None,
    }
}

/// 3種類のハンドルは型が違うだけで、探し方は同じ。
macro_rules! handle_functions {
    ($type:ty, $get:ident, $get_if_same:ident) => {
        /// ハンドルが持つ関数に、`identifier` 用のハンドルを探させる。
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $get(
            handle: *const $type,
            identifier: *const c_char,
        ) -> *const $type {
            c_assert!(!handle.is_null(), "handle");
            let func = (*handle).func;
            c_assert!(func.is_some(), "handle->func");
            func.map_or(null(), |func| func(handle, identifier))
        }

        /// 識別子が一致すれば自分自身を、違えばnullを返す。
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $get_if_same(
            handle: *const $type,
            identifier: *const c_char,
        ) -> *const $type {
            c_assert!(!handle.is_null(), "handle");
            let own = (*handle).typesupport_identifier;
            c_assert!(!own.is_null(), "handle->typesupport_identifier");
            c_assert!(!identifier.is_null(), "identifier");
            if libc::strcmp(own, identifier) == 0 { handle } else { null() }
        }
    };
}
handle_functions!(
    rosidl_message_type_support_t,
    get_message_typesupport_handle,
    get_message_typesupport_handle_function
);
handle_functions!(
    rosidl_service_type_support_t,
    get_service_typesupport_handle,
    get_service_typesupport_handle_function
);
handle_functions!(
    rosidl_runtime_c__Sequence__bound,
    get_sequence_bound_handle,
    get_sequence_bound_handle_function
);

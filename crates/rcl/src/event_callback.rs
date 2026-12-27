//! `rcl/event_callback.h`
use core::ptr::null;
use ros2_abi::rcl::*;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_event_callback_with_data()
-> rcl_event_callback_with_data_t {
    rcl_event_callback_with_data_t { callback: None, user_data: null() }
}

//! `rcl/context.h`
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU64, Ordering};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, write_stderr_fmt};

use crate::util::print_error_line;

hidden!(__cleanup_context);

/// 有効かどうかの目印。0 なら無効。他のスレッドが読むので必ずアトミックに触る。
unsafe fn instance_id<'a>(context: *const rcl_context_t) -> &'a AtomicU64 {
    AtomicU64::from_ptr((&raw const (*context).instance_id_storage).cast_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_zero_initialized_context() -> rcl_context_t {
    rcl_context_t {
        global_arguments: rcl_get_zero_initialized_arguments(),
        r#impl: null_mut(),
        instance_id_storage: 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_context_fini(context: *mut rcl_context_t) -> rcl_ret_t {
    check_arg!(context, RCL_RET_INVALID_ARGUMENT);
    if (*context).r#impl.is_null() {
        return RCL_RET_OK;
    }
    if rcl_context_is_valid(context) {
        set_error!(c"rcl_shutdown() not called on the given context");
        return RCL_RET_INVALID_ARGUMENT;
    }
    check_allocator!(
        &raw const (*(*context).r#impl).allocator,
        c"invalid allocator",
        RCL_RET_INVALID_ARGUMENT
    );
    __cleanup_context(context)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_context_get_init_options(
    context: *const rcl_context_t,
) -> *const rcl_init_options_t {
    check_arg!(context, null());
    check_null_msg!((*context).r#impl, c"context is zero-initialized", null());
    &raw const (*(*context).r#impl).init_options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_context_get_instance_id(
    context: *const rcl_context_t,
) -> rcl_context_instance_id_t {
    check_arg!(context, 0);
    instance_id(context).load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_context_get_domain_id(
    context: *mut rcl_context_t,
    domain_id: *mut usize,
) -> rcl_ret_t {
    if !rcl_context_is_valid(context) {
        return RCL_RET_INVALID_ARGUMENT;
    }
    check_arg!(domain_id, RCL_RET_INVALID_ARGUMENT);
    *domain_id = (*(*context).r#impl).rmw_context.actual_domain_id;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_context_is_valid(context: *const rcl_context_t) -> bool {
    check_arg!(context, false);
    rcl_context_get_instance_id(context) != 0
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_context_get_rmw_context(
    context: *mut rcl_context_t,
) -> *mut rmw_context_t {
    check_arg!(context, null_mut());
    check_null_msg!((*context).r#impl, c"context is zero-initialized", null_mut());
    &raw mut (*(*context).r#impl).rmw_context
}

/// 片付けの途中の失敗を標準エラーに出して先へ進む。返すのは最初の失敗。
macro_rules! note_failure {
    ($result:ident, $ret:expr, $what:literal) => {{
        if $result == RCL_RET_OK {
            $result = $ret;
        }
        write_stderr_fmt!(
            c"[rcl|context.c:%d] %s while cleaning up context, memory may be leaked: ",
            line!() as core::ffi::c_int,
            $what.as_ptr(),
        );
        print_error_line();
        rcutils_reset_error();
    }};
}

/// `rcl_init` の途中で失敗したコンテキストも片付けるので、作りかけの部分は飛ばす。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn __cleanup_context(context: *mut rcl_context_t) -> rcl_ret_t {
    let mut result = RCL_RET_OK;
    instance_id(context).store(0, Ordering::SeqCst);

    if !(*context).global_arguments.r#impl.is_null() {
        let ret = rcl_arguments_fini(&raw mut (*context).global_arguments);
        if ret != RCL_RET_OK {
            note_failure!(result, ret, c"failed to finalize global arguments");
        }
    }

    let implementation = (*context).r#impl;
    if !implementation.is_null() {
        let allocator = (*implementation).allocator;
        if !(*implementation).init_options.r#impl.is_null() {
            let ret = rcl_init_options_fini(&raw mut (*implementation).init_options);
            if ret != RCL_RET_OK {
                note_failure!(result, ret, c"failed to finalize init options");
            }
        }
        if !(*implementation).rmw_context.implementation_identifier.is_null() {
            let ret = rmw_context_fini(&raw mut (*implementation).rmw_context);
            if ret != RMW_RET_OK {
                note_failure!(
                    result,
                    rcl_convert_rmw_ret_to_rcl_ret(ret),
                    c"failed to finalize rmw context"
                );
            }
        }
        let argv = (*implementation).argv;
        if !argv.is_null() {
            for i in 0..(*implementation).argc.max(0) as usize {
                let argument = *argv.add(i);
                if !argument.is_null() {
                    allocator.free(argument.cast());
                }
            }
            allocator.free(argv.cast());
        }
        allocator.free(implementation.cast());
    }

    // `rcl_context_is_valid` を呼びうる他のスレッドに備え、目印（すでに0）は通常の書き込みで触らない。
    (*context).global_arguments = rcl_get_zero_initialized_arguments();
    (*context).r#impl = null_mut();
    result
}

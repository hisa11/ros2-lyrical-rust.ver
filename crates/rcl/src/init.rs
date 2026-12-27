//! `rcl/init.h`
use core::ffi::{CStr, c_char, c_int};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicU64, Ordering};
use ros2_abi::interfaces::ros_trace_rcl_init;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, set_error_fmt};

use crate::installed::check_versions;
use crate::util::autoinit_logging;

/// 次の `rcl_init` に割り当てる番号。0 は「無効なコンテキスト」の意味なので使わない。
static NEXT_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init(
    argc: c_int,
    argv: *const *const c_char,
    options: *const rcl_init_options_t,
    context: *mut rcl_context_t,
) -> rcl_ret_t {
    if argc > 0 {
        check_arg!(argv, RCL_RET_INVALID_ARGUMENT);
        for i in 0..argc as usize {
            check_null_msg!(*argv.add(i), c"argv[i] argument is null", RCL_RET_INVALID_ARGUMENT);
        }
    } else if !argv.is_null() {
        set_error!(c"argc is <= 0, but argv is not NULL");
        return RCL_RET_INVALID_ARGUMENT;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!((*options).r#impl, c"options->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    let allocator = (*(*options).r#impl).allocator;
    check_allocator!(&allocator, RCL_RET_INVALID_ARGUMENT);
    check_arg!(context, RCL_RET_INVALID_ARGUMENT);
    autoinit_logging(allocator);
    debug!(rcl_init, c"Initializing ROS client library, for context at address: %p", context);

    if !(*context).r#impl.is_null() {
        set_error!(c"rcl_init called on an already initialized context");
        return RCL_RET_ALREADY_INIT;
    }
    let ret = check_versions();
    if ret != RCL_RET_OK {
        return ret;
    }
    (*context).global_arguments = rcl_get_zero_initialized_arguments();

    // 途中で失敗しても `__cleanup_context` が未初期化の部分に触らないよう、ゼロで埋めて確保する。
    let implementation: *mut rcl_context_impl_t =
        allocator.zalloc(1, size_of::<rcl_context_impl_t>()).cast();
    check_null_msg!(
        implementation,
        c"failed to allocate memory for context impl",
        RCL_RET_BAD_ALLOC
    );
    (*context).r#impl = implementation;
    (*implementation).rmw_context = rmw_get_zero_initialized_context();
    (*implementation).allocator = allocator;

    if let Err(ret) = initialize(argc, argv, options, context) {
        __cleanup_context(context);
        return ret;
    }
    ros_trace_rcl_init(context.cast_const().cast());
    RCL_RET_OK
}

fn check(ret: rcl_ret_t) -> Result<(), rcl_ret_t> {
    if ret == RCL_RET_OK { Ok(()) } else { Err(ret) }
}

/// 確保済みの `context->impl` を埋めてRMWを初期化する。片付けは呼び出し側が行う。
unsafe fn initialize(
    argc: c_int,
    argv: *const *const c_char,
    options: *const rcl_init_options_t,
    context: *mut rcl_context_t,
) -> Result<(), rcl_ret_t> {
    let implementation = (*context).r#impl;
    let allocator = (*implementation).allocator;
    check(rcl_init_options_copy(options, &raw mut (*implementation).init_options))?;

    (*implementation).argc = argc.into();
    copy_argv(argc, argv, implementation)?;

    let ret = rcl_parse_arguments(argc, argv, allocator, &raw mut (*context).global_arguments);
    if ret != RCL_RET_OK {
        log!(rcl_init, RCUTILS_LOG_SEVERITY_ERROR, c"Failed to parse global arguments");
        return Err(ret);
    }

    let instance_id = NEXT_INSTANCE_ID.fetch_add(1, Ordering::SeqCst);
    if instance_id == 0 {
        set_error!(c"unique rcl instance ids exhausted");
        NEXT_INSTANCE_ID.store(u64::MAX, Ordering::SeqCst);
        return Err(RCL_RET_ERROR);
    }
    AtomicU64::from_ptr(&raw mut (*context).instance_id_storage)
        .store(instance_id, Ordering::SeqCst);

    let rmw_options = &raw mut (*(*implementation).init_options.r#impl).rmw_init_options;
    (*rmw_options).instance_id = instance_id;
    if (*rmw_options).domain_id == RCL_DEFAULT_DOMAIN_ID {
        check(rcl_get_default_domain_id(&raw mut (*rmw_options).domain_id))?;
    }
    let requested_range =
        (*(*options).r#impl).rmw_init_options.discovery_options.automatic_discovery_range;
    set_discovery_options(
        &raw mut (*rmw_options).discovery_options,
        requested_range == RMW_AUTOMATIC_DISCOVERY_RANGE_NOT_SET,
        allocator,
    )?;
    set_enclave(
        rmw_options,
        (*(*options).r#impl).rmw_init_options.enclave,
        (*(*context).global_arguments.r#impl).enclave,
        allocator,
    )?;
    check(rcl_get_security_options_from_environment(
        (*rmw_options).enclave,
        &raw const (*implementation).allocator,
        &raw mut (*rmw_options).security_options,
    ))?;

    let ret = rmw_init(rmw_options, &raw mut (*implementation).rmw_context);
    if ret != RMW_RET_OK {
        forward_error!();
        return Err(rcl_convert_rmw_ret_to_rcl_ret(ret));
    }
    Ok(())
}

unsafe fn copy_argv(
    argc: c_int,
    argv: *const *const c_char,
    implementation: *mut rcl_context_impl_t,
) -> Result<(), rcl_ret_t> {
    let allocator = (*implementation).allocator;
    (*implementation).argv = null_mut();
    if argc <= 0 || argv.is_null() {
        return Ok(());
    }
    let count = argc as usize;
    let copies: *mut *mut c_char = allocator.zalloc(count, size_of::<*mut c_char>()).cast();
    check_null_msg!(copies, c"failed to allocate memory for argv", Err(RCL_RET_BAD_ALLOC));
    (*implementation).argv = copies;
    for i in 0..count {
        let argument = CStr::from_ptr(*argv.add(i));
        let copy = allocator.dup_bytes(argument.as_ptr(), argument.count_bytes());
        check_null_msg!(
            copy,
            c"failed to allocate memory for string entry in argv",
            Err(RCL_RET_BAD_ALLOC)
        );
        *copies.add(i) = copy;
    }
    Ok(())
}

unsafe fn set_discovery_options(
    discovery: *mut rmw_discovery_options_t,
    range_from_environment: bool,
    mut allocator: rcl_allocator_t,
) -> Result<(), rcl_ret_t> {
    if range_from_environment {
        check(rcl_get_automatic_discovery_range(discovery))?;
    }
    let off = (*discovery).automatic_discovery_range == RMW_AUTOMATIC_DISCOVERY_RANGE_OFF;
    if (*discovery).static_peers_count == 0 && !off {
        check(rcl_get_discovery_static_peers(discovery, &mut allocator))?;
    }
    if (*discovery).static_peers_count > 0 && off {
        log!(rcl_init,
            RCUTILS_LOG_SEVERITY_WARN,
            c"Note: ROS_AUTOMATIC_DISCOVERY_RANGE is set to OFF, but found static peers in ROS_STATIC_PEERS. ROS_STATIC_PEERS will be ignored."
        );
    }

    let range = (*discovery).automatic_discovery_range;
    let mut range_name = rcl_automatic_discovery_range_to_string(range);
    if range_name.is_null() {
        range_name = c"not recognized".as_ptr();
    }
    debug!(rcl_init, c"Automatic discovery range is %s (%d)", range_name, range);
    debug!(rcl_init, c"Static peers count is %lu", (*discovery).static_peers_count);
    for i in 0..(*discovery).static_peers_count {
        let peer = (*discovery).static_peers.add(i);
        debug!(rcl_init, c"\t%s", (&raw const (*peer).peer_address).cast::<c_char>());
    }
    Ok(())
}

/// `requested` はコマンドラインの `--enclave`。無ければ `/`。
unsafe fn set_enclave(
    rmw_options: *mut rmw_init_options_t,
    original: *const c_char,
    requested: *const c_char,
    allocator: rcl_allocator_t,
) -> Result<(), rcl_ret_t> {
    // 利用者の指定した enclave があると `rcl_init_options_copy` が複製を持ち込む。
    // 浅いコピーをするRMWのものまで解放しないよう、元と別の領域のときだけ片付ける。
    let copied = (*rmw_options).enclave;
    if !copied.is_null() && copied.cast_const() != original {
        (*rmw_options).allocator.free(copied.cast());
    }
    let enclave = if requested.is_null() { c"/".as_ptr() } else { requested };
    (*rmw_options).enclave = rcutils_strdup(enclave, allocator);
    let enclave = (*rmw_options).enclave;
    check_null_msg!(enclave, c"failed to set context name", Err(RCL_RET_BAD_ALLOC));

    let mut validation_result = 0;
    let mut invalid_index = 0;
    check(rcl_validate_enclave_name(enclave, &mut validation_result, &mut invalid_index))?;
    if validation_result != RCL_ENCLAVE_NAME_VALID {
        set_error_fmt!(
            c"Enclave name is not valid: '%s'. Invalid index: %zu",
            rcl_enclave_name_validation_result_string(validation_result),
            invalid_index,
        );
        return Err(RCL_RET_ERROR);
    }
    Ok(())
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_shutdown(context: *mut rcl_context_t) -> rcl_ret_t {
    debug!(rcl_shutdown, c"Shutting down ROS client library, for context at address: %p", context);
    check_arg!(context, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*context).r#impl;
    check_null_msg!(implementation, c"context is zero-initialized", RCL_RET_INVALID_ARGUMENT);
    if !rcl_context_is_valid(context) {
        set_error!(c"rcl_shutdown already called on the given context");
        return RCL_RET_ALREADY_SHUTDOWN;
    }
    let ret = rmw_shutdown(&raw mut (*implementation).rmw_context);
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    AtomicU64::from_ptr(&raw mut (*context).instance_id_storage).store(0, Ordering::SeqCst);
    RCL_RET_OK
}

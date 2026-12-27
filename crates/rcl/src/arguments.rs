//! コマンドライン引数の解釈（`rcl/arguments.h`）
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcl_yaml_param_parser::*;
use ros2_abi::rcutils::*;
use ros2_abi::{
    can_set_msg_and_return_with, check_allocator, check_arg, check_null_msg, set_error,
    set_error_fmt,
};

use crate::util::yes_no;

// ---- 結果の取り出し ----

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_arguments() -> rcl_arguments_t {
    rcl_arguments_t { r#impl: null_mut() }
}

/// 添字の配列を複製する。空なら `Ok(null)`。
unsafe fn copy_indices(
    indices: *const c_int,
    count: c_int,
    allocator: &rcl_allocator_t,
) -> Result<*mut c_int, rcl_ret_t> {
    let count = usize::try_from(count).unwrap_or(0);
    if count == 0 {
        return Ok(null_mut());
    }
    let copy = allocator.alloc(size_of::<c_int>() * count).cast::<c_int>();
    if copy.is_null() {
        return Err(RCL_RET_BAD_ALLOC);
    }
    core::ptr::copy_nonoverlapping(indices, copy, count);
    Ok(copy)
}

unsafe fn output_indices(
    indices: Result<*mut c_int, rcl_ret_t>,
    output: *mut *mut c_int,
) -> rcl_ret_t {
    *output = indices.unwrap_or(null_mut());
    indices.err().unwrap_or(RCL_RET_OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_count_unparsed(
    args: *const rcl_arguments_t,
) -> c_int {
    if args.is_null() || (*args).r#impl.is_null() {
        return -1;
    }
    (*(*args).r#impl).num_unparsed_args
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_unparsed(
    args: *const rcl_arguments_t,
    allocator: rcl_allocator_t,
    output_unparsed_indices: *mut *mut c_int,
) -> rcl_ret_t {
    check_arg!(args, RCL_RET_INVALID_ARGUMENT);
    let arguments = (*args).r#impl;
    check_null_msg!(arguments, c"args->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(output_unparsed_indices, RCL_RET_INVALID_ARGUMENT);
    output_indices(
        copy_indices((*arguments).unparsed_args, (*arguments).num_unparsed_args, &allocator),
        output_unparsed_indices,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_count_unparsed_ros(
    args: *const rcl_arguments_t,
) -> c_int {
    if args.is_null() || (*args).r#impl.is_null() {
        return -1;
    }
    (*(*args).r#impl).num_unparsed_ros_args
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_unparsed_ros(
    args: *const rcl_arguments_t,
    allocator: rcl_allocator_t,
    output_unparsed_ros_indices: *mut *mut c_int,
) -> rcl_ret_t {
    check_arg!(args, RCL_RET_INVALID_ARGUMENT);
    let arguments = (*args).r#impl;
    check_null_msg!(arguments, c"args->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(output_unparsed_ros_indices, RCL_RET_INVALID_ARGUMENT);
    output_indices(
        copy_indices(
            (*arguments).unparsed_ros_args,
            (*arguments).num_unparsed_ros_args,
            &allocator,
        ),
        output_unparsed_ros_indices,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_param_files_count(
    args: *const rcl_arguments_t,
) -> c_int {
    if args.is_null() || (*args).r#impl.is_null() {
        return -1;
    }
    (*(*args).r#impl).num_param_files_args
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_param_files(
    arguments: *const rcl_arguments_t,
    allocator: rcl_allocator_t,
    parameter_files: *mut *mut *mut c_char,
) -> rcl_ret_t {
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(arguments, RCL_RET_INVALID_ARGUMENT);
    let source = (*arguments).r#impl;
    check_null_msg!(source, c"arguments->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    check_arg!(parameter_files, RCL_RET_INVALID_ARGUMENT);

    let count = usize::try_from((*source).num_param_files_args).unwrap_or(0);
    let files = allocator.alloc(size_of::<*mut c_char>() * count).cast::<*mut c_char>();
    *parameter_files = files;
    if files.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    for i in 0..count {
        let file = rcutils_strdup(*(*source).parameter_files.add(i), allocator);
        if file.is_null() {
            for copied in 0..i {
                allocator.free((*files.add(copied)).cast());
            }
            allocator.free(files.cast());
            *parameter_files = null_mut();
            return RCL_RET_BAD_ALLOC;
        }
        *files.add(i) = file;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_param_overrides(
    arguments: *const rcl_arguments_t,
    parameter_overrides: *mut *mut rcl_params_t,
) -> rcl_ret_t {
    check_arg!(arguments, RCL_RET_INVALID_ARGUMENT);
    let source = (*arguments).r#impl;
    check_null_msg!(source, c"arguments->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    check_arg!(parameter_overrides, RCL_RET_INVALID_ARGUMENT);
    if !(*parameter_overrides).is_null() {
        set_error!(c"Output parameter override pointer is not null. May leak memory.");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if !(*source).parameter_overrides.is_null() {
        *parameter_overrides = rcl_yaml_node_struct_copy((*source).parameter_overrides);
        if (*parameter_overrides).is_null() {
            return RCL_RET_BAD_ALLOC;
        }
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_get_log_levels(
    arguments: *const rcl_arguments_t,
    log_levels: *mut rcl_log_levels_t,
) -> rcl_ret_t {
    check_arg!(arguments, RCL_RET_INVALID_ARGUMENT);
    let source = (*arguments).r#impl;
    check_null_msg!(source, c"arguments->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    check_arg!(log_levels, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(
        &raw const (*source).allocator,
        c"invalid allocator",
        RCL_RET_INVALID_ARGUMENT
    );
    rcl_log_levels_copy(&raw const (*source).log_levels, log_levels)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remove_ros_arguments(
    argv: *const *const c_char,
    args: *const rcl_arguments_t,
    allocator: rcl_allocator_t,
    nonros_argc: *mut c_int,
    nonros_argv: *mut *mut *const c_char,
) -> rcl_ret_t {
    check_arg!(args, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(nonros_argc, RCL_RET_INVALID_ARGUMENT);
    check_arg!(nonros_argv, RCL_RET_INVALID_ARGUMENT);
    if !(*nonros_argv).is_null() {
        set_error!(c"Output nonros_argv pointer is not null. May leak memory.");
        return RCL_RET_INVALID_ARGUMENT;
    }
    *nonros_argc = rcl_arguments_get_count_unparsed(args);
    let Ok(count) = usize::try_from(*nonros_argc) else {
        set_error!(c"Failed to get unparsed non ROS specific arguments count.");
        return RCL_RET_INVALID_ARGUMENT;
    };
    if count == 0 {
        return RCL_RET_OK;
    }
    check_arg!(argv, RCL_RET_INVALID_ARGUMENT);

    // 添字は直接読めるが、確保の回数を上流に合わせる（上流のテストが何回目で失敗させるかを数えている）。
    let mut indices = null_mut();
    let ret = rcl_arguments_get_unparsed(args, allocator, &raw mut indices);
    if ret != RCL_RET_OK {
        return ret;
    }
    let remaining = allocator.alloc(size_of::<*const c_char>() * count).cast::<*const c_char>();
    if !remaining.is_null() {
        for i in 0..count {
            *remaining.add(i) = *argv.offset(*indices.add(i) as isize);
        }
    }
    allocator.free(indices.cast());
    *nonros_argv = remaining;
    if remaining.is_null() { RCL_RET_BAD_ALLOC } else { RCL_RET_OK }
}

// ---- 規則の構文解析 ----

/// 規則として読めなかった。理由はエラー状態に入れてある（無いこともある）。
struct Invalid;
type Parsed<T = ()> = Result<T, Invalid>;

fn parsed(ret: rcl_ret_t) -> Parsed {
    if ret == RCL_RET_OK { Ok(()) } else { Err(Invalid) }
}

struct Lexer(rcl_lexer_lookahead2_t);

impl Lexer {
    /// `text` を読む間だけ先読みバッファを用意する。
    unsafe fn run(
        text: *const c_char,
        allocator: rcl_allocator_t,
        parse: impl FnOnce(&mut Self) -> Parsed,
    ) -> Parsed {
        let mut lexer = Self(rcl_get_zero_initialized_lexer_lookahead2());
        parsed(rcl_lexer_lookahead2_init(&raw mut lexer.0, text, allocator))?;
        let result = parse(&mut lexer);
        if rcl_lexer_lookahead2_fini(&raw mut lexer.0) != RCL_RET_OK {
            if result.is_err() {
                log!(
                    _rcl_parse_log_level,
                    RCUTILS_LOG_SEVERITY_ERROR,
                    c"Failed to fini lookahead2 after error occurred"
                );
            }
            return Err(Invalid);
        }
        result
    }

    unsafe fn peek(&mut self) -> Parsed<rcl_lexeme_t> {
        let mut lexeme = RCL_LEXEME_NONE;
        parsed(rcl_lexer_lookahead2_peek(&raw mut self.0, &raw mut lexeme))?;
        Ok(lexeme)
    }

    unsafe fn accept(&mut self) -> Parsed {
        parsed(rcl_lexer_lookahead2_accept(&raw mut self.0, null_mut(), null_mut()))
    }

    unsafe fn accept_if(&mut self, lexeme: rcl_lexeme_t) -> Parsed<bool> {
        if self.peek()? != lexeme {
            return Ok(false);
        }
        self.accept()?;
        Ok(true)
    }

    unsafe fn expect(&mut self, lexeme: rcl_lexeme_t) -> Parsed {
        parsed(rcl_lexer_lookahead2_expect(&raw mut self.0, lexeme, null_mut(), null_mut()))
    }

    unsafe fn expect_token(&mut self) -> Parsed<(*const c_char, usize)> {
        let (mut text, mut length) = (null(), 0);
        parsed(rcl_lexer_lookahead2_expect(
            &raw mut self.0,
            RCL_LEXEME_TOKEN,
            &raw mut text,
            &raw mut length,
        ))?;
        Ok((text, length))
    }

    /// これから読む位置。
    unsafe fn text(&self) -> *const c_char {
        rcl_lexer_lookahead2_get_text(&raw const self.0)
    }

    /// `start` から、これから読む位置の手前までを複製する。
    unsafe fn copy_since(
        &self,
        start: *const c_char,
        allocator: &rcl_allocator_t,
        failure: &CStr,
    ) -> Parsed<*mut c_char> {
        duplicate(start, self.text().offset_from_unsigned(start), allocator, failure)
    }

    /// 省略できる `ノード名:` があれば読む。無ければnull。
    unsafe fn node_name_prefix(&mut self, allocator: &rcl_allocator_t) -> Parsed<*mut c_char> {
        let (mut first, mut second) = (RCL_LEXEME_NONE, RCL_LEXEME_NONE);
        parsed(rcl_lexer_lookahead2_peek2(&raw mut self.0, &raw mut first, &raw mut second))?;
        if (first, second) != (RCL_LEXEME_TOKEN, RCL_LEXEME_COLON) {
            return Ok(null_mut());
        }
        let (token, length) = self.expect_token()?;
        self.expect(RCL_LEXEME_COLON)?;
        duplicate(token, length, allocator, c"failed to allocate node name")
    }
}

unsafe fn duplicate(
    text: *const c_char,
    length: usize,
    allocator: &rcl_allocator_t,
    failure: &CStr,
) -> Parsed<*mut c_char> {
    let copy = rcutils_strndup(text, length, *allocator);
    check_null_msg!(copy, failure, Err(Invalid));
    Ok(copy)
}

/// 名前の1区切りとして使えない字句だった。
unsafe fn unexpected_token<T>(lexeme: rcl_lexeme_t) -> Parsed<T> {
    match lexeme {
        RCL_LEXEME_WILD_ONE => set_error!(c"Wildcard '*' is not implemented"),
        RCL_LEXEME_WILD_MULTI => set_error!(c"Wildcard '**' is not implemented"),
        _ => set_error!(c"Expecting token or wildcard"),
    }
    Err(Invalid)
}

/// 名前の先頭の `~/` か `/`。どちらも省略できる。
unsafe fn name_prefix(lexer: &mut Lexer) -> Parsed {
    match lexer.peek()? {
        RCL_LEXEME_TILDE_SLASH | RCL_LEXEME_FORWARD_SLASH => lexer.accept(),
        _ => Ok(()),
    }
}

unsafe fn match_token(lexer: &mut Lexer) -> Parsed {
    match lexer.peek()? {
        RCL_LEXEME_TOKEN => lexer.accept(),
        lexeme => unexpected_token(lexeme),
    }
}

unsafe fn replacement_token(lexer: &mut Lexer) -> Parsed {
    match lexer.peek()? {
        RCL_LEXEME_TOKEN => lexer.accept(),
        RCL_LEXEME_BR1..=RCL_LEXEME_BR9 => {
            set_error!(c"Backreferences are not implemented");
            Err(Invalid)
        }
        _ => Err(Invalid),
    }
}

/// `[rostopic://|rosservice://]foo/bar:=baz`
unsafe fn name_rule(lexer: &mut Lexer, rule: &mut rcl_remap_impl_t) -> Parsed {
    rule.r#type = match lexer.peek()? {
        RCL_LEXEME_URL_SERVICE => RCL_SERVICE_REMAP,
        RCL_LEXEME_URL_TOPIC => RCL_TOPIC_REMAP,
        _ => RCL_TOPIC_REMAP | RCL_SERVICE_REMAP,
    };
    if rule.r#type != RCL_TOPIC_REMAP | RCL_SERVICE_REMAP {
        lexer.accept()?;
    }

    let start = lexer.text();
    name_prefix(lexer)?;
    match_token(lexer)?;
    while lexer.peek()? != RCL_LEXEME_SEPARATOR {
        lexer.expect(RCL_LEXEME_FORWARD_SLASH)?;
        match_token(lexer)?;
    }
    rule.r#match = lexer.copy_since(start, &rule.allocator, c"failed to copy match")?;
    lexer.expect(RCL_LEXEME_SEPARATOR)?;

    let start = lexer.text();
    name_prefix(lexer)?;
    replacement_token(lexer)?;
    while lexer.peek()? != RCL_LEXEME_EOF {
        lexer.expect(RCL_LEXEME_FORWARD_SLASH)?;
        replacement_token(lexer)?;
    }
    rule.replacement = lexer.copy_since(start, &rule.allocator, c"failed to copy replacement")?;
    Ok(())
}

/// `/foo/bar`。末尾の `/` はあってもよい。
unsafe fn absolute_namespace(lexer: &mut Lexer) -> Parsed {
    lexer.expect(RCL_LEXEME_FORWARD_SLASH)?;
    while lexer.accept_if(RCL_LEXEME_TOKEN)? && lexer.accept_if(RCL_LEXEME_FORWARD_SLASH)? {}
    lexer.expect(RCL_LEXEME_EOF)
}

/// `__ns:=/foo/bar`
unsafe fn namespace_rule(lexer: &mut Lexer, rule: &mut rcl_remap_impl_t) -> Parsed {
    lexer.expect(RCL_LEXEME_NS)?;
    lexer.expect(RCL_LEXEME_SEPARATOR)?;
    let start = lexer.text();
    if absolute_namespace(lexer).is_err() {
        log!(
            _rcl_parse_remap_namespace_replacement,
            RCUTILS_LOG_SEVERITY_WARN,
            c"Namespace not remapped to a fully qualified name (found: %s)",
            start
        );
        return Err(Invalid);
    }
    rule.replacement = lexer.copy_since(start, &rule.allocator, c"failed to copy namespace")?;
    rule.r#type = RCL_NAMESPACE_REMAP;
    Ok(())
}

/// `__node:=foo`（`__name:=foo`）
unsafe fn node_name_rule(lexer: &mut Lexer, rule: &mut rcl_remap_impl_t) -> Parsed {
    lexer.expect(RCL_LEXEME_NODE)?;
    lexer.expect(RCL_LEXEME_SEPARATOR)?;
    let Ok((name, length)) = lexer.expect_token() else {
        log!(
            _rcl_parse_remap_nodename_replacement,
            RCUTILS_LOG_SEVERITY_WARN,
            c"Node name not remapped to invalid name: '%s'",
            lexer.text()
        );
        return Err(Invalid);
    };
    rule.replacement = duplicate(name, length, &rule.allocator, c"failed to allocate node name")?;
    rule.r#type = RCL_NODENAME_REMAP;
    Ok(())
}

/// 失敗したら `output_rule` は空に戻る。
unsafe fn parse_remap_rule(
    arg: *const c_char,
    allocator: rcl_allocator_t,
    output_rule: *mut rcl_remap_t,
) -> Parsed {
    *output_rule = rcl_get_zero_initialized_remap();
    check_arg!(arg, Err(Invalid));
    let rule = allocator.alloc(size_of::<rcl_remap_impl_t>()).cast::<rcl_remap_impl_t>();
    if rule.is_null() {
        return Err(Invalid);
    }
    rule.write(rcl_remap_impl_t {
        r#type: RCL_UNKNOWN_REMAP,
        node_name: null_mut(),
        r#match: null_mut(),
        replacement: null_mut(),
        allocator,
    });
    (*output_rule).r#impl = rule;

    let result = Lexer::run(arg, allocator, |lexer| {
        let rule = &mut *rule;
        rule.node_name = lexer.node_name_prefix(&allocator)?;
        match lexer.peek()? {
            RCL_LEXEME_NODE => node_name_rule(lexer, rule)?,
            RCL_LEXEME_NS => namespace_rule(lexer, rule)?,
            _ => name_rule(lexer, rule)?,
        }
        lexer.expect(RCL_LEXEME_EOF)
    });
    if result.is_err() && rcl_remap_fini(output_rule) != RCL_RET_OK {
        log!(
            _rcl_parse_remap_rule,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to fini remap rule after error occurred"
        );
    }
    result
}

/// `foo.bar`。1区切りの中には `/` も使える。
unsafe fn param_name(lexer: &mut Lexer, allocator: &rcl_allocator_t) -> Parsed<*mut c_char> {
    unsafe fn section(lexer: &mut Lexer) -> Parsed {
        let mut lexeme = lexer.peek()?;
        if !matches!(lexeme, RCL_LEXEME_TOKEN | RCL_LEXEME_FORWARD_SLASH) {
            return unexpected_token(lexeme);
        }
        while matches!(lexeme, RCL_LEXEME_TOKEN | RCL_LEXEME_FORWARD_SLASH) {
            lexer.accept()?;
            lexeme = lexer.peek()?;
        }
        Ok(())
    }

    let start = lexer.text();
    section(lexer)?;
    while lexer.peek()? != RCL_LEXEME_SEPARATOR {
        lexer.expect(RCL_LEXEME_DOT)?;
        section(lexer)?;
    }
    lexer.copy_since(start, allocator, c"failed to copy param name")
}

/// `[node:]foo.bar:=<YAMLの値>`
unsafe fn parse_param_rule(arg: *const c_char, params: *mut rcl_params_t) -> Parsed {
    check_arg!(arg, Err(Invalid));
    let allocator = (*params).allocator;
    Lexer::run(arg, allocator, |lexer| {
        let mut node_name = lexer.node_name_prefix(&allocator)?;
        if node_name.is_null() {
            node_name = rcutils_strdup(c"/**".as_ptr(), allocator);
            if node_name.is_null() {
                return Err(Invalid);
            }
        }
        let result = param_name(lexer, &allocator).and_then(|name| {
            let result = lexer.expect(RCL_LEXEME_SEPARATOR).and_then(|()| {
                if rcl_parse_yaml_value(node_name, name, lexer.text(), params) {
                    Ok(())
                } else {
                    Err(Invalid)
                }
            });
            allocator.free(name.cast());
            result
        });
        allocator.free(node_name.cast());
        result
    })
}

/// `:=` の手前までをロガー名とみなす。字句の種類は問わない。
unsafe fn logger_name(lexer: &mut Lexer, allocator: &rcl_allocator_t) -> Parsed<*mut c_char> {
    let start = lexer.text();
    while lexer.peek()? != RCL_LEXEME_SEPARATOR {
        lexer.accept()?;
        if lexer.peek()? == RCL_LEXEME_EOF {
            return Err(Invalid);
        }
    }
    lexer.copy_since(start, allocator, c"failed to copy logger name")
}

unsafe fn severity_level(text: *const c_char, allocator: &rcl_allocator_t) -> Parsed<c_int> {
    let mut level = 0;
    if rcutils_logging_severity_level_from_string(text, *allocator, &raw mut level)
        != RCUTILS_RET_OK
    {
        set_error!(c"Argument does not use a valid severity level");
        return Err(Invalid);
    }
    Ok(level)
}

/// `logger:=level`、または既定のレベルを変える `level`
unsafe fn parse_log_level(arg: *const c_char, log_levels: *mut rcl_log_levels_t) -> Parsed {
    unsafe fn setting(
        lexer: &mut Lexer,
        name: *const c_char,
        log_levels: *mut rcl_log_levels_t,
    ) -> Parsed {
        if *name == 0 {
            set_error!(c"Argument has an invalid logger item that name is empty");
            return Err(Invalid);
        }
        lexer.expect(RCL_LEXEME_SEPARATOR)?;
        let (level, _) = lexer.expect_token()?;
        lexer.expect(RCL_LEXEME_EOF)?;
        let level = severity_level(level, &(*log_levels).allocator)?;
        parsed(rcl_log_levels_add_logger_setting(log_levels, name, level))
    }

    check_arg!(arg, Err(Invalid));
    let allocator = (*log_levels).allocator;
    Lexer::run(arg, allocator, |lexer| {
        if let Ok(name) = logger_name(lexer, &allocator) {
            let result = setting(lexer, name, log_levels);
            allocator.free(name.cast());
            return result;
        }
        let level = severity_level(arg, &allocator)?;
        let default = (*log_levels).default_logger_level;
        if default != level && default != RCUTILS_LOG_SEVERITY_UNSET {
            debug!(
                _rcl_parse_log_level,
                c"Minimum default log level will be replaced from %d to %d", default, level
            );
        }
        (*log_levels).default_logger_level = level;
        Ok(())
    })
}

/// 引数をそのまま文字列として持つ。2回目以降は前の値を捨てる。
unsafe fn replace_text(
    slot: &mut *mut c_char,
    arg: *const c_char,
    allocator: &rcl_allocator_t,
    overriding: &CStr,
    failure: &CStr,
) -> Parsed {
    if !slot.is_null() {
        debug!(rcl_parse_arguments, overriding, *slot);
        allocator.free((*slot).cast());
        *slot = null_mut();
    }
    check_arg!(arg, Err(Invalid));
    *slot = rcutils_strdup(arg, *allocator);
    check_null_msg!(*slot, failure, Err(Invalid));
    Ok(())
}

// ---- 引数の並びの解析 ----

/// 値を1つ取るフラグ。
struct Flag {
    name: &'static CStr,
    short: Option<&'static CStr>,
    parse: unsafe fn(&mut rcl_arguments_impl_t, *const c_char) -> Parsed,
    /// 引数: 添字, 引数, `name`, `short`
    mismatch: &'static CStr,
    /// 引数: フラグ, 値, 元のエラー
    failure: &'static CStr,
    /// 引数: フラグ
    missing_value: &'static CStr,
}

const NOT_THIS_FLAG: &CStr = c"Arg %d (%s) is not a %s flag.";
const NEITHER_FLAG: &CStr = c"Arg %d (%s) is not a %s nor a %s flag.";

static FLAGS: [Flag; 7] = [
    Flag {
        name: RCL_PARAM_FLAG,
        short: Some(RCL_SHORT_PARAM_FLAG),
        parse: param_override_flag,
        mismatch: NEITHER_FLAG,
        failure: c"Couldn't parse parameter override rule: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing %s flag. No parameter override rule found.",
    },
    Flag {
        name: RCL_REMAP_FLAG,
        short: Some(RCL_SHORT_REMAP_FLAG),
        parse: remap_flag,
        mismatch: NEITHER_FLAG,
        failure: c"Couldn't parse remap rule: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing %s flag. No remap rule found.",
    },
    Flag {
        name: RCL_PARAM_FILE_FLAG,
        short: None,
        parse: param_file_flag,
        mismatch: NOT_THIS_FLAG,
        failure: c"Couldn't parse params file: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing %s flag. No file path provided.",
    },
    Flag {
        name: RCL_LOG_LEVEL_FLAG,
        short: None,
        parse: log_level_flag,
        mismatch: NOT_THIS_FLAG,
        failure: c"Couldn't parse log level: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing log level flag: '%s'. No log level provided.",
    },
    Flag {
        name: RCL_EXTERNAL_LOG_FILE_NAME_PREFIX,
        short: None,
        parse: log_file_name_flag,
        mismatch: NOT_THIS_FLAG,
        failure: c"Couldn't parse log file name prefix: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing %s flag. No string prefix provided.",
    },
    Flag {
        name: RCL_EXTERNAL_LOG_CONFIG_FLAG,
        short: None,
        parse: log_config_file_flag,
        mismatch: NOT_THIS_FLAG,
        failure: c"Couldn't parse log configuration file: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing %s flag. No file path provided.",
    },
    Flag {
        name: RCL_ENCLAVE_FLAG,
        short: Some(RCL_SHORT_ENCLAVE_FLAG),
        parse: enclave_flag,
        mismatch: NOT_THIS_FLAG,
        failure: c"Couldn't parse enclave name: '%s %s'. Error: %s",
        missing_value: c"Couldn't parse trailing %s flag. No enclave path provided.",
    },
];

unsafe fn param_override_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    parse_param_rule(value, args.parameter_overrides)?;
    debug!(rcl_parse_arguments, c"Got param override rule : %s\n", value);
    Ok(())
}

unsafe fn remap_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    let rule = args.remap_rules.add(args.num_remap_rules as usize);
    parse_remap_rule(value, args.allocator, rule)?;
    args.num_remap_rules += 1;
    debug!(rcl_parse_arguments, c"Got remap rule : %s\n", value);
    Ok(())
}

unsafe fn param_file_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    check_arg!(value, Err(Invalid));
    let file = rcutils_strdup(value, args.allocator);
    check_null_msg!(file, c"Failed to allocate memory for parameters file path", Err(Invalid));
    if !rcl_parse_yaml_file(file, args.parameter_overrides) {
        args.allocator.free(file.cast());
        return Err(Invalid);
    }
    *args.parameter_files.add(args.num_param_files_args as usize) = file;
    args.num_param_files_args += 1;
    debug!(
        rcl_parse_arguments,
        c"Got params file : %s\ntotal num param files %d", file, args.num_param_files_args
    );
    Ok(())
}

unsafe fn log_level_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    parse_log_level(value, &raw mut args.log_levels)?;
    debug!(rcl_parse_arguments, c"Got log level: %s\n", value);
    Ok(())
}

unsafe fn log_file_name_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    replace_text(
        &mut args.external_log_file_name_prefix,
        value,
        &args.allocator,
        c"Overriding log file name : %s\n",
        c"Failed to allocate memory for external log file name prefix",
    )?;
    debug!(
        rcl_parse_arguments,
        c"Got log file name prefix : %s\n", args.external_log_file_name_prefix
    );
    Ok(())
}

unsafe fn log_config_file_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    replace_text(
        &mut args.external_log_config_file,
        value,
        &args.allocator,
        c"Overriding log configuration file : %s\n",
        c"Failed to allocate memory for external log config file",
    )?;
    debug!(
        rcl_parse_arguments,
        c"Got log configuration file : %s\n", args.external_log_config_file
    );
    Ok(())
}

unsafe fn enclave_flag(args: &mut rcl_arguments_impl_t, value: *const c_char) -> Parsed {
    replace_text(
        &mut args.enclave,
        value,
        &args.allocator,
        c"Overriding security enclave : %s\n",
        c"Failed to allocate memory for enclave name",
    )?;
    debug!(rcl_parse_arguments, c"Got enclave: %s\n", args.enclave);
    Ok(())
}

const ENABLE_PREFIX: &CStr = c"--enable-";
const DISABLE_PREFIX: &CStr = c"--disable-";

/// `--enable-<suffix>` / `--disable-<suffix>`。当てはまれば「無効にするか」を返す。
fn disabling_flag(arg: &CStr, suffix: &CStr) -> Option<bool> {
    let is =
        |prefix: &CStr| arg.to_bytes().strip_prefix(prefix.to_bytes()) == Some(suffix.to_bytes());
    if is(ENABLE_PREFIX) {
        Some(false)
    } else if is(DISABLE_PREFIX) {
        Some(true)
    } else {
        None
    }
}

/// 値を取らないフラグ。当てはまれば設定して `true`。
unsafe fn parse_log_output_flag(args: &mut rcl_arguments_impl_t, index: c_int, arg: &CStr) -> bool {
    for (suffix, disabled, message) in [
        (RCL_LOG_STDOUT_FLAG_SUFFIX, &mut args.log_stdout_disabled, c"Disable log stdout ? %s\n"),
        (RCL_LOG_ROSOUT_FLAG_SUFFIX, &mut args.log_rosout_disabled, c"Disable log rosout ? %s\n"),
        (
            RCL_LOG_EXT_LIB_FLAG_SUFFIX,
            &mut args.log_ext_lib_disabled,
            c"Disable log external lib ? %s\n",
        ),
    ] {
        if let Some(value) = disabling_flag(arg, suffix) {
            *disabled = value;
            debug!(rcl_parse_arguments, message, yes_no(value));
            return true;
        }
        set_error_fmt!(
            c"Argument is not a %s%s nor a %s%s flag.",
            ENABLE_PREFIX.as_ptr(),
            suffix.as_ptr(),
            DISABLE_PREFIX.as_ptr(),
            suffix.as_ptr()
        );
        debug!(
            rcl_parse_arguments,
            c"Couldn't parse arg %d (%s) as %s%s or %s%s flag. Error: %s",
            index,
            arg.as_ptr(),
            ENABLE_PREFIX.as_ptr(),
            suffix.as_ptr(),
            DISABLE_PREFIX.as_ptr(),
            suffix.as_ptr(),
            rcutils_get_error_string().str.as_ptr()
        );
        rcutils_reset_error();
    }
    false
}

/// `--ros-args` の外の引数。昔の書き方のリマップ規則でなければ、利用者の引数として残す。
unsafe fn parse_user_argument(args: &mut rcl_arguments_impl_t, index: c_int, arg: *const c_char) {
    let rule = args.remap_rules.add(args.num_remap_rules as usize);
    if parse_remap_rule(arg, args.allocator, rule).is_ok() {
        log!(
            rcl_parse_arguments,
            RCUTILS_LOG_SEVERITY_WARN,
            c"Found remap rule '%s'. This syntax is deprecated. Use '%s %s %s' instead.",
            arg,
            RCL_ROS_ARGS_FLAG.as_ptr(),
            RCL_REMAP_FLAG.as_ptr(),
            arg
        );
        // 上流はここで次の引数を表示し、末尾では argv の外を読む。
        debug!(rcl_parse_arguments, c"Got remap rule : %s\n", arg);
        args.num_remap_rules += 1;
        return;
    }
    debug!(
        rcl_parse_arguments,
        c"Couldn't parse arg %d (%s) as a remap rule in its deprecated form. Error: %s",
        index,
        arg,
        rcutils_get_error_string().str.as_ptr()
    );
    rcutils_reset_error();
    *args.unparsed_args.add(args.num_unparsed_args as usize) = index;
    args.num_unparsed_args += 1;
}

unsafe fn parse_all(args: &mut rcl_arguments_impl_t, argv: &[*const c_char]) -> rcl_ret_t {
    let mut parsing_ros_args = false;
    let mut next = 0;
    'arguments: while let Some(&argument) = argv.get(next) {
        let index = next as c_int;
        next += 1;
        check_null_msg!(argument, c"argv contains a null argument", RCL_RET_INVALID_ARGUMENT);
        let arg = CStr::from_ptr(argument);
        if arg == RCL_ROS_ARGS_FLAG {
            parsing_ros_args = true;
            continue;
        }
        if !parsing_ros_args {
            parse_user_argument(args, index, argument);
            continue;
        }
        if arg == RCL_ROS_ARGS_EXPLICIT_END_TOKEN {
            parsing_ros_args = false;
            continue;
        }

        for flag in &FLAGS {
            if arg != flag.name && Some(arg) != flag.short {
                debug!(
                    rcl_parse_arguments,
                    flag.mismatch,
                    index,
                    argument,
                    flag.name.as_ptr(),
                    flag.short.map_or(null(), CStr::as_ptr)
                );
                continue;
            }
            let Some(&value) = argv.get(next) else {
                set_error_fmt!(flag.missing_value, argument);
                return RCL_RET_INVALID_ROS_ARGS;
            };
            next += 1;
            if (flag.parse)(args, value).is_err() {
                let error = rcutils_get_error_string();
                rcutils_reset_error();
                set_error_fmt!(flag.failure, argument, value, error.str.as_ptr());
                return RCL_RET_INVALID_ROS_ARGS;
            }
            continue 'arguments;
        }
        if !parse_log_output_flag(args, index, arg) {
            *args.unparsed_ros_args.add(args.num_unparsed_ros_args as usize) = index;
            args.num_unparsed_ros_args += 1;
        }
    }
    RCL_RET_OK
}

/// `capacity` 個で確保した配列を使った分に縮める。0個なら解放してnullにする。
unsafe fn shrink<T>(
    array: &mut *mut T,
    used: c_int,
    capacity: usize,
    allocator: &rcl_allocator_t,
) -> bool {
    let used = used as usize;
    if used == 0 {
        allocator.free((*array).cast());
        *array = null_mut();
    } else if used < capacity {
        // 上流の一部は `state` の代わりに `&allocator` を渡していて、独自のallocatorが壊れる。
        let shrunk = allocator.realloc((*array).cast(), size_of::<T>() * used);
        if shrunk.is_null() {
            return false;
        }
        *array = shrunk.cast();
    }
    true
}

unsafe fn parse(args: &mut rcl_arguments_impl_t, argv: &[*const c_char]) -> rcl_ret_t {
    let allocator = args.allocator;
    let argc = argv.len();
    // どの引数も高々1つの配列に1つ入るだけなので、`argc` 個あれば足りる。
    args.remap_rules = allocator.alloc(size_of::<rcl_remap_t>() * argc).cast();
    if args.remap_rules.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    args.parameter_overrides = rcl_yaml_node_struct_init(allocator);
    if args.parameter_overrides.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    args.parameter_files = allocator.alloc(size_of::<*mut c_char>() * argc).cast();
    if args.parameter_files.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    args.unparsed_ros_args = allocator.alloc(size_of::<c_int>() * argc).cast();
    if args.unparsed_ros_args.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    args.unparsed_args = allocator.alloc(size_of::<c_int>() * argc).cast();
    if args.unparsed_args.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    let ret = rcl_log_levels_init(&raw mut args.log_levels, &allocator, argc);
    if ret != RCL_RET_OK {
        return ret;
    }

    let ret = parse_all(args, argv);
    if ret != RCL_RET_OK {
        return ret;
    }

    if !shrink(&mut args.remap_rules, args.num_remap_rules, argc, &allocator)
        || !shrink(&mut args.parameter_files, args.num_param_files_args, argc, &allocator)
        || !shrink(&mut args.unparsed_ros_args, args.num_unparsed_ros_args, argc, &allocator)
        || !shrink(&mut args.unparsed_args, args.num_unparsed_args, argc, &allocator)
    {
        return RCL_RET_BAD_ALLOC;
    }
    if (*args.parameter_overrides).num_nodes == 0 {
        rcl_yaml_node_struct_fini(args.parameter_overrides);
        args.parameter_overrides = null_mut();
    }
    rcl_log_levels_shrink_to_size(&raw mut args.log_levels)
}

unsafe fn allocate_impl(allocator: &rcl_allocator_t) -> *mut rcl_arguments_impl_t {
    let arguments =
        allocator.alloc(size_of::<rcl_arguments_impl_t>()).cast::<rcl_arguments_impl_t>();
    if !arguments.is_null() {
        arguments.write(rcl_arguments_impl_t {
            unparsed_ros_args: null_mut(),
            num_unparsed_ros_args: 0,
            unparsed_args: null_mut(),
            num_unparsed_args: 0,
            parameter_overrides: null_mut(),
            parameter_files: null_mut(),
            num_param_files_args: 0,
            remap_rules: null_mut(),
            num_remap_rules: 0,
            log_levels: rcl_get_zero_initialized_log_levels(),
            external_log_file_name_prefix: null_mut(),
            external_log_config_file: null_mut(),
            log_stdout_disabled: false,
            log_rosout_disabled: false,
            log_ext_lib_disabled: false,
            enclave: null_mut(),
            allocator: *allocator,
        });
    }
    arguments
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_parse_arguments(
    argc: c_int,
    argv: *const *const c_char,
    allocator: rcl_allocator_t,
    args_output: *mut rcl_arguments_t,
) -> rcl_ret_t {
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    let Ok(argc) = usize::try_from(argc) else {
        set_error!(c"Argument count cannot be negative");
        return RCL_RET_INVALID_ARGUMENT;
    };
    if argc > 0 {
        check_arg!(argv, RCL_RET_INVALID_ARGUMENT);
    }
    check_arg!(args_output, RCL_RET_INVALID_ARGUMENT);
    if !(*args_output).r#impl.is_null() {
        set_error!(c"Parse output is not zero-initialized");
        return RCL_RET_INVALID_ARGUMENT;
    }

    let arguments = allocate_impl(&allocator);
    (*args_output).r#impl = arguments;
    if arguments.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    if argc == 0 {
        return RCL_RET_OK;
    }
    let ret = parse(&mut *arguments, core::slice::from_raw_parts(argv, argc));
    if ret != RCL_RET_OK && rcl_arguments_fini(args_output) != RCL_RET_OK {
        log!(
            rcl_parse_arguments,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to fini arguments after earlier failure"
        );
    }
    ret
}

// ---- 複製と解放 ----

unsafe fn copy_into(
    source: &rcl_arguments_impl_t,
    copy: &mut rcl_arguments_impl_t,
) -> Result<(), rcl_ret_t> {
    let allocator = copy.allocator;
    copy.unparsed_args = copy_indices(source.unparsed_args, source.num_unparsed_args, &allocator)?;
    copy.num_unparsed_args = source.num_unparsed_args;
    copy.unparsed_ros_args =
        copy_indices(source.unparsed_ros_args, source.num_unparsed_ros_args, &allocator)?;
    copy.num_unparsed_ros_args = source.num_unparsed_ros_args;

    let count = source.num_remap_rules as usize;
    if count > 0 {
        copy.remap_rules = allocator.alloc(size_of::<rcl_remap_t>() * count).cast();
        if copy.remap_rules.is_null() {
            return Err(RCL_RET_BAD_ALLOC);
        }
        for i in 0..count {
            let rule = copy.remap_rules.add(i);
            *rule = rcl_get_zero_initialized_remap();
            match rcl_remap_copy(source.remap_rules.add(i), rule) {
                RCL_RET_OK => copy.num_remap_rules += 1,
                ret => return Err(ret),
            }
        }
    }

    if !source.parameter_overrides.is_null() {
        copy.parameter_overrides = rcl_yaml_node_struct_copy(source.parameter_overrides);
        // 上流は失敗を見ておらず、上書きの指定が黙って消える。
        if copy.parameter_overrides.is_null() {
            return Err(RCL_RET_BAD_ALLOC);
        }
    }

    let count = source.num_param_files_args as usize;
    if count > 0 {
        copy.parameter_files = allocator.zalloc(count, size_of::<*mut c_char>()).cast();
        if copy.parameter_files.is_null() {
            return Err(RCL_RET_BAD_ALLOC);
        }
        for i in 0..count {
            let file = rcutils_strdup(*source.parameter_files.add(i), allocator);
            if file.is_null() {
                return Err(RCL_RET_BAD_ALLOC);
            }
            *copy.parameter_files.add(i) = file;
            copy.num_param_files_args += 1;
        }
    }

    if !source.enclave.is_null() {
        copy.enclave = rcutils_strdup(source.enclave, allocator);
        if copy.enclave.is_null() {
            set_error!(c"Error while copying enclave argument");
            return Err(RCL_RET_BAD_ALLOC);
        }
    }
    Ok(())
}

/// ログ関係の設定（レベル、出力先、外部ログのファイル名）は写さない。上流と同じ。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_copy(
    args: *const rcl_arguments_t,
    args_out: *mut rcl_arguments_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    check_arg!(args, RCL_RET_INVALID_ARGUMENT);
    let source = (*args).r#impl;
    check_null_msg!(source, c"args->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    check_arg!(args_out, RCL_RET_INVALID_ARGUMENT);
    if !(*args_out).r#impl.is_null() {
        set_error!(c"args_out must be zero initialized");
        return RCL_RET_INVALID_ARGUMENT;
    }

    let copy = allocate_impl(&(*source).allocator);
    (*args_out).r#impl = copy;
    if copy.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    let Err(ret) = copy_into(&*source, &mut *copy) else {
        return RCL_RET_OK;
    };
    if rcl_arguments_fini(args_out) != RCL_RET_OK {
        set_error!(c"Error while finalizing arguments due to another error");
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_arguments_fini(args: *mut rcl_arguments_t) -> rcl_ret_t {
    check_arg!(args, RCL_RET_INVALID_ARGUMENT);
    let arguments = (*args).r#impl;
    check_null_msg!(arguments, c"rcl_arguments_t finalized twice", RCL_RET_ERROR);
    let allocator = (*arguments).allocator;
    let release = |pointer: *mut c_void| {
        if !pointer.is_null() {
            allocator.free(pointer);
        }
    };

    let mut ret = RCL_RET_OK;
    if !(*arguments).remap_rules.is_null() {
        for i in 0..(*arguments).num_remap_rules as usize {
            let remap_ret = rcl_remap_fini((*arguments).remap_rules.add(i));
            if remap_ret != RCL_RET_OK {
                ret = remap_ret;
                log!(
                    rcl_arguments_fini,
                    RCUTILS_LOG_SEVERITY_ERROR,
                    c"Failed to finalize remap rule while finalizing arguments. Continuing..."
                );
            }
        }
        release((*arguments).remap_rules.cast());
    }
    let log_levels_ret = rcl_log_levels_fini(&raw mut (*arguments).log_levels);
    if log_levels_ret != RCL_RET_OK {
        ret = log_levels_ret;
        log!(
            rcl_arguments_fini,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to finalize log levels while finalizing arguments. Continuing..."
        );
    }
    release((*arguments).unparsed_args.cast());
    release((*arguments).unparsed_ros_args.cast());
    if !(*arguments).parameter_overrides.is_null() {
        rcl_yaml_node_struct_fini((*arguments).parameter_overrides);
    }
    if !(*arguments).parameter_files.is_null() {
        for i in 0..(*arguments).num_param_files_args as usize {
            release((*(*arguments).parameter_files.add(i)).cast());
        }
        release((*arguments).parameter_files.cast());
    }
    release((*arguments).enclave.cast());
    release((*arguments).external_log_file_name_prefix.cast());
    release((*arguments).external_log_config_file.cast());
    release(arguments.cast());
    (*args).r#impl = null_mut();
    ret
}

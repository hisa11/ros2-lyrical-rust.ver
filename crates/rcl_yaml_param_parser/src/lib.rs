//! `librcl_yaml_param_parser.so`
//!
//! YAMLの字句・構文解析は上流と同じ libyaml に任せる。`yaml_parser_t` と `yaml_event_t` が
//! 公開シンボルの引数に現れるため、別の実装には替えられない。
mod arrays;
mod libyaml;
mod name_index;
mod namespace;
mod node_params;
mod parse;
mod parser;
mod value;
mod variant;

use core::ffi::{CStr, c_uint};

pub const PARAMS_KEY: &CStr = c"ros__parameters";

pub type data_types_t = c_uint;
pub const DATA_TYPE_UNKNOWN: data_types_t = 0;
pub const DATA_TYPE_BOOL: data_types_t = 1;
pub const DATA_TYPE_INT64: data_types_t = 2;
pub const DATA_TYPE_DOUBLE: data_types_t = 3;
pub const DATA_TYPE_STRING: data_types_t = 4;
pub const DATA_TYPE_BYTE: data_types_t = 5;

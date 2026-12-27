//! クレート内で共有する小さな道具。
use core::ffi::{CStr, VaList, c_char, c_int};

unsafe extern "C-unwind" {
    pub fn vsnprintf(
        buffer: *mut c_char,
        size: usize,
        format: *const c_char,
        args: VaList<'_>,
    ) -> c_int;
}

/// NUL終端文字列をバイト列として借りる。文字コードは仮定しない。
#[inline]
pub unsafe fn bytes<'a>(s: *const c_char) -> &'a [u8] {
    CStr::from_ptr(s).to_bytes()
}

/// `snprintf(dst, size, "%s", src)` と同じ切り詰めでコピーする。`size` は1以上。
pub unsafe fn copy_truncated(dst: *mut c_char, size: usize, src: &[u8]) {
    let n = src.len().min(size - 1);
    core::ptr::copy_nonoverlapping(src.as_ptr().cast(), dst, n);
    *dst.add(n) = 0;
}

/// 固定長バッファへの追記。数値の整形を `snprintf` なしで行うために使う。
pub struct Digits<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Digits<N> {
    pub const fn new() -> Self {
        Self { buf: [0; N], len: 0 }
    }

    pub fn push(&mut self, byte: u8) {
        if self.len < N {
            self.buf[self.len] = byte;
            self.len += 1;
        }
    }

    /// `%.{width}lu`：`width` 桁に満たなければ0で埋め、超えればそのまま出す。
    pub fn push_u64(&mut self, mut value: u64, width: usize) {
        let mut tmp = [b'0'; 20];
        let mut start = tmp.len();
        while value != 0 {
            start -= 1;
            tmp[start] = b'0' + (value % 10) as u8;
            value /= 10;
        }
        start = start.min(tmp.len() - width.min(tmp.len()));
        for &digit in &tmp[start..] {
            self.push(digit);
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.buf.get(..self.len).unwrap_or(&self.buf)
    }
}

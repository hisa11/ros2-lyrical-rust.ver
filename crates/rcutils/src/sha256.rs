//! `rcutils/sha256.h`
use ros2_abi::rcutils::*;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (word, chunk) in w.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*chunk);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let t1 = h.wrapping_add(s1).wrapping_add(choice).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(majority);
        (h, g, f, e) = (g, f, e, d.wrapping_add(t1));
        (d, c, b, a) = (c, b, a, t1.wrapping_add(t2));
    }
    for (total, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *total = total.wrapping_add(value);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_sha256_init(ctx: *mut rcutils_sha256_ctx_t) {
    (*ctx).datalen = 0;
    (*ctx).bitlen = 0;
    (*ctx).state = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_sha256_update(
    ctx: *mut rcutils_sha256_ctx_t,
    data: *const u8,
    len: usize,
) {
    if len == 0 {
        return;
    }
    let ctx = &mut *ctx;
    let mut input = core::slice::from_raw_parts(data, len);
    if ctx.datalen > 0 {
        // `datalen` は利用者から見える構造体の中にある。壊れていても外に書かない。
        let free = ctx.data.get_mut(ctx.datalen..).unwrap_or_default();
        let take = input.len().min(free.len());
        for (out, byte) in free.iter_mut().zip(input) {
            *out = *byte;
        }
        ctx.datalen += take;
        input = input.get(take..).unwrap_or_default();
        if ctx.datalen < 64 {
            return;
        }
        compress(&mut ctx.state, &ctx.data);
        ctx.bitlen += 512;
    }
    // 揃ったブロックは作業領域を経由せず入力から直接処理する。
    let (blocks, rest) = input.as_chunks::<64>();
    for block in blocks {
        compress(&mut ctx.state, block);
    }
    ctx.bitlen += 512 * blocks.len() as u64;
    ctx.data[..rest.len()].copy_from_slice(rest);
    ctx.datalen = rest.len();
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_sha256_final(
    ctx: *mut rcutils_sha256_ctx_t,
    output_hash: *mut u8,
) {
    let ctx = &mut *ctx;
    let used = ctx.datalen.min(63);
    let mut padding = Some(0x80);
    for byte in ctx.data.iter_mut().skip(used) {
        *byte = padding.take().unwrap_or(0);
    }
    if used >= 56 {
        compress(&mut ctx.state, &ctx.data);
        ctx.data.fill(0);
    }
    ctx.bitlen += used as u64 * 8;
    ctx.data[56..].copy_from_slice(&ctx.bitlen.to_be_bytes());
    compress(&mut ctx.state, &ctx.data);
    let output = core::slice::from_raw_parts_mut(output_hash, RCUTILS_SHA256_BLOCK_SIZE);
    for (out, word) in output.as_chunks_mut::<4>().0.iter_mut().zip(ctx.state) {
        *out = word.to_be_bytes();
    }
}

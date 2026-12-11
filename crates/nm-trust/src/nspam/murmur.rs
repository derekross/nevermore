//! MurmurHash3 x86 32-bit, seed 0 (as nspam's feature hashing uses).

pub fn hash32(data: &[u8]) -> i32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let mut h1: u32 = 0;
    let blocks = data.len() / 4;
    for i in 0..blocks {
        let k = &data[i * 4..i * 4 + 4];
        let mut k1 = u32::from_le_bytes([k[0], k[1], k[2], k[3]]);
        k1 = k1.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1.rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64);
    }
    let tail = &data[blocks * 4..];
    let mut k1: u32 = 0;
    if tail.len() >= 3 {
        k1 ^= (tail[2] as u32) << 16;
    }
    if tail.len() >= 2 {
        k1 ^= (tail[1] as u32) << 8;
    }
    if !tail.is_empty() {
        k1 ^= tail[0] as u32;
        k1 = k1.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h1 ^= k1;
    }
    h1 ^= data.len() as u32;
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(0x85eb_ca6b);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(0xc2b2_ae35);
    h1 ^= h1 >> 16;
    h1 as i32
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_values() {
        // Reference values for MurmurHash3_x86_32 with seed 0.
        assert_eq!(super::hash32(b""), 0);
        assert_eq!(super::hash32(b"hello") as u32, 0x248b_fa47);
        assert_eq!(super::hash32(b"The quick brown fox jumps over the lazy dog") as u32, 0x2e4f_f723);
    }
}

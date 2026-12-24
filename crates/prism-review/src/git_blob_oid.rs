//! Git `blob <len>\0<bytes>` object-ID computation (SHA-1 40-hex and SHA-256 64-hex)
//! for verifying raw working-tree bytes against `git diff --full-index` target OIDs.

use sha2::{Digest, Sha256};

/// Compute the lowercase hex Git blob OID (`blob <len>\0<bytes>`) matching the
/// repository's object-ID hex length (`40` for SHA-1, `64` for SHA-256).
pub(super) fn git_blob_oid_hex(bytes: &[u8], oid_hex_len: usize) -> Option<String> {
    let header = format!("blob {}\0", bytes.len());
    match oid_hex_len {
        40 => Some(sha1_two_slices(header.as_bytes(), bytes)),
        64 => {
            let mut hasher = Sha256::new();
            hasher.update(header.as_bytes());
            hasher.update(bytes);
            Some(format!("{:x}", hasher.finalize()))
        }
        _ => None,
    }
}

pub(super) fn matches_git_blob_oid(bytes: &[u8], expected_oid: &str) -> bool {
    git_blob_oid_hex(bytes, expected_oid.len())
        .is_some_and(|actual| actual.eq_ignore_ascii_case(expected_oid))
}

/// Streaming RFC 3174 SHA-1 over `prefix || body` (`O(1)` working memory).
fn sha1_two_slices(prefix: &[u8], body: &[u8]) -> String {
    let mut state: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut block = [0u8; 64];
    let mut filled = 0usize;

    sha1_feed(&mut state, &mut block, &mut filled, prefix);
    sha1_feed(&mut state, &mut block, &mut filled, body);

    let total_bits = ((prefix.len() as u64) + (body.len() as u64)).wrapping_mul(8);
    sha1_feed(&mut state, &mut block, &mut filled, &[0x80]);
    let zeros = if filled <= 56 {
        56 - filled
    } else {
        120 - filled
    };
    let z = [0u8; 64];
    if zeros > 64 {
        sha1_feed(&mut state, &mut block, &mut filled, &z);
        sha1_feed(&mut state, &mut block, &mut filled, &z[..zeros - 64]);
    } else {
        sha1_feed(&mut state, &mut block, &mut filled, &z[..zeros]);
    }
    sha1_feed(
        &mut state,
        &mut block,
        &mut filled,
        &total_bits.to_be_bytes(),
    );
    debug_assert_eq!(filled, 0);

    format!(
        "{:08x}{:08x}{:08x}{:08x}{:08x}",
        state[0], state[1], state[2], state[3], state[4]
    )
}

fn sha1_feed(state: &mut [u32; 5], block: &mut [u8; 64], filled: &mut usize, mut input: &[u8]) {
    while !input.is_empty() {
        let take = (64 - *filled).min(input.len());
        block[*filled..*filled + take].copy_from_slice(&input[..take]);
        *filled += take;
        input = &input[take..];
        if *filled == 64 {
            sha1_compress(state, block);
            *filled = 0;
        }
    }
}

fn sha1_compress(state: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for (i, chunk) in block.chunks_exact(4).enumerate() {
        w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }

    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, &wi) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | ((!b) & d), 0x5a827999),
            20..=39 => (b ^ c ^ d, 0x6ed9eba1),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
            _ => (b ^ c ^ d, 0xca62c1d6),
        };
        let temp = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(k)
            .wrapping_add(wi);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = temp;
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_blob_oid_matches_known_sha1_and_sha256_vectors() {
        assert_eq!(
            git_blob_oid_hex(b"", 40).as_deref(),
            Some("e69de29bb2d1d6434b8b29ae775ad8c2e48c5391")
        );
        assert_eq!(
            git_blob_oid_hex(b"x = 2\n", 40).as_deref(),
            Some("407de3068e7b5950585d5abed9776d104235a85d")
        );
        // Exact padding-boundary vectors (`(header_len + body_len) % 64` == 55, 56, 63, and 2).
        for (len, expected) in [
            (47usize, "5e3bf7e629b4908cce461530c17a64365cb47303"),
            (48usize, "12d42395b020f44bb7710113b31f688d0ebeda7c"),
            (55usize, "d1985ddc2983785702b9a90effd5aff2f7cfdca4"),
            (121usize, "0c525b7b26223743d7365218e1dafcd901767a08"),
        ] {
            let body = vec![b'a'; len];
            assert_eq!(git_blob_oid_hex(&body, 40).as_deref(), Some(expected));
            assert!(matches_git_blob_oid(&body, &expected.to_ascii_uppercase()));
        }

        assert_eq!(
            git_blob_oid_hex(b"", 64).as_deref(),
            Some("473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813")
        );
        assert!(git_blob_oid_hex(b"x", 32).is_none());
    }
}

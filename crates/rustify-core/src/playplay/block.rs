// SPDX-FileCopyrightText: 2026-2027 Davidonchik
// SPDX-License-Identifier: LicenseRef-Rustify-1.0
// See Schedule A.1 in docs/licensing-v1/LICENSE.md.
//! Windows PlayPlay fast block transform (clean-room Rust implementation).
//!
//! Implements the 13-round T-table cipher and countdown/state mutation of the
//! routine at `Spotify.dll` RVA `0x0e6ac3c`, using our extracted table blob in
//! `data/win_tables.bin`.

use std::sync::OnceLock;

const TABLE_COUNT: usize = 112;
const TABLE_SIZE: usize = 256;
const ROUNDS: usize = 13;

type Table = [u32; TABLE_SIZE];
pub(crate) type Tables = [Table; TABLE_COUNT];

/// Table-group indices (0..27) for the four output words of each round.
const ROUND_GROUPS: [[usize; 4]; ROUNDS] = [
    [11, 10, 8, 9],
    [14, 13, 12, 15],
    [24, 27, 26, 25],
    [7, 5, 6, 4],
    [20, 23, 21, 22],
    [25, 26, 24, 27],
    [4, 6, 7, 5],
    [20, 22, 23, 21],
    [26, 24, 27, 25],
    [4, 5, 7, 6],
    [23, 20, 22, 21],
    [16, 18, 19, 17],
    [0, 1, 2, 3],
];

/// For each round, the input-byte index used by table slot `4*j + t`.
const ROUND_PERMS: [[usize; 16]; ROUNDS] = [
    [12, 13, 14, 15, 8, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7],
    [7, 4, 5, 6, 12, 13, 14, 15, 11, 8, 9, 10, 2, 3, 0, 1],
    [11, 7, 0, 15, 12, 8, 4, 1, 2, 13, 9, 5, 6, 3, 14, 10],
    [5, 3, 13, 10, 15, 8, 7, 1, 11, 6, 0, 14, 2, 12, 9, 4],
    [13, 7, 10, 1, 2, 14, 4, 11, 6, 9, 0, 12, 8, 3, 15, 5],
    [10, 12, 6, 0, 15, 5, 3, 9, 1, 11, 13, 7, 4, 2, 8, 14],
    [10, 0, 5, 12, 7, 14, 8, 2, 13, 11, 1, 6, 3, 4, 15, 9],
    [1, 15, 6, 9, 4, 11, 3, 13, 10, 2, 12, 7, 14, 5, 8, 0],
    [7, 9, 3, 13, 1, 15, 5, 11, 8, 2, 12, 6, 14, 4, 10, 0],
    [6, 12, 1, 8, 15, 0, 11, 5, 9, 7, 13, 2, 3, 10, 4, 14],
    [10, 2, 4, 15, 1, 7, 14, 9, 12, 11, 3, 5, 6, 13, 8, 0],
    [5, 15, 9, 3, 11, 1, 7, 13, 0, 6, 12, 10, 14, 8, 2, 4],
    [3, 0, 1, 2, 14, 15, 12, 13, 6, 7, 4, 5, 11, 8, 9, 10],
];

pub(crate) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Box<Tables>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let raw = include_bytes!("data/win_tables.bin");
        assert_eq!(
            raw.len(),
            TABLE_COUNT * TABLE_SIZE * 4,
            "win_tables.bin has the wrong size"
        );
        let mut out = Box::new([[0u32; TABLE_SIZE]; TABLE_COUNT]);
        for (table_index, table) in out.iter_mut().enumerate() {
            for (byte, entry) in table.iter_mut().enumerate() {
                let p = (table_index * TABLE_SIZE + byte) * 4;
                *entry = u32::from_le_bytes([raw[p], raw[p + 1], raw[p + 2], raw[p + 3]]);
            }
        }
        out
    })
}

pub(crate) fn round_keys(state: &[u8; 0x2e8]) -> [u32; 52] {
    let mut keys = [0u32; 52];
    for (i, key) in keys.iter_mut().enumerate() {
        let p = 0x10 + i * 4;
        *key = u32::from_le_bytes([state[p], state[p + 1], state[p + 2], state[p + 3]]);
    }
    keys
}

#[inline(always)]
fn input_byte(words: [u32; 4], index: usize) -> usize {
    ((words[index >> 2] >> ((index & 3) * 8)) as u8) as usize
}

#[inline(always)]
fn round_word<const R: usize, const J: usize>(
    words: [u32; 4],
    keys: &[u32; 52],
    tables: &'static Tables,
) -> u32 {
    let base = ROUND_GROUPS[R][J] * 4;
    let perm = ROUND_PERMS[R];
    let mut value = keys[R * 4 + J];
    value ^= tables[base][input_byte(words, perm[J * 4])];
    value ^= tables[base + 1][input_byte(words, perm[J * 4 + 1])];
    value ^= tables[base + 2][input_byte(words, perm[J * 4 + 2])];
    value ^= tables[base + 3][input_byte(words, perm[J * 4 + 3])];
    value
}

#[inline(always)]
fn round<const R: usize>(
    words: [u32; 4],
    keys: &[u32; 52],
    tables: &'static Tables,
) -> [u32; 4] {
    [
        round_word::<R, 0>(words, keys, tables),
        round_word::<R, 1>(words, keys, tables),
        round_word::<R, 2>(words, keys, tables),
        round_word::<R, 3>(words, keys, tables),
    ]
}

/// Transform `state[0..16]` with cached round keys and tables.
#[inline(always)]
pub(crate) fn transform_cached(
    state: &[u8; 0x2e8],
    keys: &[u32; 52],
    tables: &'static Tables,
    out: &mut [u8; 16],
) {
    let mut words = [
        u32::from_le_bytes([state[0], state[1], state[2], state[3]]),
        u32::from_le_bytes([state[4], state[5], state[6], state[7]]),
        u32::from_le_bytes([state[8], state[9], state[10], state[11]]),
        u32::from_le_bytes([state[12], state[13], state[14], state[15]]),
    ];
    words = round::<0>(words, keys, tables);
    words = round::<1>(words, keys, tables);
    words = round::<2>(words, keys, tables);
    words = round::<3>(words, keys, tables);
    words = round::<4>(words, keys, tables);
    words = round::<5>(words, keys, tables);
    words = round::<6>(words, keys, tables);
    words = round::<7>(words, keys, tables);
    words = round::<8>(words, keys, tables);
    words = round::<9>(words, keys, tables);
    words = round::<10>(words, keys, tables);
    words = round::<11>(words, keys, tables);
    words = round::<12>(words, keys, tables);
    out[0..4].copy_from_slice(&words[0].to_le_bytes());
    out[4..8].copy_from_slice(&words[1].to_le_bytes());
    out[8..12].copy_from_slice(&words[2].to_le_bytes());
    out[12..16].copy_from_slice(&words[3].to_le_bytes());
}

/// Transform `state[0..16]` with the round keys in `state[0x10..0xe0]`.
#[cfg(test)]
pub(crate) fn block_transform(state: &[u8; 0x2e8], out: &mut [u8; 16]) {
    let keys = round_keys(state);
    transform_cached(state, &keys, tables(), out);
}

/// Apply the post-transform countdown and permutation-byte updates.
///
/// Returns `true` when the old countdown was zero, meaning the caller should
/// run the separate VM/reseed routine.
pub(crate) fn advance(state: &mut [u8; 0x2e8]) -> bool {
    let old = u16::from_le_bytes([state[0x2e0], state[0x2e1]]);
    state[0x2e0..0x2e2].copy_from_slice(&old.wrapping_sub(1).to_le_bytes());

    let last = state[0xf] as usize;
    state[0xf] = state[0xe0 + last];
    if old & 0xff == 0 {
        let prev = state[0xe] as usize;
        state[0xe] = state[0x1e0 + prev];
    }

    old == 0
}

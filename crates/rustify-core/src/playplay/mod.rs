// SPDX-FileCopyrightText: 2026-2027 Davidonchik
// SPDX-License-Identifier: LicenseRef-Rustify-1.0
// See Schedule A.1 in docs/licensing-v1/LICENSE.md.
//! PlayPlay audio decryption engine (license response -> key -> stream cipher).
//!
//! PlayPlay v5 token `0213a00644c2185c48cead464fbf6625` identifies the Windows
//! Spotify 1.3.14.3042 client protocol. The client's key-derivation, context
//! initialization, seek and reseed routines are executed by our own lifted
//! interpreter in `winvm`; the block transform is a clean implementation using
//! the fixed tables in `data/win_tables.bin`. See `data/NOTICE.md`.

mod block;
mod winvm;

use std::fmt;

/// PlayPlay protocol constants accepted by the live backend.
pub const PLAYPLAY_VERSION: i32 = 5;
pub const PLAYPLAY_TOKEN: [u8; 16] = [
    0x02, 0x13, 0xa0, 0x06, 0x44, 0xc2, 0x18, 0x5c,
    0x48, 0xce, 0xad, 0x46, 0x4f, 0xbf, 0x66, 0x25,
];

#[derive(Debug, Clone)]
pub struct PlayPlayError(pub String);

impl fmt::Display for PlayPlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PlayPlayError {}

impl From<String> for PlayPlayError {
    fn from(s: String) -> Self {
        Self(s)
    }
}

struct Cipher {
    state: [u8; 0x2e8],
    keystream: [u8; 16],
    block: u64,
    keys: [u32; 52],
    tables: &'static block::Tables,
}

pub struct PlayPlayEngine {
    cipher: Option<Cipher>,
}

/// Start loading the lifted PlayPlay resources before a fetch needs them.
pub(crate) fn preload() {
    winvm::preload();
}

fn parse_license(response: &[u8]) -> Result<([u8; 16], [u8; 4]), PlayPlayError> {
    if response.len() != 24 {
        return Err(PlayPlayError(format!(
            "expected a 24-byte PlayPlay response, got {}",
            response.len()
        )));
    }
    let mut field1 = None;
    let mut field2 = None;
    let mut pos = 0usize;
    while pos < response.len() {
        let tag = response[pos];
        pos += 1;
        let field = tag >> 3;
        let wire = tag & 7;
        if wire != 2 {
            return Err(PlayPlayError("invalid PlayPlay response field".into()));
        }
        let len = *response
            .get(pos)
            .ok_or_else(|| PlayPlayError("truncated PlayPlay response".into()))?
            as usize;
        pos += 1;
        let end = pos
            .checked_add(len)
            .filter(|&end| end <= response.len())
            .ok_or_else(|| PlayPlayError("truncated PlayPlay response".into()))?;
        match field {
            1 if len == 16 && field1.is_none() => {
                field1 = Some(response[pos..end].try_into().unwrap());
            }
            2 if len == 4 && field2.is_none() => {
                field2 = Some(response[pos..end].try_into().unwrap());
            }
            _ => return Err(PlayPlayError("invalid PlayPlay response field".into())),
        }
        pos = end;
    }
    let field1 = field1.ok_or_else(|| PlayPlayError("missing PlayPlay key field".into()))?;
    let field2 = field2.ok_or_else(|| PlayPlayError("missing PlayPlay token field".into()))?;
    Ok((field1, field2))
}

impl Cipher {
    fn refresh_keys(&mut self) {
        self.keys = block::round_keys(&self.state);
    }

    fn seek(&mut self, block: u64) -> Result<(), PlayPlayError> {
        if block > u32::MAX as u64 {
            return Err(PlayPlayError("PlayPlay block index is out of range".into()));
        }
        winvm::seek_state(&mut self.state, block).map_err(PlayPlayError)?;
        self.refresh_keys();
        block::transform_cached(&self.state, &self.keys, self.tables, &mut self.keystream);
        self.block = block;
        Ok(())
    }

    fn next_block(&mut self) -> Result<(), PlayPlayError> {
        if block::advance(&mut self.state) {
            winvm::reseed_state(&mut self.state).map_err(PlayPlayError)?;
            self.refresh_keys();
        }
        block::transform_cached(&self.state, &self.keys, self.tables, &mut self.keystream);
        self.block = self.block.wrapping_add(1);
        Ok(())
    }

    fn decrypt(&mut self, offset: u64, data: &mut [u8]) -> Result<(), PlayPlayError> {
        if data.is_empty() {
            return Ok(());
        }
        let block = offset >> 4;
        if block != self.block {
            if self.block.checked_add(1) == Some(block) {
                self.next_block()?;
            } else {
                self.seek(block)?;
            }
        }
        let mut position = (offset & 15) as usize;
        let mut pos = 0usize;
        while pos < data.len() {
            let available = 16 - position;
            let count = available.min(data.len() - pos);
            if count == 16 && position == 0 {
                let k0 = u64::from_le_bytes(self.keystream[0..8].try_into().unwrap());
                let k1 = u64::from_le_bytes(self.keystream[8..16].try_into().unwrap());
                let d0 = u64::from_le_bytes(data[pos..pos + 8].try_into().unwrap()) ^ k0;
                let d1 = u64::from_le_bytes(data[pos + 8..pos + 16].try_into().unwrap()) ^ k1;
                data[pos..pos + 8].copy_from_slice(&d0.to_le_bytes());
                data[pos + 8..pos + 16].copy_from_slice(&d1.to_le_bytes());
            } else {
                for i in 0..count {
                    data[pos + i] ^= self.keystream[position + i];
                }
            }
            pos += count;
            position = 0;
            if pos < data.len() {
                self.next_block()?;
            }
        }
        Ok(())
    }
}

impl PlayPlayEngine {
    pub fn new() -> Result<Self, PlayPlayError> {
        Ok(Self { cipher: None })
    }

    /// Derive the 28-byte PlayPlay key record from the 24-byte license response.
    pub fn derive(&mut self, response: &[u8]) -> Result<[u8; 28], PlayPlayError> {
        let (field1, field2) = parse_license(response)?;
        winvm::derive_record(&field1, &field2).map_err(PlayPlayError)
    }

    pub fn init_cipher(&mut self, key: &[u8; 28]) -> Result<(), PlayPlayError> {
        let state = winvm::init_state(key).map_err(PlayPlayError)?;
        let tables = block::tables();
        let keys = block::round_keys(&state);
        let mut keystream = [0u8; 16];
        block::transform_cached(&state, &keys, tables, &mut keystream);
        // The initial state is already positioned at block 0.
        self.cipher = Some(Cipher {
            state,
            keystream,
            block: 0,
            keys,
            tables,
        });
        Ok(())
    }

    pub fn decrypt(&mut self, offset: u64, data: &mut [u8]) -> Result<(), PlayPlayError> {
        let cipher = self
            .cipher
            .as_mut()
            .ok_or_else(|| PlayPlayError("cipher is not initialized".into()))?;
        cipher.decrypt(offset, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cipher_hex(s: &str) -> Vec<u8> {
        let b = s.as_bytes();
        (0..b.len() / 2)
            .map(|i| u8::from_str_radix(std::str::from_utf8(&b[i * 2..i * 2 + 2]).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn engine_reference_vector() {
        let response = cipher_hex("0a10000102030405060708090a0b0c0d0e0f120401000000");
        let mut engine = PlayPlayEngine::new().unwrap();
        let key = engine.derive(&response).unwrap();
        assert_eq!(
            key.to_vec(),
            cipher_hex("ba3c57099cac756d38a07cbce1b51b2b6575815b81cc0fc601000000")
        );
        engine.init_cipher(&key).unwrap();
        let mut data: Vec<u8> = (0..64).map(|i| (i * 3) as u8).collect();
        engine.decrypt(0, &mut data).unwrap();
        assert_eq!(
            data,
            cipher_hex("bd0a1db18d9fd3189a40238c5ea0fef492355b6a234cd1ab8488cf0f897c0825816a19cb5b11c9373bd60eb185fa9ee9f6516ccec33fcdcd4409b3b7f5a1eb40")
        );
    }

    #[test]
    fn seek_and_piecewise_match_sequential() {
        let response = cipher_hex("0a10000102030405060708090a0b0c0d0e0f120401000000");
        let total = 1_100_000usize;
        let original: Vec<u8> = (0..total).map(|i| ((i * 31 + 7) & 0xff) as u8).collect();

        let mut e1 = PlayPlayEngine::new().unwrap();
        let key1 = e1.derive(&response).unwrap();
        e1.init_cipher(&key1).unwrap();
        let mut whole = original.clone();
        e1.decrypt(0, &mut whole).unwrap();

        let mut e2 = PlayPlayEngine::new().unwrap();
        let key2 = e2.derive(&response).unwrap();
        assert_eq!(key1, key2);
        e2.init_cipher(&key2).unwrap();

        // Random offsets, unaligned lengths, jumping forward and backward, and
        // crossing the block-transform boundary must all match sequential output.
        let plan: Vec<(usize, usize)> = vec![
            (900_000, 13_337),
            (17, 500),
            (1_099_000, 999),
            (1_000, 500_000),
            (0, 16),
            (1_002, 700_000),
            (500_000, 400_000),
        ];
        for (pos, len) in plan {
            if pos >= total {
                continue;
            }
            let end = (pos + len).min(total);
            let mut buf = original[pos..end].to_vec();
            e2.decrypt(pos as u64, &mut buf).unwrap();
            assert_eq!(buf, whole[pos..end], "mismatch at offset {pos} len {}", end - pos);
        }
    }

    #[test]
    fn empty_decrypt_and_invalid_inputs() {
        let mut engine = PlayPlayEngine::new().unwrap();
        assert!(engine.decrypt(0, &mut []).is_err());
        assert!(engine.derive(&[0u8; 23]).is_err());
        assert!(engine.derive(&[0u8; 24]).is_err());
        let response = cipher_hex("0a10000102030405060708090a0b0c0d0e0f120401000000");
        let key = engine.derive(&response).unwrap();
        engine.init_cipher(&key).unwrap();
        engine.decrypt(12345, &mut []).unwrap();
    }

    #[test]
    fn license_parser_variants() {
        let f1 = cipher_hex("000102030405060708090a0b0c0d0e0f");
        let f2 = cipher_hex("01000000");
        let normal = cipher_hex("0a10000102030405060708090a0b0c0d0e0f120401000000");
        let swapped = cipher_hex("1204010000000a10000102030405060708090a0b0c0d0e0f");
        let parsed = parse_license(&normal).unwrap();
        assert_eq!(parsed.0.to_vec(), f1);
        assert_eq!(parsed.1.to_vec(), f2);
        assert_eq!(parse_license(&swapped).unwrap().0.to_vec(), f1);
        for bad in [
            cipher_hex("0a10000102030405060708090a0b0c0d0e0f"),
            cipher_hex("0a0f000102030405060708090a0b0c0d0e0f120401000000"),
            cipher_hex("0a10000102030405060708090a0b0c0d0e0f12050100000000"),
            cipher_hex("0a10000102030405060708090a0b0c0d0e0f0a10000102030405060708090a0b0c0d0e0f"),
            cipher_hex("080000000000000000000000000000000000000000000000"),
        ] {
            assert!(parse_license(&bad).is_err());
        }
    }

    #[test]
    fn reseed_boundary_vectors() {
        let record: [u8; 28] =
            cipher_hex("ba3c57099cac756d7955ddfd44af683526107de96ec8cf3b01000000")
                .try_into()
                .unwrap();
        let mut engine = PlayPlayEngine::new().unwrap();
        engine.init_cipher(&record).unwrap();
        for (block, hex) in [
            (62_060u64, "5f828fe617b6d34c2bf1ac0210a71904"),
            (62_061, "6c136053d92abfc272dd38cbaad133e1"),
            (127_596, "a0b25d6ba8655ff7ac04f6076f8fd9bb"),
            (127_597, "f616926758e2c5089707c77232354a39"),
            (193_132, "4c48ef7d7f516253a4f4ec1fb7529660"),
            (193_133, "79f302dcd64a978b573262f250adaf3d"),
            (258_668, "fbce96687060f19017523f7ed11ca6f6"),
            (258_669, "cd1460583db0d589512388f80d558e04"),
        ] {
            let mut buf = [0u8; 16];
            engine.decrypt(block * 16, &mut buf).unwrap();
            assert_eq!(buf.to_vec(), cipher_hex(hex), "block {block}");
        }
        // Seeking to the next block after finishing one uses next_block, and
        // offsets beyond the lifted 32-bit block index are rejected.
        let mut buf = [0u8; 16];
        assert!(engine.decrypt((1u64 << 32) * 16, &mut buf).is_err());
        engine.decrypt(0x119 * 16, &mut buf).unwrap();
        assert_eq!(
            buf.to_vec(),
            cipher_hex("9cd4564a5d643903790b86d434fb4f63")
        );
    }

    #[test]
    fn aligned_chunks_match_whole() {
        let record: [u8; 28] =
            cipher_hex("ba3c57099cac756d7955ddfd44af683526107de96ec8cf3b01000000")
                .try_into()
                .unwrap();
        let original: Vec<u8> = (0..512).map(|i| ((i * 37 + 11) & 0xff) as u8).collect();
        let mut whole_engine = PlayPlayEngine::new().unwrap();
        whole_engine.init_cipher(&record).unwrap();
        let mut whole = original.clone();
        whole_engine.decrypt(0, &mut whole).unwrap();

        let mut chunk_engine = PlayPlayEngine::new().unwrap();
        chunk_engine.init_cipher(&record).unwrap();
        let mut chunks = original.clone();
        for offset in (0..chunks.len()).step_by(16) {
            chunk_engine
                .decrypt(offset as u64, &mut chunks[offset..offset + 16])
                .unwrap();
        }
        assert_eq!(chunks, whole);
    }

    #[test]
    fn live_playplay_vector() {
        let field1: [u8; 16] = cipher_hex("811d2d23806c69f38632ac23c4014dd2")
            .try_into()
            .unwrap();
        let record = winvm::derive_record(&field1, &[0, 0, 0, 0]).unwrap();
        assert_eq!(
            record.to_vec(),
            cipher_hex("ba3c57099cac756d7955ddfd44af683526107de96ec8cf3b01000000")
        );
        let state = winvm::init_state(&record).unwrap();
        assert_eq!(
            &state[..16],
            cipher_hex("0359497501dca72e0287c28ade296cdd").as_slice()
        );
        let mut out = [0u8; 16];
        block::block_transform(&state, &mut out);
        assert_eq!(out.to_vec(), cipher_hex("1e28e62da2708d0963be8b62ba0bfe4e"));
    }

    #[test]
    fn live_record_stream_vector() {
        let response = cipher_hex("0a10811d2d23806c69f38632ac23c4014dd21204b91876be");
        let mut engine = PlayPlayEngine::new().unwrap();
        let record = engine.derive(&response).unwrap();
        assert_eq!(
            record.to_vec(),
            cipher_hex("ba3c57099cac756d7955ddfd44af683526107de96ec8cf3b01000000")
        );
        engine.init_cipher(&record).unwrap();
        let mut data: Vec<u8> = (0..64).map(|i| (i * 3) as u8).collect();
        engine.decrypt(0, &mut data).unwrap();
        assert_eq!(
            data,
            cipher_hex("1e2be024ae7f9f1c7ba595439e2cd463b626e232e8dd57469424f4f4d5aec46bbf54ca077664bbd9e30c838f5b4b2dc77250f49ab36f68ad435f883d41828c43")
        );
    }
}

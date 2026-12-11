# nspam model

LightGBM spam model by Barry Deen (MIT, see LICENSE), taken from the MIT
Wisp client at commit 09e26e0e72b4d666218c742928b9e418bc331ea2
(`app/src/main/assets/nspam/`).

- `model.txt.gz`: gzip of `model.txt`, sha256 of the uncompressed file
  `0c6e63604b78a668b8bd282d5bc5ad07e54331dd27a6c3f5c06113b8b2c84960`.
- `calibration.json`: `calib_x`/`calib_y` from `calibration.npz`
  (sha256 `62653a59086ae153f70ca4efc15d6d89d2ea4658c6fae962fdc4c74172358c3b`).

The Rust port in `src/nspam/` follows Wisp's Kotlin implementation (MIT).
Parity with it is checked by `tests/nspam_parity.rs` against scores
produced by a line-for-line Java translation of that Kotlin code.

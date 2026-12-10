# nests-listen (spike)

Can Rust join a live Nests audio room over MoQ? Listens only, with a throwaway
key generated per run: it signs a NIP-98 login for moq-auth, publishes nothing
to relays, and sends no audio.

```
cargo run                                  # finds a live room on public relays
cargo run -- 30312:<host-pubkey-hex>:<d>   # or join a specific room
```

Result on 2026-12-10 (moq-net / moq-tokio / hang 0.22.1):
- moq-auth accepted the NIP-98 login and returned a listen-only JWT.
- Connected to moq.nostrnests.com:4443 over QUIC (WebTransport).
- No live room existed at the time, so catalog + audio frames are untested.
  Rerun with a live room's coordinate to finish the check.

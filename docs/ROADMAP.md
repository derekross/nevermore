# Roadmap

What is planned for Nevermore and not done yet. Nothing here has a date.

## Getting Nevermore to people

- **Arch User Repository: `nevermore-bin` and `nevermore`.** The first
  installs what the GitHub release built, the second builds a tagged release
  from source. The recipes are in `packaging/aur`, and the release workflow
  updates them on the AUR once there is a key for it. Waiting for the AUR to
  accept new accounts (still closed on 2026-12-24).
- **Google Play.** After Zapstore has been out for a while.
- **Code signing for macOS and Windows.** Those builds are unsigned.

## Speed

- **The relay list's lock in nostr-sdk.** Up to three seconds at launch when
  a relay doesn't answer (see the end of `PERFORMANCE.md`). A one-line
  fix is known and measured; it belongs in the SDK.

## Android

- **Lenore and the summary column.** Left out on the phone on purpose;
  revisit if there is a way to run them that suits a phone.
- **iOS.** If Nevermore finds an audience.

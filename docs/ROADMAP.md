# Roadmap

What is planned for Nevermore and not done yet. Nothing here has a date.

## Getting Nevermore to people

- **Arch User Repository: `nevermore-bin`.** A package that installs what
  the GitHub release already built, so Arch and Omarchy users can run
  `yay -S nevermore-bin`. Needs an AUR account and a recipe that fetches
  the release by tag (the one in `packaging/arch` builds from a local
  checkout).
- **Arch User Repository: `nevermore`.** The same, built from the source of
  a tagged release on the user's machine.
- **Updating the AUR from the release workflow.** A new tag bumps the
  version and checksum and pushes to the AUR, with a key kept in the
  repository's secrets.
- **Omarchy's own package repository.** A request to the Omarchy project,
  so Nevermore can be installed like its bundled apps.
- **Zapstore from the GitHub release.** Point `android/zapstore.yaml` at
  the GitHub release, so Zapstore serves the same APK that CI built and
  signed (it serves one built by hand today).
- **Google Play.** After Zapstore has been out for a while.
- **Code signing for macOS and Windows.** Those builds are unsigned.

## Android

- **Custom emoji in reactions.** Your own `:name:` reaction shows as a
  heart on the phone; the desktop shows the picture.
- **Article drafts in the Drafts menu.** They are in the composer's Article
  tab only.
- **Lenore and the summary column.** Left out on the phone on purpose;
  revisit if there is a way to run them that suits a phone.
- **iOS.** If Nevermore finds an audience.

## Desktop

- **A folded Decks entry on the rail,** as on Android: collapsed until
  tapped.

## Both

- **Replies as kind 1 notes.** Replies to ordinary notes go out as NIP-22
  comments (kind 1111) today; decide whether they should be kind 1.

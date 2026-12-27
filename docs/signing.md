# Release signature

macOS remembers permissions per signature. Every release since 0.2.1 is signed with one self-signed certificate, "Nitfix Release Signing", valid until December 2056. `xtask/src/sign.rs` names its SHA-1, and `cargo xtask dist` fails with any other. Notarization would need an Apple Developer ID instead.

**If the key is lost, everyone has to give the permissions again once.** If it leaks, someone else can make an app that inherits them. Never commit it.

| Part | Place on the release Mac |
| --- | --- |
| Certificate and key | `~/Library/Keychains/nitfix-signing.keychain-db` |
| Password of that file | Login keychain, item `nitfix-signing` |

A backup needs both. Copy the file to a safe place. This puts the password on the clipboard, so you can save it in a password manager:

```sh
security find-generic-password -s nitfix-signing -w | pbcopy
```

To release from another Mac, copy the file to the same place there and add the password. The command asks for it:

```sh
security add-generic-password -a nitfix -s nitfix-signing -w
```

Everyone else builds with `cargo xtask bundle --release --sign -`.

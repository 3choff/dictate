# Settings and credentials

Preferences live in the application's data directory as `settings.json`. Writes replace the file atomically. Geometry and compact-view changes update only their own fields under the settings lock.

API keys stay in the native credential store. Transcription and rewrite commands retrieve them in Rust. Settings responses expose only provider availability, never saved key values. Model variants share their provider's key. Credentials are cached in Rust for the app session; cached values and vault serialization buffers are cleared from memory when dropped using `zeroize`. In-flight requests necessarily receive their own key copy.

On macOS, every provider is stored inside one versioned Keychain item: service `com.3choff.dictate.api-keys`, account `provider-vault-v1`, label `Dictate API keys`. Only the non-secret list of provider names is stored in item attributes. Ordinary settings and status queries read attributes, not passwords. The Settings window separately loads saved keys through a Settings-only command into masked password fields; its eye controls reveal and hide those values. Loading or revealing a key does not save it, and replacement is enabled only for an edited value. The vault unlocks on the first operation that needs a key (including loading credential fields in Settings), then all providers use the same session cache. An access denial is not cached, so the next operation can retry. Updates modify the same item in place, preserving its Keychain access controls and Always Allow approval. No permissive ACL or access-for-all-applications setting is used.

Old per-provider Keychain items migrate together at the first operation that needs credentials. This one-time migration can still require approval for each old item. Dictate reads back and verifies the consolidated vault before removing any old item. If cleanup is interrupted, the existing vault remains authoritative and deleted keys cannot be resurrected from leftover items. An empty vault is retained when the last key is deleted. Subsequent launches access only one protected item. A denied or locked Keychain produces an error rather than silently replacing keys.

The system controls approvals: a locked Keychain, a different app identity, or a rebuilt ad-hoc development executable can still prompt again. Stable signed builds are required for approval to remain reliable across updates. Dictate does not change Keychain protection or system trust settings to suppress those prompts.

Windows retains per-provider entries through the native `keyring` Credential Manager backend, respecting its per-entry size limit. Successful reads are cached for the session; save and delete refresh the cache. Provider availability uses credential attributes instead of the password API. Windows does not have macOS's per-item Keychain approval flow.

Existing plaintext JSON keys migrate automatically. Each new credential is read back after saving. The legacy fields are removed only when every required migration succeeds. Existing system credentials take precedence on a retry. A migration failure leaves the original file intact and prevents subsequent settings writes until the user retries successfully. Normal preferences and backups never contain the vault or its keys.

## Backup and reset

Customize contains a Backup group with Export, Import, and Reset. Native dialogs choose the backup file and confirm replacement or reset.

Exports contain format `dictate-settings`, version `1`, the source platform, app version, and preferences. Keys and credential-presence metadata are excluded. A backup restores preferences on another device, but keys must already exist in its credential store or be entered there.

Import validates the complete backup before replacement. Unknown fields, credential fields, unsupported values, duplicate shortcuts, incomplete JSON, and files larger than 16 MB are rejected. Windows imports replace macOS Live composition with Typing and an Fn recording shortcut with the default. Positions outside connected displays are centered. Import and reset reconcile native theme, shortcuts, window geometry, and login-item state. Failures attempt to restore the previous preferences and OS effects.

Reset keeps all saved API keys, OS permissions, and the installed Dictate Live input method. Import and reset require dictation and rewriting to finish first. Deleting a saved key is a separate confirmed action in its provider settings.

## Verification

`cargo test --lib` covers shared credential routing, metadata-only status, one unlock shared across providers, interrupted migrations, verified cleanup, cache refresh on key changes, prevention of deleted-key resurrection, settings-only roundtrips, malformed and unsupported imports, and normalization of macOS-only preferences for Windows. These tests use simulated migration storage and do not read or write personal API keys.

The native Windows credential backend and login-item behavior require verification on Windows. macOS development and installed builds may have different Keychain access approvals because of code signing.

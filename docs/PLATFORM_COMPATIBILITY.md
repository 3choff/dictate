# Windows and macOS development

The repository supports development on either host. macOS support is still being
improved; editing on a Mac does not establish that every feature works there.
See [macOS development](MACOS.md) for setup, permissions, and manual validation.

## File conventions

`.gitattributes` keeps text in LF format and Windows batch scripts in CRLF format.
Binary assets are excluded from text conversion. `.editorconfig` gives editors
the same newline policy. Avoid whole-project formatting in functional changes.
Use repository-relative paths in source and configuration; obtain user-data and
resource directories through Tauri rather than hard-coded host paths.

## Platform boundaries

- Keep transcription, rewriting, settings, and shared UI code in their existing
  modules. No folder migration is required for macOS development.
- Preserve Windows-specific behavior under `#[cfg(target_os = "windows")]`.
  Keep Windows-only dependencies in the existing target dependency section of
  `src-tauri/Cargo.toml`.
- Add macOS implementations under `#[cfg(target_os = "macos")]`, behind the same
  service interfaces. For substantial implementations, use separate platform
  files within the relevant service rather than spreading conditional logic
  through commands or providers.
- Do not replace a Windows implementation with a macOS implementation. Avoid
  treating all non-Windows platforms as macOS.
- Keep common Tauri settings in `src-tauri/tauri.conf.json`. When platform
  overrides are needed, introduce `tauri.macos.conf.json` or
  `tauri.windows.conf.json` in the same directory. Preserve effective Windows
  configuration when extracting shared settings into overrides.

## Compatibility work to review

Review keyboard modifiers and key codes, focus restoration, global shortcuts,
clipboard insertion, microphone and Accessibility permissions, transparent
windows, tray/menu behavior, and platform icons and packaging. The current code
already has some platform branches; those are a starting point, not proof of
complete macOS support.

## Validation

Keep repository preparation separate from runtime behavior changes. Review diffs
for accidental formatting and asset changes. A successful macOS build does not
validate Windows-only branches: validate each supported platform on its own host
before releasing. Follow the user's current testing instructions; this
preparation does not run tests or change application behavior.

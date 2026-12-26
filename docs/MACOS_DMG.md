# macOS installer presentation

The macOS-only `src-tauri/tauri.macos.conf.json` defines the Finder window size, background, and app/Applications icon positions. Tauri applies this configuration automatically on macOS during `cargo tauri build --bundles dmg` from `src-tauri`.

The installer uses the real bundled Dictate icon and an Applications folder shortcut. Its background contains:

- Dictate
- Speak naturally. Write effortlessly.
- Drag Dictate into your Applications folder

Regenerate the background from the repository root after changing its source:

```sh
swift scripts/render-dmg-background.swift
```

The PNG is committed as a build asset, so normal builds do not require running the renderer. Windows installers are unaffected. Preserve this DMG configuration when using alternative packaging scripts; a plain `hdiutil create` without Finder metadata will not reproduce the layout.

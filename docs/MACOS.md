# macOS development

Work on `codex/macos-compatibility` until both platforms have been validated.
Windows remains supported through its existing configuration, input engine,
focus protection, and platform-specific dependencies.

## Build and run

Install Apple's Command Line Tools and Rust. In a new terminal, load Cargo if
needed, then build from the repository:

```sh
source "$HOME/.cargo/env"
cd src-tauri
cargo build
cargo run
```

The debug binary embeds `Info.plist` through Tauri. To create an application
bundle, install the matching Tauri CLI and build:

```sh
cargo install tauri-cli --version '~2.8' --locked
cargo tauri build
```

`tauri.macos.conf.json` is merged automatically on macOS. It enables app/DMG
packaging with the PNG application icon and audio-input entitlements. The
shared `macOSPrivateApi` setting and Cargo feature enable transparent macOS
windows; Tauri does not use that setting for Windows window behavior.

Distributable builds still require configuring Apple signing and notarization.
Unsigned development builds are intended for local use. The native panel
dependency is pinned to a specific revision so upgrades are deliberate.

## Permissions

- Microphone: allow Dictate when macOS requests access. It can also be managed
  under System Settings → Privacy & Security → Microphone.
- Accessibility: Dictate requests access when recording or editing is attempted.
  Enable it under System Settings → Privacy & Security → Accessibility, then
  retry. Development builds may be attributed to the terminal that launched
  them; packaged builds use the app's identity. macOS may require restarting the
  application after a permission change.

The microphone usage description states that audio uses the selected provider;
this app's transcription is not necessarily local.

## Platform behavior

- On macOS 13+, the installed app uses `SMAppService.mainApp` for Open at Login.
  The first installed launch migrates the old preference and removes only
  Dictate's legacy LaunchAgents. Later launches respect System Settings; the
  selector reads native status and refreshes when Settings regains focus.
  Development executables cannot register themselves as application login items.
  Login startup is independent of staying open to receive dictation shortcuts.
- Settings, the main window, transcript bubble, and shared context menu use
  native Liquid Glass on macOS 26+, with Popover vibrancy on older versions.
  Rounded clipping follows the compact handle/pill and transcript bubble.
  The nonactivating dictation panels override private AppKit appearance queries
  to draw active glass without taking keyboard focus. Future macOS changes may
  require revisiting those guarded overrides.
- Windows wait for their initial theme, layout, and material preparation before
  appearing. Initial presentation suppresses color transitions.
- Settings measures all sections after loading settings and fonts, sizing to the
  tallest section within the monitor's usable work area.
- The shared transcript overlay initially grows in width to 480 logical pixels,
  then locks its width and grows upward to four lines. Further text scrolls to
  the bottom with a top-edge fade. macOS placement avoids the Dock and menu bar.
- The main window and transcript overlay use nonactivating native panels, so
  they can appear above another app without taking its keyboard focus.
- The transcript overlay ignores mouse clicks and queries the focused text caret
  through Accessibility, including character bounds and rich-text markers when
  direct insertion-point bounds are unavailable. Its fallback is below the main
  window, or above when space below is insufficient. Detection-state diagnostics
  use the `[macOS overlay caret]` prefix without logging document text.
  Electron accessibility is requested when needed, including empty composer
  marker bounds. Temporary failures after transcript commits retain a successful
  caret anchor for the same destination app and recording session.
  The overlay is prepared hidden at startup because WebView creation activates
  the app. Later displays use `orderFrontRegardless` on AppKit's main thread,
  avoiding Tauri's focus-requesting generic show path.
- Settings can be dragged by its top bar. Reopening places it relative to the
  main window; its last dragged position is not saved.
- The menu-bar icon and macOS application PNG share the filled microphone
  artwork from the Windows ICO; the PNG is extracted without resampling.
- Text editing uses Command for copy, paste, select all, save, undo, and cut;
  redo uses Command+Shift+Z, and delete-word uses Option+Backspace.
  The "delete that" voice command uses native Option+Backspace on macOS:
  it deletes the current selection first, otherwise the preceding word.
- Default app shortcuts use Control+Shift on both macOS and Windows. Saved
  shortcut choices are preserved; use the reset button to apply new defaults
  to a previously saved binding. Command bindings display as `Cmd` on macOS.
- Input events are dispatched to AppKit's main thread. The Enigo CoreGraphics
  handle stays on that thread instead of being shared through Tauri state.
  Text and editing keys use private CoreGraphics event sources with explicit
  modifier flags and matching key-down/key-up events. Streaming voice commands
  use the same platform editing conventions as batch transcription.
- A zero-gain output keeps the WebKit audio worklet connected to the destination
  without playing microphone audio through the speakers.

## Manual verification before merging

Gemini Live's Smart toggle selects SMART or VERBATIM. Server-side speech detection
supplies utterance boundaries. SMART finals are cumulative in observed sessions:
Dictate extracts only the suffix after the previous raw server snapshot before
word correction and local command processing. Duplicate finals add nothing.
An exact standalone key command is buffered until its utterance completes and
kept with its final result, so commands consumed by SMART can execute locally
once. A subsequent speech-start signal also flushes an otherwise unfinalized
command before accepting the next utterance. Longer non-command speech cancels
partial command matches.
Both modes use the selected insertion method. No whole-session text
selection/replacement mechanism is used. If SMART revises earlier text without a
recognized local command, that result is skipped with a warning; later commands
and incremental text remain active. After a local command, a fresh server draft
can be accepted when it matches the current utterance hypothesis after ignoring
case, punctuation, and spacing. Unverified earlier text is never replayed.

Debug builds print `[Gemini Live trace]` and `[Gemini Live flow]` diagnostics to
the launching terminal. These show event types, text lengths, final-result
duplication/prefix relationships, and local command actions, without logging the
dictated text, audio, or API key. They establish the actual event sequence before
changing provider semantics. Release builds can opt in with
`DICTATE_GEMINI_TRACE=1`.

On macOS, check first-launch permissions, recording by mouse and shortcut,
push-to-talk, insertion and rewriting in another app, voice editing commands,
settings keyboard input, both window layouts, the glowing wave, tray menus,
monitor placement, transcript overlay, and launch-at-login using a packaged app.

Repeat the affected workflows on Windows before merging. A macOS compilation
check cannot validate Win32 code or Windows runtime behavior. Do not migrate user
settings automatically or replace Windows shortcuts with Mac shortcuts globally.

## Live composition input

Settings → Customize → Insertion Mode includes **Live composition** on macOS.
Clipboard and Typing remain available. Live composition suppresses the transcript
overlay and disables its settings toggle. The saved overlay preference is
restored when another insertion method is selected. Error overlays remain
available in every input mode.

1. Choose Live composition and click **Install Dictate Live**. Dictate installs
   the bundled component in `~/Library/Input Methods`, enables it and selects it
   automatically. If already installed, the same button reads **Activate Dictate Live**.
2. If macOS switches keyboards, choose Dictate Live from the input menu in the app
   where you want to dictate. If it is missing, add it in System Settings →
   Keyboard → Text Input → Edit → +, search for Dictate Live, then click Add.
   The initial Input Sources list shows only sources already added. macOS may
   require logging out and back in
   after the first installation.
3. Focus an editable field and start dictation. Streaming providers that supply
   interim results update native marked text. Final results replace that
   composition. Batch providers insert their final results through the same
   input method, without interim previews. When text is selected, interim
   previews are deferred until the final result so editing commands preserve
   the original selection.

The input method is packaged only for macOS and built with the active Rust
target's architecture using Apple's Swift compiler and InputMethodKit. Its
control connection is a user-only Unix socket in the app's Application Support
directory. Recording tokens bind each update to its original input session.
Editing and switching text fields keep the recording session open. The newly
focused Dictate Live input client adopts the recording token. If the caret or
field changes, the old preview range is discarded and subsequent text uses the
current selection. Updates pause quietly while no compatible input client is
focused. Speech finalized during that pause is not queued for later insertion. A
temporary marked selection is restored before voice-command key actions.
If the editor loses a preview and Dictate cannot verify its contents, Dictate
skips that update, displays a warning, and continues with final text only for
the rest of the recording. Starting a new recording restores previews.

Installing a newer component replaces only an existing component with Dictate
Live's bundle identifier. Select another input source and then Dictate Live if
macOS is still running the previous helper. macOS controls which input sources
are permitted in secure/password fields.


## Gemini streaming model comparison

The transcription model dropdown offers both Gemini 3.5 Transcribe Live and
Gemini Transcribe Live 1. Both use the saved Gemini API key, language selection,
Smart transcription setting, and insertion mode. Choosing one does not replace
the other. The existing selection remains unchanged until another model is selected.

Gemini Transcribe Live 1 uses `gemini-transcribe-live-1` through the shared
Live API streaming provider. Its selected model identifier appears in Gemini
trace output when tracing is enabled.

Gemini streaming stop sends `audioStreamEnd` and waits up to eight seconds for
turn completion before closing the socket. The stop request waits for ordered
transcript insertion and native composition cleanup. If the stream ends without
a final for the last hypothesis, Dictate preserves that hypothesis as plain text
and displays a warning. Unfinalized text never executes voice commands.

# Initial setup

Dictate uses the existing Settings window for a guided setup flow. New
installations start it automatically. Existing installations keep their preferences
and can choose About → Run setup. No preferences are reset when starting setup.

Progress is written to `onboarding.json` beside `settings.json`. It is intentionally
excluded from preference exports: permissions, input-source readiness, and practice
results belong to the current device. Interrupted setup resumes at its saved step.
Resetting preferences also clears setup completion and schedules onboarding for
the next application launch; the immediate Settings refresh does not open it.

The steps reuse the normal provider/key fields, recording shortcut, Push-to-Talk,
insertion selector, Dictate Live activation, login preference, and compact-view
controls. Dictionary and rewriting remain available after setup.

The connection step saves the selected model and credentials without a verification
request or a verification gate. The practice step tests actual transcription and
text insertion. A successful settings import marks setup complete (with its test
skipped) and closes the onboarding window; the next Settings open is the normal
view. Cancelled or failed imports do not change setup completion.

The microphone check uses a local MediaStream and level meter. It distinguishes a
muted/ended stream from a quiet connected microphone, and releases it when leaving
the step or closing setup. Permission status is rechecked on return to the window.

Practice runs the normal main-window recorder, provider, and selected insertion
method. Completion requires a successful backend insertion notification and text
in the practice field, or an explicit Skip test. Manual typing alone is insufficient.
Practice may incur normal provider charges. Input-method activation alone is not
reported as successful end-to-end composition; the practice step checks that.

macOS-specific controls are absent on Windows. Setup uses the shared Settings
presentation, themes, shimmers, and reduced-motion behavior.


## Focused setup presentation

Setup uses a centered 640 × 640 logical-pixel surface, clamped to the monitor work area. Its sidebar and footer are hidden. Each screen has a short heading and one main task; shortcut options are shown directly and startup preferences are on the final page. Exiting setup restores the normal Settings layout. Import still completes and closes setup, and connection verification is not required.

Accessibility status refreshes while the permission screen is open and on return from System Settings. A fixed OS microphone privacy link helps recover from a previously denied microphone request. Practice reports insertion in another field, shows model errors, and provides retry guidance if text has not arrived. It never treats manual typing alone as a passed test. No microphone selector is added.

The top-right close control pauses setup: it stops local microphone checks, requests the practice recorder to stop, and saves the current step as incomplete before closing. There is no separate Continue later button. Setup resumes on the next launch.

The welcome preview animates the Dictate wave with simulated levels. Back and the bottom page indicators support direct navigation. macOS has eight pages, including Accessibility, and Windows has seven. Jumping to the last page does not mark practice as passed. Only Finish setup completes the wizard, or a successful backup import.

Navigation occupies a fixed footer below the scrollable page content. The primary action, secondary action slot and progress dots keep the same vertical positions on each page. Pages without a secondary action reserve that space without adding a focusable control.

All page titles share a fixed content origin below Back. Long content remains accessible in the scrollable body while the title and navigation footer retain their positions. Smaller displays use a reduced top inset.

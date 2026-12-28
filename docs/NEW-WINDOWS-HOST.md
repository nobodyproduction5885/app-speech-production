# Preparing another Windows machine

Check the pinned Node and Rust requirements in the root manifests. Inspect the Windows speech and WebView prerequisites and verify the preview files against `vendor/PROVENANCE.json`. Keep a backup outside the checkout.

Run `python scripts/check-source.py --public` for the public source contracts. Running without the flag also checks for the separate host inspection, handoff and Toolkit scripts. The root Cargo checks and desktop build are separate. Choose an installed test voice explicitly, render a short synthetic phrase and verify playback before opening a personal project.

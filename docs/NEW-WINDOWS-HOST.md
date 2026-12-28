# Preparing another Windows machine

Check the pinned Node and Rust requirements in the root manifests. Inspect the Windows speech and WebView prerequisites and verify the preview files against `vendor/PROVENANCE.json`. Keep a backup outside the checkout.

Start with `python scripts/check-source.py`. The root Cargo checks and desktop build are separate. Choose an installed test voice explicitly, render a short synthetic phrase and verify playback before opening a personal project.

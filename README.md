# Speech Production

**Application** · Source under review

Compare speech takes and prepare voice exports using a Windows-oriented production workflow.

[Current scope](docs/STATUS.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) · [Notices](THIRD-PARTY-NOTICES.md)

## Try a small example

Start with [`tests/bridge.test.mjs`](tests/bridge.test.mjs).

Check a preview take and its bridge response. Review [host setup](docs/NEW-WINDOWS-HOST.md) and [portable projects](docs/PORTABILITY.md) before attempting a Windows voice export.

## Scope and data

The bundled browser preview is read-only. The production UI and native Windows speech path have separate dependencies. Use recordings you have permission to process.

Use fictional inputs in a separate workspace. Keep credentials, personal data, exports and backups outside the checkout.

## Check the source

GitHub Actions checks the documentation, source contracts, mock bridge, view model and default Rust workspace members. Native voice, hardware and desktop acceptance require a Windows host.

Use Node 24.18 or a compatible later 24.x release and `pnpm@11.22.0`. See [package scripts](package.json) for the available checks. The command below uses Rust and Cargo. Start in a clean checkout at the repository root.

```sh
cargo check --locked --manifest-path Cargo.toml
```

The root Rust workspace excludes the desktop crate. Check its manifest separately on a Windows development host.

These checks cover selected components. See [validation boundaries](docs/STATUS.md) before using the results to assess a release.

## License

[Source-available evaluation](LICENSE) applies to the original project material. Third-party components retain their own terms.

# Speech Production · Current scope

Compare speech takes and prepare voice exports using a Windows-oriented production workflow.

The bundled browser preview is read-only. The production UI and native Windows speech path have separate dependencies. Use recordings you have permission to process.

## Validation boundaries

Start with the [source instructions](../README.md) and the [example or implementation](../tests/bridge.test.mjs). Compare the observed result with the expected behavior before relying on it.

The root Rust workspace excludes the desktop crate. Check its manifest separately on a Windows development host.

Run `python scripts/check-public-source.py` with Python 3.10 or later for an offline link and inventory check. It does not install dependencies, start a service or validate application behavior.

## Roadmap and limits

The status labels below come from source or project notes. A TODO records an idea without a delivery date or commitment.

- **Scope** · Read-only preview dependencies and the production dependency graph differ. [Source](../THIRD-PARTY-NOTICES.md)

## Test references

- [`tests/bridge.test.mjs`](../tests/bridge.test.mjs)
- [`tests/test_contracts.py`](../tests/test_contracts.py)
- [`tests/test_lifecycle_retention.py`](../tests/test_lifecycle_retention.py)

## Reporting results

Record the commit, operating system, tool versions, exact command and observed output. Distinguish source checks from interactive use, installation and release qualification. Mark checks that require unavailable inputs as unverified.

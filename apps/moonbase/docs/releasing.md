# Releasing moonbase

Use the [product release guide](../../../docs/monorepo.md#releases) and run
`just release-product moonbase` from the repository root. The product version
lives in [Cargo.toml](../Cargo.toml). Existing clients continue to read the
[product releases](https://github.com/moonframehq/moonbase/releases).

## Verifying a download

The [verification instructions](../../../docs/monorepo.md#verification) use
the Moonframe workflow identity. For builds before the migration, use the
workflow identity and instructions at the original release tag.

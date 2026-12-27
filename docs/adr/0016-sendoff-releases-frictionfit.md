# sendoff releases frictionfit

The old release script uploaded Linux and Windows archives before pushing the tag. The tap's Mac build downloaded the Linux archives to write the formula. The gate needs to check that build offline.

Only when the owner asks for a release, run `sendoff plan frictionfit`. Review the commits, version, order and any refusals, then run `sendoff run <plan id>`. Resume an interrupted run with the same id.

sendoff runs the gate on the planned commit, pushes the tag and starts the tap workflow. The gate's `sendoff check` and the tap both call `packaging/release.sh build vX.Y.Z OUT`. The tag supplies `FRICTIONFIT_RELEASE` without changing `Cargo.toml`. The tap signs and notarizes the universal macOS binary. sendoff checks the published formula, signed archive and installed version.

The tag starts [this repository's workflow](../../.github/workflows/release.yml) named `release vX.Y.Z`. It publishes the Linux and Windows archives, their checksums and the Scoop manifest. sendoff looks for that run by name while waiting for the tap and reports a failed build. The tap [checks both Linux downloads](https://github.com/sunfmin/homebrew-tap/blob/main/.github/workflows/linux.sh) against `SHA256SUMS` before publishing the formula.

Dispatching the workflow by hand checks all five targets at the selected ref with the supplied version and publishes nothing. The run is named `check builds at <ref>`. Zig supplies the C compiler for bundled SQLite in both static musl Linux builds.

With `after = "scoop"` in `sendoff.toml`, sendoff calls `packaging/release.sh scoop vX.Y.Z` after verification and installation. It checks the manifest against the tag's Windows ZIP digest and updates the bucket with the host's GitHub login. If that fails, resuming the same plan retries the bucket update without publishing or installing again.

## Considered Options

- The tap's [shared archive workflow](https://github.com/sunfmin/homebrew-tap/blob/main/.github/workflows/fit.yml) accepts three other tools. Keeping the cross-compilers here lets the gate check the same targets the tag builds.
- Updating Scoop from the tag workflow would require giving this repository write access to the bucket.

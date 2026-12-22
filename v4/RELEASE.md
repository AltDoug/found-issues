# Private builds and release checks

The marketplace stays on 3.x. A development archive or a passing checksum
check does not authorize changing a profile, trusting hooks or publishing.

## Try fi4 locally

Use this on Apple silicon macOS or x86-64 Linux. Start in a trusted
source checkout with the [build prerequisites](README.md#try-one-issue).
Choose the digest of an independently verified executable for this exact
build and platform. Do not take that digest from an unverified download.

```bash
set -eu
export CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/check.bash
native="$CARGO_TARGET_DIR/release/found-issues"
python3 -B v4/preview.py install "$native" "$approved_sha256"
"$HOME/.local/bin/fi4" --version
```

The installer verifies the bytes, architecture and CLI version. On macOS
it checks local signature integrity. It creates one executable at
`~/.local/bin/fi4` and refuses an occupied name. Both directories under
your home must be owned by you, without symlinks or group or other write
bits. Check any additional ACLs yourself. It leaves PATH, host profiles
and the 3.x command alone. Use the full path if needed.

Start with `fi4`, `fi4 upgrade` and `fi4 review next`. They do not start
models. `fi4 doctor --codex` checks for old user hooks. If old automation
is active, keep recording and fixing in separate disposable checkouts.
See [upgrading](README.md#upgrading-from-3x) before changing anything.
To stop using this CLI, remove only the verified copy of `fi4` that you
installed. To update it, save that copy for rollback first, move it out
of the way and repeat the verified install. Keep the Markdown ledgers.

## Build and verify the archives

Use a reviewed source revision and pinned build inputs. Check the locked
build and tests on each platform. Compare clean builds before signing.
For a distribution candidate, complete the Apple steps below **before**
pinning the final Mac binary. Signing changes its digest.

On each native build host run the following with a new output directory.

```bash
python3 -B v4/distribute.py "$native" "$approved_sha256" "$new_output"
```

Bring both sets of archives and the two trusted executables to the
verification host. Use the same source, Python and compression toolchain.
Set the paths and separately approved digests in the shell. Assemble
only those six archives and their combined manifest in a new directory.

```bash
set -euo pipefail
mkdir "$combined"
cp "$mac_archives"/*.tar.gz "$linux_archives"/*.tar.gz "$combined/"
cat "$mac_archives/SHA256SUMS" "$linux_archives/SHA256SUMS" |
  LC_ALL=C sort > "$combined/SHA256SUMS"
verify=(python3 -B v4/preview.py verify "$combined"
  --mac "$mac_cli" "$mac_sha256" --linux "$linux_cli" "$linux_sha256")
"${verify[@]}"
```

Expect `6 archives match the pinned builds.` The verifier reconstructs
every catalog and compares the complete bytes without executing any
archive content. This private check permits local builds. It does not
establish the identity of a publisher.

## Apple distribution

This step covers the prebuilt command-line program inside a downloadable
Mac plugin. It helps Gatekeeper verify the publisher and check the download.
It involves no Mac App Store listing. Local builds and the Linux archives
can be tested independently. An Apple developer account alone does not
confirm that this Mac has a usable [Developer ID certificate](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/)
and its private key. Check with `security find-identity -v -p codesigning`.

Use an authorized Mac and an existing Developer ID Application identity.
Sign the final executable with a secure timestamp and the hardened runtime.
Submit a ZIP containing that signed executable to Apple's notary service
using approved credentials. Require an **Accepted** result and retain the
submission ID and log privately. A standalone executable cannot have a
ticket stapled to it. Keep the signed bytes intact when packaging.
Follow Apple's [notarization instructions](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)
and [distribution workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow).

On the verification Mac, run the same array with the intended ten-character
team ID. This additionally requires a valid
[Developer ID signature](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements),
hardened runtime, timestamp and online ticket check.

```bash
"${verify[@]}" --team "$apple_team_id"
```

Require `Apple signature and ticket verified.` Test a fresh quarantined
download on a clean Mac with Gatekeeper enabled. If a check fails, keep
the build private. Never ask testers to disable Gatekeeper.

## Before publishing

1. On each target, set `FI_PREVIEW` to the absolute final executable path
   (including the signed bytes on Mac). Run the [six local checks](BETA.md#install-upgrade-and-roll-back)
   against the final archives. Check actual host trust prompts and
   fresh-session recall separately. Never grant trust on a user's behalf.
2. Check the [trial results](TRIALS.md) against the [tracking and repair
   criteria](BETA.md#matched-tasks). Count failed, skipped and unverified
   work separately. Only make usability claims backed by direct observations.
3. Check release versions, changelog, compatibility notes, recovery steps,
   signed artifacts and marketplace entries together. Obtain release
   approval before creating a public version or changing the catalog.
   Recheck the published bytes before recommending an upgrade.

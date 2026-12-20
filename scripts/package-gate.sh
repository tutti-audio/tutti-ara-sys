#!/usr/bin/env bash
# The package gate: what `cargo package` would ship for tutti-ara-sys holds the licences and the
# notice, the generated bindings carry the SDK's notice in their header, and nothing of the repo's
# machinery (the SDK submodule, the generator, the C tests, scratch). The SDK's headers it needs to be
# compiled against are in `include/`, equal to the submodule's (`roundtrip/tests/repo.rs`) is in it.
set -euo pipefail
cd "$(dirname "$0")/.."

list=$(cargo package -p tutti-ara-sys --list --allow-dirty --locked)
echo "$list"

for required in LICENSE-APACHE LICENSE-MIT NOTICE README.md Cargo.toml src/lib.rs src/bindings.rs src/sized.rs build.rs include/ARA_API/ARAInterface.h include/ARA_API/ARAVST3.h include/stubs/MacTypes.h; do
    grep -qx "$required" <<<"$list" || { echo "package gate: $required is not packaged" >&2; exit 1; }
done
if grep -E '^(vendor|generator|roundtrip|target|scripts)/' <<<"$list"; then
    echo "package gate: the package holds files outside the crate" >&2
    exit 1
fi

# The packaged bindings (the file as it is in the tree, which is what is packaged) say whose they
# are and that they were changed, in their leading comment.
header=$(sed -n '/^[^\/]/q;p' crates/tutti-ara-sys/src/bindings.rs)
for needle in "Celemony Software GmbH" "Apache License, Version 2.0" "MODIFIED"; do
    grep -q "$needle" <<<"$header" || { echo "package gate: bindings.rs header lacks \"$needle\"" >&2; exit 1; }
done

# The notice names the pinned tag and commit.
tag=$(awk '$1=="tag"{print $2}' sdk-pin.txt)
commit=$(awk '$1=="commit"{print $2}' sdk-pin.txt)
grep -q "$tag" crates/tutti-ara-sys/NOTICE && grep -q "$commit" crates/tutti-ara-sys/NOTICE \
    || { echo "package gate: NOTICE does not name $tag $commit" >&2; exit 1; }
echo "package gate: ok"

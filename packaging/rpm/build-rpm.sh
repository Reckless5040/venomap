#!/usr/bin/env bash
# Build the OpenSynapse RPM in ./rpmbuild from the current source tree.
# Install the result with: sudo dnf install rpmbuild/RPMS/*/opensynapse-*.rpm
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
T="$ROOT/rpmbuild"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
SPEC_VERSION="$(sed -n 's/^Version: *//p' packaging/rpm/opensynapse.spec)"
if [ "$VERSION" != "$SPEC_VERSION" ]; then
    echo "Cargo.toml says $VERSION but the spec says $SPEC_VERSION; make them match." >&2
    exit 1
fi

command -v cargo >/dev/null || { echo "cargo not found on PATH" >&2; exit 1; }

mkdir -p "$T"/{SOURCES,SPECS,BUILD,RPMS,SRPMS}
tar --exclude=./target --exclude=./rpmbuild --exclude=./.claude \
    --exclude=./.git \
    --transform "s,^\.,opensynapse-$VERSION," \
    -czf "$T/SOURCES/opensynapse-$VERSION.tar.gz" .
cp packaging/rpm/opensynapse.spec "$T/SPECS/"

rpmbuild --define "_topdir $T" -ba "$T/SPECS/opensynapse.spec"

echo
echo "Built:"
ls -1 "$T"/RPMS/*/opensynapse-"$VERSION"-*.rpm

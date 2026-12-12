#!/usr/bin/env bash
# Inspect the package metadata and payload produced by the Linux bundle smoke test.
set -Eeuo pipefail

# Name the command when a check exits without printing its own message.
trap 'echo "failed at line ${LINENO}: ${BASH_COMMAND}" >&2' ERR

bundle_dir=${BUNDLE_DIR:-target/dx/hotdog/bundle}

mapfile -t appimages < <(find "$bundle_dir" -name '*.AppImage' -print)
mapfile -t debs < <(find "$bundle_dir" -name '*.deb' -print)
mapfile -t rpms < <(find "$bundle_dir" -name '*.rpm' -print)

printf '%s\n' "${appimages[@]+"${appimages[@]}"}" "${debs[@]+"${debs[@]}"}" "${rpms[@]+"${rpms[@]}"}"

if (( ${#appimages[@]} != 1 || ${#debs[@]} != 1 || ${#rpms[@]} != 1 )); then
  echo "expected one AppImage, one .deb, and one .rpm under ${bundle_dir}" >&2
  exit 1
fi

appimage=$(readlink -f "${appimages[0]}")
deb=${debs[0]}
rpm_pkg=${rpms[0]}

packaged_deb_depends=$(dpkg-deb -f "$deb" Depends)
if [[ "$packaged_deb_depends" != "$DEB_DEPENDS" ]]; then
  echo "deb Depends mismatch: expected '$DEB_DEPENDS', got '$packaged_deb_depends'" >&2
  exit 1
fi

packaged_rpm_requires=$(rpm -qp --requires "$rpm_pkg" | awk '!/^rpmlib\(/')
if [[ "$packaged_rpm_requires" != "$RPM_REQUIRES" ]]; then
  echo "rpm Requires mismatch: expected '$RPM_REQUIRES', got '$packaged_rpm_requires'" >&2
  exit 1
fi

staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
mkdir -p "$staging/deb" "$staging/rpm" "$staging/appimage"

dpkg-deb -x "$deb" "$staging/deb"
rpm2archive -n - <"$rpm_pkg" | tar -xf - -C "$staging/rpm"
(cd "$staging/appimage" && "$appimage" --appimage-extract)

# Every format renders the shared desktop template.
desktop_entry=usr/share/applications/hotdog.desktop
for root in "$staging/deb" "$staging/rpm" "$staging/appimage/squashfs-root"; do
  if ! grep -Fqx "$DESKTOP_TEMPLATE_MARKER" "$root/$desktop_entry"; then
    echo "desktop template marker missing from ${root#"$staging/"}/$desktop_entry" >&2
    exit 1
  fi
done

# Each format packages the file from its own files table and not the other's.
package_files=usr/share/hotdog
grep -Fqx "$PACKAGE_FILE_TEST_TOKEN" "$staging/deb/$package_files/deb-file-test.txt"
grep -Fqx "$PACKAGE_FILE_TEST_TOKEN" "$staging/rpm/$package_files/rpm-file-test.txt"
[[ ! -e "$staging/deb/$package_files/rpm-file-test.txt" ]]
[[ ! -e "$staging/rpm/$package_files/deb-file-test.txt" ]]

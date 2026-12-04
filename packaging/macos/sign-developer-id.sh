#!/bin/bash
set -euo pipefail

if [[ $# != 2 || ! -d ${1:-}/Contents/MacOS || -z ${2:-} || ${2:-} == - ]]; then
    echo "Usage: $0 '/path/to/Stream Tube.app' 'Developer ID Application: Name (TEAMID)'" >&2
    exit 2
fi

app=$1
identity=$2
source_dir=$(cd "$(dirname "$0")" && pwd -P)
extension="$app/Contents/PlugIns/Stream Tube Safari History Extension.appex"
sign_options=(--force --options runtime --timestamp --sign "$identity")
developer_id_requirement='=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists'

if [[ -d $extension ]]; then
    codesign "${sign_options[@]}" --entitlements "$source_dir/safari-history/entitlements.plist" "$extension"
    codesign --verify --strict -R "$developer_id_requirement" "$extension"
fi

# Homebrew supplies libmpv outside this signing team and LuaJIT generates code in memory.
codesign "${sign_options[@]}" --entitlements "$source_dir/mpv-entitlements.plist" "$app"
codesign --verify --deep --strict -R "$developer_id_requirement" "$app"

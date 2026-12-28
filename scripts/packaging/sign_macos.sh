#!/bin/bash
set -euo pipefail
umask 077

if [[ "$OSTYPE" != darwin* || "${GITHUB_ACTIONS:-}" != true || "${RUNNER_ENVIRONMENT:-}" != github-hosted ]]; then
  echo '签名仅允许在 GitHub 托管的 macOS 执行器上运行' >&2
  exit 1
fi
: "${APPLE_CERTIFICATE:?缺少 Developer ID Application 证书}"
: "${APPLE_CERTIFICATE_PASSWORD:?缺少证书密码}"
: "${APPLE_ID:?缺少公证账号}"
: "${APPLE_PASSWORD:?缺少 Apple 应用专用密码}"
: "${APPLE_TEAM_ID:?缺少开发团队标识}"

# 使用一次性钥匙串，不把证书文件或密码传给前端构建步骤。
work=$(mktemp -d "$RUNNER_TEMP/qp-sign.XXXXXXXX")
keychain="$work/build.keychain-db"
password=$(openssl rand -hex 32)
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -f "$work/certificate.p12"
  rmdir "$work" 2>/dev/null || true
}
trap cleanup EXIT
printf '%s' "$APPLE_CERTIFICATE" | base64 -D > "$work/certificate.p12"
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$work/certificate.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign >/dev/null
rm -f "$work/certificate.p12"
unset APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain"
identity=$(security find-identity -v -p codesigning "$keychain" | python3 -c '
import os, re, sys
team = "(" + os.environ["APPLE_TEAM_ID"] + ")"
names = re.findall(r"\"(Developer ID Application: [^\"]+)\"", sys.stdin.read())
matches = [n for n in names if n.endswith(team)]
if len(matches) != 1:
    sys.exit("需要当前团队唯一有效的 Developer ID Application 签名身份")
print(matches[0])
')
echo "::add-mask::$identity"
export APPLE_SIGNING_IDENTITY="$identity"

# Tauri 先签名、公证并装订应用本身。最终镜像额外签名和公证，供下载时独立校验。
pnpm --filter @questpilot/desktop exec tauri bundle --bundles dmg --ci
version=$(node -p "require('./package.json').version")
dmg="target/release/bundle/dmg/QuestPilot_${version}_aarch64.dmg"
test -s "$dmg"
codesign --force --timestamp --sign "$identity" "$dmg"
xcrun notarytool submit "$dmg" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
  --team-id "$APPLE_TEAM_ID" --wait --output-format json | python3 -c '
import json, sys
submission = json.load(sys.stdin)
if submission.get("status") != "Accepted":
    sys.exit("Apple 未接受安装镜像，请检查公证记录 " + submission.get("id", ""))
'
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
codesign --verify --strict "$dmg"
spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"

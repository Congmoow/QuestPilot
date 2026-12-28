[CmdletBinding()]
param([Parameter(Mandatory)][ValidateSet('azure', 'pfx')][string] $Mode)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or !$IsWindows) {
    throw '签名仅允许在 GitHub 托管的 Windows 执行器上运行'
}

function New-ArtifactSigningConfig {
    if ($env:SIGNING_ENDPOINT -notmatch '^https://[a-z0-9-]+\.codesigning\.azure\.net/?$' -or
        !$env:SIGNING_ACCOUNT -or !$env:SIGNING_PROFILE) {
        throw 'Microsoft Artifact Signing 区域地址、账户或证书配置不完整'
    }
    $sdk = Get-ChildItem -Path "$([Environment]::GetFolderPath('ProgramFilesX86'))\Windows Kits\10\bin\*\x64\signtool.exe" |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if (!$sdk -or [version]$sdk.Directory.Parent.Name -lt [version]'10.0.22621.0') {
        throw '缺少与签名客户端兼容的 Windows SDK x64 SignTool'
    }
    $runtimes = dotnet --list-runtimes
    if (!($runtimes -match '^Microsoft\.NETCore\.App 1[0-9]\.')) {
        throw 'Microsoft Artifact Signing 客户端需要 .NET 10 或更新的 x64 运行时'
    }

    # 校验固定版本后才让 SignTool 加载微软签名客户端。
    $dir = Join-Path $env:RUNNER_TEMP 'qp-signing-client'
    $archive = Join-Path $env:RUNNER_TEMP 'qp-signing-client.nupkg'
    $uri = 'https://api.nuget.org/v3-flatcontainer/microsoft.artifactsigning.client/1.0.151/microsoft.artifactsigning.client.1.0.151.nupkg'
    Invoke-WebRequest -Uri $uri -OutFile $archive -TimeoutSec 90 -MaximumRetryCount 2
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne '35375A4BC4E1102DA729FC3D8D9925F774C3BAAE6B8B7FF6398D948CA9AB0D8A') {
        throw '签名客户端的摘要不匹配'
    }
    [IO.Compression.ZipFile]::ExtractToDirectory($archive, $dir)
    $library = Join-Path $dir 'bin\x64\Azure.CodeSigning.Dlib.dll'
    $metadata = Join-Path $dir 'profile.json'
    @{
        Endpoint = $env:SIGNING_ENDPOINT
        CodeSigningAccountName = $env:SIGNING_ACCOUNT
        CertificateProfileName = $env:SIGNING_PROFILE
    } | ConvertTo-Json | Set-Content -LiteralPath $metadata -Encoding utf8NoBOM
    return @{
        signCommand = @{
            cmd = $sdk.FullName
            args = @('sign', '/fd', 'SHA256', '/tr', 'http://timestamp.acs.microsoft.com',
                     '/td', 'SHA256', '/dlib', $library, '/dmdf', $metadata, '%1')
        }
    }
}

$certificate = $null
$certPath = Join-Path $env:RUNNER_TEMP 'qp-code-signing.pfx'
try {
    if ($Mode -eq 'azure') {
        $windows = New-ArtifactSigningConfig
    } else {
        if (!$env:WINDOWS_CERTIFICATE -or !$env:WINDOWS_CERTIFICATE_PASSWORD) {
            throw '缺少 Windows 签名证书或密码'
        }
        $password = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
        [IO.File]::WriteAllBytes($certPath, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
        $certificate = Import-PfxCertificate -FilePath $certPath -CertStoreLocation Cert:\CurrentUser\My -Password $password
        if (@($certificate).Count -ne 1 -or !$certificate.HasPrivateKey -or $certificate.NotAfter -lt (Get-Date)) {
            throw 'Windows 签名需要一份有效且包含私钥的代码签名证书'
        }
        $windows = @{
            certificateThumbprint = $certificate.Thumbprint
            digestAlgorithm = 'sha256'
            timestampUrl = 'http://timestamp.digicert.com'
            tsp = $true
        }
    }
    $env:WINDOWS_CERTIFICATE = $null
    $env:WINDOWS_CERTIFICATE_PASSWORD = $null
    $config = Join-Path $env:RUNNER_TEMP 'qp-windows-sign.json'
    @{ bundle = @{ windows = $windows } } | ConvertTo-Json -Depth 8 |
        Set-Content -LiteralPath $config -Encoding utf8NoBOM
    pnpm --filter @questpilot/desktop exec tauri bundle --bundles nsis --ci --config $config
    if ($LASTEXITCODE -ne 0) { throw 'Windows 签名打包失败' }

    $version = (Get-Content -LiteralPath package.json -Raw -Encoding utf8 | ConvertFrom-Json).version
    $installer = "target/release/bundle/nsis/QuestPilot_${version}_x64-setup.exe"
    foreach ($binary in @('target/release/questpilot-tauri.exe', $installer)) {
        & "$PSScriptRoot/windows_check.ps1" -Program $binary -Version $version -Signature True
    }
} finally {
    if (Test-Path -LiteralPath $certPath) { Remove-Item -LiteralPath $certPath -Force }
    if ($certificate -and $Mode -eq 'pfx') {
        foreach ($item in @($certificate)) {
            if ($item.HasPrivateKey) { Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($item.Thumbprint)" -DeleteKey }
        }
    }
}

[CmdletBinding()]
param(
    [Parameter(Mandatory, ParameterSetName = 'Binary')][string] $Program,
    [Parameter(Mandatory, ParameterSetName = 'Binary')][string] $Version,
    [Parameter(Mandatory, ParameterSetName = 'Binary')][ValidateSet('True', 'False')][string] $Signature,
    [Parameter(Mandatory, ParameterSetName = 'Window')][int] $ProcessId
)

$ErrorActionPreference = 'Stop'
if ($PSCmdlet.ParameterSetName -eq 'Binary') {
    $info = (Get-Item -LiteralPath $Program).VersionInfo
    if ($info.ProductVersion -cne $Version) {
        throw "安装后的程序版本不符，应为 $Version，实际为 $($info.ProductVersion)"
    }
    if ($Signature -eq 'True') {
        $sign = Get-AuthenticodeSignature -LiteralPath $Program
        if ($sign.Status -ne 'Valid' -or !$sign.TimeStamperCertificate) {
            throw '安装后的主程序缺少有效的 Authenticode 签名或时间戳'
        }
    }
    return
}

if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw '窗口验收仅在 GitHub 托管的临时系统上运行'
}
$process = Get-Process -Id $ProcessId
if ($process.ProcessName -ne 'questpilot-tauri' -or !$process.Path.StartsWith(
    [IO.Path]::GetFullPath($env:RUNNER_TEMP).TrimEnd('\') + '\',
    [StringComparison]::OrdinalIgnoreCase
)) {
    throw '不是本次临时安装的程序'
}
$deadline = [DateTime]::UtcNow.AddSeconds(70)
do {
    $process.Refresh()
    if ($process.HasExited) { throw "窗口出现前程序退出 $($process.ExitCode)" }
    if ($process.MainWindowTitle -match '启动失败') { throw '数据库初始化失败' }
    if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -match 'QuestPilot' -and $process.Responding) {
        # 等待 WebView 初始化，短暂出现后退出的窗口不能视为启动成功。
        Start-Sleep -Seconds 3
        $process.Refresh()
        if ($process.HasExited -or !$process.Responding -or !$process.CloseMainWindow()) {
            throw '主窗口无法正常关闭'
        }
        return
    }
    Start-Sleep -Milliseconds 250
} while ([DateTime]::UtcNow -lt $deadline)
throw '没有出现可响应的 QuestPilot 主窗口'

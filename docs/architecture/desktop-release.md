# QuestPilot 2.0 双平台发布

维护者可以在 Windows 推送分支并观察 GitHub Actions。Windows x64 使用 NSIS，Apple 芯片 Mac 使用 DMG。Mac 构建由 GitHub 的 [macOS 托管执行器](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) 完成。当前未提供 Intel Mac 构建。

## 升级与恢复

1. 关闭正在写入题库的其他实例。升级前先备份整个应用数据目录。Windows 使用 `%APPDATA%\com.questpilot.desktop`，macOS 使用 `~/Library/Application Support/com.questpilot.desktop`。如仍有 WAL 文件，请与同一时间点的数据库一起保留。
2. 1.9.1 用户手动安装对应平台的新版本。2.0 预览版可在「系统设置 → 外观」手动检查更新。Windows 按向导安装。Mac 打开 DMG，退出正在使用的旧版，用新应用替换「应用程序」中的原副本。
3. 首次打开 1.9.1 的数据库时，程序在 `backups/pre-v2-*.db` 写入独立快照。改表、建表、复制记录和外键检查在同一事务中完成。失败后先排除磁盘空间、文件权限或其他实例占用等问题，再重新启动。
4. 较早预览版若在旧表改名后中断，升级器会识别保留下来的旧表。新库为空时可自动续迁。若新旧表均有用户记录，程序会停止并报告冲突。请保留数据库和全部备份，分别核对两个版本中的新增记录，避免直接覆盖。
5. 如需人工恢复，请先完全退出应用，保留当前目录的独立副本。用隔离的空白测试账户，将选定快照的副本命名为 `questpilot.db`，单独放进该账户的空数据目录，确认没有其他版本遗留的 WAL 文件。核对题库、题目、错题、练习和对话，重启后再次检查。确认数据可用再决定是否替换原库。旧版快照可能含历史明文设置，应像原始题库一样保密，切勿上传至公开 Issue。
6. 数据库快照仅覆盖 SQLite 内容。外部图片、附件文件和系统凭据需单独保留。迁移到其他账户或设备后可能需要重新填写 API 密钥。

## 在 Windows 发起双平台验收

- [CI](../../.github/workflows/ci.yml) 运行 Windows、macOS 原生 Rust 检查以及前端和浏览器测试。真实凭据读写用例仅在托管执行器中使用临时账户名和合成值。
- [Desktop package checks](../../.github/workflows/desktop-packages.yml) 接受手动触发，也在 `release/**` 和 `fix/*-release-readiness` 分支有非文档改动时触发。候选包仅作为短期工作流产物保存，Windows 包未签名，Mac 包仅有临时签名。这个入口没有发布权限。
- [原生验收工作流](../../.github/workflows/native-build.yml) 将构建与安装分到不同机器。执行器用固定 SHA-256 核对历史版本，再运行安装包。每个场景都检查主窗口、退出和二次启动。升级用例使用[合成数据库](../../crates/qp-store/tests/fixtures/v1_9_1.sql)，会检查题库、题目、练习、错题、对话、升级记录和快照。

| 平台 | 全新安装 | 从 1.9.1 升级 | 从 beta.4 升级 |
| --- | --- | --- | --- |
| Windows x64 | NSIS | NSIS 原位置升级 | NSIS 原位置升级 |
| macOS arm64 | 挂载 DMG 并复制应用 | 替换应用包 | beta.4 无 Mac 包 |

验收使用真实程序和安装包，窗口验证不会点击用户的安装向导。正式发布后仍应核对真实客户端的在线发现、下载、安装提示和升级结果。浏览器测试和自动安装无法代替所有[人工体验检查](tauri-release-manual-checklist.md)。

## 2.0.0 的分发方式

本次开源发行使用未签名的 Windows x64 安装包和仅做临时签名的 Apple 芯片 Mac 安装包。Mac 包未经过 Apple 公证。系统可能提示未知发布者或阻止打开。请从[项目发布页](https://github.com/Congmoow/QuestPilot/releases)下载，核对文件名和 `SHA256SUMS.txt`。校验值可用来检查文件内容，不能证明发布者身份。

在下载目录中运行对应命令，将输出与校验清单中的同名文件比对。如不一致，请停止安装。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\QuestPilot_2.0.0_x64-setup.exe
```

```sh
shasum -a 256 QuestPilot_2.0.0_aarch64.dmg
```

[发布工作流](../../.github/workflows/release.yml)的 `UNSIGNED_STABLE_TAG` 只允许完整匹配的正式标签使用这条路径，当前为 `v2.0.0`。后续版本仍默认校验签名配置。如需继续未签名分发，请在对应版本的代码评审中明确设置该标签。删除或清空该项即可恢复所有正式版本的签名要求。

## 签名凭据

启用正式签名时，在仓库 **Settings → Secrets and variables → Actions** 配置。证书和密码只放在 [Secrets](https://github.com/Congmoow/QuestPilot/settings/secrets/actions)，不要写入脚本、聊天、Issue、日志或 Git。以下变量名与工作流完全对应。

### Windows 二选一

**Microsoft Artifact Signing** 适合没有可导出私钥的维护者。按[微软开户及身份验证说明](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart)配置公共信任签名配置文件，确认地区和账户符合条件。为应用注册设置 [GitHub OIDC 联合身份](https://docs.github.com/en/actions/how-tos/secure-your-work/security-harden-deployments/oidc-in-azure)，限制到本仓库的 `main` 和计划发布的具体标签。仅授予目标签名配置文件所需的签名角色。将以下项目放入 [Variables](https://github.com/Congmoow/QuestPilot/settings/variables/actions)。

| 名称 | 值 |
| --- | --- |
| `AZURE_CLIENT_ID`、`AZURE_TENANT_ID` | 应用注册的客户端和租户 ID |
| `SIGNING_ENDPOINT` | 所在区域的签名服务 HTTPS 地址，主机以 `.codesigning.azure.net` 结尾 |
| `SIGNING_ACCOUNT`、`SIGNING_PROFILE` | Artifact Signing 账户名称和证书配置文件名称 |

构建使用 [Microsoft 官方 SignTool 集成](https://learn.microsoft.com/en-us/azure/artifact-signing/how-to-signing-integrations)，固定客户端版本与下载摘要。无需长期 Azure 客户端密码。

**已有可导出的受信代码签名证书** 可配置 `WINDOWS_CERTIFICATE`（带私钥的 PFX 文件的 Base64）及 `WINDOWS_CERTIFICATE_PASSWORD` 两项 Secrets。请遵守证书提供方的密钥存储要求，硬件或托管密钥请使用相应服务。两套均完整时优先云签名。工作流会核验主程序和安装包的 Authenticode 签名、时间戳，并在安装后重新检查主程序。

### Apple 芯片 Mac

由开发团队的账户持有人准备 [Developer ID Application 证书](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/)。已有可用 P12 时可以全程从 Windows 配置。首次制证和导出可以使用可信的 Mac 或专用云 Mac。按 [Tauri 签名与公证文档](https://v2.tauri.app/distribute/sign/macos/) 配置下列 Secrets。

| 名称 | 值 |
| --- | --- |
| `APPLE_CERTIFICATE` | 包含匹配私钥的 Developer ID Application P12 的 Base64 |
| `APPLE_CERTIFICATE_PASSWORD` | 导出 P12 使用的密码 |
| `APPLE_ID`、`APPLE_TEAM_ID` | 公证账号及开发团队 ID |
| `APPLE_PASSWORD` | Apple 为公证生成的应用专用密码，请勿使用登录密码 |

工作流在临时钥匙串中匹配团队身份，签名并公证应用和最终 DMG，校验装订票据。安装验收在另一台 Mac 执行器上核验应用签名、票据和 Gatekeeper 评估结果。

## 正式发布

1. 在候选分支完成上述自动化和人工验收。准备正式版本时，将根包、桌面包、绑定包、Tauri 配置、Cargo 工作区和锁文件以及设置与浏览器预览中的版本更新为 `2.0.0`，核对变更并合入 `main`。
2. 如需再次演练，在 `main` 手动运行 [Build and Release](../../.github/workflows/release.yml)，**标签留空**。工作流按当前版本的策略执行 CI、打包和双平台安装验收，不创建标签或 GitHub Release。启用签名的版本还须验证凭据、签名和公证，任何一步失败都会中止。
3. 在通过验收的同一 `main` 提交上推送附注标签 `v2.0.0`。工作流再次核验来源、版本、签名策略和安装。手动指定标签时也只接受已存在且与当前提交一致的标签。
4. 发布任务先创建草稿。Windows 安装包、Mac 镜像和 `SHA256SUMS.txt` 的名称、大小和 GitHub 摘要必须与构建结果一致。再次检查标签和主分支指向后才公开。检查失败时请检查草稿与日志，避免覆盖既有发行版或移动已发布标签。
5. 带预发布标识的标签只会生成预览版。常规候选分支验证无需推送标签。未签名的正式版与预览版都会在发行说明中标注实际签名状态。

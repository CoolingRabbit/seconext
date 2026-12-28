# SecoNext

## 软件是做什么的

SecoNext 是一款专注**华为 SSL VPN** 的原生 macOS 客户端，使用 **Rust + GPUI** 编写，采用 macOS 原生毛玻璃背景并**自动跟随系统的亮色 / 暗色外观**。用来替代因 kext 内核扩展和 x86_64 架构而无法在现代 Apple Silicon Mac 上运行的旧版 SecoClient。

- **协议支持**：仅华为 SVN / USG SSL VPN（SecoClient / UniVPN NEM 协议），支持 Legacy 与 V1 两代协议、TCP/UDP 数据面以及二次验证码（MFA）。
- **唯一工作模式：无感系统代理（免 root、免 TUN）**：自动接管系统 HTTP/HTTPS/SOCKS 代理，内网网段走加密隧道、其余公网自动直连；断开、退出或异常退出后重启都会还原原设置。系统代理状态读取使用原生 `SystemConfiguration` 接口，写入调用 macOS 自带 `networksetup`（macOS 仅允许 root 或 Apple 私有签名工具直接写持久化代理库，FlClash 同样调用 `networksetup`）。
- **两步引导新建连接**：填配置名称和远程网关 → 点「下一步」自动识别协议代际与证书信任并应用 → 填用户名和密码 → 完成。
- **凭据本机保存，不用钥匙串**：用户名保存在 `profiles.json`，密码单独保存在 `~/.config/seco-next/credentials.json`（文件权限 `0600`、目录权限 `0700`）；导入/导出配置均**不包含用户名和密码**。
- **FlClash 式侧边导航与极简主页**：无标题栏品牌 Logo，左侧竖向导航栏直达「主页 / 配置 / 日志 / 关于」（跟随系统亮/暗色）。主页展示连接状态、分配的虚拟 IP、运行时长和圆底连接钮，以及实时上下行速率、网关延迟、累计总流量、60 秒速率走势图和隧道状态摘要（协议代际、内网 DNS、分流规则条数）；「配置」页卡片可切换当前连接、一键连接或进入「高级配置」调整端口、网段、代际、证书等参数。
- **代理加固**：普通 HTTP 转发自动剥离 `Proxy-Connection` / `Keep-Alive` 等逐跳头并向上游发送 `Connection: close`（WebSocket `Upgrade` 正常透传），带连接/响应超时、并发清理和防自连环路保护；SOCKS5 UDP ASSOCIATE 明确拒绝以便客户端立即回退 TCP。

![主界面预览](docs/screenshots/dashboard.png)

## 怎么用

### 1. 构建与安装（macOS Apple Silicon）

也可以从本仓库的 [GitHub Releases](https://github.com/CoolingRabbit/seconext/releases) 下载预编译的 DMG / ZIP 发行包（Apple Silicon，ad-hoc 签名首次打开如遇拦截见下文说明）。

环境只需 Command Line Tools 和 Rust 工具链（无需完整 Xcode，也无需 Swift：图标由纯 Rust 工具生成，界面着色器运行时编译）：

```bash
export PATH="$HOME/.cargo/bin:$PATH"
./scripts/build-app.sh

# 安装到应用程序目录（ad-hoc 本地签名，本机编译可直接打开）
rm -rf /Applications/SecoNext.app
cp -R build/SecoNext.app /Applications/
xattr -cr /Applications/SecoNext.app
open /Applications/SecoNext.app
```

要本地生成 DMG、ZIP 和 SHA-256 校验清单发行包，运行 `./scripts/build-release.sh`（产物输出到 `build/release/`）。从 Releases 下载的 ad-hoc 签名包若首次打开提示无法验证开发者或应用已损坏，将 `SecoNext.app` 放入 `/Applications` 后执行 `xattr -cr /Applications/SecoNext.app` 再打开即可。

### 2. 桌面界面用法

1. 左侧栏切换到「**配置**」页，点右上角圆形「**+**」（或主页右上角「新建连接」）打开居中的两步引导弹窗：
   - 第 1 步填「配置名称」和「远程网关」（默认端口 `10443`），点「下一步」自动探测代际并处理自签证书指纹，成功自动进入第 2 步；
   - 第 2 步输入用户名和密码，点「完成并保存」。取消弹窗或切换左侧页面不会留下空配置。
2. 回到「主页」，点击右侧**圆底连接钮**连接或断开；也可在「配置」卡片上直接点「连接」。连接后主页显示连接状态、分配的虚拟 IP、运行时长与系统代理生效状态，并实时更新上下行速率、网关往返延迟（TCP RTT）、累计上下行/总流量、最近 60 秒速率走势曲线与隧道状态摘要（实际协商出的 Legacy/V1 代际、内网 DNS 状态、生效网段条数）；需要二次验证码时会弹出输入框。
3. 从 0.5.0 之前的版本升级：原钥匙串密码不会自动迁移，首次连接会自动进入「高级配置」并聚焦密码框，请重输一次后点「保存修改」（此后只读写本地 `0600` 文件，不访问钥匙串）。
4. 切换当前连接在「配置」页点击卡片左侧区域即可（右侧选中对勾表示当前默认连接）；端口、网段、代际、证书、导入导出、删除都在该卡片右侧的「高级配置」中。左侧栏「关于」页只展示协议支持与参考内容、开发者仓库与信息。

### 3. 命令行用法（可选）

核心也提供独立的命令行程序（与 App 同为「无感系统代理」模式，退出自动还原）：

```bash
cd core && cargo build --release
BIN=./target/release/seco-core

# 探测网关证书指纹与协议代际（不发送账号密码）
$BIN probe -g vpn.example.com:10443

# 启动无感系统代理（Ctrl+C 断开并自动还原系统代理）
$BIN connect -g vpn.example.com:10443 -u 用户名 --pin <指纹hex> --listen 127.0.0.1:1080
```

### 4. 运行测试

```bash
cd core && cargo test      # 协议单元测试、模拟网关集成测试与代理加固回归测试
cd ../gui && cargo test    # 本地密码存储权限、导入导出脱敏与输入框测试
```

## 仓库结构

```text
├── core/                        # Rust 华为协议引擎库与 CLI（crate 名 seco-core）
│   ├── src/                     # 帧/加密/TLS/会话/用户态协议栈/规则分流代理/系统代理管理
│   ├── tests/                   # 模拟网关集成测试与代理加固回归测试
│   └── examples/mock_gw.rs      # 本地模拟华为 SVN 网关（测试与联调用）
├── gui/                         # GPUI 桌面客户端（crate 名 seco-gui）
│   └── src/                     # main.rs 现代自适应界面与引导卡、bridge.rs 桥接与本机凭据存储、text_input.rs 输入框
├── tools/
│   └── icon-gen/                # 纯 Rust App 图标生成器（tiny-skia 矢量绘制并输出 iconset/PNG）
├── scripts/
│   ├── build-app.sh             # 一键编译 release（含路径脱敏与 strip）、调用 Rust 图标工具、组装签名 .app
│   └── build-release.sh         # 生成 DMG、ZIP 与 SHA-256 校验清单发行包（输出至 build/release/）
├── docs/                        # 协议技术参考笔记与 README 预览图
├── dev-log.md                   # 开发日志（遵循 Model / Harness 记录规范）
├── THIRD_PARTY_NOTICES.md       # 第三方参考与开源许可说明
└── LICENSE                      # MIT 许可证
```

# SecoNext 开发日志

## 2026-12-31 · 将日志环境记录放入代码块

```
- Model：Kimi K3.2 Flash · thinking_effort=40
- Harness：Kimi Chat 云端沙箱
```

- 将各条目已有的 Model、Harness 两行记录统一放进代码块，已记录的环境值保持不变。
- 本次只调整环境记录排版，不改写历史条目正文与原有先后顺序。

## 2026-12-31 · 规范开发日志环境记录格式

```
- Model：Kimi K3.2 Flash · thinking_effort=40
- Harness：Kimi Chat 云端沙箱
```

- 压缩汇总条目原有的 Model/Harness（`Kimi K3.2 Flash · High` / `Kimi Code Desktop 1.8.1`）保留为该汇总条目自身的记录，不外推为各压缩子阶段共同的环境，也不拆写无依据的子阶段环境。
- 汇总条目正文与整理说明保持原样；后续新增日志在文件一级标题正下方新增带 `Model`、`Harness` 的独立条目。

## 开发历程压缩汇总（2026-12-25 至 2026-12-28）

```
- Model：Kimi K3.2 Flash · High
- Harness：Kimi Code Desktop 1.8.1
```

本文件由项目早期多次分段开发日志合并压缩而成（历史分段细节可在本地保留的 Git 历史备份中查阅）。当前仓库为新建立的私有仓库 `https://github.com/CoolingRabbit/seconext`，采用全新初始提交，不携带早期提交历史；软件版本 `0.6.1`，MIT 许可证。项目定位已收敛为：**仅支持华为 SSL VPN、仅保留「无感系统代理」一种工作模式**的原生 macOS 客户端（Rust + GPUI），替代在 Apple Silicon 上因 kext 与 x86_64 架构无法运行的旧版华为 SecoClient 7.0.2.26。

### 关键阶段与结论汇总

1. **安装包逆向与协议分析（2026-12-25）**
   - 旧版 `secoclient-macosx-7.0.2.26.tar` 为纯 x86_64 Qt 5.5.1 应用，依赖内核扩展 `net.sf.tuntaposx.tun`，在现代 Apple Silicon macOS 上无法运行；解包、二进制与手册分析均未将原包、解包产物或原始手册正文提交进 Git（`.gitignore` 排除）。
   - 核心协议为华为 SVN / USG NEM（与后继 UniVPN 同源，验证帧魔数 `0xC192A4D6`/`0xFEFCEFBE`、认证响应 `0xF0F0F0F0` 等常量），仅针对 SSL VPN（NEM）重构。
2. **Rust 协议引擎与本地模拟网关（0.1–0.2）**
   - 选用 Rust（`tokio` + `rustls` + `smoltcp` 用户态 TCP/IP 栈）实现 Legacy 与 V1 两代协议、TCP 与 UDP（模式 3）隧道、V1 GCM 加密与二次验证码（MFA）、自签证书 `pin-sha256` 固定与企业自定义 CA。
   - 编写本地模拟网关（`core/examples/mock_gw.rs`）与端到端集成测试，验证 Legacy TCP/UDP、V1 MFA GCM 隧道回环、错误密码/指纹拒绝、TLS 1.2 默认与 TLS 1.3 可选。客户端指纹对齐官方 macOS SecoClient（真实物理网卡 MAC、`OS=Mac64`、握手版本字段、默认最高 TLS 1.2）。
3. **GPUI 界面初版与交互修复（0.2–0.3.1）**
   - 选用 GPUI（`runtime_shaders` 模式，无需完整 Xcode/Metal 离线着色器编译）实现原生毛玻璃界面、矢量图标与二级设置页；修复 GPUI 字体显示与自绘输入框中文/emoji 退格越界崩溃问题（`text_input.rs` 增加偏移区间清洗与单元测试）。
   - 真机连接实测通过（Legacy 代际、非默认端口网关登录成功，分配虚拟 IP 与内网 DNS）；诊断明确本地代理模式下仅配置了代理的应用流量走隧道（ICMP `ping` 不走 SOCKS/HTTP 代理，内网直连路由默认不变属预期）。
4. **无感系统代理模式与分流加固（0.4.0）**
   - 新增 `core/src/sysproxy.rs`（按默认路由接口映射网络服务、保存原系统代理快照到 `0600` 备份文件、断开/退出自动严格还原），规则分流（全隧道 > 手填自定义网段 > 网关 `REQVIP` 下发路由 > 兜底 `0.0.0.0/0`）；内网走隧道、公网本机直连；本地域名解析命中网段走隧道，本地解析失败回退隧道 DNS。
5. **协议与模式收敛、去钥匙串与向导化界面（0.5.0）**
   - Safari 访问内网群晖 DSM 出现「不断刷新」根因查明：并非隧道或请求不通，而是 WebContent 渲染进程冷缓存首屏并发下内存涨至 3.6–4.3 GB 触发内存压力被系统回收后自动重载。针对性加固普通 HTTP 代理：剥离 `Proxy-Connection`/`Keep-Alive` 等逐跳头并向上游发 `Connection: close`（WebSocket Upgrade 单独透传）、连接/写/响应超时、防自连环路保护、SOCKS5 UDP ASSOCIATE 立即拒绝回退 TCP；32 路并发回归测试通过。
   - 收敛为仅华为协议（删除 OpenConnect/Fortinet 预留）与仅无感系统代理（删除 utun 全局 VPN、本地白名单模式及相关子进程提权代码），精简 CLI 为 `probe` 与 `connect`。
   - 按主人要求弃用系统钥匙串并移除 `keyring` 依赖：密码单独存入 `~/.config/seco-next/credentials.json`（文件 `0600`、目录 `0700`、原子写入），配置文件与导入导出 JSON 均不含账密；实现两步引导新建卡片（自动探测代际与自签证书指纹并应用）、极简主页与高级配置分离、系统亮/暗色实时跟随与关于页。
6. **FlClash 风格导航重构与原生系统代理读取（0.5.1–0.6.0）**
   - 对标本机 FlClash 桌面布局：移除标题栏品牌 Logo，改左侧贯穿竖向导航栏（选中胶囊 + 蓝色竖条），右侧大标题页头 + 卡片网格；新增「配置」卡片页（蓝勾选中、并列独立的连接/高级配置按钮、唯一按钮 id）、模态新建引导弹窗；「关于」页精简为仅「协议支持与参考内容」「开发者仓库与信息」两块。
   - 纯 Rust 图标生成器（`tools/icon-gen/`，基于 `tiny-skia`）替代 Swift 脚本；系统代理读取改用原生 `SystemConfiguration`（`SCDynamicStore` 主服务 + `SCNetworkProtocol` 读取快照，移除 `/sbin/route` 与所有 `networksetup -get*` 查询子进程）。实测确认第三方 ad-hoc 软件直接写持久化代理被系统拒绝（`SCError 1003`），故写入保留系统自带 `networksetup`（与 FlClash 相同机制），保留备份防二次覆盖保护并通过真机严格相等往返测试。修复交通灯与侧栏分割线重叠（分割线下移至 `58pt` 以下绘制并经像素扫描验证）。
7. **主页运行指标卡与走势曲线（0.6.0–0.6.1）**
   - 主页新增「实时速率」「网关延迟」「累计总流量」三卡（网关延迟为每 3 秒对 VPN 网关的 TCP 往返 RTT 测量，附延迟测试单元测试）；随后增加「速率走势」60 秒双折线曲线卡（蓝下载、青上传、峰值标注）与「隧道状态摘要」卡（实际协商代际由 `TunnelHandle.generation` 正式透出、内网 DNS 状态点、分流网段条数而不暴露具体网段）。
   - 使用本地模拟网关完整跑通「引导识别 → 本地凭据保存 → 真连接 → 隧道内网域名打流量 → 断开还原 → 删除测试项」闭环：实测连接显示虚拟 IP、`1 ms` 网关延迟、Legacy、DNS 已就绪、2 条网段；脉冲流量下上下行速率实时变化、累计流量增长、曲线呈现起伏波形；测试后清理全部模拟配置、密码条目与模拟进程，验证断开自动还原系统代理。
8. **发行打包与构建脱敏（0.6.1）**
   - 新增 `scripts/build-release.sh`：输出带 `Applications` 链接的 UDZO DMG、`ditto` ZIP 与 `SHA256SUMS.txt`（已在本机通过 DMG 挂载和 ZIP 解包后的 `codesign` 验证及 SHA-256 校验）。
   - 构建脱敏：`scripts/build-app.sh` 通过 `RUSTC` 包装脚本注入 `--remap-path-prefix`（兼容路径空格）并配合 release `strip = true`，消除二进制内嵌的本机用户名与编译绝对路径（构建期不改动 Git 仓库敏感信息）；最终本地验证二进制中用户名、工作区路径、既有配置名称、网关 IP、证书指纹出现次数均为 0。

### 历史记录整理说明（2026-12-28）
- 早期追加日志曾使用非原子读写同一文件的写法导致部分旧段落被覆盖，后已从 Git 历史完整找回并核对无缺失；随后按本次要求合并压缩为单份汇总记录。
- 全新私有仓库 `https://github.com/CoolingRabbit/seconext` 以单次初始提交建立；本地旧 Git 历史已做备份留存于项目 `build/`（已被 `.gitignore` 忽略）目录下。

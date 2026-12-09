# auto-upgrade-ftp

> FTP 自动升级程序 v2.0 —— 基于 Rust + egui 的 Windows 桌面升级器（32 位 x86，兼容 Windows 7）

[![Version](https://img.shields.io/badge/version-2.0.0-blue.svg)](Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows%207%2B-lightgrey.svg)](#系统要求)
[![License](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

`upgrade.exe` 是一个单文件、零依赖的 Windows 客户端升级工具：双击运行后连接 FTP 服务器，递归比对 `/update` 目录与本地文件，自动下载缺失或更新的文件，写入下载记录，并启动目标程序。

---

## 功能特性

- **按文件增量同步**：递归列出 FTP `/update` 目录，只下载本地缺失或服务器已更新的文件。
- **零外部依赖**：CRT 静态链接，无需安装 Visual C++ 运行库，单 exe 即可分发。
- **Windows 7 兼容**：使用 Win7 原生 API 与垫片 DLL 补齐 Win8+ 入口点，Win7 上自动切换深色主题。
- **配置内嵌 exe**：把 FTP 连接信息、启动参数、窗口标题等写入 exe 尾部数据块，运行时自读，不产生额外配置文件。
- **现代化界面**：基于 egui/eframe 的无边框卡片界面，支持浅色 / 深色 / 跟随系统主题。
- **进程占用处理**：目标程序正在运行时，自动请求其关闭（WM_CLOSE，不强杀）后再替换文件。
- **完整日志**：运行日志按天写入 `%LOCALAPPDATA%\upgrade\logs`，业务下载记录写入 exe 同目录 `download.log`。

---

## 工作原理

```
检测 → 比较 → 下载 → 记录 → 运行
```

1. **检测**：读取 exe 内嵌配置，连接 FTP（自动重试 2 次），递归 `LIST` 更新目录。
2. **比较**：与本地文件及 `download.log` 中的下载时间比对（详见[比较规则](#比较规则)）。
3. **下载**：按需下载缺失/更新的文件，保留相对目录结构，界面实时显示进度、速度与剩余时间。
4. **记录**：每个文件下载完成后追加一行到 `download.log`。
5. **运行**：按配置启动目标程序（可设置为无更新时也运行）。

---

## 快速开始

### 系统要求

| 项目 | 要求 |
|---|---|
| 运行环境 | Windows 7 / Windows 10 1803+ / Windows 11（x86 及 64 位 WoW64） |
| 构建环境 | Windows + Rust 工具链（建议 stable），32 位目标 `i686-pc-windows-msvc` |

### 构建

```powershell
rustup target add i686-pc-windows-msvc
cargo build --release --target i686-pc-windows-msvc
```

产物：`target\i686-pc-windows-msvc\release\upgrade.exe`

> 图标与版本资源由 `build.rs` 通过 `assets/app.rc` 编译嵌入。

### 运行

```powershell
upgrade.exe               # 正常流程：检测 → 下载 → 运行
upgrade.exe /config       # 打开配置窗口，配置写入 exe 自身
upgrade.exe /force        # 忽略比较，全部重新下载
```

| 退出码 | 含义 |
|---|---|
| `0` | 成功 |
| `3` | 网络错误 |
| `5` | 下载失败 / 文件被占用 |
| `8` | 用户取消 |

### 分发

1. 在开发机运行 `upgrade.exe /config`，填写 FTP 信息与目标程序并保存。
2. 如需代码签名，**必须在 `/config` 写入之后**执行（写入会改变 exe 内容，导致签名失效）。
3. 将 `upgrade.exe` 复制到客户机主程序目录，双击运行。

**Windows 7 额外要求**：需将以下垫片 DLL 与 exe 放在同一目录（Win10/11 上随附也无副作用）。

| 文件 | 作用 |
|---|---|
| `api-ms-win-core-synch-l1-2-0.dll` | 补齐 `WaitOnAddress` 家族（现代 Rust 运行时使用） |
| `bcryptprimitives.dll` | 补齐 `ProcessPrng`（转发 `RtlGenRandom`） |

若 Win7 提示“找不到入口点”，请确认上述 DLL 与 exe 同目录。

---

## 配置说明

配置以 `magic + len + JSON + crc32` 数据块的形式追加在 exe 末尾，通过 `upgrade.exe /config` 图形界面修改。

| 字段 | 说明 |
|---|---|
| `ftp.host` / `ftp.port` | FTP 地址与端口（默认 21） |
| `ftp.user` / `ftp.password` | FTP 账号（`type=0` 普通 FTP；FTPS 仅预留） |
| `ftp.path` | 更新目录，默认 `/update` |
| `run.exe` | 更新完成后运行的程序；相对路径相对 exe 所在目录，空 = 不运行 |
| `run.args` | 启动参数（支持引号） |
| `run.auto_start` | 检测到更新时自动开始下载（默认 `true`） |
| `run.auto_run` | 更新完成后自动运行目标程序（默认 `true`） |
| `run.run_when_nothing` | 无更新时也运行目标程序（默认 `true`） |
| `ui.title` / `ui.theme` | 窗口标题；主题 `light` / `dark` / `system` |
| `ui.icon_path` | 窗口图标 `.ico` 路径，空 = 使用编译内置图标 |

> ⚠️ **安全提示**：配置写入会改变 exe 内容（代码签名失效）；FTP 密码以明文形式内嵌，任何拿到 exe 的人都可读出。建议为升级账号设置只读权限并限制目录范围。

---

## 比较规则

| 情况 | 结果 |
|---|---|
| 本地不存在该文件 | 下载 |
| 服务器修改时间（MDTM，UTC）> `download.log` 中该文件最后下载时间 + 2s 容差 | 下载 |
| 服务器修改时间 ≤ 下载时间 | 跳过 |
| 本地有文件但日志无记录（手工拷贝） | 下载 |
| 服务器不支持 MDTM | 已存在即跳过（日志 WARN），需 `/force` |

要点：

- 只参考 `download.log` 中的下载时间，**不看本地文件修改时间**。
- 服务器端删除文件，本地**不会**删除。
- 服务器时钟慢于客户端时，刚上传的文件可能被判为旧文件 → 校准服务器时间或使用 `/force`。
- 上传工具若“保留原修改时间”，重传旧文件不会触发更新（预期行为）。

---

## 日志与排错

| 文件 | 位置 | 内容 |
|---|---|---|
| 运行日志 | `%LOCALAPPDATA%\upgrade\logs\upgrade.log.yyyy-MM-dd` | 连接、LIST 结果、每个文件的决策、重试 |
| 业务记录 | exe 同目录 `download.log` | 下载时间、相对路径、字节数、服务器修改时间 |
| 崩溃日志 | `%LOCALAPPDATA%\upgrade\logs\panic.log` | panic 信息 |

常见问题：

- **写入 exe 失败**：目录不可写（如 `Program Files`）→ 以管理员身份运行或更换目录。
- **文件被占用**：提示“xxx 正在使用”→ 关闭相关程序后重试。
- **无法连接**：检查地址、端口与网络策略；程序会自动重试 2 次（间隔 3s）。

更多细节见 [运维手册](docs/运维手册.md)。

---

## 项目结构

```
.
├── assets/                 # 图标与 Windows 资源脚本（app.rc / icon.ico）
├── docs/                   # 运维手册
├── src/
│   ├── main.rs             # 入口：CLI 解析、内嵌配置读取、窗口创建
│   ├── app.rs              # eframe 应用主体与模式切换
│   ├── cli.rs              # /config、/force、/embed-icon、/cleanup-old
│   ├── core/               # 状态、事件、错误、后台工作线程
│   ├── embedded/           # exe 尾部配置块读写与自替换
│   ├── net/                # FTP 连接、目录遍历、下载
│   ├── platform/           # Windows 兼容、窗口、进程、图标、路径
│   ├── sync/               # 比较计划、执行、download.log
│   └── ui/                 # 主界面、配置界面、组件与主题
├── build.rs                # 编译图标/版本资源
├── Cargo.toml
└── docs/运维手册.md
```

---

## 技术栈

| 组件 | 用途 |
|---|---|
| [eframe / egui](https://github.com/emilk/egui) 0.37 | 原生窗口与即时模式 UI |
| [suppaftp](https://crates.io/crates/suppaftp) 13 | FTP 客户端 |
| [clap](https://crates.io/crates/clap) 4 | 命令行参数解析 |
| [serde](https://serde.rs/) / serde_json | 内嵌配置序列化 |
| [crc32fast](https://crates.io/crates/crc32fast) | 配置块完整性校验 |
| [tracing](https://crates.io/crates/tracing) | 文件日志 |
| [windows-sys](https://crates.io/crates/windows-sys) 0.60 | Win32 API 调用 |
| [embed-resource](https://crates.io/crates/embed-resource) | 编译期嵌入图标与版本信息 |

---

## 许可证

本项目采用 [MIT License](LICENSE) 开源。

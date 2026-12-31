<p align="center">
  <a href="https://rexllz.github.io/hifi-curve/?lang=zh">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/otofex-banner-dark.svg">
      <source media="(prefers-color-scheme: light)" srcset="docs/otofex-banner-light.svg">
      <img alt="Otofex" src="docs/otofex-banner-light.svg" width="560">
    </picture>
  </a>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-149674.svg" alt="MIT License"></a>
  <a href="https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0"><img src="https://img.shields.io/badge/release-v0.4.0-e09b3d.svg" alt="Release v0.4.0"></a>
  <a href="#快速上手"><img src="https://img.shields.io/badge/platform-Linux%20%C2%B7%20PipeWire-3b7ea1.svg" alt="Linux PipeWire"></a>
  <a href="#otofex-是什么"><img src="https://img.shields.io/badge/runtime-100%25%20本地%20CPU-2c5f5d.svg" alt="100% 本地 CPU"></a>
  <a href="https://rexllz.github.io/hifi-curve/?lang=zh"><img src="https://img.shields.io/badge/demo-浏览器直接试听-0f9d76.svg" alt="浏览器试听"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="https://rexllz.github.io/hifi-curve/?lang=zh"><strong>打开浏览器试听 ↗</strong></a> · <a href="https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh">盲听试听室 ↗</a> · <a href="https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0">下载 0.4.0 ↓</a>
</p>

---

## Otofex 是什么？

**Otofex**（改名发布前安装包与仓库名仍为 `hifi-curve`）是一款免费开源的 Linux 桌面本地调音面板：**一个面板，调好整台电脑的声音。** 浏览器、游戏、电影和音乐软件共享同一套设置，系统里依然选中你平常的耳机。

- **全机共享、零延迟热切 EQ** — 内置本地 [AutoEq](data/README.md) 耳机匹配库、9 套预设（*Default*、*Flat*、*Warm*、*Vocal*、*Dialogue*、*Bass boost*、*Soft treble*、*V-shape*、*Open-ear*）与五段实时滑块。边播边切在 **20 毫秒**内平滑过渡，**0 ms** 额外缓冲，不断流、不重连。
- **可选 Air / Air+ / Film 三档补高频** — 面板上方一键选择 **Air**（Classic 经典模型，5 ms）、**Air+**（Air 2 自适应模型，5 ms）或可选 **Film**（90.33 ms），再点当前挡位即关。**对低码率 MP3 与部分 AAC 音源效果最明显**；高码率 AAC 160 与 Opus 96 基本不干预。
- **安装默认关闭、懂避让、纯本地运行** — 首次安装默认保持系统直连，不加开机自启。纯 CPU 本地运算、零显卡要求、零云端上传、不碰麦克风；语音通话、蓝牙免提、环绕声或多软件混播时自动暂停补高频并如实显示状态。

### 日常对比

| 日常场景 | **Otofex（免费 · MIT）** | 逐个软件调音 | 传统复杂音效插件 |
| --- | --- | --- | --- |
| 全电脑统一调音 | **一个面板管所有软件，耳机选择不变，20 ms 零延迟切换** | 游戏、浏览器、播放器各自独立，很多软件没 EQ | 需手连虚拟节点或折腾几十个参数，切换易断流 |
| 低码率 MP3 与 AAC | **按需开启 Air / Air+（5 ms），低码率最明显；高码率 AAC/Opus 几乎不干预** | 只能拉高现有频段，截断的高频拉不回来 | 固定激励器容易把本来清晰的歌推刺耳 |
| 通话、游戏与多软件混播 | **自动暂停 Air 并保留 0 ms EQ，蓝牙通话/环绕声自动直连** | 需手动开关 | 容易常驻生效，导致语音发刺或增加延迟 |
| 隐私与可控性 | **安装默认关闭，纯本地 CPU 零联网，随时一键恢复直连** | 取决于各软件账号与平台 | 部分商业软件需付费或常驻重型后台 |

---

## 安装之前，先用浏览器试听

- **[5 秒真实压缩对比页](https://rexllz.github.io/hifi-curve/?lang=zh)** — 对比真实 MP3 64 kb/s、AAC 96 kb/s、Opus 96 kb/s 与 10 kHz 截频（响度严格对齐；Opus 96 kb/s 片段上 Air+ 参与度为 0%）。
- **[离线盲听试听室](https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh)** — 载入你熟悉的歌，在浏览器离线完成 6 轮盲选与 12 轮 ABX 测试。

<p align="center">
  <a href="docs/controls.md">
    <img src="docs/control.png" alt="本地桌面控制面板实拍截图，展示当前耳机、Air / Air+ / Film 三档选择、EQ 与高采样率开关、可展开的 Demo 试听和五段均衡器" width="680">
  </a>
</p>

*截自当前最新桌面面板（改名发布前标题仍显示 Hi-Fi Curve）。*

---

## 挡位速览

| 使用场景 | 推荐设置 | 48 kHz 下额外延迟 |
| --- | --- | ---: |
| 语音通话或保持原样 | 全部关闭（*首次安装默认状态*） | 0 ms |
| 竞技游戏、乐器练习或高码率流媒体 | **仅开 EQ** | 0 ms |
| 日常听歌与低码率 MP3 / AAC | **EQ + Air+**（或 **Air**） | 5 ms |
| 专心对比熟悉的专辑或电影 | 可选 **[Film 模式](https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh&compare=film)** | 90.33 ms |

> **实测数据与已知边界**：在独立测试集的 855 个受损样本（57 段有足够高频的录音 × 15 种受损版本）中，Air+ 的 12–20 kHz 频谱误差改善主要集中在 **MP3 64 kb/s（+9.48 个百分点）** 和 **AAC 96 kb/s（+3.53 个百分点）**，而 **AAC 160 kb/s（−0.25）** 与 **Opus 96 kb/s（−0.04）** 几乎没有改善。Film 会为所有经过滤镜的应用增加约 90 ms 缓冲，打游戏请选回 Air / Air+ 或只开 EQ，看视频请留意口型；若人声齿音发尖，关掉 Air 保留 EQ 即可。完整数据见 [docs/adaptive.md](docs/adaptive.md)。

---

## 快速上手

适用于带 PipeWire、WirePlumber、双声道输出、systemd 用户服务、`wpctl` 与 `xdg-open` 的 Linux 桌面。纯 CPU 运行，无需显卡、账号或额外下载模型。（*改名发布前安装包与命令仍为 `hifi-curve` / `hifi-control`。*）

**Linux x86-64（glibc 2.43+）** — [下载 0.4.0 预编译包](https://github.com/rexllz/hifi-curve/releases/download/v0.4.0/hifi-curve-0.4.0-linux-x86_64.tar.gz)，按 [校验说明](docs/controls.md#prebuilt-bundle) 核对后，以普通用户在下载目录运行：

```sh
tar -xzf hifi-curve-0.4.0-linux-x86_64.tar.gz &&
./hifi-curve-0.4.0-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

不确定 glibc 版本？运行 `getconf GNU_LIBC_VERSION`。其他发行版请看下方[从源码编译安装](#从源码编译安装)。

1. 保持平常的耳机选中并播放熟悉的声音（首次安装默认关闭处理，也不开启登录自启）。
2. 打开 **EQ** 体验自动 [AutoEq](data/README.md) 匹配或切换 **Warm / Vocal / Dialogue**（**Flat** 归零对照）。
3. 低码率音源想试补高频，可直接点面板上方的 **Air / Air+ / Film**（再点当前挡位即关），或展开 **Demo** 用内置片段对比。
4. **随时一键恢复系统直连**：关掉面板里的开关，或运行：

```sh
~/.local/bin/hifi-control off
```

---

## 从源码编译安装

需要当前稳定版 Rust 工具链、Git、`pkg-config`、`libclang`、PipeWire 与 SPA 开发头文件，以及 PipeWire `filter-chain` / LADSPA 支持和 WirePlumber 智能滤镜。

- **Debian / Ubuntu：** `pkg-config libclang-dev libpipewire-0.3-dev libspa-0.2-dev`
- **Arch / CachyOS：** `pkgconf clang pipewire`

```sh
git clone --depth 1 https://github.com/rexllz/hifi-curve.git &&
cd hifi-curve &&
./install.sh &&
~/.local/bin/hifi-control web
```

想先不安装直接前台试跑？参见[前台运行说明](docs/controls.md#foreground-playback)，随时 `Ctrl+C` 退出。

---

## 常见问题排查

| 现象 | 排查方式 |
| --- | --- |
| 听不出变化 | 播放时运行 `~/.local/bin/hifi-curve status`。独占硬件或手动直连设备的音频流会绕过滤镜。 |
| Air 显示正在等待 | 确保当前只有一路双声道播放。多软件混播、通话或路径不明确时 Air 会自动暂停，EQ 继续工作。 |
| 蓝牙耳机突然发闷 | 检查是否切入了[蓝牙通话模式](docs/controls.md#when-bluetooth-sounds-like-a-phone-call)，通话后切回立体声即可。 |
| 顶栏出现峰值警告（`!`） | 降低 EQ 提升幅度或先试 **Flat**。新版会话 EQ 不做固定音量衰减。 |

---

## 文档与开源协议

- [完整控制手册、快捷键与卸载](docs/controls.md) · [Noctalia 与 Niri 集成](docs/controls.md#noctalia-and-niri)
- [独立测试数据与已知边界](docs/adaptive.md) · [系统集成与稳定性测试](docs/integration.md)
- [离线浏览器试听室](docs/browser.md) · [模型训练](training/README.md) · [隐私与安全说明](SECURITY.md)

代码与原创[模型权重](model/README.md)均采用 [MIT 协议](LICENSE) 开源。第三方许可详见 [THIRD_PARTY.txt](THIRD_PARTY.txt)，AutoEq 协议见 [data/AutoEq-LICENSE.txt](data/AutoEq-LICENSE.txt)，试听曲目致谢见 [control/assets/README.md](control/assets/README.md)。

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
  <a href="#为什么选择-otofex"><img src="https://img.shields.io/badge/runtime-100%25%20本地%20CPU-2c5f5d.svg" alt="100% 本地 CPU"></a>
  <a href="https://rexllz.github.io/hifi-curve/?lang=zh"><img src="https://img.shields.io/badge/demo-浏览器直接试听-0f9d76.svg" alt="浏览器试听"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="https://rexllz.github.io/hifi-curve/?lang=zh"><strong>打开浏览器试听 ↗</strong></a> · <a href="https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh">盲听试听室 ↗</a> · <a href="https://github.com/rexllz/hifi-curve/releases/tag/v0.4.0">下载 0.4.0 ↓</a>
</p>

---

## Otofex 是什么？

**Otofex**（原名 Hi-Fi Curve）是一款面向 Linux 桌面的免费开源音质引擎。它的目标很简单：**让你不用到处找无损音源、不用开高价会员、也不用换耳机，插上手边现有的耳机，日常听歌、看剧、刷视频和打游戏开箱就能变好听。**

网页视频、流媒体音乐和电影为了节省流量往往会经过有损压缩，声音容易发闷、缺少高频空气感。Otofex 不要求你面对几十个专业音频旋钮，而是把整套能力浓缩成桌面控制面板里的**两个直观开关**：

- **EQ（音色塑形）** — 内置本地 [AutoEq](data/README.md) 耳机库，可自动匹配常见耳机，也提供 **Warm、Vocal、Dialogue、Bass boost、Soft treble** 等 9 套预设；边播边切在 20 毫秒内平滑过渡，零延迟、不卡顿。
- **Air 2（高频空气感恢复）** — 实时识别被压缩削掉的高频段，以仅 **5 毫秒**超低延迟温和补回自然的细节与空气感；遇到本身就很通透的录音、语音通话或多软件混播时会自动让路。

---

## 为什么选择 Otofex？

- **不用再苦寻无损音源** — 直接改善你电脑上本来就在播的流媒体音乐、网页视频、电影和游戏。
- **现有耳机开箱升级** — 内置 AutoEq 耳机自动匹配 + 9 套精选音色预设 + 五段实时滑块，不必为了好声音先买一堆外设。
- **一次设置，全电脑所有应用共享** — 浏览器、音乐播放器、游戏和影音软件共用一套本地面板；系统里依然选你平常那副耳机，无需折腾虚拟声卡。
- **零延迟热切音色** — 电影播到一半想突出人声对白，或听歌想多一点温暖低音，点一下 20 ms 丝滑渐变，不重连、无爆音。
- **懂分寸，不乱加刺耳味精** — 语音通话、蓝牙免提通话模式、多声道环绕声、以及多个应用同时出声时自动暂停补高频，状态栏实时如实提示。
- **100% 本地运行，永久免费开源** — 模型内置，普通 CPU 即可安静运行；无需显卡、无需账号、零云端上传、不碰麦克风，随时一键恢复直连。

### 日常体验对比

| 你最关心的体验 | 找无损音源 + 买硬件 | 传统专业音效 / EQ 插件 | **Otofex** |
| --- | --- | --- | --- |
| 刷网页视频、听普通流媒体也能受益 | 需专门找无损资源或开高价会员 | 只能调音色，补不回被切掉的高频 | **开箱生效：EQ 调音色 + Air 2 补高频** |
| 非专业用户上手成本 | 硬件投入高、曲库整理麻烦 | 几十个专业参数与连线图，容易调乱 | **两个开关 + 9 套预设 + 自动匹配耳机** |
| 语音通话、游戏、多软件同时发声 | 需手动切换 | 固定强开，容易让通话发刺或产生延迟 | **自动避让，顶栏实时透明显示当前路径** |
| 电影/游戏播到一半切换预设 | 不适用 | 容易咔嗒声或短暂断流 | **20 ms 平滑过渡，零额外延迟** |
| 隐私、硬件要求与价格 | 硬件费用 + 持续订阅费 | 良莠不齐，部分收费或需登录 | **永久免费开源（MIT），纯本地 CPU，零云端** |

---

## 安装之前，先用自己的耳朵验货

无需下载任何客户端，手机和电脑浏览器打开就能听：

- **[5 秒真实压缩对比页](https://rexllz.github.io/hifi-curve/?lang=zh)** — 直接听同一首歌经过真实 MP3 64 kb/s、AAC 96 kb/s、Opus 96 kb/s 或 10 kHz 截频后的对比，响度严格对齐，绝不靠“拉大音量”骗耳朵。
- **[离线盲听试听室](https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh)** — 拖入一首你最熟悉的歌，在浏览器本地离线完成 6 轮盲选与 12 轮 ABX 测试。

<p align="center">
  <a href="docs/controls.md">
    <img src="docs/control.png" alt="Otofex 本地桌面控制面板截图，展示当前耳机、实时路径状态、独立的 EQ 与 Air 开关、试听按钮和五段均衡器" width="680">
  </a>
</p>

---

## 按场景一键选挡位

| 使用场景 | 推荐设置 | 48 kHz 下额外处理延迟 |
| --- | --- | ---: |
| 语音通话或完全直连 | 两个开关均关闭 | 0 ms |
| 竞技游戏、乐器练习或纯调音色 | **仅开 EQ** | 0 ms |
| 日常听歌、网页视频与常规游戏 | **EQ + Air 2**（推荐主力） | 5 ms |
| 专心品鉴熟悉的专辑或电影 | 可选 **[Film 模式](https://rexllz.github.io/hifi-curve/listening-room.html?lang=zh&compare=film)** | 90.33 ms |

> **坦诚说明物理边界与 Film 模式**：有损压缩已经丢弃的录音信息无法在数学上 100% 复原，Air 2 做的是克制的声学估计，在低码率 MP3/AAC 上收益最明显，在高品质音源上变化极微。Film 会为经过滤镜的所有应用增加约 90 ms 缓冲，打游戏或发现电影口型略慢时请切回 Air 2；若个别曲目人声齿音发尖，关掉 Air 保留 EQ 即可。完整实测与失败案例见 [docs/adaptive.md](docs/adaptive.md)。

---

## 快速上手

适用于带有 PipeWire、WirePlumber、双声道输出、systemd 用户服务、`wpctl` 与 `xdg-open` 的 Linux 桌面。纯 CPU 运行，无需显卡、账号或额外下载模型。（*当前 0.4.0 安装包与命令名暂沿用本仓库的 `hifi-curve` / `hifi-control`。*）

**Linux x86-64（glibc 2.43 及以上）** — [下载 0.4.0 预编译安装包](https://github.com/rexllz/hifi-curve/releases/download/v0.4.0/hifi-curve-0.4.0-linux-x86_64.tar.gz)，按 [校验说明](docs/controls.md#prebuilt-bundle) 核对后，以普通用户在下载目录运行：

```sh
tar -xzf hifi-curve-0.4.0-linux-x86_64.tar.gz &&
./hifi-curve-0.4.0-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

不确定系统的 glibc 版本？运行 `getconf GNU_LIBC_VERSION`。其他 Linux 发行版请看下方[从源码编译安装](#从源码编译安装)。

### 装好后的前 60 秒

1. 以舒适音量播放一首熟悉的歌或视频。首次安装默认关闭所有效果，也不会开启登录自启。
2. 打开 **EQ**，体验自动 [AutoEq](data/README.md) 耳机匹配，或点选 **Warm / Vocal / Dialogue**（**Flat** 可一键归零对照）。
3. 打开 **Air 2** 体验高频空气感恢复，也可以连点面板里的 **Play 10 kHz cut** 从头听对比。
4. **随时一键恢复系统直连**：关掉面板里的两个开关，或运行：

```sh
~/.local/bin/hifi-control off
```

---

## 从源码编译安装

需要当前稳定版 Rust 工具链、Git、`pkg-config`、`libclang`、PipeWire 与 SPA 开发头文件，以及 PipeWire 的 `filter-chain` / LADSPA 支持和 WirePlumber 智能滤镜。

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
| Air 显示正在等待 | 确保当前只有一路双声道播放。多软件同时发声、通话或路径不明确时 Air 会自动暂停，EQ 可继续工作。 |
| 蓝牙耳机突然发闷 | 检查耳机是否切入了[蓝牙通话模式](docs/controls.md#when-bluetooth-sounds-like-a-phone-call)，通话结束后在系统声音设置里切回立体声即可。 |
| 顶栏出现峰值警告（`!`） | 适当降低 EQ 提升幅度或先试 **Flat**。新版会话 EQ 不做固定音量衰减。 |

---

## 文档与开源协议

- [完整控制手册、快捷键与卸载](docs/controls.md) · [Noctalia 与 Niri 集成](docs/controls.md#noctalia-and-niri)
- [独立评测数据与已知限制](docs/adaptive.md) · [系统集成与稳定性测试](docs/integration.md)
- [离线浏览器试听室](docs/browser.md) · [模型训练](training/README.md) · [隐私与安全说明](SECURITY.md)

代码与原创[模型权重](model/README.md)均采用 [MIT 协议](LICENSE) 开源。第三方许可详见 [THIRD_PARTY.txt](THIRD_PARTY.txt)，AutoEq 协议见 [data/AutoEq-LICENSE.txt](data/AutoEq-LICENSE.txt)，试听曲目致谢见 [control/assets/README.md](control/assets/README.md)。

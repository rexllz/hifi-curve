<h1 align="center"><img src="docs/otofex-banner.svg" alt="Otofex" width="100%"></h1>

<p align="center"><b>Linux 全局均衡器。调音色、补高频，最高 192 kHz 输出，所有应用都能用。</b><br>告别音源焦虑，好声音全程离线。补高频是可选的，为低码率音源准备。</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/许可证-MIT-0b76b8" alt="许可证：MIT"></a>
  <a href="https://github.com/rexllz/otofex/releases/tag/v0.4.3"><img src="https://img.shields.io/badge/版本-v0.4.3-2f8f5b" alt="版本 0.4.3"></a>
  <a href="#快速上手"><img src="https://img.shields.io/badge/平台-Linux%20%C2%B7%20PipeWire-3d6f86" alt="平台：使用 PipeWire 的 Linux"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/语言-Rust-c2562d" alt="使用 Rust 编写"></a>
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="https://rexllz.github.io/otofex/?lang=zh">浏览器试听</a> ·
  <a href="#快速上手">安装</a> ·
  <a href="docs/controls.md">操作手册</a> ·
  <a href="docs/adaptive.md">实测数据</a>
</p>

## Otofex 是什么？

Otofex 是一套给 Linux 桌面用的全局均衡器。游戏、音乐和视频都在一个本地面板里调，系统里照常选着你平时用的耳机。

- **一套 EQ，多个应用共用。** 九种预设任选，也可以手动调五个频段。边听边切，预设在 20 毫秒内平滑过渡，EQ 不增加缓冲。
- **自动查找你的耳机。** Otofex 拿已连接设备的名字，在存放于本机的近 6,000 条 [AutoEq](data/README.md) 数据里查找，用上这个型号的温和修正。比如 `WH-1000XM5`，凭蓝牙名字就能找到。耳放不知道插着哪副耳机，这时请自己选预设。你自己调的曲线始终优先。
- **可选的高频增强。** 压缩过的声音听起来发闷时，点选 **Air**、**Air+** 或 **Film**。再点一次就关闭，EQ 保持不变。
- **让有线耳放跑高采样率。** 打开 **High rates**，Otofex 就按设备支持的最高一档去请求：192、176.4、96 或 88.2 kHz，EQ 和 Air+ 也在这个采样率下工作。系统可能拒绝请求，蓝牙保持自己的采样率，单靠提高采样率也不会多出细节。
- **顶栏标记和面板。** 用 [Noctalia](#顶栏面板) 时，一眼就能看到声音此刻经过了哪些处理，点一下就能切换。
- **默认关闭。** 首次安装不启用任何处理，也不开启登录自启。全部在本机 CPU 上运行，不需要账号和显卡，也不使用麦克风。

Otofex 原名 Hi-Fi Curve。已安装的用户可以保留原有设置。命令仍然是 `hifi-curve` 和 `hifi-control`，下载文件也沿用 `hifi-curve` 前缀。

## 先听听看

- **[五秒对比](https://rexllz.github.io/otofex/?lang=zh)**：在相同响度下比较压缩音频、Air+ 和原声，还可以试听九种 EQ 预设。
- **[试听室](https://rexllz.github.io/otofex/listening-room.html?lang=zh)**：离线播放你自己的文件，可以做 6 轮盲选或 12 轮 ABX 测试。

<p align="center">
  <a href="docs/controls.md"><img src="docs/control.png" alt="Otofex 控制面板，显示当前输出、Air / Air+ / Film 按钮、EQ 与高采样率开关、折叠的 Demo 区域和五段均衡器" width="680"></a>
</p>

## 顶栏面板

用 [Noctalia](docs/controls.md#noctalia-and-niri) 的话，音量旁边会显示此刻真正生效的处理，而不只是你打开了什么。点一下就能打开面板，直接切换，也能看到实际输出采样率。

| 标记 | 你听到的是 |
| --- | --- |
| `EQ+A2` | 均衡器和 Air+ 都在工作 |
| `EQ` | 只有均衡器，Air+ 关着或在等待 |
| `Direct` | 直接播放，比如蓝牙通话时 |
| 末尾的 `!` | 提升过头，峰值保护刚刚介入 |

安装时加上 `--noctalia` 就有面板，顶栏标记还需要[在配置里加几行](docs/controls.md#read-the-top-bar-at-a-glance)。

<p align="center">
  <a href="docs/controls.md#noctalia-and-niri"><img src="docs/panel.png" alt="Noctalia 顶栏上的 Otofex 标记和展开的面板，输出设备为 48 kHz，已选 Air+，EQ 已开启" width="360"></a>
</p>

另外：**Auto setup** 一键打开 EQ、Air+ 和高采样率，应用曲线前可以先看[虚线预览](docs/controls.md#session-equalizer)，通话和环绕声不受影响，提升过头时有峰值保护，可以设为[登录时启动](docs/controls.md#start-on-login)，也可以从源码[不安装直接运行](docs/controls.md#foreground-playback)。

## 快速上手

需要使用 PipeWire 和 WirePlumber 0.5 或更高版本的 Linux 桌面、双声道输出、systemd 用户服务、`wpctl` 和 `xdg-open`。安装只写入你的用户目录。

**Linux x86-64，glibc 2.39 或更高**，例如 Debian 13、Ubuntu 26.04、Fedora 43 和 Arch · [下载 0.4.3 安装包](https://github.com/rexllz/otofex/releases/download/v0.4.3/hifi-curve-0.4.3-linux-x86_64.tar.gz)，[校验文件](docs/controls.md#prebuilt-bundle)，然后以普通用户在下载目录运行：

```sh
tar -xzf hifi-curve-0.4.3-linux-x86_64.tar.gz &&
./hifi-curve-0.4.3-linux-x86_64/install.sh --prebuilt &&
~/.local/bin/hifi-control web
```

不确定版本？运行 `getconf GNU_LIBC_VERSION` 和 `wireplumber --version`。Ubuntu 24.04 自带的 WirePlumber 是 0.4，无法使用 Otofex。其他 Linux 系统请[从源码编译](#从源码编译)。

**从旧版升级？** 先关闭已打开的面板。如果在用 Noctalia 面板，请在 `--prebuilt` 后加上 `--noctalia`，一起更新。正在运行的滤镜需要[重新加载](docs/controls.md#source-and-upgrades)。

1. 用舒适的音量播放一段熟悉的声音，确认 **Default output** 下面显示的是你的耳机。
2. 打开 **EQ**，会使用匹配到的耳机曲线或温和的默认曲线。想要更多低音可以试 **Warm**。**Flat** 会把五个频段归零。
3. 点选 **Air+**，展开 **Demo**，按 **Play 10 kHz cut**，从头对比同一段声音。如果人声发尖，关掉它，保留 EQ。

**想恢复直接播放**，关掉两种效果，或运行 `~/.local/bin/hifi-control off`。**想卸载**，在解压后的文件夹或源码目录运行 `./install.sh --uninstall`，设置会保留。[会删除哪些文件](docs/controls.md#remove-the-integration)。

## 该用哪一档

| 用途 | 先试 | 48 kHz 下增加的缓冲 |
| --- | --- | ---: |
| 通话，或保持原样 | 全部关闭 | 0 ms |
| 调整音色，或对时机敏感的游戏 | 只开 EQ | 0 ms |
| 听起来发闷的低码率 MP3 或 AAC | Air+ 或 Air，可搭配 EQ | 5 ms |
| 对比电影和专辑 | [Film](https://rexllz.github.io/otofex/listening-room.html?lang=zh&compare=film) | 90.33 ms |

Film 会延迟所有经过滤镜的声音。如果声音和画面对不上，请切回 Air+。PipeWire 1.6 会把延迟告诉播放器，Debian 13 和 Fedora 43 自带的 1.4 不会。多路声音同时播放或路径不明确时，增强会暂停，EQ 继续工作。耳机处于通话模式时，声音直接播放。

**Air+ 对有些录音有用，对有些没用。** 它只能推测缺失的高频，无法还原原声。我们用 57 段录音的 [855 个受损版本](docs/adaptive.md#final-87-recording-check)做了测试，12–20 kHz 误差的平均变化如下，正数表示更接近原声。

| MP3 64 kb/s | AAC 96 kb/s | AAC 160 kb/s | Opus 96 kb/s |
| ---: | ---: | ---: | ---: |
| +9.48 个百分点 | +3.53 个百分点 | −0.25 个百分点 | −0.04 个百分点 |

如果音源接近后两种，通常只开 EQ 就够了。

## 模型和引擎

- **专为补高频训练的小模型。** Air+ 用一个网络，Film 再加一个，每个 295,384 个参数、1.2 MB。两个都用 202 段 CC0 录音从头训练，方法是拿受损的版本对照原声。权重采用 MIT 许可，录音清单和局限见[模型卡（英文）](model/adaptive/README.md)。
- **用 Rust 写，处理时间很宽裕。** 48 kHz 下，每 128 个采样要在 2.67 毫秒内算完。在 Ryzen 9 9955HX 上，EQ 和 Film 一起开平均 0.03 毫秒，最慢的一次 0.21 毫秒（[原始数据](docs/results/adaptive/film-cpu.csv)）。播放时，处理声音的代码[不申请内存、不加锁、不读文件](docs/design.md#audio-thread-constraints)。
- **和你的应用分开运行。** 每个输出一个独立进程。送进网络的是一份 48 kHz 的副本，原声保持原来的采样率。

### Arch Linux 软件包

想让 pacman 管理 Otofex，可以自己打包：

```sh
sudo pacman -S --needed git base-devel
git clone --depth 1 https://github.com/rexllz/otofex.git
cd otofex/packaging/arch
makepkg -si
```

装好后运行 `hifi-control web`。[打包配方](packaging/arch/PKGBUILD)会以当前用户编译已发布的版本、跑一遍测试，安装时才要求输入密码。以前用过 `./install.sh` 的话，先运行 `./install.sh --uninstall`。软件包里没有 Noctalia 面板，需要它请用上面的安装包。卸载时运行 `hifi-control off` 和 `sudo pacman -R otofex`。

## 从源码编译

需要当前稳定版 Rust 工具链、Git、pkg-config、libclang，以及 PipeWire 和 SPA 开发头文件。桌面还需要支持 PipeWire filter-chain、LADSPA 和 WirePlumber 智能滤镜。

- **Debian 和 Ubuntu** 的相关软件包包括 `pkg-config`、`libclang-dev`、`libpipewire-0.3-dev` 和 `libspa-0.2-dev`。
- **Arch** 的相关软件包包括 `pkgconf`、`clang` 和 `pipewire`。

```sh
git clone --depth 1 https://github.com/rexllz/otofex.git &&
cd otofex &&
./install.sh &&
~/.local/bin/hifi-control web
```

想先不安装，直接试用？参见[前台运行](docs/controls.md#foreground-playback)，按 **Ctrl+C** 停止。

## 常见问题

| 现象 | 怎么检查 |
| --- | --- |
| 听不出变化 | 播放时运行 `~/.local/bin/hifi-curve status`。独占音频和直接指定硬件的声音可能绕过滤镜。 |
| Air 显示正在等待 | 只播放一路双声道声音。混播或路径不明确时 Air 会等待，EQ 可以继续工作。 |
| 蓝牙耳机声音发闷 | 检查是否切到了[通话模式](docs/controls.md#when-bluetooth-sounds-like-a-phone-call)，通话后切回立体声。 |
| 出现峰值警告（`!`） | 降低提升过的频段，或试试 **Flat**。 |
| 仍然看到单独的 Air 开关 | 那是 0.4.0 的面板。[升级控制面板](docs/controls.md#source-and-upgrades)后重新打开。 |

## 文档与许可证

[操作、快捷键与卸载](docs/controls.md) · [Noctalia 与 Niri](docs/controls.md#noctalia-and-niri) · [实测数据与局限](docs/adaptive.md) · [系统测试](docs/integration.md) · [离线播放器](docs/browser.md) · [模型训练](training/README.md) · [安全说明](SECURITY.md) · [参与开发](CONTRIBUTING.md)

Copyright (c) 2026 rexllz。代码和原创[模型权重](model/README.md)采用 [MIT 许可证](LICENSE)。另见[第三方声明](THIRD_PARTY.txt)、[AutoEq 条款](data/AutoEq-LICENSE.txt)和[试听素材致谢](control/assets/README.md)。

如果你基于它开发，请注明出处并附上链接：

```md
Based on [Otofex](https://github.com/rexllz/otofex) by rexllz
```

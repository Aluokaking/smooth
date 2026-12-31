# Smooth fork notices

This is an **unofficial community fork** of [fursonek/smooth](https://github.com/fursonek/smooth),
based on [v0.7.1 (`0b93af7`)](https://github.com/fursonek/smooth/tree/0b93af734ee2cc3ff02f89d10e24eb874bd22107).
We thank fursonek and all Smooth contributors for the original Windows shell. All original copyright
notices and authorship are preserved. The fork is maintained independently of both upstream projects.

The program as a whole is licensed under the [GNU General Public License, version 3 only](LICENSE)
(`GPL-3.0-only`). Smooth's own code in `compose`, `motion` and `shapes` retains its original choice
of [MIT](crates/compose/LICENSE-MIT) or [Apache 2.0](crates/compose/LICENSE-APACHE).
The portions adapted from Atrium Desktop retain the MIT notice below under either choice.
The [same notice](crates/compose/LICENSE-ATRIUM) ships with the `compose` crate.

## Modifications to Smooth · 2026-12-27 – 2026-12-31

On 2026-12-30, this fork ported the following changes from its December 27–29 work on Smooth
v0.6.0 to Smooth v0.7.1.
This notice records the modifications and dates under [GPLv3 §5(a)](LICENSE).

- **Liquid Glass.** Added real-time Direct3D 11 refraction over a live desktop backdrop from DXGI
  Desktop Duplication. Softened the rim and limited chromatic dispersion near high-contrast edges
  to keep text legible. The renderer processes desktop frames locally and falls back to the wallpaper
  when live capture is unavailable. Power saving suspends duplication and uses static glass.
  Improved light-mode contrast over paper, kept monochrome edges neutral and skipped redundant
  work on cursor-only frames and desktop changes outside the individual glass regions.
- **Spotlight.** Pressing <kbd>Win</kbd> opens a macOS Tahoe–style search pill centred horizontally
  at 40% of the work area height, adjusted to fit shorter screens. Circular buttons open the clipboard,
  settings and a power menu. The power button only opens the menu, which disables sleep or hibernation
  when Windows reports it unavailable. Typing expands the search results. The original Start layouts
  remain available from Settings. The bar can omit the pill. Opening Spotlight also reveals the
  auto-hidden bar on that screen and keeps the results clear of it.
- **Icons and search.** Removed unwanted icon borders, added fallbacks for blank icons, merged
  duplicate app and file results, and filtered maintenance shortcuts from search. Added bounded
  discovery of portable apps and shortcuts in desktop folders, Start menu shortcuts and Windows
  App Paths. Search also recognises names typed with different spacing and separators. Added
  full pinyin and initials for Chinese app names, Tab completion and rounded Spotlight icons.
- **Menus and controls.** Refined native notification-area menus, keyboard navigation, panel layout
  and animations. Localized the new controls and kept upstream Bluetooth, vertical bars and widgets.
- **Launching apps.** Removed inherited `ELECTRON_RUN_AS_NODE` at startup. Desktop pins keep
  their original shortcuts and working folders. A single-threaded COM worker runs shell launches
  and reports failures so pending animations stop.
- **Updates.** Restricted update checks to Liquid Glass releases from Aluokaking/smooth. Validate
  the tag, page, executable URL, size, SHA-256 and full fork version. ZIP packages open on GitHub.
- **Tests.** Added regression tests for the new behavior and isolated the optional US International
  keyboard layout in the platform tests so single-language Windows installations can run them.

### Additional changes on 2026-12-31 · 0.7.1-liquid-glass.3

- Indexed app names, executable names, aliases and Mandarin readings. Updated ranking and search
  history, added phrase readings and offline unit conversions, and tied result actions to stable
  identifiers. Added translations for the copy action.
- Improved light-theme text and controls, aligned Alt+Tab thumbnail corners and scaled the glass
  shader’s rim and frost with display density. Rebound surfaces after device loss and refreshed
  newly visible desktop regions even when capture supplied no further frames. Released shared
  Direct3D and DXGI resources before the UI thread exits.
- Grouped desktop changes, serialized app and shortcut scans and discarded superseded results.
  Checked process identity and window overlap when switching, added pinyin filtering and paged
  large thumbnail grids. Cleared obsolete releases after a successful empty update check.
- Extended regression coverage and enabled CI for the fork branch.

## Chinese search · MIT License

A compact table of Mandarin readings is generated at build time with
[rust-pinyin](https://github.com/mozillazg/rust-pinyin) 0.11 (plain readings only).

```text
The MIT License (MIT)

Copyright (c) 2016 mozillazg

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Atrium Desktop · MIT License

Special thanks to **[wynter-yaxley and the Atrium Desktop contributors](https://github.com/wynter-yaxley/atrium-desktop)**.
Atrium Desktop inspired this fork's Liquid Glass renderer. The Direct3D 11 / DXGI implementation in
[`crates/compose/src/liquid_gpu.rs`](crates/compose/src/liquid_gpu.rs) and the Liquid mode in
[`crates/compose/src/glass.rs`](crates/compose/src/glass.rs) adapt optical refraction and glass
shader techniques from Atrium's [glass shader](https://github.com/wynter-yaxley/atrium-desktop/blob/660c847c834b8fb9ecd49c718d1624ae62d25055/native/core/render/shaders/glass.hlsl),
including the corner profile, lens refraction and colour dispersion. The overlay exclusion in
[`crates/shell/src/win.rs`](crates/shell/src/win.rs) also follows Atrium's
[desktop capture approach](https://github.com/wynter-yaxley/atrium-desktop/blob/660c847c834b8fb9ecd49c718d1624ae62d25055/native/core/render/capture.cpp).

Keep the following copyright and permission notice with copies or substantial portions of the adapted
software. When distributing a build of this fork, include the [GPL](LICENSE) and this notice, and
provide the corresponding source for that build as required by GPLv3 §6.

```text
MIT License

Copyright (c) 2026 wynter-yaxley and Atrium Desktop contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## 中文摘要

本项目是 [fursonek/smooth](https://github.com/fursonek/smooth) v0.7.1（`0b93af7`）的非官方社区分支，
保留原项目的版权声明和作者署名，完整程序遵循 [GNU GPL 第 3 版](LICENSE)（仅限该版本，`GPL-3.0-only`）。

2026 年 12 月 27 日至 30 日，本分支加入了基于 Direct3D 11 和 DXGI 桌面复制的实时液态玻璃折射效果，
减轻了文字边缘的色散。按下 <kbd>Win</kbd> 键即可在工作区高度约 40% 处打开水平居中的聚焦搜索框，
通过圆形按钮访问剪贴板、设置和电源菜单。此次修改还改进了应用图标、搜索去重、维护类快捷方式过滤和原生菜单。
2026 年 12 月 30 日移植到 v0.7.1 时，保留了上游的搜索记忆、竖向任务栏、蓝牙和原版开始菜单等功能，
接入了节电模式，并改进了 Electron 应用启动环境和快捷方式处理。聚焦搜索新增拼音、首字母匹配和 Tab 补全。

更新器仅检查 Aluokaking/smooth 的液态玻璃版本，仅有 ZIP 包时打开对应的发布页。

感谢 Smooth 的所有贡献者。特别感谢 [wynter-yaxley 和 Atrium Desktop 的贡献者](https://github.com/wynter-yaxley/atrium-desktop)。
本分支的液态玻璃渲染器借鉴并改编了 Atrium Desktop 的光学折射与玻璃着色器技术。相关部分保留上方的 MIT 版权声明和许可全文。

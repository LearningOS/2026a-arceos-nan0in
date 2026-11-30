# 第一题：彩色输出——代码细节 → 组件框架 → 总体设计

本文对应本仓库的 `print_with_color`，不是照搬最新版 ArceOS 的实现。
阅读顺序按照“具体一行代码如何工作 → 它经过哪些组件 → 为什么这样设计”展开。

## 0. 阅读依据与实验边界

优先级：本期 [做题指南](STUDENT_GUIDE.md) 和本地测试脚本 > 当前仓库源码 > 教材中的历史示例路径。

配套手册：

- [ArceOS 教材 §1.5：运行 Hello World](https://rcore-os.cn/arceos-tutorial-book/ch01-05.html)：理解编译、生成镜像、启动模拟器的关系。
- [§2.2：ArceOS 框架设计](https://rcore-os.cn/arceos-tutorial-book/ch02-02.html)：理解应用、系统组件与基础库的层次。
- [§3.1：从引导到输出](https://rcore-os.cn/arceos-tutorial-book/ch03-01.html)：理解硬件抽象层与启动入口。
- [§3.3：axruntime](https://rcore-os.cn/arceos-tutorial-book/ch03-03.html)：理解初始化与应用执行两个阶段。
- [Rust Reference：条件编译](https://doc.rust-lang.org/reference/conditional-compilation.html#the-cfg_attr-attribute)。
- [core::format_args!](https://doc.rust-lang.org/core/macro.format_args.html)：理解格式化参数和堆分配的区别。
- [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)：查看 SGR（`CSI Pm m`）的颜色与复位定义。

教材中的 `libax`、`qemu_virt_riscv` 等名称与本仓库有差异。本文以本地的 `axstd`、`riscv64_qemu_virt` 为准。
Context7 检索返回月度配额耗尽，因此这里直接核对以上官方教材、Rust 文档和本地源码。

本题只修改应用的 Rust 源码，不改测试、依赖、工作流或内核输出实现。

## 1. 细节：逐行理解应用

文件：[main.rs](../arceos/exercises/print_with_color/src/main.rs)。

```rust
#![cfg_attr(feature = "axstd", no_std)]
#![cfg_attr(feature = "axstd", no_main)]

#[cfg(feature = "axstd")]
use axstd::println;

#[cfg_attr(feature = "axstd", no_mangle)]
fn main() {
    println!("\x1b[32m[WithColor]: Hello, Arceos!\x1b[0m");
}
```

### 1.1 `#![cfg_attr(...)]`：为什么入口可以有两种运行方式？

- `#![...]` 是作用于整个 crate 的内部属性。
- `cfg_attr(条件, 属性)` 在编译期决定是否添加属性，不是运行时判断。
- `feature = "axstd"` 来自 Cargo 特性。应用的 `Cargo.toml` 把 `axstd` 声明为可选依赖；启用同名特性会启用它。
- 开启特性时，`no_std` 关闭普通 `std` 的自动引入；但仍能使用 `core`，也能显式使用其他依赖。
- `no_main` 关闭普通 Rust 可执行程序的默认入口机制；它不删除下面的 `main` 函数。
- 未开启特性时，这两项属性不生效，可按宿主机普通 Rust 程序编译。这能检查字符串，但不能代替裸机测试。

### 1.2 `#[cfg(...)] use axstd::println`

开启 `axstd` 时，输出宏来自课程库；否则用宿主机 `std` 预导入的宏。
两种环境的调用形式相近，但底层完全不同：前者走 ArceOS 的控制台路径，后者走宿主操作系统。
不要因为名字同为 `println!`，就把第一题当成运行在 Linux 用户态的程序。

### 1.3 `#[cfg_attr(..., no_mangle)]`

在本仓库固定的 Rust 2021／nightly 工具链下，这让函数保留名为 `main` 的链接符号，供运行时的外部声明定位。
裸机启动的真正早期入口是 `axhal` 的 `_start`，而不是这里的 `main`。
`axruntime` 初始化后才调用应用。`no_mangle` 不等于自动构造操作系统入口。

### 1.4 颜色到底是什么？

修改的是字符串中的字节协议，而不是驱动中的“颜色寄存器”：

| 片段 | 字节／含义 |
| --- | --- |
| `\x1b` | ESC，十六进制 `1b`，十进制 27 |
| `[` | 与 ESC 组成常用的 7 位 CSI 引入序列 |
| `32` | SGR 参数：绿色前景色 |
| `m` | SGR 控制序列的结束字符 |
| `[WithColor]: Hello, Arceos!` | 实际问候语，原样保留 |
| `\x1b[0m` | 重置显示属性，避免污染后续终端输出 |
| `println!` 增加的换行 | 完成这一行输出 |

`"\x1b[32m"` 是 Rust 普通字符串，编译后第一个字节就是 ESC。
写成 `"\\x1b[32m"` 或原始字符串 `r"\x1b[32m"` 会把反斜杠和字母当普通文本，不会得到相同效果。

ArceOS 负责发送字节；支持此协议的终端负责解释颜色。输出重定向到日志文件时，文件里仍然保存控制字节，而不是“带颜色的字体”。
因此验收应同时看终端效果和原始字节，不能仅凭日志查看器的渲染判断。

### 1.5 为什么不用 `format!` 或引入颜色库？

本题使用静态字符串就足够，不需要动态内存。
本地 `axstd::println!` 通过 `format_args!` 构造格式化参数并附加换行，然后交给输出函数；这条静态字符串路径不需要申请堆上的 `String`。
`no_std` 不代表不能格式化，也不代表不能打印；它只是没有默认的宿主标准库环境。

## 2. 框架：一次输出跨过哪些层？

### 2.1 当前默认单核构建的实际调用链

```text
应用 main
  → axstd::println!                         ulib/axstd/src/macros.rs
  → axstd::io::__print_impl                 ulib/axstd/src/io/stdio.rs
  → stdout().lock().write_fmt(...)
  → StdoutRaw::write
  → arceos_api::stdio::ax_console_write_bytes
                                             api/arceos_api/src/imp/mod.rs
  → axhal::console::write_bytes             modules/axhal/src/lib.rs
  → 按字节循环调用 putchar
  → riscv64_qemu_virt::console::putchar     平台 console.rs
  → sbi_rt::legacy::console_putchar
  → 固件提供的控制台服务
  → QEMU 串口重定向／宿主终端解释 ANSI 控制序列
```

源码导航：

- [输出宏](../arceos/ulib/axstd/src/macros.rs)。
- [标准输入输出实现](../arceos/ulib/axstd/src/io/stdio.rs)。
- [统一 API 实现](../arceos/api/arceos_api/src/imp/mod.rs)。
- [硬件抽象层](../arceos/modules/axhal/src/lib.rs)。
- [当前 RISC-V 平台控制台](../arceos/modules/axhal/src/platform/riscv64_qemu_virt/console.rs)。

`write_fmt` 把格式化输出写入实现 `Write` 的目标；`StdoutRaw::write` 再把字节交给统一 API。
这里没有必经的中间堆字符串，也不保证所有内容只产生一次底层写调用。
`stdout` 锁在格式化写入期间被持有；锁的具体类型随配置变化，不应把单任务实现直接等同于 Linux 的线程互斥锁。

如果开启 `smp`，`__print_impl` 会改走 `ax_console_write_fmt → axlog::print_fmt`，与内核日志共享输出同步逻辑。
所以“完整调用链”必须说明构建特性，而不能把单核分支说成所有配置都相同。

应用与 ArceOS 组件之间是普通链接调用，不是 Linux 系统调用。
更底层 SBI 调用涉及固件服务，是另外一层边界。

### 2.2 `main` 之前：谁准备好了运行环境？

```text
QEMU virt + 默认 BIOS／OpenSBI
  → 内核 _start
  → 保存 hart ID 与设备树地址，建立启动栈
  → 初始化启动页表，设置 satp，刷新地址转换缓存
  → 调整高地址栈／入口地址
  → axhal 平台 rust_entry
  → 清理 BSS、初始化当前 CPU、设置异常入口和早期时钟
  → axruntime::rust_main
  → 按 features 初始化所需组件
  → 应用 main
  → 返回运行时
  → 本题默认非多任务配置下关闭系统
```

对应源码：

- [RISC-V 启动汇编](../arceos/modules/axhal/src/platform/riscv64_qemu_virt/boot.rs)。
- [平台 Rust 入口](../arceos/modules/axhal/src/platform/riscv64_qemu_virt/mod.rs)。
- [运行时](../arceos/modules/axruntime/src/lib.rs)。
- [链接布局](../arceos/modules/axhal/linker.lds.S)：`ENTRY(_start)` 指定入口，`.text.boot` 放入代码段前部。
- [平台关闭实现](../arceos/modules/axhal/src/platform/riscv64_qemu_virt/misc.rs)：使用 SBI reset 接口请求关机。

细节区分：启动阶段的页表已经存在，不代表本题开启了 `axruntime/paging` 的完整内存管理初始化；
同样，仓库里存在文件系统、分配器和调度器，也不代表第一题都启用了它们。
`axruntime` 通过条件编译决定初始化哪些能力。

#### 启动源码中的几个关键数值

下面数值来自本地平台配置与 `boot.rs`，不是通用于所有机器的常量：

- `0x8020_0000`：当前配置的内核物理起始地址。
- `a0`、`a1`：启动约定传入的 hart ID 和设备树地址。启动汇编先存到 `s0`、`s1`，防止后续调用覆盖它们。
- `BOOT_STACK + TASK_STACK_SIZE`：作为初始栈顶，栈向低地址增长；进入 Rust 前必须先有可用的栈。
- `BOOT_PT_SV39`：包含 512 个 `u64` 项，长度正好为 4096 字节；链接脚本安排其位置。
- 表项 `[2]`：建立 `0x8000_0000..0xc000_0000` 的低地址映射。
- 表项 `[0x102]`：建立 `0xffff_ffc0_8000_0000..0xffff_ffc0_c000_0000` 的高地址映射。
- 两个表项使用同一个物理页号。Sv39 顶层叶子表项覆盖 1 GiB，所以这里并未创建逐个 4 KiB 页的映射。
- `(0x80000 << 10) | 0xef`：前者把物理页号放到 PTE 的页号字段；后者置 V/R/W/X/G/A/D，未置 U。这是较宽松的启动映射，不是最终用户态隔离策略。
- `satp::set(Sv39, 0, page_table_root >> 12)`：向地址转换控制寄存器写入模式、ASID 和根页表物理页号；随后的 `sfence.vma` 同步地址转换状态。
- `PHYS_VIRT_OFFSET = 0xffff_ffc0_0000_0000`：本平台的线性映射偏移。启动后把栈地址和目标入口调整到高地址；启动中的同址映射让切换过程的当前指令仍可执行。

注意两个移位的含义不同：`>> 12` 把字节地址变成 4 KiB 页号，`<< 10` 把物理页号放入 PTE 编码位置。
这里只是沿启动源码解释已有机制，第一题不需要修改页表、权限或地址配置。

### 2.3 构建系统如何把这些组件组装起来？

测试脚本从仓库根目录进入 `arceos/`，调用：

```sh
make run A=exercises/print_with_color/
```

本地 Makefile 默认 `ARCH=riscv64`、`SMP=1`、`MODE=release`、`LOG=warn`。
`A` 选择应用目录；构建逻辑读取其 Cargo 包名。这里包名实际为 `print_with_colord`，虽然目录没有最后那个 `d`，也不要为此改配置。

[features.mk](../arceos/scripts/make/features.mk) 将配置转成 Cargo features；例如默认日志选择会生成 `axstd/log-level-warn`，激活可选的 `axstd` 依赖及其运行时依赖链。
[cargo.mk](../arceos/scripts/make/cargo.mk) 指定裸机 target、链接脚本和输出目录；
[build.mk](../arceos/scripts/make/build.mk) 构建 ELF，再用 objcopy 产生裸二进制。
[qemu.mk](../arceos/scripts/make/qemu.mk) 对 RISC-V 使用 `-machine virt -bios default -kernel ...`，默认无图形输出。

本题不要直接把仓库根目录的 `cargo run` 当作官方测试：那样既没有走同样的裸机启动流程，也没有同样的评测条件。

## 3. 总体：这一行修改说明了什么？

### 3.1 目录与职责

| 层次 | 本仓库位置 | 职责 |
| --- | --- | --- |
| 应用／练习 | `arceos/exercises/` | 指定应用行为和实验需求 |
| 应用库 | `arceos/ulib/axstd/` | 提供接近 Rust std 的调用形式 |
| API 与特性组装 | `arceos/api/` | 暴露统一接口，组合系统能力 |
| 系统组件 | `arceos/modules/` | 硬件抽象、运行时、内存、任务、文件系统等 |
| 基础组件 | 仓库组件目录及 Cargo 依赖 | 为系统组件提供可复用机制；并非全部源码都放在本仓库 |

本题的颜色属于应用展示策略，因此只改应用字符串，而不是让 `axhal` 给所有输出强制加颜色。
这样日志、其他应用和底层控制台仍能保持原来的语义。

### 3.2 与 rCore 的关系

本题中，应用与所需内核组件链接为一个 Unikernel 镜像，应用直接调用组件接口。
它不是“Linux 进程调用内核 write”的结构。复用的是接口和实现边界，而不是假定已有进程隔离。

后续课程在组件基础上增加用户地址空间、系统调用或虚拟机执行环境，才涉及另外的保护边界。
不能从第一题能打印，就推断已经具备用户进程、文件系统或 Guest 支持。

### 3.3 六题的实际路线

| 顺序 | 题目 | 后续需要补足的能力 |
| --- | --- | --- |
| 1 | `print_with_color` | 看清应用到硬件的最小路径 |
| 2 | `ramfs_rename` | 对照 `/tmp` 挂载追踪 RAM 文件系统节点操作 |
| 3 | `alt_alloc` | 替代分配器如何服务应用的动态分配 |
| 4 | `support_hashmap` | 在 axstd 的集合接口中提供应用所需类型 |
| 5 | `sys_map` | 把用户文件映射需求落实到系统调用与内存管理 |
| 6 | `simple_hv` | 解释并处理 Guest 的退出与关机请求 |

前三个层次可以用三个问题串起来：应用想输出什么？框架如何传递这些字节？系统为何把各层职责这样拆开？

## 4. 测试与学习验收

### 4.1 官方脚本检查什么？

[test-print.sh](../scripts/test-print.sh) 准备镜像、运行应用，检查控制台输出末尾是否包含 ESC `[`，
再去除常见 SGR 序列，检查是否保留 `Hello, Arceos!`。成功标记为 `print_with_color pass`。

这是一项宽松检查：它没有严格证明颜色序列恰好包住问候语，也没有验证末尾复位。
我们的实现仍满足真实需求：问候语本身着色，并在结束后复位，而不是借用无关日志中的颜色蒙混通过。

### 4.2 复现命令

在仓库根目录执行 `./scripts/docker.sh` 进入课程容器，再执行：

```sh
./scripts/test-print.sh
```

课程镜像和工具链版本以仓库配置为准。直接按普通宿主 Rust 程序运行只能检查字符串；裸机结果必须实际编译到 RISC-V target 并启动 QEMU。

### 4.3 本次运行记录

测试日期：2026-11-30。原始源码来自当前 `HEAD` 的独立本地归档，因此修改前测试没有覆盖工作区中的新代码。

| 检查 | 修改前 | 修改后 |
| --- | --- | --- |
| 宿主普通 Rust 程序的原始输出 | 没有 ESC 字节 | 绿色序列、问候语、复位、换行全部匹配 |
| 原版 `scripts/test-print.sh` + RISC-V 裸机编译 + QEMU | `No color`，`print_with_color fault`，退出码 1 | `Has color`、`Has Hello, Arceos!`、`print_with_color pass`，退出码 0 |
| QEMU 原始日志中的完整问候语 | 普通文字 | 确认 `ESC[32m` 和 `ESC[0m` 包住完整问候语 |

实际测试工具为 Rust `1.83.0-nightly (d6c8169c1 2024-09-03)`（`nightly-2024-09-04`），target 为 `riscv64gc-unknown-none-elf`；
本机 QEMU 为 `11.1.3`。已额外安装指定 Rust 工具链，但未改变宿主默认工具链。

**环境差异：**课程固定 Docker 镜像的拉取长时间未完成，本次已停止拉取并保留已下载缓存；
因此上述通过结果来自本机 QEMU，而不是镜像中的 QEMU `8.2.2`。尚未做课程容器复测，也未推送触发线上评测。
后续不能把这项本地通过直接写成“线上已得 100 分”或“六题均已通过”。

**后续线上验证（2026-11-30）：**提交 `26ae54d` 的
[Actions 46386373565](https://github.com/LearningOS/2026a-arceos-nan0in/actions/runs/46386373565)
确认第一题通过，并上传 **100/600**。上传日志返回 `OpenCamp accepted the score (result=1).`；
`gh-pages` 的 `course-2078.json` 对应相同提交，且 `upload.status` 为 `accepted`。
整体工作流因其余五题尚未完成而标红，上传任务本身成功。

后来固定课程镜像已成功就绪，包含第一题在内的六题均已在干净快照中通过正式评分器的本地复测。
此处保留最初的环境记录；最新全阶段验证入口见 [学习索引](LEARNING_INDEX.md)。

本次原始日志保存在仓库的 `tmp/learning/01/`（已被 Git 忽略）：

```text
print-before-host.log
print-after-host.log
print-before-qemu-native.log
print-after-qemu-native.log
print-before-qemu-native.exit
print-after-qemu-native.exit
```

当前本机环境的复现方式如下，不修改仓库测试脚本。每次新开终端，在仓库根目录执行：

```sh
export RUSTUP_TOOLCHAIN=nightly-2024-09-04
mkdir -p tmp/tools
llvm="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin"
ln -sf "$llvm/llvm-objcopy" tmp/tools/rust-objcopy
ln -sf "$llvm/llvm-objdump" tmp/tools/rust-objdump
export PATH="$PWD/tmp/tools:$PATH"
./scripts/test-print.sh
```

这里的工具链覆盖用于直接选择已安装的课程 nightly；两个软链接让 Makefile 找到配套的二进制转换工具。
此方式只说明本次第一题的环境，后续涉及 C 用户程序时还需核对 RISC-V musl 工具链等依赖。

### 4.4 自检问题

1. `no_main` 已启用，为什么仍然有 `fn main()`？谁调用它？
2. 为什么颜色控制序列应放在应用，而不是给 `putchar` 添加默认绿色？
3. 为什么没申请堆也能用 `println!`？
4. 单核和 `smp` 的输出同步路径有什么区别？
5. 为什么日志中的 ESC 字节比截图更适合自动验证？
6. `_start` 的启动页表与 `paging` 特性控制的后续初始化有什么区别？

能沿本地源码回答这些问题，才算理解了这道题，而不只是记住了 `\x1b[32m`。

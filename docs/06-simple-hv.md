# 第六题：让 Guest 真实执行、退出并正常关机

依据：[本期指南](STUDENT_GUIDE.md)、本地 Guest、上下文汇编和 SBI 消息解码代码，
并核对 [RISC-V H 扩展手册](https://docs.riscv.org/reference/isa/v20260120/priv/hypervisor.html)。
以下数值是本练习虚拟平台的约定，不是物理 CPU 的真实 ID 或真实设备寄存器。

## 1. 细节：先逐条读 Guest

[Guest 源码](../arceos/payload/skernel2/src/main.rs) 保持原样：

```asm
csrr a1, mhartid
ld   a0, 64(zero)
li   a7, 8
ecall
```

Guest 在 VS 模式运行，不能直接读取机器级 mhartid。地址 `0x40` 也没有映射为普通 Guest RAM。
两个访问分别触发需要宿主处理的异常；最后以 legacy SBI 8 请求关机。
课程已有检查要求最终 a1 为 `0x1234`、a0 为 `0x6688`。正确做法是在相应资源访问时模拟返回值，
而不是改 Guest、删除原断言或直接输出关机成功标记。

### CSR 读取模拟

[emulate.rs](../arceos/exercises/simple_hv/src/emulate.rs) 检查真实指令编码：

- opcode 必须为 SYSTEM，funct3 为 CSRRS。
- rs1 必须为 x0，表示纯读取，而不是写入或设置位。
- CSR 编号必须为 `0xf14`，即 mhartid。
- 从指令中解析 rd，而不是无条件写 a1。

匹配后返回虚拟 hart ID `0x1234`，由调用方写入 Guest 保存的目标寄存器。
其他 CSR 或写入形式不假装支持。

### MMIO 读取模拟

对 Guest load-page-fault，检查 opcode、funct3 确认是 RV64 LD；从保存的 rs1 和符号扩展后的 12 位立即数重建有效地址。
只有重建地址与故障地址均为 `0x40` 才返回虚拟设备值 `0x6688`。
通过 `set_reg` 写目标寄存器时保留 x0 永远为零的规则。

两种成功模拟的指令都是 32 位，完成后 `sepc += 4`，让 Guest 继续下一条指令。
不能对所有未知异常都跳过四字节，因为压缩指令、其他异常和重试语义可能不同。

### 从哪里取指令？

这个 Guest 的 `vsatp=0`，因此 Guest 虚拟地址等于 Guest 物理地址。
仍然不能把 `sepc` 直接当宿主指针解引用：必须通过 Guest 的二阶段地址空间查询，
用 `AddrSpace::read` 读取四字节并按小端组成指令。
这一简化不适用于已经启用 Guest 自己页表的操作系统。

### VM 上下文切换

[主程序](../arceos/exercises/simple_hv/src/main.rs) 在调用汇编前保存 IRQ 状态并关闭宿主中断，
防止普通内核 trap 看到暂时替换中的 stvec、sscratch 或寄存器状态。
退出后恢复宿主 hstatus，在完成异常检查后恢复原 IRQ 状态。
Guest 的 hstatus 只保存在上下文对象中，进入汇编时才装入，不提前污染宿主执行环境。
初始化明确设置异常委托和 Guest 的裸地址转换状态。

### 二阶段根页表不是普通 Sv39 根

手册要求 Sv39x4 根为 16 KiB 且按 16 KiB 对齐，不能把普通 4 KiB 页表指针直接当通用二阶段根。
本题新增按 16 KiB 对齐的根对象，复用 Guest 低地址空间的下级表；其余根项清零。
不复制宿主高地址内核映射，避免它们变成 Guest 可访问的物理别名。
对象在运行过程中保持存活；结束后先恢复宿主 hgatp 并执行 HFENCE.GVMA，再释放根对象和下级表。
当前布局覆盖练习使用的低地址 Guest 区域，并非完整多 VM 地址空间管理器。

### 修复镜像加载越界

原 [loader.rs](../arceos/exercises/simple_hv/src/loader.rs) 从 64 字节栈数组复制 4096 字节，存在越界读取。
现在读取完整镜像，检查非空、检查对齐长度加法溢出，分配足够页面，再通过 `AddrSpace::write` 只复制实际有效内容。
没有为了通过测试保留这个未定义行为。

### SBI 关机和宿主结束

Guest 的 ECALL 由课程已有 SBI 解码器识别；保留原来的 a0/a1 校验后才打印正常关机标记。
已解码但未实现的 SBI 请求返回不支持错误并推进调用位置；无法解码的请求仍明确终止。
正常完成后不再用 panic 表示成功，而是返回运行时正常退出。

## 2. 框架：Guest 不是一个普通用户进程

```text
宿主 ArceOS（HS 模式）
  → 从文件系统加载 Guest 镜像
  → 建立 Guest RAM 和二阶段映射
  → 准备 vCPU 保存区，设置返回虚拟化状态
  → _run_guest 保存宿主、装入 Guest，SRET
Guest（VS 模式）执行真实指令
  → 受限 CSR / MMIO / SBI 触发退出
  → _guest_exit 保存 Guest，恢复宿主
  → 解码并模拟，更新 Guest 状态后再次进入
  → SBI 关机退出循环，恢复宿主地址转换状态
```

第五题是用户程序通过 syscall 请求内核服务；第六题是 Guest 内核通过虚拟化退出请求 Hypervisor 服务。
两者都有寄存器保存与异常处理，但特权级、地址转换和 ABI 都不同。

## 3. 总体：本题提供的是最小虚拟平台

实现了一个虚拟 CPU 标识、一个只读 MMIO 寄存器和关机通道，并验证 Guest 确实读到了它们。
不声称支持任意 Guest OS、虚拟时钟、通用设备模拟、多核 vCPU、迁移或嵌套虚拟化。
组件复用体现在：内存、文件系统、分配器继续复用；vCPU 上下文和退出策略是新增加的层。

## 4. 实测与环境差异

两个独立指令模拟单元测试通过，覆盖纯 CSR 读取、拒绝写 CSR、错误 CSR、有效地址检查、错误指令和 x0 不变性。
本机 QEMU 11.1.3 的 VM 退出路径出现额外 InstructionGuestPageFault，未把该运行写成通过。

重新拉取后，仓库固定 Docker 镜像已成功就绪；用其中 QEMU 8.2.2 复测，实际输出：

```text
a0 = 0x6688, a1 = 0x1234
Shutdown vm normally!
Hypervisor ok!
simple_hv pass
```

日志位于 `tmp/learning/06/qemu-course-image.log`；源码未改 Guest 指令、原有寄存器断言或评测成功条件。
课程环境测试与本机新版本失败分别保留，不通过修改测试掩盖差异。线上结果另核验。

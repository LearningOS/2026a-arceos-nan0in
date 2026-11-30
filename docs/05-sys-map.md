# 第五题：把文件内容映射进用户地址空间

依据：[本期指南](STUDENT_GUIDE.md)、[用户程序](../arceos/payload/mapfile_c/mapfile.c)、本地 `axmm` 和 POSIX API 源码，
并对照 [mmap 手册](https://man7.org/linux/man-pages/man2/mmap.2.html) 区分教学子集与完整系统语义。

## 1. 细节：参数、文件对象、映射和错误回滚

### 用户要求什么？

C 程序创建含 `hello, arceos!` 的文件，打开只读描述符，再调用：

```c
mmap(NULL, 32, PROT_READ, MAP_PRIVATE, fd, 0)
```

返回值应是用户可读的虚拟地址，不能直接返回内核缓冲区地址或文件节点地址。
失败按 Linux ABI 返回负 errno，musl 包装后得到 `MAP_FAILED`；原示例只检查 NULL 不够严格，因此额外测试使用 MAP_FAILED。

### 参数检查

[sys_mmap](../arceos/exercises/sys_map/src/syscall.rs) 的参数来自用户 a0～a5；RISC-V 系统调用号 222 在分发器中已接好。

- 长度必须非零，按 4096 字节向上取整，checked 加法防止溢出。
- 文件偏移非负且按页对齐。
- 拒绝未知 prot/flags 位；当前只支持私有映射，匿名私有映射也可用。
- MAP_SHARED、MAP_FIXED、PROT_NONE 和当前未实现的只写映射返回明确错误。
- 文件映射验证 fd 和普通文件类型；匿名映射忽略 fd。
- 用户传入地址只是 hint。占用或不可用时另找空闲区，不擅自覆盖旧映射。
- 跳过零页，默认搜索起点为 `0x1000_0000`，不把 NULL 作为成功结果。

### 保留文件游标

`mmap` 不应通过 seek/read 改变描述符的当前读写位置。
因此在 [FileLike](../arceos/api/arceos_posix_api/src/imp/fd_ops.rs) 上增加偏移读取接口，非可定位对象默认报 ESPIPE；
[普通文件实现](../arceos/api/arceos_posix_api/src/imp/fs.rs) 转发到受锁保护的 `File::read_at`。

映射过程中持有从 fd 表取出的 Arc，按偏移分块读取，不反复根据 fd 号寻找可能被替换的对象。
因此不需要先改变、再恢复共享游标，也不会因映射完成后 close(fd) 就删除已复制的私有页。

### 建立用户映射

当前任务的 `task_ext().aspace` 是用户地址空间。
`find_free_area` 从现有区域集合中寻找不重叠的页对齐区间，再由 `map_alloc(..., populate=true)` 分配并清零物理页。
权限由 PROT_READ/WRITE/EXEC 转换，并加 USER 标志。

读取以一页大小的内核缓冲区循环进行：每次尊重实际读取字节数，而不是假定一次 read 就读满。
通过 `AddrSpace::write` 按页查询物理映射并写入数据，不能把用户虚拟地址直接当成连续的内核物理缓冲区。
遇到 EOF 时结束，尚未写入的空间保持为零。

### 错误必须释放什么？

内容加载失败时撤销新映射。为让这一步真实有效，同步修复了两处内存管理行为：

1. [AddrSpace::unmap](../arceos/modules/axmm/src/aspace.rs) 通过 MemorySet 调用后端撤销，更新区域记录并释放物理帧，
   不再只删页表却留下区域占用。
2. [预分配后端](../arceos/modules/axmm/src/backend/alloc.rs) 在物理页耗尽或建立 PTE 失败时返回失败，回收本轮已分配页面，
   不再遇到缺页帧后静默继续并报告成功。

这两个修复是资源所有权问题：一个失败的系统调用不应遗留可见半成品映射。

## 2. 框架：现在确实出现了用户态／内核态边界

```text
用户 C 程序 / musl mmap
  → ecall，a7=222，a0～a5 为参数
  → TrapFrame 与系统调用分发
  → sys_mmap 检查并持有文件对象
  → 当前进程的 AddrSpace / MemorySet
  → 分配物理帧、建立用户页表项
  → 通过 VFS 的偏移读取填充内容
  → 返回用户虚拟地址
  → 用户 load 指令真正读回文件内容
```

用户 ELF 的加载、用户栈、任务扩展信息与上下文切换原本已由课程提供。
本题只补上 mmap 路径，而不是重新实现完整进程系统。
与前四题的 Unikernel 直接库调用不同，这里有系统调用 ABI 和用户页表权限。

## 3. 总体：实现的是哪一种 mmap？

这是**急切填充的私有副本**：映射建立时立即分配内存并读入文件，不是完整的缺页加载／COW 系统。
不支持共享映射写回、固定地址替换、文件变化通知、完整 EOF 页 SIGBUS 行为或全部 Linux 标志。
当前 EOF 之后保持零的行为属于教学简化，不应宣称实现了完整 POSIX mmap。
此外本题没有增加完整的用户 munmap/mprotect 系统调用；内部撤销和保护接口是不同层次的能力。

## 4. 本地环境与实测

本机最初用 libclang 23 配合旧 bindgen，生成了不正确的 opaque iovec，导致编译失败。
没有手工修改生成绑定、课程脚本或 Cargo 锁文件；在忽略目录安装 libclang 18.1.1，令 `LIBCLANG_PATH` 指向它后重新生成即可通过。
RISC-V musl 工具链按课程 Dockerfile 的固定 SHA-256 校验，并安装在 `tmp/musl/`，未修改系统目录。

```sh
export RUSTUP_TOOLCHAIN=nightly-2024-09-04
export PATH="$PWD/tmp/tools:$PWD/tmp/musl/riscv64-linux-musl-cross/bin:$PATH"
export LIBCLANG_PATH="$PWD/tmp/clang18/clang/native"
./scripts/test-sys_map.sh
```

本机原版测试输出 `Read back content: hello, arceos!`、正常用户退出和 `sys_mmap pass`。
原始日志在 `tmp/learning/05/qemu-clang18.log`。

固定课程容器就绪后，又运行了使用独立文件夹具的附加探针，确认非零文件偏移、跨页内容、EOF 零填充、
描述符游标保持、关闭 fd 后映射仍有效、匿名页读写、已占用 hint 回退，以及零长度、非法偏移、无效 fd、
尺寸溢出、共享映射和无读权限的错误返回。失败映射之后能够重新使用同一个 hint，检查了区域记录回滚。
成功标记为 `mmap probe: all boundary checks passed`，用户进程正常以 0 退出，
日志在 `tmp/learning/05/probe-course-image.log`。

探针没有替换正式题目的源文件或评测规则。早期本机探针把大块文件写入也纳入检查，未通过；
最终用宿主 mcopy 准备确定的文件内容，隔离测试 mmap 路径，不把无关大块写入失败冒充为已解决。

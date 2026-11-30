# 第三题：双端早期内存分配器

依据：[本期做题指南](STUDENT_GUIDE.md)、本地固定版本 `allocator` trait 源码，以及
[教材 §3.4：动态内存与组件划分](https://rcore-os.cn/arceos-tutorial-book/ch03-04.html)。
教材说明组合关系；本题的双端 bump 算法以 `bump_allocator` 中的原始设计注释为准。

## 1. 细节：先看状态和不变量

[实现](../arceos/modules/bump_allocator/src/lib.rs) 保存五个整数：

```text
start            b_pos                      p_pos              end
| 字节区已消耗空间 | →      空闲空间      ← | 永久保留的页面区 |
```

- `start`：可用区间起点；`end`：原区间末端向下按页对齐后的边界。
- `b_pos`：字节分配的下一位置；`p_pos`：页面分配的下一上界。
- `count`：尚未释放的字节分配个数，不是已分配字节数。
- 核心不变量：`start <= b_pos <= p_pos <= end`。

### 字节分配

1. 按 `Layout::align()` 向上对齐 `b_pos`。
2. 对尺寸和加法做溢出检查；零尺寸请求在此实现中消耗一个字节，避免生成空指针。
3. 若结束位置超过 `p_pos`，返回 `NoMemory`，不改变状态。
4. 成功后更新游标与计数，返回非空指针。

对齐公式是 `(pos + align - 1) & !(align - 1)`；加法必须用 checked 运算，避免回绕后错误放行。
不必写 `unsafe` 来计算地址；真正的内存有效性来自运行时交给分配器的可用内存区域。

### 字节释放

本算法不维护单块空闲链表。释放一块只减少 `count`，只有 `count == 0` 才把 `b_pos` 整体回退到 `start`。
这保证仍存活对象不会被下一次分配覆盖；代价是部分释放的洞暂时无法重用。
调用方仍须遵守分配器契约：只释放有效分配、只释放一次。范围和计数断言不是完整的重复释放检测器。

### 页分配

页面从高地址往下分配。先用 checked 乘法计算 `num_pages * SIZE`，再向下对齐起点。
`align_pow2` 表示**对齐字节数**，不是指数；本地固定版本要求它是至少一页的 2 次幂。
如果新起点低于 `b_pos`，分配失败且状态不变。

按题目原始设计，页不回收；`dealloc_pages` 是明确的空操作。
为满足大对齐而跳过的空间也永久保留，因此 `used_pages` 包括这些对齐间隙。
`available_pages` 则先把字节游标向上按页对齐，计算空闲区中还能容纳的完整页数。

### 补充内存的限制

单区间 bump 不能表示任意多段内存。本实现只接受紧接 `end` 的完整页区域，并要求还没有分配页面。
重叠返回 `MemoryOverlap`；其他不受支持的扩展返回 `InvalidParam`，不伪装成成功。
[alt_axalloc](../arceos/modules/alt_axalloc/src/lib.rs) 的两层添加接口也改为真实转发，不保留 `unimplemented!()`。

## 2. 框架：Vec 如何拿到内存？

```text
Vec::with_capacity / 集合内部申请
  → Rust alloc / GlobalAlloc
  → alt_axalloc::GlobalAllocator
  → SpinNoIrq 锁
  → EarlyAllocator 的字节接口
```

启动时则是另一条链：

```text
axruntime::init_allocator
  → axhal 提供可用物理内存区域
  → 转为当前内核可访问的虚拟地址
  → alt_axalloc::global_init
  → EarlyAllocator::init
```

算法本身不需要知道 QEMU、SBI 或任务调度；包装层处理全局分配器注册和并发保护，运行时提供内存。
与普通 `axalloc` 的选择由特性决定。本题不同时启用两套全局分配器。

## 3. 总体：为什么用简单分配器做替换实验？

重点是让同一个应用通过稳定接口使用另一个内存策略，而不是把这个早期分配器包装成通用高性能堆。
它适合短期初始化或批量生命周期一致的对象，不适合长期运行、任意交错释放的负载。

练习的 `Vec<usize>` 有 3,000,000 个元素。在 RV64 上仅元素区就需要 24,000,000 字节，约 22.9 MiB；
排序还可能申请临时空间，因此仅有一个很小的静态数组并不能正确满足需求。
本实现没有缩小 N、跳过排序或硬编码成功输出。

## 4. 实测

```sh
export RUSTUP_TOOLCHAIN=nightly-2024-09-04
export PATH="$PWD/tmp/tools:$PATH"
./scripts/test-alt_alloc.sh
cd arceos
cargo test -p bump_allocator --target x86_64-unknown-linux-gnu
```

本机 QEMU 输出 `Bump tests run OK!` 和 `alt_alloc pass`。
三个单元测试覆盖双端不重叠、对齐、最后一次字节释放后的回退、页面不回收、失败状态保持、算术溢出和扩展限制。
日志保存在 `tmp/learning/03/`；线上结果单独核验。

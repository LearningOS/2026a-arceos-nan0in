# 第四题：在 no_std 应用库中提供真正的 HashMap

依据：[本期指南](STUDENT_GUIDE.md)、本地 `axstd` 的 alloc 特性与集合导出，以及
[Rust alloc 的集合文档](https://doc.rust-lang.org/alloc/collections/index.html)。
本实现是教学用哈希表子集，不冒充完整的 Rust std API。

## 1. 细节：为什么原来的导出不够？

应用用 `extern crate axstd as std`，因此 `std::collections` 实际指向课程应用库。
原实现只重导出了 `alloc::collections`，其中没有应用需要的 `HashMap`。
不能用 `BTreeMap` 起一个 HashMap 的别名来回避题目：树和哈希表是不同的数据结构。

新增文件：

- [collections/mod.rs](../arceos/ulib/axstd/src/collections/mod.rs)：保留原来的 alloc 集合，并导出新类型。
- [hashmap.rs](../arceos/ulib/axstd/src/collections/hashmap.rs)：真正的分桶哈希表实现。

### 数据布局与哈希

表结构为 `Vec<Vec<(K, V)>>`，外层为桶，内层保存哈希碰撞的键值对；另存一个条目数。
桶数始终为 2 次幂，因此 `hash & (bucket_count - 1)` 可以定位桶。
`Hash` trait 负责将键输入 `Hasher`；私有 FNV-1a hasher 逐字节更新 64 位状态。
空表不申请桶，第一次插入时创建 16 个桶。

### 插入与扩容

先在目标桶中按 `Eq` 找相等的键。相等时替换值并返回旧值，条目数不变。
新键插入前，若负载达到 3/4，就把桶数加倍，并对所有旧键重新定位。
旧桶下标不能直接沿用，因为桶数已改变。
再哈希时移动键和值，不要求它们实现 Clone，也不把迁移误算成新增条目。

### 查找、删除与遍历

- `get` 只搜索对应桶；借助 `Borrow<Q>`，String 键支持用 `&str` 查找。
- `remove` 在桶内定位并移除元素，减小条目数；不保证桶内次序。
- `iter` 展平所有桶，返回键和值的引用，不复制条目；遍历次序未定义。
- `len`、`is_empty` 与 `Default` 提供当前子集需要的基本行为。

测试用的强制碰撞键会把不同键送入同一桶，用来验证实现没有把“哈希相同”误当成“键相等”。

## 2. 框架：集合接口与内存机制分离

```text
应用 std::collections::HashMap
  → axstd::collections::HashMap
  → Hash / Eq / Borrow 等 core trait
  → alloc::vec::Vec 管理桶及条目
  → 当前系统的全局分配器
```

对应用只暴露集合行为；哈希表不直接访问硬件，也不决定底层物理页如何分配。
本题应用用正常 alloc 配置；第三题替代分配器是另一个应用配置，不要把两个练习的特性混为一谈。
本次没有修改 Cargo 配置或锁文件，也没有借用未声明的传递依赖。

## 3. 总体：可用接口不等于完整标准库

本实现足以完成 50,000 个 String 键的真实插入和遍历，且支持额外的查找、替换和删除。
它不是 std HashMap 的全部接口：没有 Entry、自定义 BuildHasher、全部迭代器或完整容量管理 API。
FNV 的确定性避免依赖系统随机源，但不抵抗针对碰撞的恶意输入；最坏查找可退化为线性，构建可退化为平方时间。
因此不能把本题的通过理解为生产级抗碰撞实现。

## 4. 实测及环境差异

原版 QEMU 测试成功输出 `test_hashmap() OK!`、`Memory tests run OK!` 和 `support_hashmap pass`。
此外直接用课程 rustc 为同一份哈希表源码构建独立单元测试，覆盖强制碰撞、扩容、替换、删除、借用查找和空表。
两个独立测试均通过，日志位于 `tmp/learning/04/isolated-unit.log`。

尝试整个 `axstd` 的 x86_64 宿主 `cargo test` 时，固定依赖 `x86_64 0.14.13` 的 Step trait 与课程旧 nightly 不兼容，
在编译依赖阶段失败（原日志 `tmp/learning/04/unit.log`）。未为此修改依赖或评测配置。
这是额外宿主测试的环境限制；RISC-V QEMU 集成测试实际通过，两个结论须分开记录。

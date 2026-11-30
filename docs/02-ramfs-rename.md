# 第二题：RAM 文件系统重命名

## 1. 细节：不是复制文件，而是替换目录项的名字

依据：[本期指南](STUDENT_GUIDE.md)、`axfs_vfs` 与 RAMFS 的本地源码，以及
[ArceOS 教材的文件系统初始化流程](https://rcore-os.cn/arceos-tutorial-book/ch03-03.html)。
依赖锁定的 VFS 实际版本为 0.1.2；不要照着其他版本的接口直接写代码。

应用在 `/tmp/f1` 写入 `hello`，随后改名为 `/tmp/f2` 并读回内容。
`/tmp` 是独立挂载的 RAMFS：即使练习同时注册了自定义根文件系统，也必须沿 `mounts.rs` 和 `root.rs` 确认实际后端。

### 目录结构和所有权

`arceos/axfs_ramfs/src/dir.rs` 的目录节点用 `BTreeMap<String, VfsNodeRef>` 保存子项。
键是名字，值是指向节点的 `Arc<dyn VfsNodeOps>`。文件数据在文件节点中，不在目录键中。
改名只替换键并保留原来的 Arc，因此已打开文件仍指向同一个节点，数据也不需要复制。
`Weak` 保存自身和父目录的弱引用，避免父子引用形成永不释放的 Arc 环。

### 实现步骤

1. `split_parent` 将路径拆成父目录路径和最后一个名字；拒绝空名字、`.` 和 `..`。
2. 从当前目录解析两个父目录。使用 `Arc::ptr_eq` 比较节点身份，而不是比较路径字符串。
3. 不同父目录返回 `Unsupported`：本题要求 rename，不实现跨目录 move。
4. 把目录 trait object 转回 `DirNode`，取得其 children 写锁。
5. 在同一锁内检查源是否存在、是否同名、目标是否已存在。
6. 创建新名字，再移除旧键、插入原节点。一次持锁覆盖完整目录项更新过程。

同名操作在源存在时成功；源不存在时仍报 `NotFound`。失败检查在移除源之前完成。
直接调用本 RAMFS 后端时，已存在的目标返回 `AlreadyExists`。
目录内的更新受写锁保护，但这不代表整个文件系统的所有跨层操作都获得了 POSIX 级事务保证。

### 容易漏掉的框架问题

原 `RootDirectory::rename` 只对源路径去掉挂载前缀，却把完整目标路径传给后端。
例如后端收到的是 `f1` 与 `/tmp/f2`，两个路径不在同一命名坐标系。
因此必须对目标也做挂载解析，确认两个路径属于同一个文件系统，再把两个内部路径一起交给后端。
跨文件系统操作返回 `Unsupported`，挂载点自身不允许被重命名。

另外，公开包装层原先会先删除目标，再处理源。本次增加了源存在检查和同路径短路，避免缺失源或同路径操作直接删掉文件。
保留了原包装层的覆盖目标行为；它与后端直接调用的 `AlreadyExists` 语义不同。
当前包装层仍不是通用的原子覆盖实现，本文不把本题结果等同于完整 POSIX rename。

## 2. 框架：路径属于哪一个文件系统？

```text
应用 std::fs::rename（这里 std 是 axstd 别名）
  → arceos_api 文件系统接口
  → axfs API / root 包装层
  → RootDirectory：定位源、目标挂载点并转换路径
  → RAMFS 的 DirNode::rename
  → children 中替换名字，保留 Arc 节点
```

源码导航：

- [应用](../arceos/exercises/ramfs_rename/src/main.rs)
- [根目录与挂载解析](../arceos/modules/axfs/src/root.rs)
- [挂载构造](../arceos/modules/axfs/src/mounts.rs)
- [目录操作](../arceos/axfs_ramfs/src/dir.rs)
- [单元测试](../arceos/axfs_ramfs/src/tests.rs)

VFS trait 定义共同接口；RAMFS 实现内存中的目录和文件；挂载层负责全局路径到后端路径的转换。
如果仅修改应用打印成功标记，或者把文件内容重新写一遍，都没有完成这个接口契约。

## 3. 总体：组件化的价值与边界

同一套应用文件 API 可以连接 RAMFS、FATFS 等不同实现。应用无需知道目录树背后的存储结构。
本题练习的是：上层负责路径路由，下层负责节点状态；修复应落在真正拥有该职责的层。
RAMFS 的文件数据存于内存，正常关机后不会持久保存。这与第一题的控制台输出属于不同的可选系统能力。

## 4. 实测与复现

```sh
# 仓库根目录，沿用第一题安装的本机工具
export RUSTUP_TOOLCHAIN=nightly-2024-09-04
export PATH="$PWD/tmp/tools:$PATH"
./scripts/test-ramfs_rename.sh

# 针对 RAMFS 的宿主单元测试
cd arceos
cargo test -p axfs_ramfs --target x86_64-unknown-linux-gnu
```

本机 QEMU 输出实际读回的 `hello` 和 `ramfs_rename pass`。
单元测试包含原有目录树测试，以及新增的内容保留、节点身份、同名、缺失源、跨目录、目标冲突和非法名字检查。
原始日志在 `tmp/learning/02/`。线上结果须另以 Actions 与成绩回执为准。

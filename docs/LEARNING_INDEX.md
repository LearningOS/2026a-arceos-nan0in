# 六题学习笔记与验证入口

每篇按 **代码细节 → 组件框架 → 总体设计 → 实测与边界** 展开。
教材说明设计思想，本期指南说明任务范围，当前源码与真实运行结果说明实际行为。

1. [彩色输出](01-print-with-color.md)：应用与启动、输出路径。
2. [RAMFS 重命名](02-ramfs-rename.md)：挂载路由、节点身份和目录项。
3. [替代分配器](03-alt-alloc.md)：双端游标、对齐、资源生命周期。
4. [HashMap](04-support-hashmap.md)：no_std 集合接口与真实哈希表。
5. [文件映射](05-sys-map.md)：系统调用、用户地址空间与错误回滚。
6. [最小 Hypervisor](06-simple-hv.md)：Guest 执行、二阶段映射和退出模拟。

## 总体地图

```text
应用需求
  ├─ Unikernel 直接调用应用库 → 输出 / 文件 / 动态内存 / 集合
  ├─ 用户程序 ecall → 系统调用分发 → 用户页表 / 文件映射
  └─ Guest 内核退出 → Hypervisor → 虚拟 CSR / MMIO / SBI
              ↓ 复用
        运行时、硬件抽象、内存、文件系统和基础算法
```

接口相似不等于保护边界相同，练习通过也不等于支持了完整 POSIX、std 或通用虚拟机平台。
各篇分别列明当前实现支持和未实现的范围。

## 环境

首选仓库 README 的固定课程容器。当前镜像已成功下载，包含课程 Rust、QEMU 8.2.2、musl 编译器及依赖缓存。
本机 QEMU 11.1.3、libclang 23 与旧课程依赖存在已记录差异；不要为适配它们随意更新 Cargo 锁文件或弱化评测。

第一题提交已线上确认 100/600 被接受。后续完整成绩以对应提交的 Actions、上传回执及 `gh-pages/course-2078.json` 为准。
本地日志和探针放在被忽略的 `tmp/learning/`，不提交磁盘镜像和构建产物。

## 课程环境完整复测（2026-11-30）

从工作区的受版本管理文件和新源码创建干净快照，在固定镜像内直接执行**未修改的**
`.github/scripts/grade.py`，而不是仅依赖单题脚本的退出码。
本地结果为 **600/600，6/6 通过**，每题的实际构建和运行退出状态均为 0。
这份本地结果标记为 `local-working-tree`，不冒用线上提交身份，也未直接调用成绩上传 API。

- 完整日志：`tmp/learning/all-course-grader.log`。
- 结构化结果：`tmp/verify-all/tmp/grade/result.json`。
- 镜像 digest：`sha256:6e2cd3cd113a743967fd9f1e8cc1456cde59913a3a02e5878b9086fe696c1bcf`。
- 附加单元测试：RAMFS、分配器、哈希表和指令模拟；见 `tmp/learning/all-course-unit.log`。

线上分数只通过本人账号推送后的正式工作流更新；完整结果仍需以该提交的上传接受回执核验。

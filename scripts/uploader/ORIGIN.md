# B 站网页投稿模块

特别感谢 [biliup](https://github.com/biliup/biliup) 的作者和贡献者。这里保留了 [v1.3.8](https://github.com/biliup/biliup/tree/v1.3.8/crates/biliup/src) 中网页投稿用到的 Rust 代码，原作者的版权和 MIT 授权全文见 [biliup-LICENSE](biliup-LICENSE)。该许可证对应来自 biliup 的部分。

## 来源与本地改动

- 上游版本为 `v1.3.8`，原始 GitHub 标签源码归档的 SHA-256 为 `d5b4c539844c42f951b89c8bf196318fb828f33ae92a690ea00d5ff6d93f0a6c`。
- `biliup/` 取自上游 `crates/biliup/src/`。保留 HTTP 客户端、错误处理、视频文件读取、线路探测、UPOS 分片上传、Studio 参数序列化、封面上传及网页投稿。删除下载器、其他站点、客户端投稿、稿件编辑、示例与无关测试。减少日志中的敏感内容。
- 凭据模块仅从本机登录文件读取网页 Cookie，上传器不写回登录文件，不包含账号、客户端密钥或登录实现。用户在本机完成扫码。投稿任务先由账号工具回读账号和近期稿件，确认失效再重新登录。
- [single_zone.rs](single_zone.rs) 是本项目的定制入口，检查娱乐分区参数。未传 `--submit` 时只预览序列化结果。真实投稿仍由项目逐条复核和进度命令发起。
- Cargo 工程只编译随包源码，通用 Rust 依赖由 [Cargo.lock](Cargo.lock) 锁定。依赖已缓存时在工作项目根目录运行 `sh uploader/build.sh --offline`。初次缺依赖且允许联网时去掉 `--offline`。不克隆或下载 biliup 源码仓库，不在 Skill 目录写构建产物。

本目录不包含登录与合集管理的命令行程序。该程序单独安装到工作目录的 `.tools/`，不参与网页投稿模块的编译。

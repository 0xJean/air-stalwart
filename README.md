# Air for Stalwart · Admin 0.1.1

基于 Stalwart WebUI 2.3.1 社区代码的独立界面，适用于管理后台和个人设置。保留服务端的认证、授权、JMAP 接口和数据模型。默认简体中文、浅色晴空蓝，可切换英语、深色和湖水绿。高级配置里没有译文的服务器字段保留原文。

应用提供管理后台和个人设置，并可在网关为 Stalwart 的独立登录页加载同源样式。密码、多因素认证、通行密钥和授权继续由 Stalwart 处理。项目不包含邮箱收发客户端和企业版专用模块。

[Air Mail MCP](apps/mcp/README.md) 是独立的 Rust 工具，可让 Agent 通过 Stalwart 管理接口查询邮箱、批量开户、修改配额、重置密码和停用账号。默认只读。它需要单独配置和启动，部署 webui.zip 不会启动 MCP 或开放写入权限。

构建管理界面需要 Node.js 22.22.1、npm 10、Python 3.11+。从源码包解压后在当前目录执行

```sh
npm ci --ignore-scripts
npm run setup
npm run check
npm run build
```

安装包 webui.zip、独立的构建源码归档和校验清单位于 output/release。只部署安装包。面向网络用户时，应按 AGPL 第 13 条显著提供对应版本完整源码的免费获取途径，例如可公开访问的版本链接。建议先读[安装和回退](docs/install.md)与[开发说明](docs/development.md)。许可和上游变更见 [NOTICE](NOTICE.md) 与 [AGPL-3.0-only](LICENSE)。

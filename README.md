# Air for Stalwart · Admin 0.1.1

基于 Stalwart WebUI 2.3.1 社区代码的独立界面，适用于管理后台和个人设置。保留服务端的认证、授权、JMAP 接口和数据模型。默认简体中文、浅色晴空蓝，可切换英语、深色和湖水绿。高级配置里没有译文的服务器字段保留原文。

应用提供管理后台和个人设置，并可在网关为 Stalwart 的独立登录页加载同源样式。密码、多因素认证、通行密钥和授权继续由 Stalwart 处理。项目不包含邮箱收发客户端和企业版专用模块。

使用 Node.js 22.22.1、npm 10、Python 3.11+。从源码包解压后在当前目录执行

```sh
npm ci --ignore-scripts
npm run setup
npm run check
npm run build
```

安装包 webui.zip、独立的构建源码归档和校验清单位于 output/release。只部署安装包。面向网络用户时，应按 AGPL 第 13 条显著提供对应版本完整源码的免费获取途径，例如可公开访问的版本链接。建议先读[安装和回退](docs/install.md)与[开发说明](docs/development.md)。许可和上游变更见 [NOTICE](NOTICE.md) 与 [AGPL-3.0-only](LICENSE)。

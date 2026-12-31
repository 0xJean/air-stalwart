# Air for Stalwart · Admin 0.1.0

基于 Stalwart WebUI 2.3.1 社区代码的独立界面，适用于管理后台和个人设置。保留服务端的认证、授权、JMAP 接口和数据模型。默认简体中文、浅色晴空蓝，可切换英语、深色和湖水绿。高级配置里没有译文的服务器字段保留原文。

本项目仅替换应用资源。邮箱收发客户端、Stalwart 服务端的密码和多因素认证页各自独立。这里不包含企业版专用模块。定位为本地候选版本，尚未进行生产部署或公开发布。

使用 Node.js 22.22.1、npm 10、Python 3.11+。从源码包解压后在当前目录执行

```sh
npm ci --ignore-scripts
npm run setup
npm run check
npm run build
```

可安装的 webui.zip、对应的 air-source.zip 和校验清单位于 output/release。建议先读[安装和回退](docs/install.md)与[开发说明](docs/development.md)。许可和上游变更见 [NOTICE](NOTICE.md) 与 [AGPL-3.0-only](LICENSE)。

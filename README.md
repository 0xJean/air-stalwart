<p align="center">
  <img src="docs/assets/air.svg" width="100%" alt="Air for Stalwart">
</p>

<p align="center">
  <strong>Stalwart 双语管理界面与 MCP 工具</strong>
</p>

<p align="center">
  <a href="README.en.md">English</a> &nbsp;·&nbsp;
  <a href="docs/install.md">安装指南</a> &nbsp;·&nbsp;
  <a href="apps/mcp/README.md">MCP</a> &nbsp;·&nbsp;
  <a href="docs/development.md">开发指南</a>
</p>

<p align="center">
  <a href="docs/assets/admin-zh.png"><img src="docs/assets/admin-zh.png" width="74%" alt="浅色管理后台，左侧为导航，右侧为邮箱账号列表和新建账号入口"></a>
  <a href="docs/assets/account-zh.png"><img src="docs/assets/account-zh.png" width="23%" alt="深色手机端个人设置，可更改语言、时区和安全选项"></a>
  <br>
  <sub>桌面管理后台　·　手机端个人设置　·　测试账号</sub>
</p>

Air for Stalwart 基于 [Stalwart WebUI 2.3.1](https://github.com/stalwartlabs/webui/tree/v2.3.1) 社区代码独立开发。**无需迁移邮箱**，原有账号、权限和邮件都保留在 Stalwart 上。日常收发邮件仍用你喜欢的客户端。

## 从一位用户到一百个邮箱

| 你想做的事 | 从这里开始 |
| --- | --- |
| 创建账号、管理域名、查看投递队列 | 安装 [Air Admin 0.1.1](docs/install.md)，访问 `/admin/` |
| 让用户自己调整语言、时区和安全设置 | 用普通账号访问同一个应用的 `/account/` |
| 让 Agent 查询邮箱、预览批量开户 | 单独运行 [Air Mail MCP 0.2.0](apps/mcp/README.md)，默认只开放查询 |

**界面和 MCP 可以单独使用。** 安装界面不会启动 MCP，运行 MCP 也无需替换原来的 WebUI。两者都在 Stalwart Community **1.4.0** 上做过隔离测试。

<details>
<summary><strong>看看登录页和新建账号表单</strong>　晴空蓝 · 湖水绿</summary>

<p align="center">
  <a href="docs/assets/login-blue.png"><img src="docs/assets/login-blue.png" width="48%" alt="晴空蓝浅色登录页"></a>
  <a href="docs/assets/login-lagoon.png"><img src="docs/assets/login-lagoon.png" width="48%" alt="湖水绿深色登录页"></a>
</p>

默认使用简体中文和浅色晴空蓝。切换到英文时，表单会保留已经填写的内容。没有译文的高级配置项会显示服务器原文。

<p align="center">
  <a href="docs/assets/create-zh.png"><img src="docs/assets/create-zh.png" width="100%" alt="正在填写新建账号表单，底部显示尚未保存的更改和创建按钮"></a>
</p>

</details>

## 安装管理界面

使用 Node.js 22.22.1、npm 10 和 Python 3.11+，在仓库根目录执行以下命令。

```sh
npm ci --ignore-scripts
npm run setup
npm run check
npm run build
(cd output/release && shasum -a 256 -c SHA256SUMS)
```

1. 在测试实例保存原有的应用包、资源地址和更新策略。将 `output/release/webui.zip` 放到 Stalwart 进程可读的版本目录中。
2. 在现有 WebUI 应用中更新 `resourceUrl`，保留应用 ID、挂载点和 OAuth 回调。重载应用资源后，分别用管理员和普通账号验证登录与退出。
3. 保留 `air-source.zip` 和 `SHA256SUMS` 供源码分发和校验。安装时只需要 `webui.zip`。Linux 也可以用 `sha256sum -c SHA256SUMS` 校验。

> [!NOTE]
> 输入密码、使用通行密钥或完成多因素认证时，浏览器会进入 Stalwart 独立提供的 `/login`。要让这一步也使用 Air 样式，请按[登录页配置](docs/install.md#第二步登录页)在网关加载同源样式表。认证仍由 Stalwart 处理。

[完整安装与回退步骤 →](docs/install.md)

## 让 Agent 预览一批新邮箱

> 在 example.test 为 user001 到 user100 各规划一个 3 GiB 的邮箱。先列出将创建、跳过和有冲突的地址，等我确认再执行。

[Air Mail MCP](apps/mcp/README.md) 通过本机 stdio 连接 Agent，通过 HTTPS 调用 Stalwart 管理接口。它支持查询、开户、修改配额、重置密码和停用账号，不提供读信、发信或删除账号的工具。

在 macOS 或 Linux 上使用 Rust 1.90+ 构建。

```sh
cd apps/mcp
cargo build --release --locked
./target/release/air-mail-mcp --version
```

先用[只读策略](apps/mcp/policy.example.json)和[客户端示例](apps/mcp/client.example.json)验证连接。要运行上面的示例，再为指定域名和前缀启用 `create_mailboxes`，配置接收方公钥，并开启人工审批。

- **先核对计划。** 首次调用省略 `confirm`，只生成预览。确认码本身不能证明有人批准。钥匙串模式另需 Mac 本机认证，文件模式应由客户端把关。
- **按账号核对结果。** 批量操作可能部分成功。成功开户的密码写入加密交付文件，不在对话中显示。遇到 `unknown` 请先核对服务器记录，避免重复提交。

[权限配置、调用参数与故障处理 →](apps/mcp/README.md)

## 参与开发

- **改主题**　编辑[设计变量](packages/tokens/design.json)，运行 `npm run tokens` 生成样式。组件布局和原生登录页样式在 [packages/ui](packages/ui)。
- **补翻译**　界面文案在 [zh.json](packages/i18n/zh.json)，服务端表单的显示名称在 [schema.zh.json](packages/i18n/schema.zh.json)。保留字段标识和提交值。
- **验证改动**　运行 `npm run check`。修改登录、表单或移动布局时，按[开发指南](docs/development.md)在隔离实例中跑 Chromium 和 WebKit 测试。提交问题时请附版本、复现步骤和脱敏截图。

## 许可与上游

项目采用 [AGPL-3.0-only](LICENSE)。Air 与 Stalwart Labs 无隶属关系。社区版源码的选取记录见 [upstream.json](upstream.json)，企业版专用文件和片段已排除。版权和变更说明见 [NOTICE](NOTICE.md)。

部署修改版供用户通过网络访问时，请按 [AGPL 第 13 条](https://www.gnu.org/licenses/agpl-3.0.html#section13)在显著位置提供免费获取该部署版本完整对应源码的途径，例如指向同一版本源码归档的链接。

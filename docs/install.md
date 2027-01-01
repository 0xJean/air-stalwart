# 在独立实例安装与回退

[English](install.en.md) · [项目首页](../README.md) · [上游应用文档](https://stalw.art/docs/management/applications/)

测试目标为 Stalwart Community 1.4.0 和内置 WebUI 应用。先在测试实例演练。此包仅用于已有服务，不初始化真实邮箱。源码归档与安装包分离。给网络用户提供对应版本的公开源码链接，保留许可和上游声明。

1. 执行 npm run build，在 output/release 运行 shasum -a 256 -c SHA256SUMS。确认本机保留旧版应用安装包、校验和、应用 ID、挂载点、旧资源 URL 和原更新策略。提前验证备用管理通道可用。
2. 把 webui.zip 复制到 Stalwart 进程可读的版本化只读目录。使用容器时路径以容器内为准，例如 file:///opt/air/0.1.1/webui.zip。不要把应用文件解压覆盖服务器目录。
3. 在原 WebUI 对应的 Application 上只更新 resourceUrl。保持现有的应用标识、两个路由、OAuth 权限和回调配置。避免上游自动更新意外覆盖自定义包。在测试环境中重新加载应用资源。隔离测试通过重启临时进程验证，真实部署请单独安排维护窗口。
4. 分别从 /admin/ 和 /account/ 进入，检查资源加载、认证回调、普通用户权限、退出和主题。密码及多因素认证会经过服务端独立的 /login 流程。应用的深层 URL 需要由 Stalwart 正确注入 base 和 OAuth 元数据。
5. 回退时先撤下对应的登录样式引用，通过原应用或备用管理通道恢复旧资源 URL 和更新策略，重新加载后核对账号和应用页面。只回退界面不会撤销用户实际提交的数据变更。

## 第二步登录页

Stalwart 独立提供 /login。更新应用后，按构建输出中的 Native login stylesheet 路径，在网关仅为 /login 的 HTML 响应在 `</head>` 前加入下列两个同源标签。将 HASH 替换成构建打印的实际指纹。保留原始样式、所有脚本和授权信息。

```html
<link rel="icon" type="image/svg+xml" href="/admin/air-mark-v1.svg">
<link rel="stylesheet" href="/admin/assets/air-auth-HASH.css">
```

若上游始终返回 gzip 格式，网关需要先解压响应，再插入标签。Nginx 可在仅监听回环地址的内部代理启用 gunzip，在外侧代理清空发给内部代理的 Accept-Encoding，使用 sub_filter 仅替换一次。继续向服务端传递原有的主机名、协议、客户端地址和完整请求。保留缓存限制和 CSP。不要把认证页面保存为静态副本。

升级时检查返回的页面确实包含一次样式引用、样式与图标均为 200、两条入口都能成功回调。服务端调整 DOM 或登录路由后，应重新验证主题。深浅模式使用登录页原生开关，应用中的可选配色只在应用内生效。

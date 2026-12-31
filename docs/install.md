# 在独立实例安装与回退

测试目标为 Stalwart Community 1.4.0 和内置 WebUI 应用。先在测试实例演练。此包仅用于已有服务，不初始化真实邮箱。不要把其中的源代码下载链接改成私有仓库地址。

1. 执行 npm run build，在 output/release 运行 shasum -a 256 -c SHA256SUMS。确认本机保留旧版应用安装包、校验和、应用 ID、挂载点、旧资源 URL 和原更新策略。提前验证备用管理通道可用。
2. 把 webui.zip 复制到 Stalwart 进程可读的版本化只读目录。使用容器时路径以容器内为准，例如 file:///opt/air/0.1.0/webui.zip。不要把应用文件解压覆盖服务器目录。
3. 在原 WebUI 对应的 Application 上只更新 resourceUrl。保持现有的应用标识、两个路由、OAuth 权限和回调配置。避免上游自动更新意外覆盖自定义包。在测试环境中重新加载应用资源。隔离测试通过重启临时进程验证，真实部署请单独安排维护窗口。
4. 分别从 /admin/ 和 /account/ 进入，检查源码下载、资源加载、认证回调、普通用户权限、退出和主题。密码及多因素认证会经过服务端独立的 /login 流程。应用的深层 URL 需要由 Stalwart 正确注入 base 和 OAuth 元数据。
5. 回退时通过原应用或备用管理通道恢复旧资源 URL 和更新策略，重新加载后核对账号和应用页面。只回退界面不会撤销用户实际提交的数据变更。

[上游应用文档](https://stalw.art/docs/management/applications/)

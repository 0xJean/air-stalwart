# 开发与验证

- apps/admin 保持上游的 React、TypeScript、JMAP 和动态表单结构。packages/tokens/design.json 维护设计变量。修改后运行 npm run tokens。主题映射和组件布局分别在 packages/themes 与 packages/ui。运行 npm run dev 只启动本机前端，真实认证需要下方隔离实例。
- 英文键位在 apps/admin/src/i18n/en.json。静态译文在 packages/i18n/zh.json。schema.zh.json 仅翻译展示标签和说明，避免修改路由、枚举值和提交内容。未知标签显示原文。
- npm run check 验证展示数据、主题输出、许可、文件边界、类型和 lint。npm run build 在空的 Vite 输出上生成应用和可独立重建的源码包。打包采用显式清单。登录页样式在 packages/ui/auth.css，复用相同的设计变量与波纹图形。源码归档独立保留，不嵌入 webui.zip。不要把私有品牌、实际信箱、测试记录、部署配置或凭据放进发布源码。
- 复核上游时在本地 Git 仓库获取 upstream.json 指定的提交，运行 python3 -B scripts/upstream.py output/review。目标必须是新目录。升级时使用 --revision 指定新提交，检查投影、许可、锁文件和服务端兼容性后再移植修改。不要合并包含企业模块的完整上游目录。

## 本机集成测试

需要本地 Unix socket 上的 Docker、OpenSSL 3、Node、Python 和 Playwright。请先构建，再执行

```sh
npx playwright install chromium webkit
docker pull --platform linux/amd64 stalwartlabs/stalwart:v1.4.0
npm run test:install
# 在隔离实例增加回退和再次安装验证
npm run test:install -- --rollback /path/to/verified-original-webui.zip
```

临时容器使用无网络模式、内存文件系统和合成账号。测试通过随机本机 HTTPS 端口访问容器内的回环接口。浏览器仅在测试上下文接受临时自签证书。测试结束销毁容器。WebKit 的移动视口测试无法替代 iOS 真机验收。

## 更新项目首页

同步维护 [中文](../README.md)和 [English](../README.en.md) 两版。测试截图默认写入 `output/playwright`，不会自动发布。只选用隔离实例的合成数据，逐张检查域名、账号、输入框和地址栏后，再将选中的图片放入 `docs/assets`。新增文件须列入 `scripts/check.py` 的源码清单。构建后检查两版首页在源码包中都能离线显示图片。

## 汉化范围

每次测试都会比对英文与中文静态键名和插值变量。隔离实例提供的布局名称、全部列表定义和 14 个核心表单中用于展示的标题、列名和标签必须存在于字典中。高级表单、帮助文案、枚举值的显示名和服务器返回的自由文本仍可回退至英文。此检查不代表所有配置组合都在浏览器中逐项验证过。

# Air Mail MCP 0.2.0

Air Mail MCP 是独立运行的 stdio 服务。它通过 HTTPS 调用 Stalwart 的管理 JMAP，已在 **Stalwart 1.4.0 内置目录**上测试。它不监听网络端口，也不需要安装 Air 管理界面。只运行管理界面不会启用 MCP。

默认只开放查询。要让 Agent 批量开户，建议只额外开放 `create_mailboxes`，保留人工批准。服务不提供读信、发信、删除账号或任意 JMAP 调用。

## 1. 准备工具

macOS 本地包提供 Apple 芯片和 Intel 通用程序，使用本地临时签名。也可以在 Linux 或 macOS 上用 Rust 1.90+ 从仓库根目录构建。

```sh
cd apps/mcp
cargo build --release --locked
target/release/air-mail-mcp --version
```

把 `air-mail-mcp` 放到 MCP 主机，例如 `/opt/air-mail/air-mail-mcp`。把 `air-mail-delivery` 放到密码接收方控制的设备。下文使用示例路径，按实际路径替换。

## 2. 先接只读

1. 在 Stalwart 上准备专用服务账号。使用普通 User 基础角色，通过 Merge 增补下表所需权限。以该账号签发继承其权限的 API Key。不要继承管理员账号的权限。
2. 把 [policy.example.json](policy.example.json) 复制为 `/etc/air-mail/policy.json`，修改站点和域名。在 macOS 上可以按下节使用钥匙串。选择文件方式时，把 Key 原文单独写入 `/etc/air-mail/api-key`，保留 `API_` 前缀。使用运行服务的用户拥有的普通文件，权限设为 `0600`，放在受保护的目录里。避免通过聊天、命令行参数、客户端配置或仓库传递密钥。
3. 执行下方检查。它读取会话和配置域的目录，成功时返回 `connected: true` 和 `writes_tested: false`。写权限需要另行验证。若代理返回其他站点或路径的 API URL，请先核对 Stalwart 的公开地址设置。
4. 参考 [client.example.json](client.example.json) 在客户端添加本地 stdio 服务。支持交互式工具审批的客户端应开启写操作确认。变更策略后重启 MCP 进程，API Key 在每次操作时重新读取。

```sh
/opt/air-mail/air-mail-mcp --config /etc/air-mail/policy.json --check
```

| 所需能力 | 在专用账号上增补的权限 |
| --- | --- |
| 查询与写前核对 | `sysDomainQuery`、`sysDomainGet`、`sysAccountQuery`、`sysAccountGet` |
| 创建普通邮箱 | `sysAccountCreate` |
| 修改配额、重置密码或停用 | `sysAccountUpdate` |

Stalwart 会检查创建者能否授予新账号所需权限。隔离测试中，只给管理方法权限并替换全部基础权限会导致开户失败。保留 User 基础角色、合并上述权限，再让 Key 继承该专用账号，已通过整套测试。参阅 [Stalwart 权限规则](https://stalw.art/docs/auth/authorization/permissions/)、[API Key](https://stalw.art/docs/auth/authentication/api-key/) 和 [账号管理](https://stalw.art/docs/auth/accounts/manage/)。

**隔离执行身份。** 域名、前缀和可用工具由本服务限制，原生管理 Key 的权限可能更宽。同一系统用户下，拥有任意 Shell 或文件操作能力的 Agent 也能访问该用户的文件。若要把限制作为安全边界，请让受控启动器以独立用户运行 MCP，限制 Agent 访问配置、Key、状态目录及启动器。优先在接收方独立设备保管私钥。使用同一台 Mac 时，可以用下面的独立交付程序与系统授权。

### macOS 钥匙串与本机审批

仅在 Mac 上使用。保留两个程序各自的签名和固定安装路径。先按第 3 节准备好最终策略和公钥。移除 `api_key_file`，改为 `"api_key_keychain": "mail-lab-01"`，两种密钥来源只能选一种。标签可使用 1 到 64 位英文字母、数字、点、短横线或下划线。

由可信的密钥管理器把 API Key 直接通过管道送入以下命令的标准输入。不要把密钥写进命令、环境变量或 MCP 配置。命令拒绝在终端中交互输入，也不会覆盖已有项目。

```sh
air-mail-mcp --config /etc/air-mail/policy.json --import-keychain
```

- 钥匙串项目名为 `Air Mail MCP - mail-lab-01`。程序按解析后的完整策略和自定义 CA 内容查找密钥。站点、工具范围、配额、接收公钥等变化后需要重新导入。先验证新策略，再撤销不再使用的服务端 Key 和本机旧项目。替换临时签名的程序后，macOS 可能要求重新允许访问该项目。仅对核实过的程序授权。
- 在这个模式下，预览标注 `local_approval_required: true`。即使提交了有效的确认码，服务也要在 Mac 上发起设备所有者认证。核对操作、域名、数量、配额和 `preview_id` 后再批准。拒绝、等待超过 75 秒或系统无法认证都会停止写入。授权后重新读取目录，继续核对确认码有效期与目标状态。无人值守的机器应保留只读。
- 如果希望私钥也保存在本机，下面三个命令分别生成、查看公钥和解密。私钥单独放在 `Air Mail Delivery` 项，解密时需通过本机认证。新建后应保留受保护的恢复途径。仅凭公钥无法恢复私钥，丢失私钥后需要重新设置未交付的密码。

```sh
air-mail-delivery keygen-keychain mail-lab-01
air-mail-delivery public-keychain mail-lab-01
air-mail-delivery open-keychain mail-lab-01 credentials.age new-credentials.json
```

## 3. 开放批量开户

在接收方设备的受保护目录运行一次。第一个命令新建私钥并只打印公钥。第二个命令用于再次查看公钥。妥善备份私钥。

```sh
air-mail-delivery keygen recipient.key
air-mail-delivery public recipient.key
```

在 MCP 主机为服务账号创建权限为 `0700` 的持久目录 `/var/lib/air-mail`。将公钥整行填入策略的 `age_recipient`，把 `allowed_actions` 设为 `["create_mailboxes"]`。按需加入其他写工具名。程序接受 [age](https://docs.rs/age/latest/age/) 的混合加密收件人格式，可使用随附工具生成。

- `origin` 是 HTTPS 站点，不带路径、末尾斜线或用户信息。会话入口为 `/jmap/session`，API 必须为同源 `/jmap/`。私有 CA 可填写 `ca_certificate` 的 PEM 文件绝对路径。服务禁止重定向，不使用环境代理。
- `allowed_domains` 精确匹配小写域名。示例的 `allowed_prefixes` 仅允许以 user 开头的本地名，空列表表示不限前缀。`protected_addresses` 接受完整的小写邮箱地址。
- 只管理普通本地 User。跳过服务账号、系统保留名、特权账号、群组成员、外部用户和额外授权的账号。禁用域、租户域和外部目录不开放操作。保留名包括 admin、root 和 postmaster。
- `max_batch` 控制单次请求数量，默认 100，范围 1 到 500。`max_quota_mib` 控制每个账号可设的最大配额，默认 3072 MiB。它们不限制累计开户数量或总容量。先核实服务器可用空间和实际容量政策。
- 只要启用开户或改密，就必须配置接收方公钥。所有写实例应共用一个本机状态目录。执行前先在隔离环境验证能解开交付文件。

## 4. 给 Agent 的示例

> 预览在 example.test 开通 user001 到 user100，共 100 个独立邮箱，每个 3 GiB。列出跳过和冲突项，等我批准再执行。完成后汇总结果和交付文件位置，请勿显示密码。

对应 `create_mailboxes` 的首次调用参数如下。

```json
{
  "domain": "example.test",
  "series": { "prefix": "user", "start": 1, "width": 3, "count": 100 },
  "quota_mib": 3072
}
```

| 工具 | 参数与行为 |
| --- | --- |
| `list_mailboxes` | `domain` 必填，可带 `prefix`、`offset`、`limit`。默认每页 50，最多 100。按 `next_offset` 翻页，配额与已用空间单位为字节。 |
| `create_mailboxes` | 用上例的 `series` 或显式 `names` 数组，二选一。已有账号跳过。别名等冲突可能在服务器提交时才发现。 |
| `update_quota` | `domain`、`names`、`quota_mib`。不允许零配额，跳过低于当前已用空间的修改。 |
| `reset_password` | `domain`、单个 `name`。仅轮换唯一的本地密码，保留其他凭据。应预期用户需要重新登录。 |
| `disable_mailboxes` | `domain`、`names`。禁用登录和收发，保留数据及原有限制。**新来信可能退信**。恢复需在后台核实原权限并操作。 |

`name` 和 `names` 仅填 @ 前面的部分，例如 `user001`。使用小写 ASCII 字母、数字、点、短横线和下划线。开户和改密由服务生成独立密码，工具不接受明文密码。

写操作首次调用省略 `confirm`。查看 `preview`、`preview_id`、`ready`、`items` 与 `consequence`，无可执行项时没有确认码。获批后以原参数再调用一次，加上返回的 `confirm`。确认码有效期 5 分钟，绑定当前策略、执行身份和计划，成功领取后即失效。新的写操作会使此前的其他预览失效。目标发生相关变更时需要重新预览。**同一客户端能完成两次调用，确认码本身无法证明人已批准。** 钥匙串模式会额外要求本机认证，文件模式应在客户端执行审批。避免同时在其他管理入口操作相同账号。

## 5. 交付与故障处理

每个操作在 `data_dir/<operation_id>/` 留下 `report.json`。其中有地址、结果与错误分类，请按敏感数据管理。批次最多提交 25 个对象，也受会话上限约束。每个对象独立确认，整批没有事务回滚。遇到 `isError` 仍应读取 `structuredContent` 的逐项结果与 `totals`。

- `credentials_file` 为相对状态目录的路径。只交付 `credentials.age` 中已确认开户或改密成功的条目。把密文传给接收方，在受保护设备上解密到新的私有文件。明文是邮箱地址到密码的 JSON 映射。导入密码管理器后按本地保密要求处理明文。
- `archive_review` 列出确认创建的地址。若归档由固定 BCC 地址清单控制，管理员应另行核对覆盖范围。工具不修改全局 Sieve 或归档规则。
- `failed` 表示服务器明确拒绝，`not_sent` 表示尚未发送。先处理原因，再仅针对需要的条目重新预览。已成功的条目继续生效。
- `unknown` 或状态目录出现 `PENDING` 表示需要人工核对。该目录的写操作会暂停，查询仍可用。停止所有写实例，按 `PENDING` 中的操作编号比对报告、服务端目录和审计记录。保留现场及 `recovery.age`。恢复文件可能含未提交或失败的候选密码，切勿直接分发。若无法确认密码状态，按受控流程重新设置。核实所有实际写入、密码交付与归档后，管理员再将 `PENDING` 移入对应操作目录存档，重启并重新预览。禁止自动重试或清空状态目录。

```sh
air-mail-delivery open recipient.key credentials.age new-credentials.json
```

## 6. 本地验收

从仓库根目录执行，需 Rust、Python 3.11+、OpenSSL 和本机 Docker。测试启动无网络的临时 Stalwart 实例，通过真实 stdio 和本机 TLS 连接操作合成数据，在退出时清理。不需要生产 Key。

```sh
(cd apps/mcp && cargo fmt -- --check && cargo clippy --locked --all-targets -- -D warnings)
(cd apps/mcp && cargo test --locked && cargo build --locked)
docker pull --platform linux/amd64 stalwartlabs/stalwart:v1.4.0
python3 -B tests/mcp.py
```

测试已打包的程序时可指定 `python3 -B tests/mcp.py --bin-dir /opt/air-mail`。覆盖 100 个邮箱、加密交付、登录抽测、重复请求、权限变化、别名冲突以及写入后丢失回执的情况。

<p align="center">
  <img src="docs/assets/air.svg" width="100%" alt="Air for Stalwart">
</p>

<p align="center">
  <strong>Bilingual admin UI &amp; MCP for Stalwart</strong>
</p>

<p align="center">
  <a href="README.md">简体中文</a> &nbsp;·&nbsp;
  <a href="docs/install.en.md">Install</a> &nbsp;·&nbsp;
  <a href="#preview-a-batch-of-mailboxes">MCP</a> &nbsp;·&nbsp;
  <a href="#contributing">Develop</a>
</p>

<p align="center">
  <a href="docs/assets/admin-en.png"><img src="docs/assets/admin-en.png" width="74%" alt="Desktop admin console showing the user directory and Create user action in light mode"></a>
  <a href="docs/assets/account-en.png"><img src="docs/assets/account-en.png" width="23%" alt="Mobile account settings with locale, time zone and security options in dark mode"></a>
  <br>
  <sub>Admin console &nbsp; · &nbsp; Account settings &nbsp; · &nbsp; Test users</sub>
</p>

Air for Stalwart is an independent project built on the community code of [Stalwart WebUI 2.3.1](https://github.com/stalwartlabs/webui/tree/v2.3.1). **No mailbox migration is required.** Keep your accounts, permissions, and mail on your existing Stalwart instance, and keep using your preferred mail client to read and send messages.

## From one account to a hundred mailboxes

| Task | Where to start |
| --- | --- |
| Create users, manage domains, and inspect the delivery queue | Open [Air Admin 0.1.1](docs/install.en.md) at `/admin/` |
| Let users manage their own language, time zone, and security settings | Sign in at `/account/` with a regular account |
| Ask an agent to list mailboxes or preview a batch of new accounts | Run [Air Mail MCP 0.2.0](#preview-a-batch-of-mailboxes) separately. It starts read-only. |

**Use either component on its own.** Installing the UI leaves MCP disabled. MCP works with the original WebUI too. Both have been tested on isolated instances of Stalwart Community **1.4.0**.

<details>
<summary><strong>Explore sign-in and user creation</strong> &nbsp; Air Blue · Lagoon</summary>

<p align="center">
  <a href="docs/assets/login-blue.png"><img src="docs/assets/login-blue.png" width="48%" alt="Chinese sign-in screen in the light blue theme"></a>
  <a href="docs/assets/login-lagoon.png"><img src="docs/assets/login-lagoon.png" width="48%" alt="Chinese sign-in screen in the dark Lagoon theme"></a>
</p>

The UI starts in Simplified Chinese with a light blue palette. Switch to English from the top bar without losing your form entries. Advanced settings without a translation retain the server's original wording.

<p align="center">
  <a href="docs/assets/create-en.png"><img src="docs/assets/create-en.png" width="100%" alt="Create user form with unsaved changes and the Create action"></a>
</p>

</details>

## Install the web interface

Run these commands at the repository root with Node.js 22.22.1, npm 10, and Python 3.11+.

```sh
npm ci --ignore-scripts
npm run setup
npm run check
npm run build
(cd output/release && shasum -a 256 -c SHA256SUMS)
```

1. On a test instance, save the current application package, resource URL, and update policy. Copy `output/release/webui.zip` to a versioned directory Stalwart can read.
2. Update `resourceUrl` on the existing WebUI application. Preserve its ID, mounts, and OAuth callbacks. Reload the application resources and verify sign-in and sign-out with both an administrator and a regular account.
3. Keep `air-source.zip` and `SHA256SUMS` for source distribution and verification. Stalwart only needs `webui.zip`. On Linux you can also verify with `sha256sum -c SHA256SUMS`.

> [!NOTE]
> Stalwart handles password entry, passkeys, and multi-factor authentication at a separate `/login` endpoint. To carry the theme through that step, [load the same-origin stylesheet at the gateway](docs/install.en.md#native-sign-in).

[Installation and rollback guide →](docs/install.en.md)

## Preview a batch of mailboxes

> Plan 100 mailboxes on example.test, from user001 to user100, with 3 GiB each. Show me which addresses would be created or skipped and flag any conflicts. Wait for my approval before applying the plan.

Air Mail MCP speaks stdio to the agent and HTTPS to Stalwart's management JMAP API. It can list and create mailboxes, update quotas, reset passwords, and disable accounts. There are no tools to read or send mail or delete accounts.

Build on macOS or Linux with Rust 1.90+.

```sh
cd apps/mcp
cargo build --release --locked
./target/release/air-mail-mcp --version
```

Start with the [read-only policy](apps/mcp/policy.example.json) and [client configuration](apps/mcp/client.example.json). To try the example, enable only `create_mailboxes` for the intended domain and prefix, set the recipient's public key, and enable human approval.

- **Review the plan.** Omit `confirm` on the first call for a preview. A confirmation code alone does not establish human approval. Keychain mode requires local authentication on the Mac. In file mode, enforce approval in the client.
- **Check each result.** Batches can partially succeed. Passwords for confirmed creations go into an encrypted delivery file and stay out of chat. Reconcile any `unknown` results with the server before retrying.

[Permissions, tool arguments, and recovery guide (中文) →](apps/mcp/README.md)

## Contributing

- **Themes** &nbsp; Edit the [design tokens](packages/tokens/design.json) and run `npm run tokens`. Component layout and native sign-in styles live in [packages/ui](packages/ui).
- **Translations** &nbsp; UI strings live in [zh.json](packages/i18n/zh.json) and server-provided field labels in [schema.zh.json](packages/i18n/schema.zh.json). Preserve field IDs and submitted values.
- **Testing** &nbsp; Run `npm run check`. For sign-in, forms, or responsive layout changes, run the isolated Chromium and WebKit tests in the [development guide (中文)](docs/development.md). Include the version, reproduction steps, and redacted screenshots in bug reports.

## License and attribution

Air is licensed under [AGPL-3.0-only](LICENSE) and is independent of Stalwart Labs. [upstream.json](upstream.json) records the community source selection, excluding enterprise-only files and snippets. See [NOTICE](NOTICE.md) for attribution and changes.

If you run a modified version over a network, prominently offer users free access to the complete corresponding source for that deployment under [AGPL section 13](https://www.gnu.org/licenses/agpl-3.0.html#section13). A link to a matching source archive is one way to do this.
